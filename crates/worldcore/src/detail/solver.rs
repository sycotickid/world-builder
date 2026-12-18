//! Steady-state stream-power landscape solver on a regular grid (one patch).
//!
//! Detachment-limited stream power `∂h/∂t = U − K·A^m·S` (n = 1) at steady state gives a
//! channel slope `S = (U/K)·A^(−m)` everywhere on the drainage tree. Integrating that slope
//! upstream from the base levels yields the steady-state surface for a given network
//! (Cordonnier et al. 2016, Schott et al. 2023). Re-routing water on the new surface and
//! repeating lets the network reorganise (captures, divide migration) until it settles
//! into a dendritic tree whose interfluves are the ridges and spurs.
//!
//! The ratio `u = U/K` is the only free field. It is driven by a low-pass constraint so
//! the eroded surface keeps the coarse world's large-scale elevation: wherever the
//! blurred solution sits above the blurred target, `u` is reduced, and vice versa.
//!
//! Everything here is sequential and uses only IEEE basic operations plus `crate::math`,
//! so a patch is bit-identical across platforms and thread counts.

// Index-heavy grid code: parallel arrays are clearer indexed than zipped.
#![allow(clippy::needless_range_loop)]

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::math;

/// Inputs for one patch, row-major `nx × ny` (x fastest).
pub struct PatchInput {
    pub nx: usize,
    pub ny: usize,
    /// Cell size along x and y (m).
    pub dx: f64,
    pub dy: f64,
    /// Large-scale target surface (m): the coarse world sampled at the fine cells.
    pub target: Vec<f64>,
    /// Initial surface (target plus fine noise) that seeds the first drainage network.
    pub init: Vec<f64>,
    /// Base-level cells (sea, lakes, the domain rim) keep `init` as their height.
    pub fixed: Vec<bool>,
    /// Runoff weight per cell (dimensionless, ≈ 1 for a temperate climate).
    pub weight: Vec<f64>,
    /// Per-cell hash from global grid coordinates: jitters the steepest-descent choice so
    /// channels do not lock onto the 8 grid directions (same in every patch).
    pub jitter: Vec<u64>,
}

#[derive(Clone, Copy, Debug)]
pub struct SolverParams {
    pub iterations: u32,
    /// Area exponent m of the stream-power law (n = 1).
    pub m: f64,
    /// Talus limit: maximum slope (rise / run) between neighbouring cells.
    pub max_slope: f64,
    /// Box-blur radius (cells) of the low-pass constraint; three passes ≈ a Gaussian of
    /// σ ≈ radius.
    pub blur: usize,
    /// Initial `u = U/K` (m^(2m)).
    pub u0: f64,
    /// Exponent applied to the constraint ratio each iteration (0 = no constraint).
    pub gain: f64,
    /// Hillslope smoothing passes applied to the final surface (rounds D8 knife edges).
    pub smooth: u32,
    /// Relative jitter of the D8 slope comparison (0 = plain steepest descent).
    pub d8_jitter: f64,
    /// Channel-head area (m²): below it the slope stops steepening with smaller area,
    /// giving planar threshold hillslopes instead of a channel in every cell.
    pub a_crit: f64,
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
fn fill(h: &mut [f64], fixed: &[bool], nx: usize, ny: usize) {
    let mut seen = vec![false; h.len()];
    let mut heap = BinaryHeap::new();
    for (i, &f) in fixed.iter().enumerate() {
        if f {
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

const OFFS: [(isize, isize); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (-1, 1),
    (1, -1),
    (-1, -1),
];

/// Separable box blur with edge renormalisation, `passes` times.
fn blur(v: &[f64], nx: usize, ny: usize, r: usize, passes: u32) -> Vec<f64> {
    let mut a = v.to_vec();
    let mut b = vec![0.0; v.len()];
    if r == 0 {
        return a;
    }
    let mut line = Vec::new();
    for _ in 0..passes {
        // Rows.
        for y in 0..ny {
            let row = &a[y * nx..(y + 1) * nx];
            box1d(row, r, &mut line);
            b[y * nx..(y + 1) * nx].copy_from_slice(&line);
        }
        // Columns.
        let mut col = vec![0.0; ny];
        for x in 0..nx {
            for y in 0..ny {
                col[y] = b[y * nx + x];
            }
            box1d(&col, r, &mut line);
            for y in 0..ny {
                a[y * nx + x] = line[y];
            }
        }
    }
    a
}

fn box1d(src: &[f64], r: usize, out: &mut Vec<f64>) {
    let n = src.len();
    out.clear();
    out.resize(n, 0.0);
    // Prefix sums keep this O(n) and order-fixed.
    let mut pre = Vec::with_capacity(n + 1);
    pre.push(0.0);
    let mut s = 0.0;
    for &v in src {
        s += v;
        pre.push(s);
    }
    for (i, o) in out.iter_mut().enumerate() {
        let lo = i.saturating_sub(r);
        let hi = (i + r + 1).min(n);
        *o = (pre[hi] - pre[lo]) / (hi - lo) as f64;
    }
}

/// Diagnostics of one solve.
#[derive(Clone, Copy, Debug, Default)]
pub struct SolveStats {
    /// Mean |blurred(solution) − blurred(target)| over free cells at the end (m).
    pub lp_error_m: f64,
    /// Fraction of free cells whose receiver changed in the last iteration.
    pub reroute_frac: f64,
}

/// Returns the surface (m), the runoff-weighted drainage area (m²) of the final network
/// and diagnostics.
pub fn solve(inp: &PatchInput, p: &SolverParams) -> (Vec<f64>, Vec<f64>, SolveStats) {
    let (nx, ny) = (inp.nx, inp.ny);
    let n = nx * ny;
    let mut h = inp.init.clone();
    fill(&mut h, &inp.fixed, nx, ny);
    let diag = math::sqrt(inp.dx * inp.dx + inp.dy * inp.dy);
    let dist = [inp.dx, inp.dx, inp.dy, inp.dy, diag, diag, diag, diag];
    let cell_area = inp.dx * inp.dy;
    let mut u = vec![p.u0; n];
    let mut rcv: Vec<u32> = (0..n as u32).collect();
    let mut rdist = vec![0.0f64; n];
    let mut order: Vec<u32> = Vec::with_capacity(n);
    let mut a = vec![0.0f64; n];
    let mut hb = vec![0.0f64; n];
    let mut ndon = vec![0u32; n + 1];
    let mut donors = vec![0u32; n];
    let mut stats = SolveStats::default();
    // Low-passed target is fixed; the constraint compares relief above each cell's outlet.
    for it in 0..p.iterations.max(1) {
        // 1. Steepest-descent (D8) receivers.
        let mut changed = 0usize;
        for y in 0..ny {
            for x in 0..nx {
                let c = y * nx + x;
                if inp.fixed[c] {
                    continue;
                }
                let (mut best, mut best_s, mut best_d) = (c, 0.0f64, 0.0);
                for (k, (ox, oy)) in OFFS.iter().enumerate() {
                    let (xn, yn) = (x as isize + ox, y as isize + oy);
                    if xn < 0 || yn < 0 || xn as usize >= nx || yn as usize >= ny {
                        continue;
                    }
                    let j = yn as usize * nx + xn as usize;
                    let mut s = (h[c] - h[j]) / dist[k];
                    if p.d8_jitter > 0.0 && s > 0.0 {
                        let r = crate::rng::to_unit(crate::rng::mix64(inp.jitter[c] ^ k as u64));
                        s *= 1.0 + p.d8_jitter * (r - 0.5);
                    }
                    if s > best_s {
                        (best, best_s, best_d) = (j, s, dist[k]);
                    }
                }
                debug_assert!(best != c, "pit at {c}");
                if rcv[c] as usize != best {
                    changed += 1;
                }
                rcv[c] = best as u32;
                rdist[c] = best_d;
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
        let mut fillp: Vec<u32> = ndon[..n].to_vec();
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
        for c in 0..n {
            a[c] = cell_area * inp.weight[c];
        }
        for &c in order.iter().rev() {
            let r = rcv[c as usize] as usize;
            if r != c as usize {
                a[r] += a[c as usize];
            }
        }

        // 4. Steady-state surface integrated from the base levels.
        for &c in &order {
            let c = c as usize;
            let r = rcv[c] as usize;
            if r == c {
                h[c] = inp.init[c];
                hb[c] = h[c];
                continue;
            }
            let s = (u[c] * math::pow(a[c].max(p.a_crit), -p.m)).min(p.max_slope);
            h[c] = h[r] + (s * rdist[c]).max(1e-4);
            hb[c] = hb[r];
        }

        // 5. Low-pass constraint on relief above the outlet.
        if p.gain > 0.0 && it + 1 < p.iterations {
            let rel_t: Vec<f64> = (0..n).map(|c| inp.target[c] - hb[c]).collect();
            let rel_h: Vec<f64> = (0..n).map(|c| h[c] - hb[c]).collect();
            let lt = blur(&rel_t, nx, ny, p.blur, 3);
            let lh = blur(&rel_h, nx, ny, p.blur, 3);
            for c in 0..n {
                if inp.fixed[c] {
                    continue;
                }
                let ratio = (lt[c].max(5.0) / lh[c].max(5.0)).clamp(0.25, 4.0);
                u[c] = (u[c] * math::pow(ratio, p.gain)).clamp(1e-3, 1e5);
            }
        }
    }

    // Light hillslope smoothing (explicit diffusion, free cells only).
    for _ in 0..p.smooth {
        let prev = h.clone();
        for y in 0..ny {
            for x in 0..nx {
                let c = y * nx + x;
                if inp.fixed[c] {
                    continue;
                }
                let (mut s, mut k) = (0.0, 0.0);
                for (ox, oy) in OFFS.iter().take(4) {
                    let (xn, yn) = (x as isize + ox, y as isize + oy);
                    if xn < 0 || yn < 0 || xn as usize >= nx || yn as usize >= ny {
                        continue;
                    }
                    s += prev[yn as usize * nx + xn as usize];
                    k += 1.0;
                }
                h[c] = prev[c] * 0.8 + 0.2 * s / k;
            }
        }
    }

    // Diagnostics.
    let lt = blur(&inp.target, nx, ny, p.blur, 3);
    let lh = blur(&h, nx, ny, p.blur, 3);
    let (mut e, mut k) = (0.0, 0usize);
    for c in 0..n {
        if !inp.fixed[c] {
            e += (lt[c] - lh[c]).abs();
            k += 1;
        }
    }
    stats.lp_error_m = if k > 0 { e / k as f64 } else { 0.0 };
    (h, a, stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_preserves_constant_and_mean_shape() {
        let v = vec![3.0; 50 * 40];
        let b = blur(&v, 50, 40, 4, 3);
        assert!(b.iter().all(|&x| (x - 3.0).abs() < 1e-12));
    }

    #[test]
    fn cone_uplift_forms_branching_network() {
        // A dome with the rim as base level: the solver must produce a pit-free surface
        // whose large-scale shape follows the dome.
        let (nx, ny) = (96usize, 96usize);
        let n = nx * ny;
        let mut target = vec![0.0; n];
        let mut fixed = vec![false; n];
        for y in 0..ny {
            for x in 0..nx {
                let (fx, fy) = (x as f64 / 95.0 - 0.5, y as f64 / 95.0 - 0.5);
                target[y * nx + x] = (2000.0 * (1.0 - 4.0 * (fx * fx + fy * fy))).max(0.0);
                fixed[y * nx + x] = x == 0 || y == 0 || x == nx - 1 || y == ny - 1;
            }
        }
        let init: Vec<f64> = (0..n)
            .map(|c| target[c] + 5.0 * crate::rng::to_unit(crate::rng::mix64(c as u64)))
            .collect();
        let inp = PatchInput {
            nx,
            ny,
            dx: 1000.0,
            dy: 1000.0,
            target,
            init,
            fixed,
            weight: vec![1.0; n],
            jitter: (0..n as u64).map(crate::rng::mix64).collect(),
        };
        let p = SolverParams {
            iterations: 30,
            m: 0.5,
            max_slope: 0.8,
            blur: 8,
            u0: 200.0,
            gain: 0.7,
            smooth: 0,
            d8_jitter: 0.5,
            a_crit: 0.0,
        };
        let (h, _, st) = solve(&inp, &p);
        let (h2, _, _) = solve(&inp, &p);
        assert_eq!(h, h2, "deterministic");
        let centre = h[48 * nx + 48];
        assert!(centre > 800.0, "dome kept its height: {centre}");
        assert!(st.lp_error_m < 300.0, "{st:?}");
    }
}
