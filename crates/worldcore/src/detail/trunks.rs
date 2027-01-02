//! Rivers-first detail (R14): the coarse network's trunk rivers as fixed, continuous channel
//! paths with a realistic planform, laid down before the stream-power solve.
//!
//! **Axis.** Each trunk reach (coarse cell `c` → `flow_to[c]`, runoff-weighted area ≥
//! [`TRUNK_AREA_M2`]) gets a *piece* per upstream trunk donor `u`: a quadratic Bézier on the
//! sphere from the midpoint of `u→c` through the control point `c` to the midpoint of `c→d`
//! (headwater reaches start at `c`). Pieces of one river meet at edge midpoints with equal
//! tangents, and a tributary's last piece ends where the main stem's does, tangentially but
//! with a short end handle (it pinches into the main stem instead of running beside it), so the
//! network is a smooth tree that passes close to the coarse river cells. A low-frequency
//! *valley wander* (wavelength ≈ 8 λ) is added along the normal so valleys do not inherit the
//! 50 km mesh geometry.
//!
//! **Planform** (drawn lines only; the solver uses the axis). A sine-generated meander train
//! (Langbein & Leopold 1966): direction angle `θ = ω sin ψ` along the channel, written in closed
//! form with Bessel coefficients so a point is a pure function of `(piece, ψ)`. Per node:
//! - width `W = 7.2 Q^0.5` m (Moody & Troutman 2002), discharge from runoff-weighted area;
//! - axis wavelength `λ = 11 W` (Leopold & Wolman 1960: λ ≈ 10.9 W^1.01), jittered ±30 %;
//! - sinuosity `1/J₀(ω)` from the valley slope relative to the Leopold & Wolman (1957)
//!   meandering–braiding threshold `S_b = 0.013 Q^−0.44`: gentle reaches 1.5–2.3, steep ones
//!   ≈ 1.05; braided reaches (slope ≥ S_b and a high erosion-rate proxy, i.e. sediment-rich)
//!   get low sinuosity and extra threads around bars;
//! - floodplain half-width from the meander-belt amplitude, wider in lowlands; inside it the
//!   solver keeps slopes near zero, so the drawn meanders lie on the carved valley floor.
//!
//! Phases accumulate along the tree from each mouth (hashed by the mouth cell), so the
//! planform is continuous through reaches, confluences, patches and tiles.
//!
//! **Profile.** A reference channel height along the axis: the plain sampler's elevation
//! sampled every ~2 km, breached downstream (running minimum), lowered by a bankfull depth and
//! given a minimum gradient. It gives the valley slope (sinuosity, braiding, floodplain
//! gradient) and a strict downstream order of channel cells (no cycles where trunks meet).
//! The solver does not pin heights to it: channel cells are a fixed *route* whose heights it
//! integrates like any valley floor, so the carved trunk valley is always the lowest line.
//!
//! Everything is sequential and built once per world (`Coarse::new`).

use crate::hydro;
use crate::math::{self, Vec3};
use crate::render::Sampler;
use crate::rng::Key;
use crate::world::World;

/// Runoff-weighted area (m²) from which a coarse river is a trunk (≈ 635 m³/s).
pub const TRUNK_AREA_M2: f64 = 5e10;
/// m³/s per km² of runoff-weighted drainage area (one weighted km² ≈ 400 mm/yr).
pub const Q_PER_KM2: f64 = 400.0 * 1e3 / 31_557_600.0;
/// Bankfull width `W = WIDTH_COEF · Q^0.5` (m).
pub const WIDTH_COEF: f64 = 7.2;
/// Meander wavelength along the valley axis per channel width.
pub const LAMBDA_PER_W: f64 = 11.0;
/// Minimum channel gradient of the profile.
const MIN_SLOPE: f64 = 2e-5;
/// Profile sample spacing (m).
const PROFILE_STEP_M: f64 = 2000.0;
/// Spacing (m) of the samples that look for the coast along a trunk.
const COAST_STEP_M: f64 = 250.0;
/// "No piece / node".
pub const NONE: u32 = u32::MAX;
/// Braid-thread phase rates and offsets (global constants: threads continue across pieces).
const BRAID: [(f64, f64, f64); 2] = [(0.43, 0.7, 1.0), (0.31, 2.3, -1.0)];

/// Per-node (coarse cell) planform parameters; a piece interpolates its two end nodes.
#[derive(Clone, Copy, Debug, Default)]
pub struct NodeParams {
    pub cell: u32,
    /// Runoff-weighted area (m²) and discharge (m³/s) of the reach leaving the node.
    pub area: f64,
    pub q: f64,
    /// Bankfull width (m).
    pub w: f64,
    /// Meander wavelength along the axis (m).
    pub lam: f64,
    /// Sine-generated curve amplitude (rad) and its target sinuosity `1/J₀(ω)`.
    pub omega: f64,
    pub sinuosity: f64,
    /// Braiding intensity 0…1.
    pub braid: f64,
    /// Valley slope from the profile, and its ratio to the braiding threshold.
    pub slope: f64,
    pub slope_ratio: f64,
    /// Floodplain half-width (m).
    pub flood: f64,
    /// Valley wander wavelength and amplitude (m).
    pub wlam: f64,
    pub wamp: f64,
}

/// One Bézier piece of the trunk tree.
#[derive(Clone, Debug)]
pub struct Piece {
    /// Coarse cell whose reach this piece belongs to, and the upstream donor cell (`NONE` for
    /// a headwater piece).
    pub cell: u32,
    pub donor: u32,
    /// Runoff-weighted area (m²) that reaches this piece's cell from lakes, from under ice
    /// (their cells are not trunk nodes, so a trunk leaving them starts here) and as
    /// meltwater; set on the node's main piece.
    pub lake_in: f64,
    /// Downstream piece (`NONE` at a mouth) and the main upstream piece (`NONE` at a head).
    pub down: u32,
    pub up: u32,
    /// Piece that begins with the water of the lake or the ice in which this one ends.
    beyond: u32,
    /// Node indices of the start and end parameters.
    pub n0: u32,
    pub n1: u32,
    /// Start parameters of a piece that begins at the shore of a lake or at the edge of the ice.
    source: Option<Box<NodeParams>>,
    /// Runoff-weighted area (m²) of the water in the piece at its start, without what its node
    /// gets from other pieces, and what the piece gains on its way.
    brought: f64,
    gained: f64,
    /// Cubic Bézier control points (unit vectors).
    b: [Vec3; 4],
    /// Arc-length fraction at `t = k/16`.
    cum: [f64; 17],
    pub len_m: f64,
    /// Meander phase at the start and its increase over the piece (increases downstream).
    pub psi0: f64,
    pub dpsi: f64,
    wpsi0: f64,
    wdpsi: f64,
    /// Cumulative meander / wander phase (from the start) at `s = k/64`: the local
    /// wavelength follows the interpolated `λ`, so amplitude and wavelength stay in step.
    psi_tab: Vec<f64>,
    wpsi_tab: Vec<f64>,
    /// A tributary's last piece (parameters switch to the main stem's near its end).
    pub trib: bool,
    /// A point in the lake or the sea that the trunk ends in.
    water: Option<Vec3>,
    /// Arc fraction up to which the trunk runs on land. Rivers are drawn that far.
    dry: f64,
    /// Channel height (m) at uniform arc fractions.
    prof: Vec<f32>,
    pub centre: Vec3,
    /// Angular radius of a cap holding the piece, its wander and floodplain.
    pub radius: f64,
}

/// The trunk network of a world.
#[derive(Clone, Debug, Default)]
pub struct Trunks {
    pub nodes: Vec<NodeParams>,
    pub pieces: Vec<Piece>,
    radius_m: f64,
}

/// Bessel function of the first kind `J_n(x)` (power series; `x ≤ 3`).
pub fn bessel_j(n: u32, x: f64) -> f64 {
    let h = 0.5 * x;
    let mut fact_n = 1.0;
    for k in 1..=n {
        fact_n *= f64::from(k);
    }
    let mut term = math::pow(h, f64::from(n)) / fact_n;
    let mut s = term;
    for m in 1..20u32 {
        term *= -h * h / (f64::from(m) * f64::from(m + n));
        s += term;
    }
    s
}

/// `ω` of a sine-generated curve with sinuosity `s` (`1/J₀(ω) = s`).
pub fn omega_for_sinuosity(s: f64) -> f64 {
    let target = 1.0 / s.max(1.0);
    let (mut lo, mut hi) = (0.0, 2.3);
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if bessel_j(0, mid) > target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Closed-form sine-generated curve terms at phase `psi` for amplitude `omega`:
/// `(J₀, p(ψ), gc(ψ))` with along-axis periodic shift `x = (λ/2π)(ψ + p/J₀)` and lateral
/// offset `y = (λ/2π) gc/J₀`.
fn sg_terms(omega: f64, psi: f64) -> (f64, f64, f64) {
    let j: Vec<f64> = (0..8).map(|n| bessel_j(n, omega)).collect();
    let mut p = 0.0;
    for k in 1..4 {
        p += j[2 * k] * math::sin(2.0 * k as f64 * psi) / k as f64;
    }
    let mut g = 0.0;
    for k in 0..4 {
        let o = (2 * k + 1) as f64;
        g -= 2.0 * j[2 * k + 1] * math::cos(o * psi) / o;
    }
    (j[0].max(0.05), p, g)
}

/// Half-amplitude (m) of the meander belt for `(λ, ω)`.
pub fn belt_half(lam: f64, omega: f64) -> f64 {
    let (j0, _, g) = sg_terms(omega, 0.0);
    lam / (2.0 * math::PI) * g.abs() / j0
}

fn slerp_mid(a: Vec3, b: Vec3) -> Vec3 {
    math::normalize(math::add(a, b))
}

impl Trunks {
    /// Builds the trunk network from the world's coarse river tree (`area_m2` is the
    /// runoff-weighted upstream area per coarse cell, `melt_m2` the part of it that enters
    /// the cell at one point as meltwater, `erosion` the erosion-rate proxy m/Myr).
    pub fn new(world: &World, area_m2: &[f64], melt_m2: &[f64], erosion: &[f32]) -> Self {
        let Some(hy) = world.hydro.as_ref() else {
            return Self::default();
        };
        let n = world.mesh.len();
        let r_m = world.radius_km() * 1000.0;
        let pts = &world.mesh.points;
        let key = Key::from_seed(&world.config.seed).derive("trunks");
        let open = |c: usize| hy.lake[c] == 0 && !hy.is_under_ice(c);
        let land = |c: usize| world.elevation[c] >= 0.0 && open(c);
        let is_trunk = |c: usize| {
            land(c) && hy.flow_to[c] != crate::hydro::NO_FLOW && area_m2[c] >= TRUNK_AREA_M2
        };
        // Nodes.
        let mut node_of = vec![NONE; n];
        let mut nodes: Vec<NodeParams> = Vec::new();
        let river = |c: usize| {
            let area = area_m2[c];
            let q = area * 1e-6 * Q_PER_KM2;
            let w = WIDTH_COEF * math::sqrt(q);
            let jit = 0.7 + 0.6 * key.unit(c as u64, 1, 0);
            let lam = LAMBDA_PER_W * w * jit;
            let wlam =
                (8.0 * lam).clamp(6_000.0, 40_000.0) * (0.8 + 0.4 * key.unit(c as u64, 2, 0));
            NodeParams {
                cell: c as u32,
                area,
                q,
                w,
                lam,
                wlam,
                wamp: 0.045 * wlam,
                ..Default::default()
            }
        };
        for c in 0..n {
            if !is_trunk(c) {
                continue;
            }
            node_of[c] = nodes.len() as u32;
            nodes.push(river(c));
        }
        if nodes.is_empty() {
            return Self::default();
        }
        // Cells whose river goes on in each node (sorted by area, largest first; ties by cell):
        // trunks, and lakes and ice with the water of a trunk. A trunk that none of them feeds
        // starts at the shore of its largest lake.
        let mut donors: Vec<Vec<u32>> = vec![Vec::new(); nodes.len()];
        let mut lakes: Vec<Vec<u32>> = vec![Vec::new(); nodes.len()];
        for c in 0..n {
            let d = hy.flow_to[c];
            if d == hydro::NO_FLOW || node_of[d as usize] == NONE {
                continue;
            }
            let node = node_of[d as usize] as usize;
            if node_of[c] != NONE || (!open(c) && area_m2[c] >= TRUNK_AREA_M2) {
                donors[node].push(c as u32);
            } else if hy.lake[c] != 0 && !hy.is_under_ice(c) {
                lakes[node].push(c as u32);
            }
        }
        for (v, lakes) in donors.iter_mut().zip(lakes) {
            if v.is_empty() {
                let larger = |&a: &u32, &b: &u32| {
                    area_m2[a as usize]
                        .total_cmp(&area_m2[b as usize])
                        .then(b.cmp(&a))
                };
                v.extend(lakes.into_iter().max_by(larger));
            }
            v.sort_by(|&a, &b| {
                area_m2[b as usize]
                    .total_cmp(&area_m2[a as usize])
                    .then(a.cmp(&b))
            });
        }
        // Pieces.
        let mut pieces: Vec<Piece> = Vec::new();
        let mut first_piece = vec![NONE; nodes.len()];
        for (ni, nd) in nodes.iter().enumerate() {
            let c = nd.cell as usize;
            let d = hy.flow_to[c] as usize;
            // A trunk ends at the coast, or halfway into the next cell like lakes do.
            let water = if world.elevation[d] < 0.0 {
                Some(hydro::sea_in(world, d))
            } else {
                (hy.lake[d] != 0).then_some(pts[d])
            };
            let end = match water {
                Some(sea) if world.elevation[d] < 0.0 => hydro::coast_between(world, pts[c], sea),
                _ => slerp_mid(pts[c], pts[d]),
            };
            first_piece[ni] = pieces.len() as u32;
            let mk = |donor: u32, b: [Vec3; 4], n0: u32| Piece {
                cell: c as u32,
                donor,
                lake_in: 0.0,
                down: NONE,
                beyond: NONE,
                up: NONE,
                n0,
                n1: ni as u32,
                source: None,
                brought: nd.area,
                gained: 0.0,
                b,
                cum: [0.0; 17],
                len_m: 0.0,
                psi0: 0.0,
                dpsi: 0.0,
                wpsi0: 0.0,
                wdpsi: 0.0,
                psi_tab: Vec::new(),
                wpsi_tab: Vec::new(),
                trib: false,
                water,
                dry: 1.0,
                prof: Vec::new(),
                centre: pts[c],
                radius: 0.0,
            };
            if donors[ni].is_empty() {
                pieces.push(mk(
                    NONE,
                    quad(pts[c], slerp_mid(pts[c], end), end, 1.0),
                    ni as u32,
                ));
            } else {
                for (k, &u) in donors[ni].iter().enumerate() {
                    let start = slerp_mid(pts[u as usize], pts[c]);
                    // Tributaries keep the tangent at the confluence but with a short end
                    // handle, so they pinch into the main stem instead of running beside it.
                    let tail = if k == 0 { 1.0 } else { 0.3 };
                    let b = quad(start, pts[c], end, tail);
                    let from = node_of[u as usize];
                    let mut piece = mk(u, b, if from == NONE { ni as u32 } else { from });
                    piece.brought = area_m2[u as usize];
                    if from == NONE {
                        piece.source = Some(Box::new(river(u as usize)));
                        piece.lake_in = area_m2[u as usize];
                    }
                    pieces.push(piece);
                }
            }
        }
        let mut enters = |node: usize, water: f64| {
            let first = &mut pieces[first_piece[node] as usize];
            first.lake_in += water;
            if first.donor != NONE {
                first.brought += water;
            }
        };
        for (ni, node) in nodes.iter().enumerate() {
            enters(ni, melt_m2[node.cell as usize]);
        }
        for c in 0..n {
            let d = hy.flow_to[c];
            if open(c) || d == crate::hydro::NO_FLOW || !open(d as usize) {
                continue;
            }
            let dn = node_of[d as usize];
            if dn != NONE && !donors[dn as usize].contains(&(c as u32)) {
                enters(dn as usize, area_m2[c]);
            }
        }
        for (ni, node) in nodes.iter().enumerate() {
            let first = first_piece[ni] as usize;
            let own = first..first + donors[ni].len().max(1);
            let brought: f64 = pieces[own].iter().map(|piece| piece.brought).sum();
            pieces[first].gained = (node.area - brought).max(0.0);
        }
        // Links: down = the piece of the downstream node whose donor is this cell; up = the
        // main (first) piece of the donor node.
        for i in 0..pieces.len() {
            let c = pieces[i].cell as usize;
            let d = hy.flow_to[c] as usize;
            if node_of[d] != NONE {
                let dn = node_of[d] as usize;
                let k = donors[dn]
                    .iter()
                    .position(|&u| u as usize == c)
                    .expect("donor");
                pieces[i].down = first_piece[dn] + k as u32;
            } else {
                let on = |&c: &usize| {
                    let next = hy.flow_to[c];
                    (next != hydro::NO_FLOW).then_some(next as usize)
                };
                let way = std::iter::successors(Some(c), on);
                let leaves = way.skip(1).find_map(|c| {
                    let node = node_of[on(&c)?];
                    (node != NONE).then_some((c as u32, node as usize))
                });
                if let Some((from, node)) = leaves {
                    let own = donors[node].iter().position(|&donor| donor == from);
                    pieces[i].beyond = first_piece[node] + own.unwrap_or(0) as u32;
                }
            }
            if pieces[i].donor != NONE {
                let from = node_of[pieces[i].donor as usize];
                if from != NONE {
                    pieces[i].up = first_piece[from as usize];
                }
                let ni = pieces[i].n1 as usize;
                pieces[i].trib = donors[ni][0] != pieces[i].donor;
            }
        }
        let mut t = Self {
            nodes,
            pieces,
            radius_m: r_m,
        };
        for p in &mut t.pieces {
            let mut prev = p.b[0];
            let mut acc = 0.0;
            p.cum[0] = 0.0;
            for k in 1..=16 {
                let q = bez(&p.b, k as f64 / 16.0);
                acc += math::angle(prev, q);
                p.cum[k] = acc;
                prev = q;
            }
            p.len_m = (acc * r_m).max(1.0);
            for v in &mut p.cum {
                *v /= acc.max(1e-12);
            }
        }
        // Topological order: upstream nodes have smaller area (area grows downstream).
        let mut order: Vec<u32> = (0..t.pieces.len() as u32).collect();
        order.sort_by(|&a, &b| {
            let na = t.pieces[a as usize].n1 as usize;
            let nb = t.pieces[b as usize].n1 as usize;
            t.nodes[na]
                .area
                .total_cmp(&t.nodes[nb].area)
                .then(a.cmp(&b))
        });
        // Wander phases (mouths first).
        for &i in order.iter().rev() {
            let i = i as usize;
            let p = &t.pieces[i];
            let tab = t.phase_table(i, |n| n.wlam);
            let dw = tab[64];
            let end = if p.down != NONE {
                t.pieces[p.down as usize].wpsi0
            } else {
                2.0 * math::PI * key.unit(u64::from(p.cell), 3, 0)
            };
            let p = &mut t.pieces[i];
            p.wdpsi = dw;
            p.wpsi0 = end - dw;
            p.wpsi_tab = tab;
        }
        // Profile: sampler elevation along the axis, breached downstream.
        let mut sampler = Sampler::new(world);
        for i in 0..t.pieces.len() {
            let to_sea = |&p: &Vec3| sampler.elevation(p) < 0.0;
            if t.pieces[i].water.filter(to_sea).is_none() {
                continue;
            }
            let steps = (t.pieces[i].len_m / COAST_STEP_M).ceil().max(2.0) as usize;
            let at = |k: usize| k as f64 / steps as f64;
            let land = (0..=steps)
                .rev()
                .find(|&k| sampler.elevation(t.axis(i, at(k))) >= 0.0);
            t.pieces[i].dry = at(land.unwrap_or(0));
        }
        for i in 0..t.pieces.len() {
            let m = ((t.pieces[i].len_m / PROFILE_STEP_M).ceil() as usize).max(2);
            let prof: Vec<f32> = (0..=m)
                .map(|k| sampler.elevation(t.axis(i, k as f64 / m as f64)))
                .collect();
            t.pieces[i].prof = prof;
        }
        let nn = t.nodes.len();
        let mut end_min = vec![f32::INFINITY; nn];
        for &i in &order {
            let i = i as usize;
            let start = {
                let p = &t.pieces[i];
                if p.source.is_some() && hy.lake[p.donor as usize] != 0 {
                    hy.lake_level[p.donor as usize]
                } else if p.donor != NONE && p.n0 != p.n1 {
                    end_min[p.n0 as usize]
                } else {
                    f32::INFINITY
                }
            };
            let p = &mut t.pieces[i];
            let mut h = start;
            for v in &mut p.prof {
                h = h.min(*v);
                *v = h;
            }
            let last = *p.prof.last().expect("profile");
            let n1 = p.n1 as usize;
            end_min[n1] = end_min[n1].min(last);
        }
        // Bankfull depth (Leopold & Maddock: d ∝ Q^0.4), then a strictly falling profile that
        // joins the downstream piece exactly.
        for p in &mut t.pieces {
            let q = t.nodes[p.n1 as usize].q;
            let depth = (0.27 * math::pow(q.max(1.0), 0.39)) as f32;
            p.prof.iter_mut().for_each(|v| *v -= depth);
        }
        for &i in order.iter().rev() {
            let i = i as usize;
            let down0 = {
                let p = &t.pieces[i];
                (p.down != NONE).then(|| t.pieces[p.down as usize].prof[0])
            };
            let p = &mut t.pieces[i];
            let m = p.prof.len() - 1;
            let ds = (p.len_m / m as f64 * MIN_SLOPE) as f32;
            if let Some(v) = down0 {
                p.prof[m] = v;
            }
            for k in (0..m).rev() {
                p.prof[k] = p.prof[k].max(p.prof[k + 1] + ds);
            }
        }
        // Per-node slope (main piece), sinuosity, braiding and floodplain.
        for ni in 0..nn {
            let p = &t.pieces[first_piece[ni] as usize];
            let drop = f64::from(p.prof[0] - p.prof[p.prof.len() - 1]);
            let slope = (drop / p.len_m).max(MIN_SLOPE);
            let nd = &mut t.nodes[ni];
            let c = nd.cell as usize;
            let sb = 0.013 * math::pow(nd.q.max(1.0), -0.44);
            let r = slope / sb;
            let sed =
                math::smoothstep(5.0, 30.0, f64::from(erosion.get(c).copied().unwrap_or(0.0)));
            let braid = math::smoothstep(1.0, 2.5, r) * sed;
            let jit = 0.75 + 0.5 * key.unit(c as u64, 4, 0);
            // Wide rivers meander less (Frasson et al. 2019: narrower sinuosity spread).
            let s = 1.0
                + 1.2 * math::exp(-1.2 * r) * jit * (1.0 - 0.75 * braid) / (1.0 + nd.w / 2500.0);
            let s = s.clamp(1.02, 2.6);
            let omega = omega_for_sinuosity(s);
            let lowland = 1.0 - math::smoothstep(0.3, 1.5, r);
            let belt = (belt_half(nd.lam, omega) + 0.5 * nd.w).max(nd.w * (1.5 + 4.0 * braid));
            nd.slope = slope;
            nd.slope_ratio = r;
            nd.braid = braid;
            nd.sinuosity = s;
            nd.omega = omega;
            nd.flood = belt * (1.0 + 1.5 * lowland) + nd.w;
        }
        for p in &mut t.pieces {
            if let Some(source) = &mut p.source {
                let node = t.nodes[p.n1 as usize];
                **source = NodeParams {
                    slope: node.slope,
                    slope_ratio: node.slope_ratio,
                    braid: node.braid,
                    sinuosity: node.sinuosity,
                    omega: node.omega,
                    flood: node.flood * (source.w / node.w),
                    ..**source
                };
            }
        }
        // Meander phases (mouths first) and bounding caps.
        for &i in order.iter().rev() {
            let i = i as usize;
            let p = &t.pieces[i];
            let (a, b) = t.ends(i);
            let tab = t.phase_table(i, |n| n.lam);
            let d = tab[64];
            let end = if p.down != NONE {
                t.pieces[p.down as usize].psi0
            } else {
                2.0 * math::PI * key.unit(u64::from(p.cell), 5, 0)
            };
            let extra = (a.wamp.max(b.wamp) + a.flood.max(b.flood) + a.lam.max(b.lam)) / r_m;
            let centre = math::normalize(math::add(
                math::add(p.b[0], p.b[3]),
                math::add(p.b[1], p.b[2]),
            ));
            let rad = (0..=16)
                .map(|k| math::angle(centre, bez(&p.b, k as f64 / 16.0)))
                .fold(0.0, f64::max);
            let p = &mut t.pieces[i];
            p.dpsi = d;
            p.psi0 = end - d;
            p.psi_tab = tab;
            p.centre = centre;
            p.radius = rad + extra;
        }
        t
    }

    /// Parameters at the start and at the end of piece `i`.
    fn ends(&self, i: usize) -> (&NodeParams, &NodeParams) {
        let p = &self.pieces[i];
        let start = p.source.as_deref();
        let start = start.unwrap_or(&self.nodes[p.n0 as usize]);
        (start, &self.nodes[p.n1 as usize])
    }

    /// Runoff-weighted area (m²) of the water that comes down to a place on its river,
    /// without the rivers that join it at its end.
    pub fn carried(&self, at: Place) -> f64 {
        let p = &self.pieces[at.piece as usize];
        p.brought + p.gained * at.s.clamp(0.0, 1.0)
    }

    /// The pieces down the river from piece `i`, each with whether a lake or ice lies before it.
    fn onward(&self, i: u32) -> impl Iterator<Item = (u32, bool)> {
        let after = |&(i, _): &(u32, bool)| {
            let p = &self.pieces[i as usize];
            let next = if p.down == NONE { p.beyond } else { p.down };
            (next != NONE).then_some((next, p.down == NONE))
        };
        std::iter::successors(after(&(i, false)), after)
    }

    /// Whether the river flows from `a` to `b`.
    pub(super) fn leads(&self, a: Place, b: Place) -> bool {
        if a.piece == b.piece {
            return a.s <= b.s;
        }
        self.onward(a.piece).any(|(i, _)| i == b.piece)
    }

    /// The piece that begins with the water of the lake or the ice in which piece `i` ends.
    #[cfg(test)]
    pub(super) fn beyond(&self, i: usize) -> Option<u32> {
        Some(self.pieces[i].beyond).filter(|&beyond| beyond != NONE)
    }

    /// Whether the lake or the ice where piece `i` begins gets the water of `a`.
    fn fills_source(&self, a: Place, i: u32) -> bool {
        self.onward(a.piece).any(|next| next == (i, true))
    }

    /// Interpolation weight between the start and end node at arc fraction `s`: linear, but a
    /// tributary's last piece keeps its own parameters until the last ~1.5 main-stem
    /// wavelengths (where it merges into the main stem's planform).
    fn weight(&self, i: usize, s: f64) -> f64 {
        let s = s.clamp(0.0, 1.0);
        let p = &self.pieces[i];
        if !p.trib {
            return s;
        }
        let b = &self.nodes[p.n1 as usize];
        let bl = (1.5 * b.lam.max(b.wlam * 0.25) / p.len_m).min(1.0);
        math::smoothstep(1.0 - bl, 1.0, s)
    }

    /// Phase gained from the start of piece `i` at `s = k/64` for wavelength `lam`.
    fn phase_table(&self, i: usize, lam: impl Fn(&NodeParams) -> f64) -> Vec<f64> {
        let len = self.pieces[i].len_m;
        let rate = |s: f64| 2.0 * math::PI * len / lam(&self.params(i, s)).max(1.0);
        let mut tab = vec![0.0; 65];
        let mut prev = rate(0.0);
        for k in 1..=64 {
            let r = rate(k as f64 / 64.0);
            tab[k] = tab[k - 1] + 0.5 * (prev + r) / 64.0;
            prev = r;
        }
        tab
    }

    /// Meander phase at arc fraction `s` of piece `i`.
    pub fn psi_at(&self, i: usize, s: f64) -> f64 {
        let p = &self.pieces[i];
        p.psi0 + tab_at(&p.psi_tab, s)
    }

    /// Planet radius (m).
    pub fn radius_m(&self) -> f64 {
        self.radius_m
    }

    fn t_of(&self, i: usize, s: f64) -> f64 {
        let cum = &self.pieces[i].cum;
        let s = s.clamp(0.0, 1.0);
        let mut k = 0;
        while k < 15 && cum[k + 1] < s {
            k += 1;
        }
        let span = (cum[k + 1] - cum[k]).max(1e-12);
        (k as f64 + ((s - cum[k]) / span).clamp(0.0, 1.0)) / 16.0
    }

    /// Interpolated node parameters at arc fraction `s` of piece `i`.
    pub fn params(&self, i: usize, s: f64) -> NodeParams {
        let p = &self.pieces[i];
        let (a, b) = self.ends(i);
        let s = self.weight(i, s);
        let l = |x: f64, y: f64| x + (y - x) * s;
        NodeParams {
            cell: p.cell,
            area: l(a.area, b.area),
            q: l(a.q, b.q),
            w: l(a.w, b.w),
            lam: l(a.lam, b.lam),
            omega: l(a.omega, b.omega),
            sinuosity: l(a.sinuosity, b.sinuosity),
            braid: l(a.braid, b.braid),
            slope: l(a.slope, b.slope),
            slope_ratio: l(a.slope_ratio, b.slope_ratio),
            flood: l(a.flood, b.flood),
            wlam: l(a.wlam, b.wlam),
            wamp: l(a.wamp, b.wamp),
        }
    }

    /// Channel height (m) at arc fraction `s`.
    pub fn height(&self, i: usize, s: f64) -> f64 {
        let prof = &self.pieces[i].prof;
        let m = prof.len() - 1;
        let x = s.clamp(0.0, 1.0) * m as f64;
        let k = (x.floor() as usize).min(m - 1);
        let f = x - k as f64;
        f64::from(prof[k]) * (1.0 - f) + f64::from(prof[k + 1]) * f
    }

    /// Share of the wander at arc fraction `s` of piece `i`. It ends where the river meets a
    /// lake, the ice or the sea, so that the river starts and ends at the shore.
    fn sway(&self, i: usize, s: f64) -> f64 {
        const SHARE: f64 = 0.25;
        let p = &self.pieces[i];
        let from_shore = if p.source.is_some() { s } else { 1.0 };
        let to_shore = if p.water.is_some() { 1.0 - s } else { 1.0 };
        math::smoothstep(0.0, SHARE, from_shore.min(to_shore))
    }

    /// Valley axis (Bézier plus wander) at arc fraction `s ∈ [0, 1]` of piece `i`.
    pub fn axis(&self, i: usize, s: f64) -> Vec3 {
        let p = &self.pieces[i];
        let s = s.clamp(0.0, 1.0);
        let t = self.t_of(i, s);
        let pos = bez(&p.b, t);
        let d = bez_d(&p.b, t);
        let nrm = math::normalize(math::cross(pos, d));
        let (a, b) = self.ends(i);
        let wt = self.weight(i, s);
        let amp = a.wamp + (b.wamp - a.wamp) * wt;
        let amp = amp * self.sway(i, s);
        let off = amp * math::sin(p.wpsi0 + tab_at(&p.wpsi_tab, s)) / self.radius_m;
        math::normalize(math::add(pos, math::scale(nrm, off)))
    }

    /// [`Self::axis`] continued past the piece ends into the downstream / main upstream piece.
    fn axis_ext(&self, i: usize, s: f64) -> Vec3 {
        let p = &self.pieces[i];
        if s > 1.0 && p.down != NONE {
            let d = p.down as usize;
            return self.axis(d, (s - 1.0) * p.len_m / self.pieces[d].len_m);
        }
        if s < 0.0 && p.up != NONE {
            let u = p.up as usize;
            return self.axis(u, 1.0 + s * p.len_m / self.pieces[u].len_m);
        }
        self.axis(i, s)
    }

    /// Unit tangent (downstream) and left normal of the axis at `s`.
    fn frame(&self, i: usize, s: f64) -> (Vec3, Vec3, Vec3) {
        let e = (20.0 / self.pieces[i].len_m).min(0.01);
        let a = self.axis_ext(i, s - e);
        let b = self.axis_ext(i, s + e);
        let c = self.axis_ext(i, s);
        let tan = math::normalize(math::sub(b, a));
        let nrm = math::normalize(math::cross(c, tan));
        (c, tan, nrm)
    }

    /// Fade of the planform for a render pixel of `px_m` (1 = full meanders; 0 = axis only).
    fn fade(lam: f64, px_m: f64) -> f64 {
        if px_m <= 0.0 {
            1.0
        } else {
            math::smoothstep(4.0, 10.0, lam / px_m)
        }
    }

    /// Point of the main channel at meander phase `psi` of piece `i`, and the lateral offset
    /// (m) used. `px_m` fades meanders below ~4–10 render pixels per wavelength.
    pub fn planform(&self, i: usize, psi: f64, px_m: f64) -> Vec3 {
        self.thread(i, psi, px_m, None).0
    }

    /// Main channel (`braid = None`) or braid thread `k`: point and whether the thread is open.
    fn thread(&self, i: usize, psi: f64, px_m: f64, braid: Option<usize>) -> (Vec3, bool) {
        let p = &self.pieces[i];
        let s0 = tab_inv(&p.psi_tab, psi - p.psi0);
        let prm = self.params(i, s0);
        let f = Self::fade(prm.lam, px_m);
        if f <= 0.0 {
            return (self.axis(i, s0), braid.is_none());
        }
        let (j0, pp, g) = sg_terms(prm.omega, psi);
        let k = prm.lam / (2.0 * math::PI) / j0 * f;
        let dx = k * pp;
        let mut y = k * g;
        let mut open = true;
        if let Some(b) = braid {
            let (rate, off, side) = BRAID[b];
            let sv = math::sin(psi * rate + off);
            let bw = prm.braid * prm.w * (1.5 + 3.0 * prm.braid) * f;
            open = sv > 0.0 && bw > 0.0;
            y += side * bw * sv.max(0.0);
        }
        let s = s0 + dx / p.len_m;
        let (c, _, nrm) = self.frame(i, s);
        (
            math::normalize(math::add(c, math::scale(nrm, y / self.radius_m))),
            open,
        )
    }

    /// Phase step of drawn vertices for pixel `px_m`, and whether the piece is drawn as the
    /// bare axis (meanders fully faded at both ends).
    fn steps(&self, i: usize, px_m: f64) -> usize {
        let p = &self.pieces[i];
        let (a, b) = self.ends(i);
        let meanders = Self::fade(a.lam, px_m).max(Self::fade(b.lam, px_m)) > 0.0;
        let n = if meanders {
            p.dpsi / (2.0 * math::PI / 20.0)
        } else {
            p.len_m / (2.0 * px_m.max(1.0))
        };
        (n.ceil() as usize).clamp(2, 20_000)
    }

    /// Drawn vertices of piece `i` at pixel size `px_m`: the main channel, then braid threads
    /// (each a list of runs). Vertices sit at fixed phases of the piece, so the same in every
    /// tile, and consecutive pieces share their end points. A river's last piece ends at the
    /// coast.
    pub fn polylines(&self, i: usize, px_m: f64) -> (Vec<Vec3>, Vec<Vec<Vec3>>) {
        let p = &self.pieces[i];
        if p.dry <= 0.0 {
            return (Vec::new(), Vec::new());
        }
        let all = self.steps(i, px_m);
        let last = self.psi_at(i, p.dry);
        let step = |k: usize| p.psi0 + p.dpsi * k as f64 / all as f64;
        let cut = (1..=all).find(|&k| p.dry < 1.0 && step(k) >= last);
        let n = cut.unwrap_or(all);
        let psi = |k: usize| if cut == Some(k) { last } else { step(k) };
        let main: Vec<Vec3> = (0..=n)
            .map(|k| self.thread(i, psi(k), px_m, None).0)
            .collect();
        let mut braids = Vec::new();
        let (a, b) = self.ends(i);
        if a.braid.max(b.braid) > 0.0 {
            for t in 0..BRAID.len() {
                let mut run: Vec<Vec3> = Vec::new();
                for k in 0..=n {
                    let (q, open) = self.thread(i, psi(k), px_m, Some(t));
                    if open {
                        if run.is_empty() && k > 0 {
                            run.push(main[k - 1]);
                        }
                        run.push(q);
                    } else if !run.is_empty() {
                        run.push(main[k]);
                        braids.push(std::mem::take(&mut run));
                    }
                }
                if run.len() >= 2 {
                    braids.push(run);
                }
            }
        }
        let longest = DRAWN_STEP_PX * px_m.max(1.0) / self.radius_m;
        let braids = braids.iter().map(|line| subdivided(line, longest));
        (subdivided(&main, longest), braids.collect())
    }

    /// Pieces whose cap may reach within `margin` (rad) of the cap `(centre, radius)`.
    pub fn near(&self, centre: Vec3, radius: f64, margin: f64) -> Vec<u32> {
        let cosmax = |a: f64| math::cos(a.min(math::PI));
        self.pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| math::dot(p.centre, centre) >= cosmax(p.radius + radius + margin))
            .map(|(i, _)| i as u32)
            .collect()
    }
}

/// Linear interpolation of a 65-entry table at `s ∈ [0, 1]`.
fn tab_at(tab: &[f64], s: f64) -> f64 {
    if tab.len() < 2 {
        return 0.0;
    }
    let x = s.clamp(0.0, 1.0) * 64.0;
    let k = (x.floor() as usize).min(63);
    tab[k] + (tab[k + 1] - tab[k]) * (x - k as f64)
}

/// Inverse of [`tab_at`] for a non-decreasing table.
fn tab_inv(tab: &[f64], v: f64) -> f64 {
    if tab.len() < 2 || tab[64] <= 0.0 {
        return 0.0;
    }
    let v = v.clamp(0.0, tab[64]);
    let k = tab.partition_point(|&x| x <= v).clamp(1, 64) - 1;
    let span = (tab[k + 1] - tab[k]).max(1e-12);
    ((k as f64 + ((v - tab[k]) / span).clamp(0.0, 1.0)) / 64.0).clamp(0.0, 1.0)
}

fn bez(b: &[Vec3; 4], t: f64) -> Vec3 {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    let mut p = [0.0; 3];
    for k in 0..4 {
        p = math::add(p, math::scale(b[k], w[k]));
    }
    math::normalize(p)
}

fn bez_d(b: &[Vec3; 4], t: f64) -> Vec3 {
    let u = 1.0 - t;
    math::add(
        math::add(
            math::scale(math::sub(b[1], b[0]), 3.0 * u * u),
            math::scale(math::sub(b[2], b[1]), 6.0 * u * t),
        ),
        math::scale(math::sub(b[3], b[2]), 3.0 * t * t),
    )
}

/// Cubic control points of the quadratic Bézier `a, q, b`; `tail` scales the end handle
/// (1 = the quadratic itself).
fn quad(a: Vec3, q: Vec3, b: Vec3, tail: f64) -> [Vec3; 4] {
    let h = |from: Vec3, k: f64| math::add(from, math::scale(math::sub(q, from), k));
    [a, h(a, 2.0 / 3.0), h(b, 2.0 / 3.0 * tail), b]
}

/// A point of the trunk network: a piece and an arc fraction of it.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub piece: u32,
    pub s: f64,
}

/// Water that enters the channels of a patch.
#[derive(Clone, Copy, Debug)]
pub struct Inflow {
    pub cell: usize,
    /// Runoff-weighted area (m²).
    pub area: f64,
    pub place: Place,
    /// Whether the area comes on top of the river's water, as from a lake or from melting ice, and
    /// is not all that the river carries here.
    pub extra: bool,
}

/// Trunk channels rasterised onto one patch.
#[derive(Default)]
pub struct PatchChannels {
    /// Claimed cells (local index, sorted): reference profile height (m), next cell
    /// downstream (local index or `NONE`), runoff-weighted area (m²).
    pub cells: Vec<(usize, f32, u32, f64)>,
    /// Place on its river of each of the `cells`.
    pub places: Vec<Place>,
    /// Area entering through the domain boundary, or from the lake or ice where a trunk begins
    /// (local index, m²).
    pub inflow: Vec<(usize, f64)>,
    /// The same with the places on their rivers.
    pub entries: Vec<Inflow>,
    /// The way from the last cell of a trunk into the lake or the sea it ends in.
    pub mouths: Vec<Vec<usize>>,
    /// Boundary crossings, in and out (local index, area m²).
    pub crossings: Vec<(usize, f64)>,
    /// Floodplain cells and their slope cap.
    pub flood: Vec<(usize, f32)>,
}

#[derive(Clone, Copy)]
struct Claim {
    has_next: bool,
    area: f64,
    piece: u32,
    place: Place,
    next: u32,
    h: f32,
}

impl Claim {
    /// Where a river passes a cell twice, the later pass wins, so its path leads on.
    fn beats(&self, o: &Claim) -> bool {
        (self.has_next, self.area, std::cmp::Reverse(self.piece))
            >= (o.has_next, o.area, std::cmp::Reverse(o.piece))
    }
}

impl Trunks {
    /// Rasterises the trunks onto a patch domain `[i0, i0+nx) × [j0, j0+ny)` of `face` of
    /// `grid` (cell size `cell_m`). Pure function of the trunks and the domain.
    #[allow(clippy::too_many_arguments)]
    pub fn rasterize(
        &self,
        grid: &super::CubeGrid,
        face: u8,
        i0: i64,
        j0: i64,
        nx: usize,
        ny: usize,
        cell_m: f64,
    ) -> PatchChannels {
        let mut out = PatchChannels::default();
        if self.pieces.is_empty() {
            return out;
        }
        let pc = grid.point(
            face,
            i0 as f64 + nx as f64 * 0.5,
            j0 as f64 + ny as f64 * 0.5,
        );
        let prad = math::angle(pc, grid.point(face, i0 as f64, j0 as f64));
        let near = self.near(pc, prad, 0.0);
        let n = nx * ny;
        let mut claim_of = vec![NONE; n];
        let mut claims: Vec<Claim> = Vec::new();
        let mut flood = vec![f32::INFINITY; n];
        let local = |p: Vec3| -> Option<(i64, i64, f64, f64)> {
            let (x, y) = grid.coords(face, p)?;
            let (lx, ly) = (x.floor() as i64 - i0, y.floor() as i64 - j0);
            Some((lx, ly, x - i0 as f64, y - j0 as f64))
        };
        let inside = |lx: i64, ly: i64| lx >= 0 && ly >= 0 && lx < nx as i64 && ly < ny as i64;
        for &pi in &near {
            let i = pi as usize;
            let p = &self.pieces[i];
            let steps = ((p.len_m / (0.25 * cell_m)).ceil() as usize).max(2);
            // Samples of this piece, then a little of the downstream one (so the last cell
            // links to the next piece's first cell).
            let mut samp: Vec<(Vec3, f64, f64, Place)> = Vec::with_capacity(steps + 12);
            for k in 0..=steps {
                let s = k as f64 / steps as f64;
                let prm = self.params(i, s);
                let place = Place { piece: pi, s };
                samp.push((self.axis(i, s), self.height(i, s), prm.area, place));
            }
            if p.down != NONE {
                let d = p.down as usize;
                let len_d = self.pieces[d].len_m;
                let ext = (2.5 * cell_m / len_d).min(1.0);
                let ke = 10;
                for k in 1..=ke {
                    let s = ext * k as f64 / ke as f64;
                    samp.push((
                        self.axis(d, s),
                        self.height(d, s),
                        self.params(d, s).area,
                        Place { piece: pi, s: 1.0 },
                    ));
                }
            }
            // Floodplain stamps (own samples only).
            for (k, &(q, _, _, Place { s, .. })) in samp.iter().enumerate().take(steps + 1) {
                if k % 2 != 0 {
                    continue;
                }
                let prm = self.params(i, s);
                let r = prm.flood / cell_m;
                if r < 0.75 {
                    continue;
                }
                let Some((_, _, fx, fy)) = local(q) else {
                    continue;
                };
                let cap = (2.0 * prm.slope).max(5e-4) as f32;
                let ri = r.ceil() as i64;
                for yy in (fy.floor() as i64 - ri)..=(fy.floor() as i64 + ri) {
                    for xx in (fx.floor() as i64 - ri)..=(fx.floor() as i64 + ri) {
                        if !inside(xx, yy) {
                            continue;
                        }
                        let (dx, dy) = (xx as f64 + 0.5 - fx, yy as f64 + 0.5 - fy);
                        if dx * dx + dy * dy <= r * r {
                            let c = yy as usize * nx + xx as usize;
                            flood[c] = flood[c].min(cap);
                        }
                    }
                }
            }
            // Runs of distinct cells.
            let mut run: Vec<(usize, f64, f64, Place)> = Vec::new();
            let mut prev_in = false;
            let mut last_cell: Option<(i64, i64)> = None;
            let flush = |run: &mut Vec<(usize, f64, f64, Place)>,
                         claims: &mut Vec<Claim>,
                         claim_of: &mut Vec<u32>,
                         out: &mut PatchChannels,
                         exits: bool| {
                for k in 0..run.len() {
                    let (c, h, a, place) = run[k];
                    let next = run.get(k + 1).map_or(NONE, |r| r.0 as u32);
                    let cl = Claim {
                        has_next: next != NONE,
                        area: a,
                        piece: pi,
                        place,
                        next,
                        h: h as f32,
                    };
                    let slot = claim_of[c];
                    if slot == NONE {
                        claim_of[c] = claims.len() as u32;
                        claims.push(cl);
                    } else if cl.beats(&claims[slot as usize]) {
                        claims[slot as usize] = cl;
                    }
                }
                if exits && let Some(&(c, _, a, _)) = run.last() {
                    out.crossings.push((c, a));
                }
                run.clear();
            };
            for (k, &(q, h, a, place)) in samp.iter().enumerate() {
                let loc = local(q).filter(|&(lx, ly, _, _)| inside(lx, ly));
                match loc {
                    Some((lx, ly, _, _)) => {
                        let adjacent = last_cell
                            .is_some_and(|(px, py)| (lx - px).abs() <= 1 && (ly - py).abs() <= 1);
                        if prev_in && !adjacent {
                            flush(&mut run, &mut claims, &mut claim_of, &mut out, false);
                        }
                        if k == 0 && p.lake_in > 0.0 {
                            let cell = ly as usize * nx + lx as usize;
                            out.inflow.push((cell, p.lake_in));
                            out.entries.push(Inflow {
                                cell,
                                area: p.lake_in,
                                place,
                                extra: true,
                            });
                        }
                        if !prev_in && k > 0 && k <= steps {
                            // Enters through the boundary: inject the upstream area (the
                            // next piece does so for its own samples).
                            let c = ly as usize * nx + lx as usize;
                            let area = self.carried(place);
                            out.inflow.push((c, area));
                            out.entries.push(Inflow {
                                cell: c,
                                area,
                                place,
                                extra: false,
                            });
                            out.crossings.push((c, a));
                        }
                        let c = ly as usize * nx + lx as usize;
                        if run.last().is_none_or(|r| r.0 != c) {
                            run.push((c, h, a, place));
                        }
                        last_cell = Some((lx, ly));
                        prev_in = true;
                    }
                    None => {
                        if prev_in {
                            flush(&mut run, &mut claims, &mut claim_of, &mut out, true);
                        }
                        prev_in = false;
                        last_cell = None;
                    }
                }
            }
            flush(&mut run, &mut claims, &mut claim_of, &mut out, false);
            if let Some(water) = p.water {
                let end = self.axis(i, 1.0);
                let steps = (math::angle(end, water) * self.radius_m / (0.25 * cell_m)).ceil();
                let mut way: Vec<usize> = (0..=steps as usize)
                    .map(|k| k as f64 / steps.max(1.0))
                    .map(|f| math::add(math::scale(end, 1.0 - f), math::scale(water, f)))
                    .map_while(|at| local(at).filter(|&(lx, ly, _, _)| inside(lx, ly)))
                    .map(|(lx, ly, _, _)| ly as usize * nx + lx as usize)
                    .collect();
                way.dedup();
                out.mouths.push(way);
            }
        }
        // A run that stops inside the domain (the end of the short extension into the
        // downstream piece, or a gap between samples) would leave a dead end there, a fixed
        // base level swallowing the trunk: link it to the lowest claimed neighbour below it.
        let exits: std::collections::HashSet<usize> =
            out.crossings.iter().map(|&(c, _)| c).collect();
        for c in 0..n {
            let slot = claim_of[c];
            if slot == NONE || claims[slot as usize].has_next || exits.contains(&c) {
                continue;
            }
            let h = claims[slot as usize].h;
            let (cx, cy) = ((c % nx) as i64, (c / nx) as i64);
            let mut best: Option<(f32, usize)> = None;
            for yy in cy - 1..=cy + 1 {
                for xx in cx - 1..=cx + 1 {
                    if !inside(xx, yy) || (xx == cx && yy == cy) {
                        continue;
                    }
                    let k = yy as usize * nx + xx as usize;
                    let sk = claim_of[k];
                    if sk == NONE {
                        continue;
                    }
                    let hk = claims[sk as usize].h;
                    if hk < h && best.is_none_or(|(hb, kb)| (hk, k) < (hb, kb)) {
                        best = Some((hk, k));
                    }
                }
            }
            if let Some((_, k)) = best {
                let cl = &mut claims[slot as usize];
                cl.next = k as u32;
                cl.has_next = true;
            }
        }
        open_loops(&claim_of, &mut claims, nx);
        for c in 0..n {
            let slot = claim_of[c];
            if slot != NONE {
                let cl = claims[slot as usize];
                out.cells.push((c, cl.h, cl.next, cl.area));
                out.places.push(cl.place);
            } else if flood[c].is_finite() {
                out.flood.push((c, flood[c]));
            }
        }
        out
    }
}

/// Longest step (pixels) of a drawn river. It is shorter than the margin of a map tile, so each
/// tile has both ends of every step that it shows.
const DRAWN_STEP_PX: f64 = 32.0;

/// `line` with points added on its steps longer than `longest` (radians).
fn subdivided(line: &[Vec3], longest: f64) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = line.first().copied().into_iter().collect();
    for step in line.windows(2) {
        let (from, to) = (step[0], step[1]);
        let parts = (math::angle(from, to) / longest).ceil().max(1.0) as u32;
        for k in 1..parts {
            let f = f64::from(k) / f64::from(parts);
            let between = math::add(math::scale(from, 1.0 - f), math::scale(to, f));
            out.push(math::normalize(between));
        }
        out.push(to);
    }
    out
}

impl Trunks {
    /// Water (m²) that each inflow adds to the channels of a patch: what the river carries there,
    /// without the water of the same river that already comes down the channels to that cell. The
    /// water of a lake holds that of the rivers into it.
    /// `next` is the cell downstream along the channels.
    pub fn added(&self, inflows: &[Inflow], next: impl Fn(usize) -> Option<usize>) -> Vec<f64> {
        let path = |cell: usize| std::iter::successors(Some(cell), |&c| next(c));
        let to_mouth = |place: Place| self.onward(place.piece).count();
        let far = |inflow: &Inflow| (path(inflow.cell).count(), to_mouth(inflow.place));
        let mut order: Vec<((usize, usize), usize)> = inflows
            .iter()
            .enumerate()
            .map(|(k, i)| (far(i), k))
            .collect();
        order.sort_by(|a, b| {
            let (along, beside) = (&inflows[a.1], &inflows[b.1]);
            b.0.cmp(&a.0)
                .then(along.place.s.total_cmp(&beside.place.s))
                .then(beside.extra.cmp(&along.extra))
                .then(a.1.cmp(&b.1))
        });
        let mut added = vec![0.0; inflows.len()];
        let mut done: Vec<usize> = Vec::new();
        for (_, k) in order {
            let here = &inflows[k];
            let above = done.iter().filter(|&&other| {
                let from = &inflows[other];
                let same = if here.extra {
                    self.fills_source(from.place, here.place.piece)
                } else {
                    self.leads(from.place, here.place)
                };
                same && path(from.cell).any(|c| c == here.cell)
            });
            let there: f64 = above.map(|&other| added[other]).sum();
            added[k] = (here.area - there).max(0.0);
            done.push(k);
        }
        added
    }
}

/// Gives every path of claimed cells an end. Where rivers cross, each cell follows the larger
/// river, and the paths can close into a loop. It opens at its lowest cell that touches a path
/// leading away.
fn open_loops(claim_of: &[u32], claims: &mut [Claim], nx: usize) {
    const ENDS: u32 = NONE - 1;
    let mut cell_of = vec![0usize; claims.len()];
    for (cell, &slot) in claim_of.iter().enumerate() {
        if slot != NONE {
            cell_of[slot as usize] = cell;
        }
    }
    let successor = |claim: &Claim| (claim.next != NONE).then(|| claim_of[claim.next as usize]);
    // The walk that first reached each claim, or ENDS once its path is known to end.
    let mut walk = vec![NONE; claims.len()];
    for start in 0..claims.len() {
        let mut path = Vec::new();
        let mut at = start;
        loop {
            if walk[at] == ENDS {
                break;
            }
            if walk[at] == start as u32 {
                let first = path
                    .iter()
                    .position(|&slot| slot == at)
                    .expect("on the path");
                let (slot, way_out) = loop_exit(&path[first..], claim_of, claims, &cell_of, nx);
                claims[slot].next = way_out;
                claims[slot].has_next = way_out != NONE;
                break;
            }
            walk[at] = start as u32;
            path.push(at);
            match successor(&claims[at]) {
                Some(next) => at = next as usize,
                None => break,
            }
        }
        for slot in path {
            walk[slot] = ENDS;
        }
    }
}

/// The lowest claim of a loop with a claimed neighbor whose path does not return to the loop,
/// and the lowest such neighbor cell ([`NONE`] when the whole loop has none).
fn loop_exit(
    looped: &[usize],
    claim_of: &[u32],
    claims: &[Claim],
    cell_of: &[usize],
    nx: usize,
) -> (usize, u32) {
    let by_height = |a: usize, b: usize| {
        let (ha, hb) = (claims[a].h, claims[b].h);
        ha.total_cmp(&hb).then(cell_of[a].cmp(&cell_of[b]))
    };
    let leads_away = |mut slot: usize| {
        for _ in 0..claims.len() {
            if looped.contains(&slot) {
                return false;
            }
            let next = claims[slot].next;
            if next == NONE {
                return true;
            }
            slot = claim_of[next as usize] as usize;
        }
        false
    };
    let mut low_first = looped.to_vec();
    low_first.sort_by(|&a, &b| by_height(a, b));
    for &slot in &low_first {
        let way_out = super::solver::neighbors(cell_of[slot], nx, claim_of.len())
            .filter(|&(_, cell)| claim_of[cell] != NONE)
            .map(|(_, cell)| claim_of[cell] as usize)
            .filter(|&other| leads_away(other))
            .min_by(|&a, &b| by_height(a, b));
        if let Some(other) = way_out {
            return (slot, cell_of[other] as u32);
        }
    }
    (low_first[0], NONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bessel_and_sinuosity() {
        assert!((bessel_j(0, 1.0) - 0.765_197_686_6).abs() < 1e-9);
        assert!((bessel_j(1, 2.0) - 0.576_724_807_8).abs() < 1e-9);
        for s in [1.05, 1.5, 2.0, 2.5] {
            let w = omega_for_sinuosity(s);
            assert!((1.0 / bessel_j(0, w) - s).abs() < 1e-6, "{s}");
        }
    }

    /// Cells 0–3 run in a loop beside cell 4, where a path leads away.
    #[test]
    fn loops_open_at_their_lowest_way_out() {
        let claim = |next: u32, h: f32| Claim {
            has_next: next != NONE,
            area: 1.0,
            piece: 0,
            place: Place { piece: 0, s: 0.0 },
            next,
            h,
        };
        let claim_of = [0, 1, 4, 3, 2, 5];
        let looped = [
            claim(1, 9.0),
            claim(4, 8.0),
            claim(3, 7.0),
            claim(0, 6.0),
            claim(5, 5.0),
            claim(NONE, 4.0),
        ];
        let mut claims = looped;
        open_loops(&claim_of, &mut claims, 3);
        let next: Vec<u32> = claims.iter().map(|claim| claim.next).collect();
        assert_eq!(next, [1, 4, 5, 0, 5, NONE]);

        let mut closed = looped;
        closed[4] = claim(1, 5.0);
        closed[5] = claim(2, 4.0);
        open_loops(&claim_of, &mut closed, 3);
        assert_eq!(closed.iter().filter(|claim| !claim.has_next).count(), 1);
        assert!(!closed[3].has_next, "the lowest cell of the loop ends it");
    }

    /// The closed-form curve has the sinuosity `1/J₀(ω)`: its length over one wavelength is
    /// `M = λ/J₀`.
    #[test]
    fn sine_generated_length() {
        for s in [1.2, 1.6, 2.2] {
            let w = omega_for_sinuosity(s);
            let lam = 1.0;
            let n = 4000;
            let mut len = 0.0;
            let pt = |psi: f64| {
                let (j0, p, g) = sg_terms(w, psi);
                let k = lam / (2.0 * math::PI) / j0;
                (lam / (2.0 * math::PI) * psi + k * p, k * g)
            };
            let mut prev = pt(0.0);
            for i in 1..=n {
                let q = pt(2.0 * math::PI * i as f64 / n as f64);
                len += math::hypot(q.0 - prev.0, q.1 - prev.1);
                prev = q;
            }
            assert!((len / lam - s).abs() < 0.01 * s, "s {s}: {len}");
        }
    }
}
