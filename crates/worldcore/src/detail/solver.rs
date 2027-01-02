//! Steady-state stream-power landscape solver on a regular grid (one patch).
//!
//! Detachment-limited stream power `∂h/∂t = U − K·A^m·S` (n = 1) at steady state gives a
//! channel slope `S = (U/K)·A^(−m)` everywhere on the drainage tree. Integrating that slope
//! upstream from the base levels yields the steady-state surface for a given network
//! (Cordonnier et al. 2016, Schott et al. 2023). Re-routing water on the new surface and
//! repeating lets the network reorganise (captures, divide migration) until it settles
//! into a dendritic tree whose interfluves are the ridges and spurs.
//!
//! Above the channel head (`A < a_crit`) the slope follows the diffusive hillslope law
//! instead: `S ∝ A` (slope grows linearly with distance from the divide), which rounds
//! ridge crests into convex hilltops. Every slope is capped by a per-cell threshold
//! (`smax`, from rock strength).
//!
//! Two fields are free and driven by low-pass constraints so the eroded surface keeps the
//! coarse world's large-scale form:
//! - `u = U/K` (channel steepness) by the blurred relief above each cell's outlet: where
//!   the blurred solution sits above the blurred target, `u` is reduced, and vice versa;
//! - the effective slope cap by the local standard deviation of elevation: where the
//!   surface is rougher than the physical relief target (`sigma`), hillslopes are made
//!   gentler (and the mean constraint then raises the valley floors), so old, slowly
//!   uplifting ranges come out lower and rounder than young, fast ones.
//!
//! Everything here is sequential and uses only IEEE basic operations plus `crate::math`,
//! so a patch is bit-identical across platforms and thread counts.

// Index-heavy grid code: parallel arrays are clearer indexed than zipped.
#![allow(clippy::needless_range_loop)]

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use crate::math;

/// Cell kinds of a patch.
pub const FREE: u8 = 0;
/// Patch rim: fixed at the target, a base level.
pub const RIM: u8 = 1;
/// Sea, lake or endorheic sink: fixed base level.
pub const BASE: u8 = 2;
/// Patch rim cell where a major river of the level above leaves the patch: the only rim
/// cells major rivers (≥ [`BIG_RIVER_M2`]) may drain into, when the patch has any.
pub const RIM_OUT: u8 = 3;
/// Rim cell next to where a major river enters: fixed, but never a receiver (water
/// entering there cannot leave straight back through the rim).
pub const WALL: u8 = 4;
/// Trunk channel cell (rivers first): always drains to its `chan_next` cell (a fixed path);
/// its height is integrated with `u` held within 0.25–4× `u0` by the mean constraint, so
/// the trunk is a gently graded valley floor that the carved valleys follow.
pub const CHAN: u8 = 5;
/// "No successor" in `PatchInput::chan_next` (the channel ends: a fixed base level).
pub const NO_NEXT: u32 = u32::MAX;
/// Height (m) that water falls to at the coast, whatever the depth of the sea there.
const SEA_LEVEL: f64 = 0.0;
/// Runoff-weighted drainage area (m²) of a major river.
pub const BIG_RIVER_M2: f32 = 1e9;

/// Inputs for one patch, row-major `nx × ny` (x fastest).
pub struct PatchInput {
    pub nx: usize,
    pub ny: usize,
    /// Cell size along x and y (m).
    pub dx: f64,
    pub dy: f64,
    /// Large-scale target surface (m): the coarse world sampled at the fine cells.
    pub target: Vec<f32>,
    /// Initial surface (target plus fine noise) that seeds the first drainage network;
    /// fixed cells keep it as their height.
    pub init: Vec<f32>,
    /// `FREE`, `RIM` or `BASE`.
    pub kind: Vec<u8>,
    /// Runoff weight per cell (dimensionless, ≈ 1 for a temperate climate).
    pub weight: Vec<f32>,
    /// Drainage area entering from outside the patch (m², runoff-weighted), on the cells
    /// where coarser-level rivers cross the rim. Such cells never drain back into the rim.
    pub inflow: Vec<f32>,
    /// Threshold hillslope gradient from rock strength (rise / run).
    pub smax: Vec<f32>,
    /// Channel-head area (m², runoff-weighted).
    pub a_crit: Vec<f32>,
    /// Target standard deviation of elevation (m) at the constraint scale; ≤ 0 disables
    /// the relief constraint for the cell.
    pub sigma: Vec<f32>,
    /// Per-cell hash from global grid coordinates: jitters the steepest-descent choice so
    /// channels do not lock onto the 8 grid directions (same in every patch).
    pub jitter: Vec<u32>,
    /// Successor (cell index or [`NO_NEXT`]) of each [`CHAN`] cell; empty when there are none.
    pub chan_next: Vec<u32>,
    /// Least drainage area (m²) of each [`CHAN`] cell, 0 elsewhere: the river's own, which the
    /// ground around its head may not supply. Empty when there are no channels.
    pub chan_area: Vec<f32>,
    /// Least height (m) of each cell, for the rims of lakes. Empty when there are none.
    pub least: Vec<f32>,
    /// Greatest height (m) of channel cells below the outlet of a lake.
    pub most: BTreeMap<usize, f64>,
    /// Today's water where it differs from `weight` and `inflow`, which shape the ground.
    pub water: Option<WaterInput>,
}

/// Runoff weights and inflow (see [`PatchInput`]) of the water that flows today.
pub struct WaterInput {
    pub weight: Vec<f32>,
    pub inflow: Vec<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct SolverParams {
    pub iterations: u32,
    /// Area exponent m of the stream-power law (n = 1).
    pub m: f64,
    /// Box-blur radius (cells) of the low-pass constraints; three passes ≈ a Gaussian of
    /// σ ≈ radius.
    pub blur: usize,
    /// Initial `u = U/K` (m^(2m)).
    pub u0: f64,
    /// Exponent applied to the mean-constraint ratio each iteration (0 = no constraint).
    pub gain: f64,
    /// Exponent applied to the relief-constraint ratio each iteration (0 = off).
    pub relief_gain: f64,
    /// Hillslope smoothing passes applied to the final surface (rounds D8 knife edges).
    pub smooth: u32,
    /// Stochastic D∞ routing (else jittered D8).
    pub dinf: bool,
    /// Relative jitter of the D8 slope comparison (0 = plain steepest descent).
    pub d8_jitter: f64,
}

#[derive(Clone, Copy)]
struct Node {
    h: f64,
    i: u32,
}
impl PartialEq for Node {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Node {}
impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Node {
    // Min-heap on (h, i).
    fn cmp(&self, o: &Self) -> Ordering {
        o.h.total_cmp(&self.h).then(o.i.cmp(&self.i))
    }
}

/// Barnes et al. (2014) priority-flood with an epsilon gradient: pit-free in place.
fn fill(h: &mut [f64], kind: &[u8], nx: usize, ny: usize) {
    let mut seen = vec![false; h.len()];
    let mut heap = BinaryHeap::new();
    for (i, &k) in kind.iter().enumerate() {
        if k == WALL {
            seen[i] = true;
        } else if k != FREE {
            seen[i] = true;
            heap.push(Node {
                h: h[i],
                i: i as u32,
            });
        }
    }
    while let Some(Node { h: hc, i }) = heap.pop() {
        let (x, y) = (i as usize % nx, i as usize / nx);
        for (ox, oy) in OFFS {
            let (xn, yn) = (x as isize + ox, y as isize + oy);
            if xn < 0 || yn < 0 || xn as usize >= nx || yn as usize >= ny {
                continue;
            }
            let j = yn as usize * nx + xn as usize;
            if seen[j] {
                continue;
            }
            seen[j] = true;
            h[j] = h[j].max(hc + 1e-3);
            heap.push(Node {
                h: h[j],
                i: j as u32,
            });
        }
    }
}

/// D8 neighbour offsets; the receiver direction stored per cell indexes this table.
pub const OFFS: [(isize, isize); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (-1, 1),
    (1, -1),
    (-1, -1),
];
/// Cells beside `cell` on a grid of `n` cells, `nx` a row, each with its index into [`OFFS`].
pub(super) fn neighbors(cell: usize, nx: usize, n: usize) -> impl Iterator<Item = (usize, usize)> {
    let (x, y) = ((cell % nx) as isize, (cell / nx) as isize);
    OFFS.iter().enumerate().filter_map(move |(k, &(ox, oy))| {
        let (xn, yn) = (x + ox, y + oy);
        let inside = xn >= 0 && yn >= 0 && xn < nx as isize && yn < (n / nx) as isize;
        inside.then(|| (k, yn as usize * nx + xn as usize))
    })
}
/// "No receiver" (base level) in a direction field.
pub const NO_DIR: u8 = 255;

/// Reusable blur scratch (prefix sums and a transposed line).
#[derive(Default)]
struct Blur {
    tmp: Vec<f32>,
    line: Vec<f64>,
    pre: Vec<f64>,
}

impl Blur {
    /// Separable box blur of `v` into `out` with edge renormalisation, `passes` times.
    fn run(&mut self, v: &[f32], out: &mut [f32], nx: usize, ny: usize, r: usize, passes: u32) {
        out.copy_from_slice(v);
        if r == 0 {
            return;
        }
        self.tmp.resize(v.len(), 0.0);
        for _ in 0..passes {
            for y in 0..ny {
                self.line.clear();
                self.line
                    .extend(out[y * nx..(y + 1) * nx].iter().map(|&x| f64::from(x)));
                box1d(
                    &self.line,
                    r,
                    &mut self.pre,
                    &mut self.tmp[y * nx..(y + 1) * nx],
                    1,
                );
            }
            for x in 0..nx {
                self.line.clear();
                self.line
                    .extend((0..ny).map(|y| f64::from(self.tmp[y * nx + x])));
                box1d(&self.line, r, &mut self.pre, &mut out[x..], nx);
            }
        }
    }
}

/// Box filter of `src` written to `out[0], out[stride], …` (prefix sums: O(n), order-fixed).
fn box1d(src: &[f64], r: usize, pre: &mut Vec<f64>, out: &mut [f32], stride: usize) {
    let n = src.len();
    pre.clear();
    pre.push(0.0);
    let mut s = 0.0;
    for &v in src {
        s += v;
        pre.push(s);
    }
    for i in 0..n {
        let lo = i.saturating_sub(r);
        let hi = (i + r + 1).min(n);
        out[i * stride] = ((pre[hi] - pre[lo]) / (hi - lo) as f64) as f32;
    }
}

/// Diagnostics of one solve.
#[derive(Clone, Copy, Debug, Default)]
pub struct SolveStats {
    /// Mean |blurred(solution) − blurred(target)| over free cells at the end (m).
    pub lp_error_m: f64,
    /// Fraction of free cells whose receiver changed in the last iteration.
    pub reroute_frac: f64,
    /// Mean ratio of the local relief (std of elevation at the constraint scale) to its
    /// physical target over free land cells with a target.
    pub relief_ratio: f64,
    /// Area of major rivers (≥ [`BIG_RIVER_M2`]) injected through the rim (km²), and the part
    /// of it that reached an ordinary rim cell again within 12 cells (rim leakage).
    pub inflow_km2: f64,
    pub inflow_leak_km2: f64,
    /// Fraction of cells lowered by the final safety cap (3 σ above the low-passed target).
    pub capped_frac: f64,
}

/// Solver output.
pub struct Solved {
    pub height: Vec<f64>,
    /// Runoff-weighted drainage area (m²) of the final network, injected inflow included.
    pub area: Vec<f32>,
    /// The same for [`PatchInput::water`], when there is one.
    pub water: Option<Vec<f32>>,
    /// Receiver direction per cell (index into [`OFFS`]; [`NO_DIR`] for base levels).
    pub dir: Vec<u8>,
    pub stats: SolveStats,
}

/// Peak memory (bytes) of [`solve`] for `cells` cells: the inputs plus its scratch
/// (excluding the patch result kept afterwards, 9 bytes a cell).
pub fn scratch_bytes(cells: usize) -> usize {
    // Inputs: target, init, weight, inflow, smax, a_crit, sigma, jitter (4 B), kind (1 B),
    // chan_next and chan_area (4 B, when trunks cross the patch), least (4 B, near lakes), water
    // (8 B, near ice).
    let input = 7 * 4 + 4 + 1 + 2 * 4 + 4 + 2 * 4;
    // h (8), u, smax, smin, a, hb, f1-f3, blur tmp (4 each), rcv, order, ndon, fillp,
    // donors (4 each), dir + fill's `seen` (1 each), the fill heap (≤ 16).
    let scratch = 8 + 9 * 4 + 5 * 4 + 2 + 16;
    cells * (input + scratch)
}

/// Runoff-weighted drainage area (m²) of a `(weight, inflow)` along the receivers `rcv`,
/// whose `order` runs upstream.
fn drain(
    area: &mut [f32],
    (weight, inflow): (&[f32], &[f32]),
    cell_area: f64,
    order: &[u32],
    rcv: &[u32],
) {
    for (c, area) in area.iter_mut().enumerate() {
        *area = (cell_area * f64::from(weight[c])) as f32 + inflow[c];
    }
    for &c in order.iter().rev() {
        let r = rcv[c as usize] as usize;
        if r != c as usize {
            area[r] += area[c as usize];
        }
    }
}

/// Whether channel cell `c` has land beside it, and all of it is lower than the river.
fn above_its_banks(h: &[f64], kind: &[u8], nx: usize, c: usize) -> bool {
    let banks = neighbors(c, nx, h.len()).filter(|&(_, beside)| kind[beside] != CHAN);
    let highest = banks.map(|(_, beside)| h[beside]).max_by(f64::total_cmp);
    highest.is_some_and(|bank| bank < h[c])
}

/// Gives channel cells at least their river's own area. It is not passed on downstream, where
/// it would count the ground beside the channel twice.
fn raise(area: &mut [f32], chan_area: &[f32]) {
    for (area, &planned) in area.iter_mut().zip(chan_area) {
        *area = area.max(planned);
    }
}

/// Solves one patch.
pub fn solve(inp: &PatchInput, p: &SolverParams) -> Solved {
    solve_interruptible(inp, p, &|| false).expect("never interrupted")
}

/// Solves one patch, giving up (`None`) when `stop` returns true at the start of an
/// iteration. `stop` never affects the result of a solve that completes.
pub fn solve_interruptible(
    inp: &PatchInput,
    p: &SolverParams,
    stop: &dyn Fn() -> bool,
) -> Option<Solved> {
    let (nx, ny) = (inp.nx, inp.ny);
    let n = nx * ny;
    let mut h: Vec<f64> = inp.init.iter().map(|&v| f64::from(v)).collect();
    let least = |c: usize| {
        inp.least
            .get(c)
            .map_or(f64::NEG_INFINITY, |&v| f64::from(v))
    };
    for c in 0..n {
        if inp.kind[c] == FREE {
            h[c] = h[c].max(least(c));
        }
    }
    fill(&mut h, &inp.kind, nx, ny);
    let diag = math::sqrt(inp.dx * inp.dx + inp.dy * inp.dy);
    let dist = [inp.dx, inp.dx, inp.dy, inp.dy, diag, diag, diag, diag];
    let cell_area = inp.dx * inp.dy;
    let mut u = vec![p.u0 as f32; n];
    let mut smax: Vec<f32> = inp.smax.clone();
    let mut rcv: Vec<u32> = (0..n as u32).collect();
    let mut dir = vec![NO_DIR; n];
    let mut order: Vec<u32> = Vec::with_capacity(n);
    let mut a = vec![0.0f32; n];
    let mut hb = vec![0.0f32; n];
    let mut ndon = vec![0u32; n + 1];
    let mut fillp = vec![0u32; n];
    let mut donors = vec![0u32; n];
    // Constraint scratch (f32: low-pass fields need no more).
    let mut bl = Blur::default();
    let (mut f1, mut f2, mut f3) = (vec![0.0f32; n], vec![0.0f32; n], vec![0.0f32; n]);
    let mut stats = SolveStats::default();
    // The relief constraint may not flatten hillslopes below what the large-scale form
    // needs: twice the gradient of the low-passed target (drainage paths are sinuous).
    let mut smin = vec![0.0f32; n];
    let mut sig = vec![0.0f32; n];
    if p.relief_gain > 0.0 {
        bl.run(&inp.target, &mut f1, nx, ny, p.blur, 3);
        for y in 0..ny {
            for x in 0..nx {
                let c = y * nx + x;
                let gx =
                    f64::from(f1[y * nx + (x + 1).min(nx - 1)] - f1[y * nx + x.saturating_sub(1)])
                        / (2.0 * inp.dx);
                let gy =
                    f64::from(f1[(y + 1).min(ny - 1) * nx + x] - f1[y.saturating_sub(1) * nx + x])
                        / (2.0 * inp.dy);
                smin[c] = (2.0 * math::sqrt(gx * gx + gy * gy) + 0.02) as f32;
            }
        }
        // Relief the constrained large-scale form already has at this scale: the fine
        // network adds the physical target on top of it (in quadrature).
        let lp: Vec<f64> = f1.iter().map(|&v| f64::from(v)).collect();
        local_std(&lp, &mut bl, &mut f2, &mut sig, &mut f3, nx, ny, p.blur);
        for c in 0..n {
            let s = inp.sigma[c];
            sig[c] = if s > 0.0 {
                math::sqrt(f64::from(sig[c] * sig[c] + s * s)) as f32
            } else {
                0.0
            };
        }
    }
    let rim_dist = |c: usize| {
        let (x, y) = (c % nx, c / nx);
        x.min(y).min(nx - 1 - x).min(ny - 1 - y)
    };
    let iters = p.iterations.max(1);
    let has_outlets = inp.kind.contains(&RIM_OUT);
    for it in 0..iters {
        if stop() {
            return None;
        }
        // 1. Steepest-descent (D8) receivers. Cells carrying inflow from beyond the rim
        //    may not hand it straight back to the rim.
        let mut changed = 0usize;
        for y in 0..ny {
            for x in 0..nx {
                let c = y * nx + x;
                if inp.kind[c] == CHAN {
                    let r = inp.chan_next[c];
                    if r != NO_NEXT {
                        let r = r as usize;
                        let (ox, oy) = (
                            (r % nx) as isize - x as isize,
                            (r / nx) as isize - y as isize,
                        );
                        rcv[c] = r as u32;
                        dir[c] = OFFS
                            .iter()
                            .position(|&o| o == (ox, oy))
                            .map_or(NO_DIR, |k| k as u8);
                    }
                    continue;
                }
                if inp.kind[c] != FREE {
                    continue;
                }
                let guard = inp.inflow[c] > 0.0 || (has_outlets && a[c] >= BIG_RIVER_M2);
                let jr = u64::from(inp.jitter[c]);
                let (mut best, mut best_s, mut best_k) = (c, 0.0f64, NO_DIR);
                let (mut alt, mut alt_s, mut alt_k) = (c, 0.0f64, NO_DIR);
                for (k, (ox, oy)) in OFFS.iter().enumerate() {
                    let (xn, yn) = (x as isize + ox, y as isize + oy);
                    if xn < 0 || yn < 0 || xn as usize >= nx || yn as usize >= ny {
                        continue;
                    }
                    let j = yn as usize * nx + xn as usize;
                    if inp.kind[j] == WALL {
                        continue;
                    }
                    let mut s = (h[c] - h[j]) / dist[k];
                    if p.d8_jitter > 0.0 && s > 0.0 {
                        let r = crate::rng::to_unit(crate::rng::mix64(jr << 3 | k as u64));
                        s *= 1.0 + p.d8_jitter * (r - 0.5);
                    }
                    if guard && inp.kind[j] == RIM {
                        if s > alt_s {
                            (alt, alt_s, alt_k) = (j, s, k as u8);
                        }
                        continue;
                    }
                    if s > best_s {
                        (best, best_s, best_k) = (j, s, k as u8);
                    }
                }
                if best == c {
                    (best, best_k) = (alt, alt_k);
                }
                // Stochastic D∞: take the steepest triangular facet (Tarboton 1997) and
                // pick its cardinal or diagonal neighbour with probability set by where the
                // facet's flow direction lies between them (a hashed, per-cell draw, so the
                // network is stable across iterations). Unbiased flow directions break up
                // the straight 0°/45° channels and herringbone of plain D8.
                if p.dinf
                    && let Some(k) = dinf_pick(&h, c, x, y, nx, ny, inp.dx, inp.dy, jr)
                {
                    let (ox, oy) = OFFS[k];
                    let j = (y as isize + oy) as usize * nx + (x as isize + ox) as usize;
                    let ok = h[j] < h[c] && inp.kind[j] != WALL && !(guard && inp.kind[j] == RIM);
                    if ok {
                        (best, best_k) = (j, k as u8);
                    }
                }
                debug_assert!(best != c, "pit at {c}");
                if rcv[c] as usize != best {
                    changed += 1;
                }
                rcv[c] = best as u32;
                dir[c] = best_k;
            }
        }
        stats.reroute_frac = changed as f64 / n as f64;

        // 2. Topological order (base levels first) via donor lists.
        ndon.iter_mut().for_each(|v| *v = 0);
        for c in 0..n {
            let r = rcv[c] as usize;
            if r != c {
                ndon[r + 1] += 1;
            }
        }
        for c in 0..n {
            ndon[c + 1] += ndon[c];
        }
        fillp.copy_from_slice(&ndon[..n]);
        for c in 0..n {
            let r = rcv[c] as usize;
            if r != c {
                donors[fillp[r] as usize] = c as u32;
                fillp[r] += 1;
            }
        }
        order.clear();
        for c in 0..n {
            if rcv[c] as usize == c {
                order.push(c as u32);
            }
        }
        let mut head = 0;
        while head < order.len() {
            let c = order[head] as usize;
            head += 1;
            for k in ndon[c]..ndon[c + 1] {
                order.push(donors[k as usize]);
            }
        }
        debug_assert_eq!(order.len(), n);

        // 3. Runoff-weighted drainage area (m²), upstream first.
        drain(&mut a, (&inp.weight, &inp.inflow), cell_area, &order, &rcv);

        // 4. Steady-state surface integrated from the base levels: stream power below the
        //    channel head, linear (diffusive, convex) hillslopes above it, capped.
        for &c in &order {
            let c = c as usize;
            let r = rcv[c] as usize;
            if r == c {
                h[c] = f64::from(inp.init[c]);
                hb[c] = h[c] as f32;
                continue;
            }
            let planned = inp.chan_area.get(c).copied().unwrap_or(0.0);
            let (ac, ar) = (f64::from(inp.a_crit[c]), f64::from(a[c].max(planned)));
            let mut s = f64::from(u[c]) * math::pow(ar.max(ac), -p.m);
            if ar < ac {
                s *= ar / ac;
            }
            let s = s.min(f64::from(smax[c]));
            let below = h[r].max(SEA_LEVEL) + 1e-4;
            let rise = (s * dist[dir[c] as usize]).max(1e-4);
            h[c] = (h[r].max(SEA_LEVEL) + rise).max(least(c));
            if let Some(&most) = inp.most.get(&c) {
                h[c] = h[c].min(most.max(below));
            }
            hb[c] = hb[r].max(SEA_LEVEL as f32);
        }

        if it + 1 == iters {
            break;
        }
        // 5a. Mean constraint on relief above the outlet.
        if p.gain > 0.0 {
            for c in 0..n {
                f3[c] = inp.target[c] - hb[c];
            }
            bl.run(&f3, &mut f1, nx, ny, p.blur, 3);
            for c in 0..n {
                f3[c] = (h[c] - f64::from(hb[c])) as f32;
            }
            bl.run(&f3, &mut f2, nx, ny, p.blur, 3);
            for c in 0..n {
                // Trunk channels follow the constraint within a narrow band (a few times
                // `u0`): graded, never steeper than the valleys they drain. Where the land on
                // all sides stays below the river, the river flattens until it lies in a valley.
                let embanked = inp.kind[c] == CHAN && above_its_banks(&h, &inp.kind, nx, c);
                let (lo, hi) = match inp.kind[c] {
                    FREE => (1e-3, 1e5),
                    CHAN if embanked => (1e-3, 0.5 * f64::from(u[c]).max(2e-3)),
                    CHAN => ((0.25 * p.u0).min(f64::from(u[c])), 4.0 * p.u0),
                    _ => continue,
                };
                let ratio =
                    (f64::from(f1[c].max(5.0)) / f64::from(f2[c].max(5.0))).clamp(0.25, 4.0);
                u[c] = (f64::from(u[c]) * math::pow(ratio, p.gain)).clamp(lo, hi) as f32;
            }
        }
        // 5b. Relief constraint on the local standard deviation.
        if p.relief_gain > 0.0 {
            local_std(&h, &mut bl, &mut f1, &mut f2, &mut f3, nx, ny, p.blur);
            for c in 0..n {
                if inp.kind[c] != FREE || sig[c] <= 0.0 {
                    continue;
                }
                let ratio = (f64::from(sig[c]) / f64::from(f2[c].max(1.0))).clamp(0.5, 2.0);
                smax[c] = (f64::from(smax[c]) * math::pow(ratio, p.relief_gain))
                    .clamp(f64::from(smin[c].min(inp.smax[c])), f64::from(inp.smax[c]))
                    as f32;
            }
        }
    }

    // Light hillslope smoothing (explicit diffusion, free cells only).
    let mut prev = Vec::new();
    for _ in 0..p.smooth {
        prev.clone_from(&h);
        for y in 0..ny {
            for x in 0..nx {
                let c = y * nx + x;
                if inp.kind[c] != FREE {
                    continue;
                }
                let (mut s, mut k) = (0.0, 0.0);
                for (ox, oy) in OFFS.iter().take(4) {
                    let (xn, yn) = (x as isize + ox, y as isize + oy);
                    if xn < 0 || yn < 0 || xn as usize >= nx || yn as usize >= ny {
                        continue;
                    }
                    s += prev[yn as usize * nx + xn as usize].max(SEA_LEVEL);
                    k += 1.0;
                }
                h[c] = prev[c] * 0.8 + 0.2 * s / k;
            }
        }
    }

    // Diagnostics.
    f3.copy_from_slice(&inp.target);
    bl.run(&f3, &mut f1, nx, ny, p.blur, 3);
    // Safety cap: where a block escaped both constraints (rare; seen as isolated massifs
    // kilometres above their surroundings), compress what stands more than 3 σ above the
    // low-passed target.
    if p.relief_gain > 0.0 {
        for c in 0..n {
            if inp.kind[c] != FREE || sig[c] <= 0.0 {
                continue;
            }
            let cap = f64::from(f1[c]) + 3.0 * f64::from(sig[c].max(100.0));
            let cap = cap.max(SEA_LEVEL);
            if h[c] > cap {
                h[c] = cap + 0.25 * (h[c] - cap);
                stats.capped_frac += 1.0 / n as f64;
            }
        }
    }
    for c in 0..n {
        if inp.kind[c] == FREE {
            h[c] = h[c].max(least(c));
        }
        f3[c] = h[c] as f32;
    }
    bl.run(&f3, &mut f2, nx, ny, p.blur, 3);
    let (mut e, mut k) = (0.0, 0usize);
    for c in 0..n {
        if inp.kind[c] == FREE {
            e += f64::from((f1[c] - f2[c]).abs());
            k += 1;
        }
    }
    stats.lp_error_m = if k > 0 { e / k as f64 } else { 0.0 };
    local_std(&h, &mut bl, &mut f1, &mut f2, &mut f3, nx, ny, p.blur);
    let (mut rr, mut kr) = (0.0, 0usize);
    for c in 0..n {
        if inp.kind[c] == FREE && sig[c] > 0.0 && rim_dist(c) > p.blur {
            rr += f64::from(f2[c]) / f64::from(sig[c]);
            kr += 1;
        }
    }
    stats.relief_ratio = if kr > 0 { rr / kr as f64 } else { 0.0 };
    // Inflow accounting: follow each injected cell a few steps downstream.
    for c in 0..n {
        if inp.inflow[c] < BIG_RIVER_M2 {
            continue;
        }
        let v = f64::from(inp.inflow[c]) * 1e-6;
        stats.inflow_km2 += v;
        let mut cur = c;
        for _ in 0..12 {
            let r = rcv[cur] as usize;
            if r == cur {
                break;
            }
            cur = r;
        }
        if inp.kind[cur] == RIM {
            stats.inflow_leak_km2 += v;
        }
    }
    let water = inp.water.as_ref().map(|water| {
        let mut area = vec![0.0f32; n];
        let input = (&water.weight[..], &water.inflow[..]);
        drain(&mut area, input, cell_area, &order, &rcv);
        raise(&mut area, &inp.chan_area);
        area
    });
    raise(&mut a, &inp.chan_area);
    Some(Solved {
        height: h,
        area: a,
        water,
        dir,
        stats,
    })
}

/// Facets `(cardinal, diagonal, cardinal-axis is x)` around a cell, as [`OFFS`] indices.
const FACETS: [(usize, usize, bool); 8] = [
    (0, 4, true),
    (0, 6, true),
    (1, 5, true),
    (1, 7, true),
    (2, 4, false),
    (2, 5, false),
    (3, 6, false),
    (3, 7, false),
];

/// Receiver direction of cell `c` by stochastic D∞ (see the routing step of [`solve`]).
#[allow(clippy::too_many_arguments)]
fn dinf_pick(
    h: &[f64],
    c: usize,
    x: usize,
    y: usize,
    nx: usize,
    ny: usize,
    dx: f64,
    dy: f64,
    hash: u64,
) -> Option<usize> {
    let at = |k: usize| {
        let (ox, oy) = OFFS[k];
        let (xn, yn) = (x as isize + ox, y as isize + oy);
        (xn >= 0 && yn >= 0 && (xn as usize) < nx && (yn as usize) < ny)
            .then(|| h[yn as usize * nx + xn as usize])
    };
    let (mut best_s, mut pick) = (0.0f64, None);
    for &(k1, k2, along_x) in &FACETS {
        let (Some(e1), Some(e2)) = (at(k1), at(k2)) else {
            continue;
        };
        let (d1, d2) = if along_x { (dx, dy) } else { (dy, dx) };
        let s1 = (h[c] - e1) / d1;
        let s2 = (e1 - e2) / d2;
        let tmax = d2 / d1;
        let (s, frac) = if s1 <= 0.0 {
            // Flow towards the diagonal only.
            ((h[c] - e2) / math::sqrt(d1 * d1 + d2 * d2), 1.0)
        } else if s2 <= 0.0 {
            (s1, 0.0)
        } else if s2 / s1 >= tmax {
            ((h[c] - e2) / math::sqrt(d1 * d1 + d2 * d2), 1.0)
        } else {
            (math::sqrt(s1 * s1 + s2 * s2), s2 / s1 / tmax)
        };
        if s > best_s {
            best_s = s;
            pick = Some((k1, k2, frac));
        }
    }
    let (k1, k2, frac) = pick?;
    let u = crate::rng::to_unit(crate::rng::mix64(hash ^ 0x9e37_79b9_7f4a_7c15));
    Some(if u < frac { k2 } else { k1 })
}
/// Local standard deviation of `h` at blur radius `r` into `sd` (uses `mean`, `tmp`).
#[allow(clippy::too_many_arguments)]
fn local_std(
    h: &[f64],
    bl: &mut Blur,
    mean: &mut [f32],
    sd: &mut [f32],
    tmp: &mut [f32],
    nx: usize,
    ny: usize,
    r: usize,
) {
    for c in 0..h.len() {
        tmp[c] = h[c] as f32;
    }
    bl.run(tmp, mean, nx, ny, r, 2);
    for c in 0..h.len() {
        let d = h[c] as f32 - mean[c];
        tmp[c] = d * d;
    }
    bl.run(tmp, sd, nx, ny, r, 2);
    for v in sd.iter_mut() {
        *v = math::sqrt(f64::from(v.max(0.0))) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_preserves_constant() {
        let v = vec![3.0f32; 50 * 40];
        let mut out = vec![0.0f32; v.len()];
        Blur::default().run(&v, &mut out, 50, 40, 4, 3);
        assert!(out.iter().all(|&x| (x - 3.0).abs() < 1e-5));
    }

    fn dome(sigma: f32) -> PatchInput {
        let (nx, ny) = (96usize, 96usize);
        let n = nx * ny;
        let mut target = vec![0.0; n];
        let mut kind = vec![FREE; n];
        for y in 0..ny {
            for x in 0..nx {
                let (fx, fy) = (x as f32 / 95.0 - 0.5, y as f32 / 95.0 - 0.5);
                target[y * nx + x] = (2000.0 * (1.0 - 4.0 * (fx * fx + fy * fy))).max(0.0);
                if x == 0 || y == 0 || x == nx - 1 || y == ny - 1 {
                    kind[y * nx + x] = RIM;
                }
            }
        }
        let init: Vec<f32> = (0..n)
            .map(|c| target[c] + 5.0 * crate::rng::to_unit(crate::rng::mix64(c as u64)) as f32)
            .collect();
        PatchInput {
            nx,
            ny,
            dx: 1000.0,
            dy: 1000.0,
            target,
            init,
            kind,
            weight: vec![1.0; n],
            inflow: vec![0.0; n],
            smax: vec![0.8; n],
            a_crit: vec![0.0; n],
            sigma: vec![sigma; n],
            jitter: (0..n as u64).map(|c| crate::rng::mix64(c) as u32).collect(),
            chan_next: Vec::new(),
            chan_area: Vec::new(),
            least: Vec::new(),
            most: BTreeMap::new(),
            water: None,
        }
    }

    fn params(relief_gain: f64) -> SolverParams {
        SolverParams {
            iterations: 30,
            m: 0.5,
            blur: 8,
            u0: 200.0,
            gain: 0.7,
            relief_gain,
            smooth: 0,
            d8_jitter: 0.5,
            dinf: true,
        }
    }

    fn sd(h: &[f64], nx: usize, ny: usize, r: usize) -> f64 {
        let (mut m, mut s, mut t) = (vec![0.0; h.len()], vec![0.0; h.len()], vec![0.0; h.len()]);
        local_std(h, &mut Blur::default(), &mut m, &mut s, &mut t, nx, ny, r);
        let mut acc = 0.0;
        let mut k = 0;
        for y in 20..ny - 20 {
            for x in 20..nx - 20 {
                acc += f64::from(s[y * nx + x]);
                k += 1;
            }
        }
        acc / f64::from(k)
    }

    /// A river that starts inside the patch, where hardly any ground drains into it, climbs no
    /// steeper than its own area allows. That area is not added to the ground it passes.
    #[test]
    fn a_river_head_without_ground_keeps_its_slope_and_area() {
        let river = 5e10f32;
        let mut inp = dome(0.0);
        let row = 48 * inp.nx;
        inp.chan_next = vec![NO_NEXT; inp.kind.len()];
        inp.chan_area = vec![0.0; inp.kind.len()];
        inp.weight.fill(1e-3);
        let (head, end) = (row + 48, row + inp.nx - 1);
        for c in head..end {
            inp.kind[c] = CHAN;
            inp.chan_next[c] = c as u32 + 1;
            inp.chan_area[c] = river;
        }
        inp.water = Some(WaterInput {
            weight: vec![0.0; inp.kind.len()],
            inflow: vec![0.0; inp.kind.len()],
        });
        let p = params(0.0);
        let solved = solve(&inp, &p);
        let water = solved.water.unwrap();
        let steepest = 4.0 * p.u0 * math::pow(f64::from(river), -p.m) * inp.dx;
        for c in head..end {
            let step = solved.height[c] - solved.height[c + 1];
            assert!(step <= steepest * 1.001, "{step} m, at most {steepest}");
            assert_eq!((solved.area[c], water[c]), (river, river));
        }
        assert!(solved.area[end] < 0.01 * river && water[end] == 0.0);
    }

    /// Only land beside a river makes a bank.
    #[test]
    fn channels_side_by_side_have_no_banks() {
        let nx = 3;
        let mut h = vec![1.0; nx * nx];
        h[4] = 2.0;
        let mut kind = vec![CHAN; nx * nx];
        assert!(!above_its_banks(&h, &kind, nx, 4));
        kind[0] = FREE;
        assert!(above_its_banks(&h, &kind, nx, 4));
        h[0] = 3.0;
        assert!(!above_its_banks(&h, &kind, nx, 4));
    }

    /// A river through a plain that can't rise with it lies in the plain and not on a dam.
    #[test]
    fn rivers_stay_below_their_banks() {
        let mut inp = dome(0.0);
        let cells = inp.kind.len();
        let row = 48 * inp.nx;
        inp.chan_next = vec![NO_NEXT; cells];
        inp.chan_area = vec![0.0; cells];
        inp.smax.fill(3e-4);
        for c in row + 10..row + inp.nx - 1 {
            inp.kind[c] = CHAN;
            inp.smax[c] = 0.8;
            inp.chan_next[c] = c as u32 + 1;
            inp.chan_area[c] = 2e11;
        }
        let solved = solve(&inp, &params(0.0));
        let dam = |c: usize| {
            let land = neighbors(c, inp.nx, cells).filter(|&(_, beside)| inp.kind[beside] == FREE);
            let highest = land.map(|(_, beside)| solved.height[beside]);
            solved.height[c] - highest.fold(f64::NEG_INFINITY, f64::max)
        };
        let worst = (row + 11..row + 90).map(dam).fold(0.0, f64::max);
        assert!(worst < 40.0, "{worst} m");
    }

    #[test]
    fn cone_uplift_forms_branching_network() {
        // A dome with the rim as base level: the solver must produce a pit-free surface
        // whose large-scale shape follows the dome.
        let inp = dome(0.0);
        let p = params(0.0);
        let s1 = solve(&inp, &p);
        let s2 = solve(&inp, &p);
        assert_eq!(s1.height, s2.height, "deterministic");
        let h = &s1.height;
        let centre = h[48 * 96 + 48];
        assert!(centre > 800.0, "dome kept its height: {centre}");
        assert!(s1.stats.lp_error_m < 300.0, "{:?}", s1.stats);
        // Pit-free: every free cell drains to a lower receiver.
        for c in 0..h.len() {
            if inp.kind[c] == FREE {
                let (x, y) = ((c % 96) as isize, (c / 96) as isize);
                let (ox, oy) = OFFS[s1.dir[c] as usize];
                assert!(h[((y + oy) * 96 + x + ox) as usize] < h[c]);
            }
        }
    }

    /// All water that falls on a patch or enters it leaves at the ends of its channels, with a
    /// lake, its rim and a river out of it on the way.
    #[test]
    fn no_water_is_lost_or_made() {
        let mut inp = dome(0.0);
        let cells = inp.kind.len();
        inp.chan_next = vec![NO_NEXT; cells];
        inp.least = vec![f32::NEG_INFINITY; cells];
        let row = 48 * inp.nx;
        let level = 1500.0;
        for c in (0..cells).filter(|c| (40..56).contains(&(c / 96)) && (30..46).contains(&(c % 96)))
        {
            let inner = (41..55).contains(&(c / 96)) && (31..45).contains(&(c % 96));
            inp.kind[c] = if inner { BASE } else { FREE };
            inp.init[c] = level;
            inp.least[c] = level;
        }
        for c in row + 45..row + inp.nx - 1 {
            inp.kind[c] = CHAN;
            inp.chan_next[c] = c as u32 + 1;
            inp.least[c] = f32::NEG_INFINITY;
        }
        inp.inflow[row + 45] = 4e10;
        for c in (0..cells).filter(|c| (60..64).contains(&(c / 96)) && (20..76).contains(&(c % 96)))
        {
            inp.least[c] = 2.0 * level;
        }
        let solved = solve(&inp, &params(0.0));
        let sum = |values: &mut dyn Iterator<Item = f32>| values.map(f64::from).sum::<f64>();
        let ends = (0..cells).filter(|&c| solved.dir[c] == NO_DIR);
        let out = sum(&mut ends.map(|c| solved.area[c]));
        let fallen = inp.dx * inp.dy * sum(&mut inp.weight.iter().copied());
        let given = fallen + sum(&mut inp.inflow.iter().copied());
        assert!((out / given - 1.0).abs() < 1e-5, "{out} of {given} m²");
        let shore = (0..cells).filter(|&c| inp.kind[c] == FREE && inp.least[c] == level);
        assert!(shore.clone().count() > 50);
        assert!(shore.clone().all(|c| solved.height[c] >= f64::from(level)));
        for c in (0..cells).filter(|&c| inp.kind[c] == FREE) {
            let (x, y) = OFFS[usize::from(solved.dir[c])];
            let next = (c as isize + y * inp.nx as isize + x) as usize;
            assert!(solved.height[c] > solved.height[next], "{c} to {next}");
        }
    }

    #[test]
    fn relief_constraint_lowers_local_relief() {
        let free = solve(&dome(0.0), &params(0.0));
        let low = solve(&dome(60.0), &params(0.5));
        let (a, b) = (sd(&free.height, 96, 96, 8), sd(&low.height, 96, 96, 8));
        assert!(b < 0.8 * a, "relief {a:.0} -> {b:.0}");
        assert!(low.stats.lp_error_m < 300.0, "{:?}", low.stats);
    }

    #[test]
    fn inflow_deepens_and_stays_inside() {
        // A ramp falling from the west rim to the sea in the east, with a big river
        // entering at the middle of the west rim: it must cross the patch to the sea and
        // cut a valley lower than without the inflow.
        let ramp = || {
            let mut inp = dome(0.0);
            for c in 0..inp.target.len() {
                let x = (c % 96) as f32;
                inp.target[c] = 1500.0 * (1.0 - x / 90.0);
                inp.init[c] = inp.target[c] + 5.0 * (inp.jitter[c] as f32 / u32::MAX as f32);
                if x >= 90.0 {
                    inp.kind[c] = BASE;
                    inp.init[c] = -50.0;
                    inp.target[c] = -50.0;
                }
            }
            inp
        };
        let base = solve(&ramp(), &params(0.0));
        let mut inp = ramp();
        let c = 48 * 96 + 1;
        inp.inflow[c] = 5e10;
        let s = solve(&inp, &params(0.0));
        assert!(s.area[c] >= 5e10);
        assert!(s.stats.inflow_leak_km2 < 1.0, "{:?}", s.stats);
        // Follow the trunk to a base level: it must be the sea, not the rim.
        let mut cur = c;
        while s.dir[cur] != NO_DIR {
            let (ox, oy) = OFFS[s.dir[cur] as usize];
            cur = (((cur / 96) as isize + oy) * 96 + (cur % 96) as isize + ox) as usize;
        }
        assert_eq!(inp.kind[cur], BASE, "trunk ends in the sea");
        assert!(s.height[c + 20] < base.height[c + 20] - 50.0);
    }
}
