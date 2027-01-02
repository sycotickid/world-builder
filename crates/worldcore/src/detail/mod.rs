//! Detail-scale erosion: ridge-and-spur relief from a steady-state stream-power model on a
//! fine cube-sphere grid, constrained to the coarse world (PROTOTYPE, not wired into the
//! pipeline, tiles or exports; see `docs/design/detail-erosion.md`).
//!
//! The planet is covered by a fixed global grid: six equi-angular cube faces with `n × n`
//! cells each (`n` from the requested resolution). Each face is cut into square patches of
//! `patch` cells. A patch is solved on its core plus a `margin` of cells on every side
//! (spilling past face edges is fine: the face parametrisation simply continues), with
//! the coarse surface as Dirichlet boundary and low-pass target. Neighbouring patches and
//! faces are cross-faded over a band of `blend` cells by a partition of unity.
//!
//! A patch is a pure function of `(world, PatchId, params)`, so any region, tile or export
//! that asks for a point gets the same value no matter which patches were solved first.

pub mod areas;
pub mod solver;
pub mod trunks;

use std::collections::BTreeMap;
use std::sync::Arc;

use rayon::prelude::*;

use crate::hydro::Hydrology;
use crate::math::{self, Vec3};
use crate::noise;
use crate::render::Sampler;
use crate::rng::Key;
use crate::world::World;

pub use areas::Areas;
pub use solver::{SolveStats, SolverParams};

/// Face frames `(normal, u axis, v axis)`.
const FACES: [(Vec3, Vec3, Vec3); 6] = [
    ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
    ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
    ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]),
    ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
];

#[derive(Clone, Copy, Debug)]
pub struct DetailParams {
    /// Target cell size at face centres (km).
    pub res_km: f64,
    /// Patch core size (cells per side).
    pub patch: u32,
    /// Extra cells solved on every side of the core.
    pub margin: u32,
    /// Width of the cross-fade band between patches / faces (cells, ≤ margin).
    pub blend: u32,
    /// Low-pass constraint scale (km); `None` = the coarse mesh spacing.
    pub constraint_km: Option<f64>,
    pub solver: SolverParams,
    pub relief: ReliefModel,
    /// Lay the coarse network's trunk rivers down first as fixed channel paths
    /// ([`trunks`], R14).
    pub rivers_first: bool,
}

impl DetailParams {
    pub fn new(res_km: f64) -> Self {
        Self {
            res_km,
            patch: 320,
            margin: 96,
            blend: 64,
            constraint_km: None,
            solver: SolverParams {
                iterations: 40,
                m: 0.5,
                blur: 0,
                u0: 150.0,
                gain: 0.6,
                relief_gain: 0.5,
                smooth: 1,
                d8_jitter: 0.6,
                dinf: true,
            },
            relief: ReliefModel::default(),
            rivers_first: true,
        }
    }
}

/// How the world's geology and climate set the fine relief (see `docs/design/detail-erosion.md`).
///
/// The erosion-rate proxy is `E = max(uplift, uplift_recent_m / 20 Myr)` (m/Myr). Local
/// relief rises with `E` and saturates at a ceiling set by rock strength (Montgomery &
/// Brandon 2002: relief tracks erosion rate until hillslopes reach their threshold angle).
#[derive(Clone, Copy, Debug)]
pub struct ReliefModel {
    /// Standard deviation of elevation at the 28 km scale (m) of an inactive range.
    pub sigma_old: f64,
    /// Extra σ₂₈ (m) of an active range in the hardest rock (soft rock gets `soft_frac` of it).
    pub sigma_active: f64,
    pub soft_frac: f64,
    /// Erosion rate (m/Myr) at which relief reaches 63 % of its ceiling.
    pub e0: f64,
    /// σ cap as a fraction of the coarse elevation (no 2 km relief on a 1 km plain).
    pub elev_frac: f64,
    /// Threshold hillslope gradient of the softest and the hardest rock.
    pub smax_soft: f64,
    pub smax_hard: f64,
    /// Channel-head area (m²) of an active range; inactive ranges get `acrit_old_mul` × it
    /// (long convex hilltops), soft rock a further `acrit_soft_mul`.
    pub acrit: f64,
    pub acrit_old_mul: f64,
    pub acrit_soft_mul: f64,
}

impl Default for ReliefModel {
    fn default() -> Self {
        Self {
            sigma_old: 140.0,
            sigma_active: 900.0,
            soft_frac: 0.55,
            e0: 40.0,
            elev_frac: 0.3,
            smax_soft: 0.45,
            smax_hard: 0.85,
            acrit: 1.2e5,
            acrit_old_mul: 14.0,
            acrit_soft_mul: 2.0,
        }
    }
}

/// Relief controls of one coarse cell.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReliefInputs {
    /// Erosion-rate proxy (m/Myr).
    pub erosion_rate: f32,
    /// Rock hardness 0 (soft sediment) … 1 (hard basement).
    pub hardness: f32,
    /// Target σ of elevation at the 28 km scale (m), before the elevation cap.
    pub sigma28: f32,
    pub smax: f32,
    pub a_crit: f32,
}

/// Relief controls of coarse cell `c` from geology (falls back to crust type / neutral
/// values when deep-time fields are absent).
pub fn relief_inputs(world: &World, rm: &ReliefModel, c: usize) -> ReliefInputs {
    let n = world.mesh.len();
    let (mut e, mut erod) = (0.0f64, 0.6f64);
    if let Some(g) = world.geology.as_ref() {
        let at = |v: &Vec<f32>| v.get(c).filter(|_| v.len() == n).map(|&x| f64::from(x));
        e = at(&g.uplift).unwrap_or(0.0).max(0.0);
        if let Some(r) = at(&g.uplift_recent_m) {
            e = e.max(r / 20.0);
        }
        erod = match at(&g.erodibility) {
            Some(v) => v,
            None => match g
                .crust
                .get(c)
                .map(|&k| crate::tectonics::CrustType::from_u8(k))
            {
                Some(crate::tectonics::CrustType::Craton) => 0.25,
                Some(crate::tectonics::CrustType::Orogen) => 0.4,
                Some(crate::tectonics::CrustType::VolcanicArc) => 0.6,
                Some(crate::tectonics::CrustType::Rift) => 0.8,
                _ => 0.6,
            },
        };
    }
    let hard = ((1.0 - erod) / 0.8).clamp(0.0, 1.0);
    let act = 1.0 - math::exp(-e.max(0.0) / rm.e0);
    let ceil = rm.sigma_active * (rm.soft_frac + (1.0 - rm.soft_frac) * hard);
    // Wetter climates erode faster for the same uplift (K ∝ runoff): slightly lower relief.
    let runoff = world
        .hydro
        .as_ref()
        .filter(|h| h.runoff_mm.len() == world.mesh.len())
        .map_or(400.0, |h| f64::from(h.ground_runoff_mm(c)).max(0.0));
    let wet = math::pow(500.0 / (runoff + 100.0), 0.12).clamp(0.85, 1.15);
    ReliefInputs {
        erosion_rate: e as f32,
        hardness: hard as f32,
        sigma28: ((rm.sigma_old + act * ceil) * wet) as f32,
        smax: (rm.smax_soft + (rm.smax_hard - rm.smax_soft) * hard) as f32,
        a_crit: (rm.acrit
            * (1.0 + (rm.acrit_old_mul - 1.0) * (1.0 - act))
            * (1.0 + (rm.acrit_soft_mul - 1.0) * (1.0 - hard))) as f32,
    }
}

/// Scale factor of the relief target for a constraint at Gaussian scale `l_km` (1 at
/// 28 km): σ(L) ∝ L^0.3 above 6 km and ∝ L^0.65 below (self-affine topography).
pub fn relief_scale(l_km: f64) -> f64 {
    if l_km >= 6.0 {
        math::pow((l_km / 28.0).min(2.0), 0.3)
    } else {
        math::pow(6.0 / 28.0, 0.3) * math::pow(l_km.max(0.05) / 6.0, 0.65)
    }
}

/// Coarse-world fields every patch reads; build once per world (`O(cells)`).
pub struct Coarse {
    /// Runoff-weighted upstream area (m²) along `hydro.flow_to` of the water that flows
    /// today, meltwater included.
    pub area_m2: Vec<f64>,
    /// The same of the ground's own runoff without any ice. It shapes the ground; far from
    /// ice both are equal.
    pub shape_m2: Vec<f64>,
    pub relief: Vec<ReliefInputs>,
    /// Dry endorheic sink cells (land, no outflow, no lake).
    pub sinks: Vec<u32>,
    /// Trunk rivers laid down before the solve (rivers-first detail, [`trunks`]).
    pub trunks: Arc<trunks::Trunks>,
}

/// Runoff weight shared by the coarse and fine drainage areas.
fn runoff_weight(runoff_mm: f64) -> f64 {
    ((runoff_mm.max(0.0) + 50.0) / 400.0).clamp(0.1, 6.0)
}

/// Runoff weight of the water a coarse cell gives to the rivers. Its own water has left
/// ground under ice before it reaches one, so only rivers from outside count there.
fn cell_weight(hydro: &Hydrology, c: usize) -> f64 {
    if hydro.is_under_ice(c) {
        0.0
    } else {
        runoff_weight(f64::from(hydro.runoff_mm[c]))
    }
}

/// Weight of the meltwater that reaches a cell from an ice margin beyond what
/// [`runoff_weight`] can hold; it enters the detail at one point instead of as rain.
fn melt_weight(hydro: &Hydrology, c: usize) -> f64 {
    let melt = hydro.melt_mm.get(c).map_or(0.0, |&mm| f64::from(mm));
    let local = runoff_weight(f64::from(hydro.local_runoff_mm(c)));
    if melt > 0.0 {
        (local + melt / 400.0 - cell_weight(hydro, c)).max(0.0)
    } else {
        0.0
    }
}

impl Coarse {
    pub fn new(world: &World, rm: &ReliefModel) -> Self {
        let n = world.mesh.len();
        let r2 = (world.radius_km() * 1000.0) * (world.radius_km() * 1000.0);
        let relief: Vec<ReliefInputs> = (0..n).map(|c| relief_inputs(world, rm, c)).collect();
        let (mut area_m2, mut sinks) = (vec![0.0; n], Vec::new());
        let mut melt_m2 = vec![0.0; n];
        let mut shape_m2 = vec![0.0; n];
        if let Some(h) = world.hydro.as_ref() {
            for c in 0..n {
                area_m2[c] = world.mesh.area[c] * r2 * cell_weight(h, c);
                melt_m2[c] = world.mesh.area[c] * r2 * melt_weight(h, c);
                area_m2[c] += melt_m2[c];
                shape_m2[c] =
                    world.mesh.area[c] * r2 * runoff_weight(f64::from(h.ground_runoff_mm(c)));
            }
            // Kahn order on the flow forest (deterministic: FIFO from index order).
            let mut indeg = vec![0u32; n];
            for &d in &h.flow_to {
                if d != crate::hydro::NO_FLOW {
                    indeg[d as usize] += 1;
                }
            }
            let mut q: Vec<u32> = (0..n as u32).filter(|&c| indeg[c as usize] == 0).collect();
            let mut head = 0;
            while head < q.len() {
                let c = q[head] as usize;
                head += 1;
                let d = h.flow_to[c];
                if d != crate::hydro::NO_FLOW {
                    let d = d as usize;
                    area_m2[d] += area_m2[c];
                    shape_m2[d] += shape_m2[c];
                    indeg[d] -= 1;
                    if indeg[d] == 0 {
                        q.push(d as u32);
                    }
                }
            }
            for c in 0..n {
                if h.flow_to[c] == crate::hydro::NO_FLOW
                    && h.lake[c] == 0
                    && world.elevation[c] >= 0.0
                {
                    sinks.push(c as u32);
                }
            }
        }
        let erosion: Vec<f32> = relief.iter().map(|r| r.erosion_rate).collect();
        let trunks = Arc::new(trunks::Trunks::new(world, &area_m2, &melt_m2, &erosion));
        Self {
            area_m2,
            shape_m2,
            relief,
            sinks,
            trunks,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PatchId {
    pub face: u8,
    pub pi: u32,
    pub pj: u32,
}

/// A solved patch: heights on cells `[i0, i0 + nx) × [j0, j0 + ny)` of its face.
#[derive(Clone, Debug)]
pub struct Patch {
    pub id: PatchId,
    pub i0: i64,
    pub j0: i64,
    pub nx: usize,
    pub ny: usize,
    pub height: Vec<f32>,
    pub areas: Areas,
    /// D8 receiver direction (index into [`solver::OFFS`], [`solver::NO_DIR`] at base
    /// levels): finer levels read it to inject this level's rivers at their rims.
    pub dir: Vec<u8>,
    pub stats: SolveStats,
}

/// The fixed global cube-sphere grid for one resolution.
#[derive(Clone, Copy, Debug)]
pub struct CubeGrid {
    /// Cells per face edge.
    pub n: u32,
    /// Parameter-space size of one cell (radians of equi-angular coordinate).
    pub delta: f64,
    pub radius_km: f64,
}

impl CubeGrid {
    pub fn new(radius_km: f64, res_km: f64) -> Self {
        let n = (math::FRAC_PI_2 * radius_km / res_km).ceil().max(4.0) as u32;
        Self {
            n,
            delta: math::FRAC_PI_2 / f64::from(n),
            radius_km,
        }
    }

    /// Unit vector at continuous cell coordinates `(x, y)` of `face` (cell `i` spans
    /// `[i, i + 1)`). Coordinates may lie a little outside `[0, n]`.
    pub fn point(&self, face: u8, x: f64, y: f64) -> Vec3 {
        let (nrm, u, v) = FACES[face as usize];
        let a = -math::PI / 4.0 + x * self.delta;
        let b = -math::PI / 4.0 + y * self.delta;
        let p = math::add(
            nrm,
            math::add(math::scale(u, math::tan(a)), math::scale(v, math::tan(b))),
        );
        math::normalize(p)
    }

    /// Continuous cell coordinates of `p` on `face`, if `p` is in that face's hemisphere.
    pub fn coords(&self, face: u8, p: Vec3) -> Option<(f64, f64)> {
        let (nrm, u, v) = FACES[face as usize];
        let d = math::dot(p, nrm);
        if d < 0.2 {
            return None;
        }
        let a = math::atan(math::dot(p, u) / d);
        let b = math::atan(math::dot(p, v) / d);
        Some((
            (a + math::PI / 4.0) / self.delta,
            (b + math::PI / 4.0) / self.delta,
        ))
    }

    pub fn patches_per_side(&self, patch: u32) -> u32 {
        self.n.div_ceil(patch)
    }
}

/// Blend weights of patches covering `p`: at most 3 faces × 2 × 2 patches.
pub fn patch_weights(
    grid: &CubeGrid,
    prm: &DetailParams,
    p: Vec3,
) -> Vec<(PatchId, f64, f64, f64)> {
    let half = f64::from(prm.blend) * 0.5;
    let nf = f64::from(grid.n);
    let ramp = |t: f64| math::smoothstep(-half, half, t);
    let np = grid.patches_per_side(prm.patch);
    let ps = f64::from(prm.patch);
    let mut faces: Vec<(u8, f64, f64, f64)> = Vec::with_capacity(3);
    let mut wsum = 0.0;
    for f in 0..6u8 {
        if let Some((x, y)) = grid.coords(f, p) {
            let out = (-x).max(x - nf).max(-y).max(y - nf);
            let w = 1.0 - ramp(out);
            if w > 0.0 {
                faces.push((f, x, y, w));
                wsum += w;
            }
        }
    }
    let axis = |x: f64| -> Vec<(u32, f64)> {
        let c = ((x / ps).floor().max(0.0) as u32).min(np - 1);
        let mut v = Vec::with_capacity(2);
        for k in c.saturating_sub(1)..=(c + 1).min(np - 1) {
            let l = if k == 0 {
                1.0
            } else {
                ramp(x - f64::from(k) * ps)
            };
            let r = if k == np - 1 {
                0.0
            } else {
                ramp(x - f64::from(k + 1) * ps)
            };
            let w = l - r;
            if w > 1e-9 {
                v.push((k, w));
            }
        }
        v
    };
    let mut out = Vec::new();
    for (f, x, y, wf) in faces {
        for &(pi, wx) in &axis(x) {
            for &(pj, wy) in &axis(y) {
                out.push((PatchId { face: f, pi, pj }, wf / wsum * wx * wy, x, y));
            }
        }
    }
    out
}

/// Deterministic seed for the fine-scale perturbation (shared by every patch).
fn detail_seed(world: &World) -> u64 {
    Key::from_seed(&world.config.seed)
        .derive("detail-erosion")
        .0
}

/// Coarse-surface inputs on a patch's cells (row-major), sampled sequentially.
struct Sampled {
    target: Vec<f32>,
    kind: Vec<u8>,
    /// Height of `BASE` cells (sea floor / lake level).
    base_h: Vec<f32>,
    /// Cells under the water of lakes.
    lakes: Vec<usize>,
    weight: Vec<f32>,
    /// Runoff weight of today's water.
    water_weight: Vec<f32>,
    smax: Vec<f32>,
    a_crit: Vec<f32>,
    /// σ₂₈ target, capped by the coarse elevation.
    sigma: Vec<f32>,
}

/// Parent level used as target: its parameters and solved patches.
pub type Parent<'a> = Option<(&'a DetailParams, &'a PatchSet)>;

#[allow(clippy::too_many_arguments)]
fn sample_inputs(
    world: &World,
    coarse: &Coarse,
    rm: &ReliefModel,
    grid: &CubeGrid,
    parent: Parent,
    face: u8,
    i0: i64,
    j0: i64,
    nx: usize,
    ny: usize,
) -> Sampled {
    let n = nx * ny;
    let mut s = Sampled {
        target: Vec::with_capacity(n),
        kind: Vec::with_capacity(n),
        base_h: Vec::with_capacity(n),
        lakes: Vec::new(),
        weight: Vec::with_capacity(n),
        water_weight: Vec::with_capacity(n),
        smax: Vec::with_capacity(n),
        a_crit: Vec::with_capacity(n),
        sigma: Vec::with_capacity(n),
    };
    let mut sampler = Sampler::new(world);
    let mut hint = None;
    let hy = world.hydro.as_ref();
    for y in 0..ny {
        for x in 0..nx {
            let p = grid.point(
                face,
                (i0 + x as i64) as f64 + 0.5,
                (j0 + y as i64) as f64 + 0.5,
            );
            let e = match parent {
                None => f64::from(sampler.elevation(p)),
                Some((pp, set)) => f64::from(sample(world, pp, set, p).0),
            };
            let (t, w, _) = world.mesh.locate(p, hint);
            hint = Some(t[0]);
            let bary =
                |f: &dyn Fn(usize) -> f64| (0..3).map(|k| f(t[k] as usize) * w[k]).sum::<f64>();
            let e_bary = bary(&|c| f64::from(world.elevation[c]));
            let level = hy.and_then(|h| lake_level(h, t, w));
            if level.is_some() {
                s.lakes.push(s.kind.len());
            }
            let (kind, height) = match level {
                Some(level) => (solver::BASE, level),
                None if e < 0.0 => (solver::BASE, e),
                None => (solver::FREE, 0.0),
            };
            // The water surface stands in for the bed, which the land beside the lake would
            // otherwise make up for.
            s.target.push(level.unwrap_or(e) as f32);
            let (mut wr, mut water) = (1.0, 1.0);
            if let Some(h) = hy {
                let open = 1.0 - bary(&|c| f64::from(u8::from(h.is_under_ice(c))));
                water = open.max(0.0) * runoff_weight(bary(&|c| f64::from(h.runoff_mm[c])));
                wr = runoff_weight(bary(&|c| f64::from(h.ground_runoff_mm(c))));
            }
            let rel = |f: &dyn Fn(&ReliefInputs) -> f32| bary(&|c| f64::from(f(&coarse.relief[c])));
            s.kind.push(kind);
            s.base_h.push(height as f32);
            s.weight.push(wr as f32);
            s.water_weight.push(water as f32);
            s.smax.push(rel(&|r| r.smax) as f32);
            // Channel heads are compared with runoff-weighted area: scale them with the same
            // weight (in wet climates too, not every cell is a channel).
            s.a_crit.push((rel(&|r| r.a_crit) * wr.max(1.0)) as f32);
            let cap = rm.elev_frac * e_bary.max(0.0) + 30.0;
            s.sigma.push(rel(&|r| r.sigma28).min(cap) as f32);
        }
    }
    s
}

/// Water level (m) of the lake at a point of triangle `t` with weights `w`. A lake ends halfway
/// between its cells and those beside it, like its outline on the maps.
pub(crate) fn lake_level(hydro: &Hydrology, t: [u32; 3], w: [f64; 3]) -> Option<f64> {
    let wet = (0..3).filter(|&k| hydro.lake[t[k] as usize] != 0);
    let share: f64 = wet.clone().map(|k| w[k]).sum();
    let nearest = wet.max_by(|&a, &b| w[a].total_cmp(&w[b]))?;
    (share > 0.5).then(|| f64::from(hydro.lake_level[t[nearest] as usize]))
}

/// Steepest fall (rise / run) of the ground behind a lake shore, and how many cells it reaches.
const SHORE_SLOPE: f64 = 0.1;
const SHORE_CELLS: u32 = 16;
/// Depth (m) below a lake shore of the channel its water leaves through.
const OUTLET_DEPTH_M: f32 = 1.0;
/// Least fall (m) per cell of that channel further down.
const OUTLET_FALL_M: f64 = 1e-3;
/// How fast that channel sinks below the ground behind the shore (depth / run), so that the river
/// runs in a ravine and not on a ridge.
const RAVINE_SLOPE: f64 = 0.1;
/// Steepest fall (rise / run) of the ground from there down to the land below, and how many cells it
/// reaches. It is about as steep as mountain sides, and so are the sides of the ravine.
const DESCENT_SLOPE: f64 = 0.5;
const DESCENT_CELLS: u32 = 32;

/// Least height (m) of each cell that keeps the water in the lakes: the shore reaches the water
/// level, and the ground behind it falls no steeper than [`SHORE_SLOPE`]. Empty without lakes.
fn lake_rims(s: &Sampled, nx: usize, (dx, dy): (f64, f64)) -> Vec<f32> {
    if s.lakes.is_empty() {
        return Vec::new();
    }
    let mut least = vec![f32::NEG_INFINITY; s.kind.len()];
    let mut ring = s.lakes.clone();
    for &c in &ring {
        least[c] = s.base_h[c];
    }
    let diagonal = math::sqrt(dx * dx + dy * dy);
    for step in 0..SHORE_CELLS {
        let mut raised = Vec::new();
        for &c in &ring {
            for (k, j) in solver::neighbors(c, nx, least.len()) {
                let run = [dx, dy, diagonal][k.div_euclid(2).min(2)];
                let fall = if step == 0 { 0.0 } else { SHORE_SLOPE * run };
                let height = least[c] - fall as f32;
                if s.kind[j] == solver::FREE && height > least[j] {
                    least[j] = height;
                    raised.push(j);
                }
            }
        }
        raised.sort_unstable();
        raised.dedup();
        ring = raised;
    }
    least
}

/// Carries the least heights that [`lake_rims`] gives on down to the land below.
fn descend(mut least: Vec<f32>, kind: &[u8], nx: usize, (dx, dy): (f64, f64)) -> Vec<f32> {
    let diagonal = math::sqrt(dx * dx + dy * dy);
    let mut ring: Vec<usize> = (0..least.len()).filter(|&c| least[c].is_finite()).collect();
    for _ in 0..DESCENT_CELLS {
        let mut raised = Vec::new();
        for &c in &ring {
            for (k, j) in solver::neighbors(c, nx, least.len()) {
                let run = [dx, dy, diagonal][k.div_euclid(2).min(2)];
                let height = least[c] - (DESCENT_SLOPE * run) as f32;
                if kind[j] == solver::FREE && height > least[j] {
                    least[j] = height;
                    raised.push(j);
                }
            }
        }
        raised.sort_unstable();
        raised.dedup();
        ring = raised;
    }
    least
}

/// Domain (core + margin) of a patch in face cell indices.
fn domain(grid: &CubeGrid, prm: &DetailParams, id: PatchId) -> (i64, i64, usize, usize) {
    let (ps, m, n) = (
        i64::from(prm.patch),
        i64::from(prm.margin),
        i64::from(grid.n),
    );
    let i0 = i64::from(id.pi) * ps - m;
    let j0 = i64::from(id.pj) * ps - m;
    let i1 = ((i64::from(id.pi) + 1) * ps).min(n) + m;
    let j1 = ((i64::from(id.pj) + 1) * ps).min(n) + m;
    (i0, j0, (i1 - i0) as usize, (j1 - j0) as usize)
}

/// A river reach of the level above (or of the coarse mesh) in this patch's face cell
/// coordinates: from, to, and runoff-weighted upstream areas at `from` (m²).
type Reach = ((f64, f64), (f64, f64), Upstream);

/// Upstream area (m²) that shapes the ground, and that of today's water.
#[derive(Clone, Copy)]
struct Upstream {
    shape: f64,
    water: f64,
}

impl Upstream {
    fn larger(self) -> f64 {
        self.shape.max(self.water)
    }
}

/// Coarse-mesh reaches near a patch (level 0).
fn coarse_reaches(
    world: &World,
    coarse: &Coarse,
    grid: &CubeGrid,
    face: u8,
    centre: Vec3,
    radius: f64,
) -> Vec<Reach> {
    let Some(h) = world.hydro.as_ref() else {
        return Vec::new();
    };
    let cosr = math::cos(radius.min(1.2));
    let mut out = Vec::new();
    for c in 0..world.mesh.len() {
        let d = h.flow_to[c];
        if d == crate::hydro::NO_FLOW || world.elevation[c] < 0.0 {
            continue;
        }
        let p = world.mesh.points[c];
        if math::dot(p, centre) < cosr {
            continue;
        }
        if let (Some(a), Some(b)) = (
            grid.coords(face, p),
            grid.coords(face, world.mesh.points[d as usize]),
        ) {
            let (shape, water) = (coarse.shape_m2[c], coarse.area_m2[c]);
            out.push((a, b, Upstream { shape, water }));
        }
    }
    out
}

/// Parent-level reaches crossing the boundary of the box `[x0, x1) × [y0, y1)` (child cells), either way.
fn parent_reaches(
    world: &World,
    grid: &CubeGrid,
    (pp, set): (&DetailParams, &PatchSet),
    face: u8,
    (x0, x1, y0, y1): (f64, f64, f64, f64),
) -> Vec<Reach> {
    let gp = CubeGrid::new(world.radius_km(), pp.res_km);
    let r = grid.delta / gp.delta;
    let np = i64::from(gp.patches_per_side(pp.patch));
    let ps = i64::from(pp.patch);
    let inside = |x: f64, y: f64| x >= x0 && x < x1 && y >= y0 && y < y1;
    let (bx0, bx1) = ((x0 * r).floor() as i64 - 2, (x1 * r).ceil() as i64 + 2);
    let (by0, by1) = ((y0 * r).floor() as i64 - 2, (y1 * r).ceil() as i64 + 2);
    let mut out = Vec::new();
    for jj in by0..by1 {
        for ii in bx0..bx1 {
            let ring = ii < bx0 + 4 || ii >= bx1 - 4 || jj < by0 + 4 || jj >= by1 - 4;
            if !ring {
                continue;
            }
            let from = ((ii as f64 + 0.5) / r, (jj as f64 + 0.5) / r);
            let id = PatchId {
                face,
                pi: ii.div_euclid(ps).clamp(0, np - 1) as u32,
                pj: jj.div_euclid(ps).clamp(0, np - 1) as u32,
            };
            let Some(patch) = set.get(&id) else {
                continue;
            };
            let (lx, ly) = (ii - patch.i0, jj - patch.j0);
            if lx < 0 || ly < 0 || lx >= patch.nx as i64 || ly >= patch.ny as i64 {
                continue;
            }
            let k = ly as usize * patch.nx + lx as usize;
            let d = patch.dir[k];
            if d == solver::NO_DIR {
                continue;
            }
            let (ox, oy) = solver::OFFS[d as usize];
            let to = (
                ((ii + ox as i64) as f64 + 0.5) / r,
                ((jj + oy as i64) as f64 + 0.5) / r,
            );
            if inside(to.0, to.1) != inside(from.0, from.1) {
                let upstream = Upstream {
                    shape: f64::from(patch.areas.shape(k)) * 1e6,
                    water: f64::from(patch.areas.water(k)) * 1e6,
                };
                out.push((from, to, upstream));
            }
        }
    }
    out
}

/// Cells (local indices) along a reach that lie inside the patch, in flow order.
fn march((a, b): ((f64, f64), (f64, f64)), i0: i64, j0: i64, nx: usize, ny: usize) -> Vec<usize> {
    let len = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) * 4.0)
        .ceil()
        .max(1.0) as usize;
    let mut out: Vec<usize> = Vec::new();
    for s in 0..=len {
        let t = s as f64 / len as f64;
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let (lx, ly) = (x.floor() as i64 - i0, y.floor() as i64 - j0);
        if lx < 0 || ly < 0 || lx >= nx as i64 || ly >= ny as i64 {
            continue;
        }
        let c = ly as usize * nx + lx as usize;
        if out.last() != Some(&c) {
            out.push(c);
        }
    }
    out
}

/// How far along `way` a trunk that ends at its first cell goes on: to water, or to another trunk
/// whose path does not come back to it. `None` if it goes on already or something is in between.
fn way_on(way: &[usize], kind: &[u8], chan_next: &[u32]) -> Option<usize> {
    let &end = way.first()?;
    if kind[end] != solver::CHAN || chan_next[end] != solver::NO_NEXT {
        return None;
    }
    let met = 1 + way[1..].iter().position(|&c| kind[c] != solver::FREE)?;
    match kind[way[met]] {
        solver::BASE => Some(met),
        solver::CHAN => {
            let next = |&c: &usize| {
                let next = chan_next[c];
                (kind[c] == solver::CHAN && next != solver::NO_NEXT).then_some(next as usize)
            };
            let mut path = std::iter::successors(Some(way[met]), next);
            (!path.any(|c| c == end)).then_some(met)
        }
        _ => None,
    }
}

/// Solves one patch. Pure function of its arguments; sequential inside.
pub fn solve_patch(
    world: &World,
    coarse: &Coarse,
    grid: &CubeGrid,
    prm: &DetailParams,
    parent: Parent,
    id: PatchId,
) -> Patch {
    solve_patch_interruptible(world, coarse, grid, prm, parent, id, &|| false)
        .expect("never interrupted")
}

/// [`solve_patch`] that gives up (`None`) once `stop` returns true; it is polled between
/// solver iterations, so a single-threaded host can serve requests during a long solve.
/// A completed solve is identical to [`solve_patch`]'s.
pub fn solve_patch_interruptible(
    world: &World,
    coarse: &Coarse,
    grid: &CubeGrid,
    prm: &DetailParams,
    parent: Parent,
    id: PatchId,
    stop: &dyn Fn() -> bool,
) -> Option<Patch> {
    if stop() {
        return None;
    }
    let (i0, j0, nx, ny) = domain(grid, prm, id);
    let n = nx * ny;
    let s = sample_inputs(
        world,
        coarse,
        &prm.relief,
        grid,
        parent,
        id.face,
        i0,
        j0,
        nx,
        ny,
    );
    // Physical cell size at the patch centre.
    let (cx, cy) = (i0 as f64 + nx as f64 * 0.5, j0 as f64 + ny as f64 * 0.5);
    let r_m = grid.radius_km * 1000.0;
    let pc = grid.point(id.face, cx, cy);
    let dx = math::angle(pc, grid.point(id.face, cx + 1.0, cy)) * r_m;
    let dy = math::angle(pc, grid.point(id.face, cx, cy + 1.0)) * r_m;
    let cell_area = dx * dy;
    // Fine-scale perturbation seeds the first network; evaluated in 3D so it is identical
    // across patches and faces.
    let seed = detail_seed(world);
    let freq = grid.radius_km / (6.0 * prm.res_km);
    let jkey = Key(seed).derive("d8");
    let jitter: Vec<u32> = (0..n)
        .map(|c| {
            let (i, j) = (i0 + (c % nx) as i64, j0 + (c / nx) as i64);
            jkey.hash(u64::from(id.face), i as u64, j as u64) as u32
        })
        .collect();
    let rims = lake_rims(&s, nx, (dx, dy));
    let ground = descend(rims.clone(), &s.kind, nx, (dx, dy));
    let mut least = ground.clone();
    let mut kind = s.kind;
    let mut init = Vec::with_capacity(n);
    for y in 0..ny {
        for x in 0..nx {
            let c = y * nx + x;
            let rim = x == 0 || y == 0 || x == nx - 1 || y == ny - 1;
            let e = f64::from(s.target[c]);
            if kind[c] == solver::BASE {
                init.push(s.base_h[c]);
                continue;
            }
            if rim {
                kind[c] = solver::RIM;
                init.push(least.get(c).map_or(e as f32, |&least| least.max(e as f32)));
                continue;
            }
            let p = grid.point(
                id.face,
                (i0 + x as i64) as f64 + 0.5,
                (j0 + y as i64) as f64 + 0.5,
            );
            let nz = noise::fbm(seed, math::scale(p, freq), 3, 2.0, 0.5);
            let amp = if parent.is_some() {
                3.0 + 0.005 * e.max(0.0)
            } else {
                10.0 + 0.02 * e.max(0.0)
            };
            init.push((e + nz * amp) as f32);
        }
    }
    let box_ = (
        (i0 + 1) as f64,
        (i0 + nx as i64 - 1) as f64,
        (j0 + 1) as f64,
        (j0 + ny as i64 - 1) as f64,
    );
    let inside = |(x, y): (f64, f64)| x >= box_.0 && x < box_.1 && y >= box_.2 && y < box_.3;
    // Dry endorheic sinks of the coarse network stay base levels (closed basins drain to
    // them, not to the patch rim).
    let radius = math::angle(pc, grid.point(id.face, i0 as f64, j0 as f64)) + world.mesh.spacing;
    let sink_r = (2.0 / prm.res_km).max(1.5);
    for &sc in &coarse.sinks {
        let sp = world.mesh.points[sc as usize];
        if math::angle(sp, pc) > radius {
            continue;
        }
        let Some((sx, sy)) = grid.coords(id.face, sp) else {
            continue;
        };
        let r = sink_r.ceil() as i64;
        for jy in (sy.floor() as i64 - r)..=(sy.floor() as i64 + r) {
            for ix in (sx.floor() as i64 - r)..=(sx.floor() as i64 + r) {
                let (lx, ly) = (ix - i0, jy - j0);
                if lx < 1 || ly < 1 || lx >= nx as i64 - 1 || ly >= ny as i64 - 1 {
                    continue;
                }
                let (ddx, ddy) = (ix as f64 + 0.5 - sx, jy as f64 + 0.5 - sy);
                let c = ly as usize * nx + lx as usize;
                if ddx * ddx + ddy * ddy <= sink_r * sink_r && kind[c] == solver::FREE {
                    kind[c] = solver::BASE;
                    init[c] = s.target[c];
                }
            }
        }
    }
    // Rivers of the level above (the coarse mesh for level 0) enter through the rim with
    // their full upstream area, and major ones may only leave where the level above says.
    let reaches = match parent {
        None => coarse_reaches(world, coarse, grid, id.face, pc, radius),
        Some(pp) => parent_reaches(world, grid, pp, id.face, box_),
    };
    // Rivers first: the trunks' fixed channel paths (applied after the rim set-up below).
    let mut chans = if prm.rivers_first {
        coarse
            .trunks
            .rasterize(grid, id.face, i0, j0, nx, ny, dx.min(dy))
    } else {
        Default::default()
    };
    // A reach of the level above that is one of the trunks crossing the rim (same river:
    // area within 2× of the trunk's, near its crossing or its source just inside) is carried by
    // the trunk channel. So is a reach as large as a trunk beside any part of one: the straight
    // line between two cells can cross the rim where the trunk runs along it.
    let near_r = match parent {
        None => 12.0,
        Some((pp, _)) => (3.0 * pp.res_km / prm.res_km).max(6.0),
    };
    let is_trunk_reach = |(a, b): ((f64, f64), (f64, f64)), area: f64| -> bool {
        let along = march((a, b), i0, j0, nx, ny);
        let Some(&c) = along
            .iter()
            .find(|&&c| kind[c] == solver::RIM || kind[c] == solver::RIM_OUT)
            .or(along.first())
        else {
            return false;
        };
        let (cx, cy) = ((c % nx) as f64, (c / nx) as f64);
        let beside = chans.cells.iter().map(|&(k, _, _, ta)| (k, ta));
        let beside = beside.filter(|_| area >= trunks::TRUNK_AREA_M2);
        let known = chans.crossings.iter().chain(&chans.inflow).copied();
        known.chain(beside).any(|(k, ta)| {
            let (kx, ky) = ((k % nx) as f64, (k / nx) as f64);
            (kx - cx).abs().max((ky - cy).abs()) <= near_r && area <= 2.0 * ta && area >= 0.5 * ta
        })
    };
    let trunk_reach: Vec<bool> = reaches
        .iter()
        .map(|&(a, b, area)| {
            area.water >= f64::from(solver::BIG_RIVER_M2) && is_trunk_reach((a, b), area.water)
        })
        .collect();
    let mut inflow = vec![0.0f32; n];
    let mut water_inflow = vec![0.0f32; n];
    let min_inflow = 20.0 * cell_area;
    for (ri, &(a, b, area)) in reaches.iter().enumerate() {
        if trunk_reach[ri] {
            continue;
        }
        if inside(a) && !inside(b) && area.larger() >= f64::from(solver::BIG_RIVER_M2) {
            // A major river leaves here: open the rim for big rivers around the crossing.
            if let Some(&c) = march((a, b), i0, j0, nx, ny)
                .iter()
                .find(|&&c| kind[c] == solver::RIM || kind[c] == solver::RIM_OUT)
            {
                let (cx, cy) = ((c % nx) as i64, (c / nx) as i64);
                for yy in (cy - 2).max(0)..=(cy + 2).min(ny as i64 - 1) {
                    for xx in (cx - 2).max(0)..=(cx + 2).min(nx as i64 - 1) {
                        let k = yy as usize * nx + xx as usize;
                        if kind[k] == solver::RIM {
                            kind[k] = solver::RIM_OUT;
                        }
                    }
                }
            }
            continue;
        }
        if inside(a) || !inside(b) || area.larger() < min_inflow {
            continue;
        }
        let cells = march((a, b), i0, j0, nx, ny);
        if let Some(&c) = cells.iter().find(|&&c| {
            let (x, y) = ((c % nx) as i64 + i0, (c / nx) as i64 + j0);
            inside((x as f64 + 0.5, y as f64 + 0.5))
        }) && kind[c] == solver::FREE
        {
            inflow[c] += area.shape as f32;
            water_inflow[c] += area.water as f32;
        }
    }
    // Wall off the rim around major inflows: their water has to find its way inwards
    // (the initial priority-flood spills it over the lowest inward path).
    const WALL_R: i64 = 8;
    for (c, (&shape, &water)) in inflow.iter().zip(&water_inflow).enumerate() {
        if shape.max(water) < solver::BIG_RIVER_M2 {
            continue;
        }
        let (cx, cy) = ((c % nx) as i64, (c / nx) as i64);
        for yy in (cy - WALL_R).max(0)..=(cy + WALL_R).min(ny as i64 - 1) {
            for xx in (cx - WALL_R).max(0)..=(cx + WALL_R).min(nx as i64 - 1) {
                let k = yy as usize * nx + xx as usize;
                if kind[k] == solver::RIM {
                    kind[k] = solver::WALL;
                }
            }
        }
    }
    // Trunk channels: fixed heights on their paths, routed along them, with the upstream
    // area injected where they enter; floodplains keep near-zero slopes.
    let mut chan_next = Vec::new();
    let mut chan_area = Vec::new();
    let mut most = BTreeMap::new();
    let mut smax = s.smax;
    if !chans.cells.is_empty() {
        chan_next = vec![solver::NO_NEXT; n];
        chan_area = vec![0.0f32; n];
        let claimable = |k: u8| k != solver::BASE;
        for &(c, h, next, area) in &chans.cells {
            if !claimable(kind[c]) {
                continue;
            }
            kind[c] = solver::CHAN;
            chan_next[c] = next;
            if let Some(least) = least.get_mut(c) {
                *least = rims[c] - OUTLET_DEPTH_M;
            }
            chan_area[c] = area as f32;
            if next == trunks::NONE {
                // Where the trunk leaves the domain it is a fixed base level: no higher than its
                // breached profile (the rim target can sit on a valley side).
                // Nor above the rim around it, so the trunk is the local outlet.
                let (cx, cy) = ((c % nx) as i64, (c / nx) as i64);
                let mut lo = init[c].min(h);
                for yy in (cy - 3).max(0)..=(cy + 3).min(ny as i64 - 1) {
                    for xx in (cx - 3).max(0)..=(cx + 3).min(nx as i64 - 1) {
                        let k = yy as usize * nx + xx as usize;
                        if matches!(kind[k], solver::RIM | solver::RIM_OUT | solver::WALL) {
                            lo = lo.min(init[k] - 1.0);
                        }
                    }
                }
                init[c] = lo;
            }
        }
        // Trunks that stop short of the lake or the sea they end in go on to it.
        for way in &mut chans.mouths {
            // The water can be narrower than a cell, with its nearest one beside the way.
            let beside = way.last().and_then(|&c| {
                let mut cells = solver::neighbors(c, nx, n).map(|(_, beside)| beside);
                cells.find(|&beside| kind[beside] == solver::BASE)
            });
            way.extend(beside);
            let Some(shore) = way_on(way, &kind, &chan_next) else {
                continue;
            };
            let end = way[0];
            for (&c, &next) in way[..shore].iter().zip(&way[1..]) {
                kind[c] = solver::CHAN;
                chan_next[c] = next as u32;
                chan_area[c] = chan_area[end];
                if let Some(least) = least.get_mut(c).filter(|_| c != end) {
                    *least = rims[c] - OUTLET_DEPTH_M;
                }
            }
        }
        // Water enters with the trunks at the rim and at their sources. A trunk cell whose upstream
        // path cells all lie in lakes, which are sinks in the solver, carries the trunk's water
        // again.
        let mut entering = chans.entries.clone();
        entering.retain(|inflow| kind[inflow.cell] != solver::BASE);
        let mut upstream = vec![0u8; n];
        const FROM_CHAN: u8 = 1;
        const FROM_OTHER: u8 = 2;
        for &(c, _, next, _) in &chans.cells {
            if next != trunks::NONE {
                upstream[next as usize] |= if kind[c] == solver::CHAN {
                    FROM_CHAN
                } else {
                    FROM_OTHER
                };
            }
        }
        let next = |c: usize| {
            let next = chan_next[c];
            (kind[c] == solver::CHAN && next != solver::NO_NEXT).then_some(next as usize)
        };
        // A river that leaves a lake stays below its level.
        for &(head, ..) in &chans.cells {
            if kind[head] != solver::CHAN || upstream[head] & FROM_CHAN != 0 {
                continue;
            }
            let beside = solver::neighbors(head, nx, n).map(|(_, beside)| beside);
            let levels = beside.filter(|beside| s.lakes.binary_search(beside).is_ok());
            let Some(level) = levels.map(|c| init[c]).min_by(f32::total_cmp) else {
                continue;
            };
            let (mut run, mut before, mut lowest) = (0.0, head, f32::INFINITY);
            for (k, c) in std::iter::successors(Some(head), |&c| next(c)).enumerate() {
                let height = f64::from(level - 0.5 * OUTLET_DEPTH_M) - OUTLET_FALL_M * k as f64;
                let bound: &mut f64 = most.entry(c).or_insert(height);
                *bound = bound.min(height);
                let on_shore = solver::neighbors(c, nx, n)
                    .any(|(_, beside)| s.lakes.binary_search(&beside).is_ok());
                let across = (c % nx).abs_diff(before % nx) as f64 * dx;
                let along = (c / nx).abs_diff(before / nx) as f64 * dy;
                run = if on_shore {
                    0.0
                } else {
                    run + math::sqrt(across * across + along * along)
                };
                before = c;
                if run > 0.0 {
                    let depth = (RAVINE_SLOPE * run).min(DESCENT_SLOPE * dx.max(dy));
                    lowest = lowest.min(ground[c] - OUTLET_DEPTH_M - depth as f32);
                    least[c] = lowest;
                }
            }
        }
        for (&(c, ..), &place) in chans.cells.iter().zip(&chans.places) {
            if kind[c] == solver::CHAN && upstream[c] == FROM_OTHER {
                entering.push(trunks::Inflow {
                    cell: c,
                    area: coarse.trunks.carried(place),
                    place,
                    extra: false,
                });
            }
        }
        let added = coarse.trunks.added(&entering, next);
        for (entry, a) in entering.iter().zip(added) {
            inflow[entry.cell] += a as f32;
            water_inflow[entry.cell] += a as f32;
        }
        for &(c, cap) in &chans.flood {
            if kind[c] == solver::FREE {
                smax[c] = smax[c].min(cap);
            }
        }
    }
    let lp_km = prm
        .constraint_km
        .unwrap_or(world.mesh.spacing * grid.radius_km);
    let mut sp = prm.solver;
    sp.blur = ((0.5 * lp_km / prm.res_km).round() as usize).max(1);
    let scale = relief_scale(sp.blur as f64 * prm.res_km) as f32;
    let same = s.water_weight == s.weight && water_inflow == inflow;
    let water = (!same).then_some(solver::WaterInput {
        weight: s.water_weight,
        inflow: water_inflow,
    });
    let inp = solver::PatchInput {
        nx,
        ny,
        dx,
        dy,
        target: s.target,
        init,
        kind,
        weight: s.weight,
        inflow,
        smax,
        a_crit: s.a_crit,
        sigma: s.sigma.iter().map(|&v| v * scale).collect(),
        jitter,
        chan_next,
        chan_area,
        least,
        most,
        water,
    };
    let to_km2 = |area: &[f32]| area.iter().map(|&v| v * 1e-6).collect();
    let out = solver::solve_interruptible(&inp, &sp, stop)?;
    Some(Patch {
        id,
        i0,
        j0,
        nx,
        ny,
        height: out.height.iter().map(|&v| v as f32).collect(),
        areas: Areas::new(to_km2(&out.area), out.water.as_deref().map(to_km2)),
        dir: out.dir,
        stats: out.stats,
    })
}

impl Patch {
    /// Bilinear sample of `field`, given by cell, at continuous face coordinates.
    fn bilinear(&self, field: impl Fn(usize) -> f32, x: f64, y: f64) -> f64 {
        let lx = (x - self.i0 as f64 - 0.5).clamp(0.0, (self.nx - 1) as f64);
        let ly = (y - self.j0 as f64 - 0.5).clamp(0.0, (self.ny - 1) as f64);
        let (xi, yi) = (
            (lx.floor() as usize).min(self.nx - 2),
            (ly.floor() as usize).min(self.ny - 2),
        );
        let (fx, fy) = (lx - xi as f64, ly - yi as f64);
        let at = |i: usize, j: usize| f64::from(field(j * self.nx + i));
        let top = at(xi, yi) * (1.0 - fx) + at(xi + 1, yi) * fx;
        let bot = at(xi, yi + 1) * (1.0 - fx) + at(xi + 1, yi + 1) * fx;
        top * (1.0 - fy) + bot * fy
    }
}

/// Latitude/longitude box (degrees). `lon_min < lon_max`, no antimeridian wrap.
#[derive(Clone, Copy, Debug)]
pub struct GeoBox {
    pub lat_min: f64,
    pub lat_max: f64,
    pub lon_min: f64,
    pub lon_max: f64,
}

impl GeoBox {
    /// Box of `size_km` square around a point.
    pub fn around(lat: f64, lon: f64, size_km: f64, radius_km: f64) -> Self {
        let half = 0.5 * size_km / radius_km * 180.0 / math::PI;
        let coslat = math::cos(lat.to_radians()).max(0.2);
        Self {
            lat_min: (lat - half).max(-89.0),
            lat_max: (lat + half).min(89.0),
            lon_min: lon - half / coslat,
            lon_max: lon + half / coslat,
        }
    }

    /// Pixel grid `(width, height)` for a resolution, and the unit vector of pixel `(x, y)`.
    pub fn raster(&self, res_km: f64, radius_km: f64) -> (usize, usize) {
        let km_deg = radius_km * math::PI / 180.0;
        let mid = 0.5 * (self.lat_min + self.lat_max);
        let h = ((self.lat_max - self.lat_min) * km_deg / res_km)
            .round()
            .max(2.0) as usize;
        let w = ((self.lon_max - self.lon_min) * km_deg * math::cos(mid.to_radians()) / res_km)
            .round()
            .max(2.0) as usize;
        (w, h)
    }

    pub fn pixel(&self, w: usize, h: usize, x: usize, y: usize) -> Vec3 {
        let lat = self.lat_max - (self.lat_max - self.lat_min) * (y as f64 + 0.5) / h as f64;
        let lon = self.lon_min + (self.lon_max - self.lon_min) * (x as f64 + 0.5) / w as f64;
        math::from_lat_lon(lat, lon)
    }
}

impl GeoBox {
    /// Box from `[west, south, east, north]` degrees (an `east` below `west` crosses the
    /// antimeridian).
    pub fn from_bounds([west, south, east, north]: [f64; 4]) -> Self {
        let east = if east < west { east + 360.0 } else { east };
        Self {
            lat_min: south.min(north).clamp(-89.9, 89.9),
            lat_max: south.max(north).clamp(-89.9, 89.9),
            lon_min: west,
            lon_max: east,
        }
    }

    /// East-west extent (km) along the box's widest parallel (the edge nearest the
    /// equator, or the equator itself), and north-south extent (km).
    pub fn size_km(&self, radius_km: f64) -> (f64, f64) {
        let km_deg = radius_km * math::PI / 180.0;
        let widest = if self.lat_min <= 0.0 && self.lat_max >= 0.0 {
            0.0
        } else {
            self.lat_min.abs().min(self.lat_max.abs())
        };
        (
            (self.lon_max - self.lon_min) * km_deg * math::cos(widest.to_radians()).max(0.0),
            (self.lat_max - self.lat_min) * km_deg,
        )
    }

    /// Whether `other` lies inside this box (longitudes compared modulo 360°).
    pub fn contains_box(&self, other: &GeoBox) -> bool {
        if other.lat_min < self.lat_min || other.lat_max > self.lat_max {
            return false;
        }
        [-360.0, 0.0, 360.0].iter().any(|shift| {
            other.lon_min + shift >= self.lon_min && other.lon_max + shift <= self.lon_max
        })
    }

    /// Points covering the box every `step_km` or closer, edges and corners included, so
    /// [`patches_at`] finds every patch with non-zero weight inside it.
    pub fn cover_points(&self, step_km: f64, radius_km: f64) -> Vec<Vec3> {
        let (w, h) = self.size_km(radius_km);
        let nx = ((w / step_km).ceil() as usize).max(1) + 1;
        let ny = ((h / step_km).ceil() as usize).max(1) + 1;
        let mut out = Vec::with_capacity(nx * ny);
        for y in 0..ny {
            let lat = self.lat_max - (self.lat_max - self.lat_min) * y as f64 / (ny - 1) as f64;
            for x in 0..nx {
                let lon = self.lon_min + (self.lon_max - self.lon_min) * x as f64 / (nx - 1) as f64;
                out.push(math::from_lat_lon(lat, lon));
            }
        }
        out
    }
}

/// A raster result.
#[derive(Clone, Debug)]
pub struct HeightGrid {
    pub width: usize,
    pub height: usize,
    /// Metres relative to sea level, row-major from the north-west corner.
    pub data: Vec<f32>,
    /// Drainage area (km²) blended like `data` (river overlays / diagnostics).
    pub area_km2: Vec<f32>,
    pub patches: usize,
}

/// Solved patches by id. Callers may keep one across requests: entries never change, and
/// are shared (`Arc`) so a host can hand its patches to an export without copying them.
pub type PatchSet = BTreeMap<PatchId, std::sync::Arc<Patch>>;
/// Solves the patches `ids` of one level that `cache` lacks (in parallel, in a fixed
/// order) and inserts them. `parent` must already cover these patches' domains and
/// parent rings (see [`ensure_cascade`]).
pub fn ensure_patches(
    world: &World,
    coarse: &Coarse,
    prm: &DetailParams,
    parent: Parent,
    ids: &[PatchId],
    cache: &mut PatchSet,
) {
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let mut need: Vec<PatchId> = ids
        .iter()
        .copied()
        .filter(|id| !cache.contains_key(id))
        .collect();
    need.sort_unstable();
    need.dedup();
    let solved: Vec<Patch> = need
        .par_iter()
        .map(|&id| solve_patch(world, coarse, &grid, prm, parent, id))
        .collect();
    for p in solved {
        cache.insert(p.id, std::sync::Arc::new(p));
    }
}

fn needed(world: &World, prm: &DetailParams, points: &[Vec3], cache: &PatchSet) -> Vec<PatchId> {
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let mut need: Vec<PatchId> = points
        .iter()
        .flat_map(|&p| patch_weights(&grid, prm, p).into_iter().map(|w| w.0))
        .filter(|id| !cache.contains_key(id))
        .collect();
    need.sort_unstable();
    need.dedup();
    need
}

/// Same-face parent patches that [`parent_reaches`] reads for patch `id`.
fn parent_ring_ids(
    world: &World,
    prm: &DetailParams,
    pp: &DetailParams,
    id: PatchId,
) -> Vec<PatchId> {
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let gp = CubeGrid::new(world.radius_km(), pp.res_km);
    let (i0, j0, nx, ny) = domain(&grid, prm, id);
    let r = grid.delta / gp.delta;
    let np = i64::from(gp.patches_per_side(pp.patch));
    let ps = i64::from(pp.patch);
    let lo = |v: i64| {
        ((v as f64 * r).floor() as i64 - 2)
            .div_euclid(ps)
            .clamp(0, np - 1) as u32
    };
    let hi = |v: i64| {
        ((v as f64 * r).ceil() as i64 + 2)
            .div_euclid(ps)
            .clamp(0, np - 1) as u32
    };
    let mut out = Vec::new();
    for pj in lo(j0 + 1)..=hi(j0 + ny as i64 - 1) {
        for pi in lo(i0 + 1)..=hi(i0 + nx as i64 - 1) {
            out.push(PatchId {
                face: id.face,
                pi,
                pj,
            });
        }
    }
    out
}

/// Eroded height (and drainage area) at `p` from solved patches of one level.
pub fn sample(world: &World, prm: &DetailParams, patches: &PatchSet, p: Vec3) -> (f32, f32) {
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let (mut h, mut a) = (0.0, 0.0);
    for (id, w, x, y) in patch_weights(&grid, prm, p) {
        let patch = &patches[&id];
        h += w * patch.bilinear(|k| patch.height[k], x, y);
        a += w * patch.bilinear(|k| patch.areas.water(k), x, y);
    }
    (h as f32, a as f32)
}

/// A coarse-to-fine chain of levels. Level 0 is constrained to the world's coarse mesh at
/// the mesh spacing; each finer level is constrained to the level above it at a few of
/// that level's cells, so large valleys (and the drainage direction across patch rims)
/// are decided once, on big patches, and finer patches only add spurs and gullies.
#[derive(Clone, Debug)]
pub struct Cascade {
    pub levels: Vec<DetailParams>,
}

impl Cascade {
    /// Levels from `top_km` down to `res_km`, refining by 4× per level.
    pub fn new(res_km: f64) -> Self {
        Self::with_top(res_km, 4.0)
    }

    pub fn with_top(res_km: f64, top_km: f64) -> Self {
        let mut res = vec![res_km];
        while res[res.len() - 1] * 4.0 <= top_km * 1.001 {
            let r = res[res.len() - 1] * 4.0;
            res.push(r);
        }
        if res[res.len() - 1] < top_km * 0.999 {
            res.push(top_km);
        }
        res.reverse();
        let mut levels: Vec<DetailParams> = Vec::new();
        for (k, &r) in res.iter().enumerate() {
            let mut p = DetailParams::new(r);
            if k == 0 {
                p.patch = 256;
                p.margin = 64;
                p.blend = 48;
            } else {
                p.constraint_km = Some(3.0 * res[k - 1]);
            }
            levels.push(p);
        }
        Self { levels }
    }

    pub fn finest(&self) -> &DetailParams {
        &self.levels[self.levels.len() - 1]
    }
}

/// Per-level patch caches of a cascade, plus the coarse-world fields they share.
#[derive(Default)]
pub struct CascadeCache {
    pub sets: Vec<PatchSet>,
    /// Shared, so a host can solve against it without holding its cache lock.
    pub coarse: Option<std::sync::Arc<Coarse>>,
}

impl CascadeCache {
    /// An empty cache sized for `cascade`, with the coarse-world fields already built
    /// (hosts that call [`solve_patch`] themselves pass `cache.coarse`).
    pub fn for_world(world: &World, cascade: &Cascade) -> Self {
        Self {
            sets: (0..cascade.levels.len()).map(|_| PatchSet::new()).collect(),
            coarse: Some(std::sync::Arc::new(Coarse::new(
                world,
                &cascade.levels[0].relief,
            ))),
        }
    }

    pub fn patches(&self) -> usize {
        self.sets.iter().map(BTreeMap::len).sum()
    }
}

/// Makes sure every level-`level` patch needed for `points`, and every ancestor patch
/// those depend on, is solved.
pub fn ensure_cascade(
    world: &World,
    cascade: &Cascade,
    level: usize,
    points: &[Vec3],
    cache: &mut CascadeCache,
) {
    if cache.sets.len() < cascade.levels.len() {
        cache.sets.resize_with(cascade.levels.len(), PatchSet::new);
    }
    let need = needed(world, &cascade.levels[level], points, &cache.sets[level]);
    ensure_ids(world, cascade, level, &need, cache);
}

/// Level-`level - 1` patches that solving the level-`level` patches `need` reads, not yet
/// in `have` (sorted, deduplicated). Parent coverage of the patches' whole domains: parent
/// blend bands are ≥ 4 parent cells wide, so sampling every 8 child cells (≤ 2 parent
/// cells at a 4× ratio) plus the rim finds every parent patch with non-zero weight. The
/// same-face parents whose rivers cross the rim are added explicitly.
fn parent_needs(
    world: &World,
    cascade: &Cascade,
    level: usize,
    need: &[PatchId],
    have: &PatchSet,
) -> Vec<PatchId> {
    let prm = &cascade.levels[level];
    let pp = &cascade.levels[level - 1];
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let mut pts = Vec::new();
    let mut ring = Vec::new();
    for &id in need {
        let (i0, j0, nx, ny) = domain(&grid, prm, id);
        for y in 0..ny {
            for x in 0..nx {
                let rim = x == 0 || y == 0 || x == nx - 1 || y == ny - 1;
                if rim || (x % 8 == 0 && y % 8 == 0) {
                    pts.push(grid.point(
                        id.face,
                        (i0 + x as i64) as f64 + 0.5,
                        (j0 + y as i64) as f64 + 0.5,
                    ));
                }
            }
        }
        ring.extend(parent_ring_ids(world, prm, pp, id));
    }
    let mut up = needed(world, pp, &pts, have);
    up.extend(ring.into_iter().filter(|id| !have.contains_key(id)));
    up.sort_unstable();
    up.dedup();
    up
}

fn ensure_ids(
    world: &World,
    cascade: &Cascade,
    level: usize,
    need: &[PatchId],
    cache: &mut CascadeCache,
) {
    if need.is_empty() {
        return;
    }
    let prm = &cascade.levels[level];
    if level > 0 {
        let up = parent_needs(world, cascade, level, need, &cache.sets[level - 1]);
        ensure_ids(world, cascade, level - 1, &up, cache);
    }
    let coarse = cache
        .coarse
        .get_or_insert_with(|| std::sync::Arc::new(Coarse::new(world, &cascade.levels[0].relief)));
    let (above, rest) = cache.sets.split_at_mut(level);
    let parent = if level > 0 {
        Some((&cascade.levels[level - 1], &above[level - 1]))
    } else {
        None
    };
    ensure_patches(world, coarse, prm, parent, need, &mut rest[0]);
}

/// Eroded heights for a lat/lon box at the cascade's finest resolution.
pub fn erode_region(world: &World, bbox: GeoBox, cascade: &Cascade) -> HeightGrid {
    erode_region_cached(world, bbox, cascade, &mut CascadeCache::default())
}

/// [`erode_region`] reusing (and filling) a cache.
pub fn erode_region_cached(
    world: &World,
    bbox: GeoBox,
    cascade: &Cascade,
    cache: &mut CascadeCache,
) -> HeightGrid {
    let prm = cascade.finest();
    let (w, h) = bbox.raster(prm.res_km, world.radius_km());
    let pts: Vec<Vec3> = (0..w * h).map(|i| bbox.pixel(w, h, i % w, i / w)).collect();
    let last = cascade.levels.len() - 1;
    ensure_cascade(world, cascade, last, &pts, cache);
    let set = &cache.sets[last];
    let vals: Vec<(f32, f32)> = pts
        .par_iter()
        .map(|&p| sample(world, prm, set, p))
        .collect();
    HeightGrid {
        width: w,
        height: h,
        data: vals.iter().map(|v| v.0).collect(),
        area_km2: vals.iter().map(|v| v.1).collect(),
        patches: cache.patches(),
    }
}

// ---------------------------------------------------------------------------------------
// Host integration (render/export-time use; see `crate::detail_view`).

/// Like [`sample`], but `None` when a patch with non-zero weight at `p` is not in `patches`
/// (so callers can render a fallback instead of panicking, and request the patch).
pub fn try_sample(world: &World, prm: &DetailParams, patches: &PatchSet, p: Vec3) -> Option<f32> {
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let mut h = 0.0;
    for (id, w, x, y) in patch_weights(&grid, prm, p) {
        let patch = patches.get(&id)?;
        h += w * patch.bilinear(|k| patch.height[k], x, y);
    }
    Some(h as f32)
}

/// Partial sample over the patches of `patches` that exist: the weighted height of those
/// present and the total weight of those missing (0 when every patch with non-zero weight
/// at `p` is present, so the height then equals [`try_sample`]'s).
pub fn partial_sample(
    world: &World,
    prm: &DetailParams,
    patches: &PatchSet,
    p: Vec3,
) -> (f64, f64) {
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let (mut h, mut missing) = (0.0, 0.0);
    for (id, w, x, y) in patch_weights(&grid, prm, p) {
        match patches.get(&id) {
            Some(patch) => h += w * patch.bilinear(|k| patch.height[k], x, y),
            None => missing += w,
        }
    }
    (h, missing)
}

/// Read-only counterpart of [`ensure_cascade`]: the patches it would solve, per level
/// (index = level, coarsest first). Lets a host solve them off a shared cache that tile
/// readers keep using meanwhile (solve level `k` with [`solve_patch`] against the cache's
/// level `k - 1`, in order, passing the cache's [`Coarse`]; see [`CascadeCache::for_world`]).
/// Shares `ensure_cascade`'s parent-coverage logic (`parent_needs`).
pub fn plan_cascade(
    world: &World,
    cascade: &Cascade,
    level: usize,
    points: &[Vec3],
    cache: &CascadeCache,
) -> Vec<Vec<PatchId>> {
    let empty = PatchSet::new();
    let mut plan = vec![Vec::new(); level + 1];
    let prm = &cascade.levels[level];
    let need = needed(world, prm, points, cache.sets.get(level).unwrap_or(&empty));
    plan_ids(world, cascade, level, need, cache, &mut plan);
    plan
}

/// Like [`plan_cascade`], for a given set of `level` patches: those (minus held ones) and
/// the coarser patches they depend on, per level.
pub fn plan_for_ids(
    world: &World,
    cascade: &Cascade,
    level: usize,
    need: Vec<PatchId>,
    cache: &CascadeCache,
) -> Vec<Vec<PatchId>> {
    let empty = PatchSet::new();
    let have = cache.sets.get(level).unwrap_or(&empty);
    let need: Vec<PatchId> = need
        .into_iter()
        .filter(|id| !have.contains_key(id))
        .collect();
    let mut plan = vec![Vec::new(); level + 1];
    plan_ids(world, cascade, level, need, cache, &mut plan);
    plan
}

fn plan_ids(
    world: &World,
    cascade: &Cascade,
    level: usize,
    need: Vec<PatchId>,
    cache: &CascadeCache,
    plan: &mut [Vec<PatchId>],
) {
    if need.is_empty() {
        return;
    }
    if level > 0 {
        let empty = PatchSet::new();
        let have = cache.sets.get(level - 1).unwrap_or(&empty);
        let up = parent_needs(world, cascade, level, &need, have);
        plan_ids(world, cascade, level - 1, up, cache, plan);
    }
    plan[level] = need;
}

/// Patch ids of `level` with non-zero weight at any of `points` (sorted, deduplicated).
pub fn patches_at(world: &World, prm: &DetailParams, points: &[Vec3]) -> Vec<PatchId> {
    needed(world, prm, points, &PatchSet::new())
}

impl Patch {
    /// Approximate heap size in bytes.
    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(&self.height[..]) + self.areas.bytes() + self.dir.len()
    }
}

/// Like [`try_sample`], returning `(height m, drainage area km²)` (river networks, see
/// `crate::detail_rivers`).
pub fn try_sample_area(
    world: &World,
    prm: &DetailParams,
    patches: &PatchSet,
    p: Vec3,
) -> Option<(f32, f32)> {
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let (mut h, mut a) = (0.0, 0.0);
    for (id, w, x, y) in patch_weights(&grid, prm, p) {
        let patch = patches.get(&id)?;
        h += w * patch.bilinear(|k| patch.height[k], x, y);
        a += w * patch.bilinear(|k| patch.areas.water(k), x, y);
    }
    Some((h as f32, a as f32))
}

impl CubeGrid {
    /// The cell `(face, i, j)` that owns `p`: faces partition the sphere by their
    /// `[0, n)²` cell ranges.
    pub fn cell_of(&self, p: Vec3) -> (u8, u32, u32) {
        let nf = f64::from(self.n);
        let mut best = (0u8, 0u32, 0u32);
        let mut best_out = f64::INFINITY;
        for f in 0..6u8 {
            if let Some((x, y)) = self.coords(f, p) {
                // ≤ 0 inside the face's [0, n)² range (0 on its far edges).
                let out = (-x).max(x - nf).max(-y).max(y - nf);
                let c = |v: f64| (v.floor().max(0.0) as u32).min(self.n - 1);
                if out < 0.0 {
                    return (f, c(x), c(y));
                }
                if out < best_out {
                    best = (f, c(x), c(y));
                    best_out = out;
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Quality, WorldConfig};

    #[test]
    fn grid_roundtrip() {
        let g = CubeGrid::new(6371.0, 50.0);
        for f in 0..6u8 {
            for &(x, y) in &[(0.5, 0.5), (10.3, 77.9), (f64::from(g.n) - 0.5, 3.0)] {
                let p = g.point(f, x, y);
                let (x2, y2) = g.coords(f, p).unwrap();
                assert!((x - x2).abs() < 1e-6 && (y - y2).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn weights_partition_unity() {
        let g = CubeGrid::new(6371.0, 50.0);
        let mut prm = DetailParams::new(50.0);
        prm.patch = 32;
        prm.margin = 12;
        prm.blend = 8;
        for i in 0..2000u64 {
            let mut r = Key(i).rng();
            let p = r.unit_vector();
            let s: f64 = patch_weights(&g, &prm, p).iter().map(|w| w.1).sum();
            assert!((s - 1.0).abs() < 1e-9, "sum {s}");
        }
    }

    /// Ice moves water, not ground: without trunk rivers, whose beds follow today's water,
    /// the detailed ground is the same with and without it.
    #[test]
    fn ice_does_not_reshape_the_ground() {
        let mut world = crate::terrain::noise_world(&WorldConfig {
            seed: "detail".into(),
            quality: Quality::Draft,
            ..Default::default()
        });
        crate::hydro::simulate(&mut world, &crate::progress::Ctx::silent()).unwrap();
        let mut prm = DetailParams::new(40.0);
        (prm.patch, prm.margin, prm.blend) = (32, 10, 8);
        prm.rivers_first = false;
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let solve = |world: &World, id: PatchId| {
            let coarse = Coarse::new(world, &prm.relief);
            solve_patch(world, &coarse, &grid, &prm, None, id)
        };
        let ids = (0..64).map(|k| PatchId {
            face: 0,
            pi: k % 8,
            pj: k / 8,
        });
        let open = ids
            .map(|id| solve(&world, id))
            .find(|patch| patch.stats.inflow_km2 > 0.0)
            .unwrap();
        let Areas::Same(ref ground) = open.areas else {
            panic!("two areas without ice");
        };
        let hydro = world.hydro.as_mut().unwrap();
        hydro.under_ice = vec![true; hydro.lake.len()];
        hydro.runoff_mm.fill(0.0);
        let iced = solve(&world, open.id);
        assert_eq!(open.height, iced.height);
        let Areas::NearIce { shape, water } = &iced.areas else {
            panic!("one area under ice");
        };
        assert!(
            ground
                .iter()
                .map(|&area| areas::to_code(area))
                .eq(shape.iter().copied())
        );
        let land = |k: &usize| open.dir[*k] != solver::NO_DIR;
        assert!((0..open.height.len()).filter(land).count() > 500);
        assert!(water.iter().all(|&code| areas::from_code(code) < 1e-6));
        assert_eq!((open.bytes(), iced.bytes()), (52 * 52 * 9, 52 * 52 * 9));
    }

    fn small_world() -> World {
        let mut world = crate::terrain::noise_world(&WorldConfig {
            seed: "trunks".into(),
            quality: Quality::Draft,
            ..Default::default()
        });
        crate::hydro::simulate(&mut world, &crate::progress::Ctx::silent()).unwrap();
        let hydro = world.hydro.as_mut().unwrap();
        hydro.ground_runoff_mm = hydro.runoff_mm.clone();
        hydro.melt_mm = vec![0.0; hydro.lake.len()];
        hydro.under_ice = vec![false; hydro.lake.len()];
        world
    }

    fn two_small_levels(res_km: f64) -> Cascade {
        let mut cascade = Cascade::with_top(res_km, 4.0 * res_km);
        for (k, l) in cascade.levels.iter_mut().enumerate() {
            (l.patch, l.margin, l.blend) = if k == 0 { (24, 8, 6) } else { (32, 10, 8) };
            l.solver.iterations = 8;
        }
        cascade
    }

    /// Coarse cells of the trunk rivers, the largest first.
    fn trunk_cells(coarse: &Coarse) -> Vec<usize> {
        let mut nodes: Vec<_> = coarse.trunks.nodes.iter().collect();
        nodes.sort_by(|a, b| b.area.total_cmp(&a.area).then(a.cell.cmp(&b.cell)));
        nodes.iter().map(|node| node.cell as usize).collect()
    }

    /// Under an ice sheet every level, and what the map and exports read, has the valleys of
    /// the rivers of old but none of their water.
    #[test]
    fn no_level_takes_the_rivers_of_old_for_water() {
        let mut world = small_world();
        let cells = trunk_cells(&Coarse::new(&world, &ReliefModel::default()));
        let hydro = world.hydro.as_mut().unwrap();
        hydro.under_ice.fill(true);
        hydro.runoff_mm.fill(0.0);
        let points: Vec<Vec3> = cells[..6].iter().map(|&c| world.mesh.points[c]).collect();
        let cascade = two_small_levels(40.0);
        let mut cache = CascadeCache::default();
        ensure_cascade(&world, &cascade, 1, &points, &mut cache);
        for (prm, set) in cascade.levels.iter().zip(&cache.sets) {
            let river =
                |patch: &Arc<Patch>| (0..patch.height.len()).any(|k| patch.areas.shape(k) > 1e5);
            assert!(set.values().any(river));
            for patch in set.values() {
                assert!((0..patch.height.len()).all(|k| patch.areas.water(k) < 1e-6));
            }
            for &p in &points {
                let there = patches_at(&world, prm, &[p]);
                if there.iter().all(|id| set.contains_key(id)) {
                    assert!(sample(&world, prm, set, p).1 < 1e-6);
                    assert!(try_sample_area(&world, prm, set, p).unwrap().1 < 1e-6);
                }
            }
        }
    }

    /// The rivers of the level above reach a finer patch with both areas: under ice the one that
    /// shaped their valley, and no water.
    #[test]
    fn finer_levels_take_over_both_areas() {
        let mut world = small_world();
        let cells = trunk_cells(&Coarse::new(&world, &ReliefModel::default()));
        let hydro = world.hydro.as_mut().unwrap();
        hydro.under_ice.fill(true);
        hydro.runoff_mm.fill(0.0);
        let cascade = two_small_levels(40.0);
        let mut cache = CascadeCache::default();
        let points = [world.mesh.points[cells[0]]];
        ensure_cascade(&world, &cascade, 1, &points, &mut cache);
        let fine = &cascade.levels[1];
        let grid = CubeGrid::new(world.radius_km(), fine.res_km);
        let mut largest: f64 = 0.0;
        for &id in cache.sets[1].keys() {
            let (i0, j0, nx, ny) = domain(&grid, fine, id);
            let across = (i0 as f64, (i0 + nx as i64) as f64);
            let down = (j0 as f64, (j0 + ny as i64) as f64);
            let parent = (&cascade.levels[0], &cache.sets[0]);
            let sides = (across.0, across.1, down.0, down.1);
            for (_, _, upstream) in parent_reaches(&world, &grid, parent, id.face, sides) {
                largest = largest.max(upstream.shape);
                assert!(upstream.water < 1.0, "{} m² of water", upstream.water);
            }
        }
        assert!(largest > 1e11, "{largest} m²");
    }

    /// A trunk that starts again below a lake or at the ice has the water from there.
    #[test]
    fn trunks_start_again_with_the_water_of_their_lake() {
        let world = small_world();
        let hydro = world.hydro.as_ref().unwrap();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let pieces = &coarse.trunks.pieces;
        let trunk = trunk_cells(&coarse);
        let mut below_lakes = 0;
        for &cell in &trunk {
            let lakes = (0..world.mesh.len())
                .filter(|&c| hydro.lake[c] != 0 && hydro.flow_to[c] as usize == cell);
            let given: f64 = lakes.map(|c| coarse.area_m2[c]).sum();
            let own = pieces.iter().filter(|piece| piece.cell as usize == cell);
            let brought: f64 = own.map(|piece| piece.lake_in).sum();
            assert!(
                (brought - given).abs() <= 1e-9 * given,
                "cell {cell}: {brought} of {given} m²"
            );
            below_lakes += usize::from(given > 0.0);
        }
        assert!(below_lakes > 5, "{below_lakes}");
    }

    /// A world without ice needs only one area, with its trunk rivers too.
    #[test]
    fn trunks_without_ice_need_one_area() {
        let world = small_world();
        let cells = trunk_cells(&Coarse::new(&world, &ReliefModel::default()));
        let points: Vec<Vec3> = cells.iter().map(|&c| world.mesh.points[c]).collect();
        let mut cache = CascadeCache::default();
        ensure_cascade(&world, &two_small_levels(40.0), 1, &points, &mut cache);
        for set in &cache.sets {
            let one = |patch: &Arc<Patch>| matches!(patch.areas, Areas::Same(_));
            assert!(set.values().all(one));
        }
    }

    /// The water of every cell reaches an end: no channel runs in a loop.
    #[test]
    fn all_water_reaches_an_end() {
        let world = small_world();
        let cells = trunk_cells(&Coarse::new(&world, &ReliefModel::default()));
        let points: Vec<Vec3> = cells.iter().map(|&c| world.mesh.points[c]).collect();
        let mut cache = CascadeCache::default();
        ensure_cascade(&world, &two_small_levels(40.0), 1, &points, &mut cache);
        for patch in cache.sets.iter().flat_map(|set| set.values()) {
            let next = |&c: &usize| {
                let offset = solver::OFFS.get(usize::from(patch.dir[c]));
                offset.map(|&(x, y)| (c as isize + y * patch.nx as isize + x) as usize)
            };
            let cells = patch.dir.len();
            let mut ends = vec![false; cells];
            for start in 0..cells {
                let course: Vec<usize> = std::iter::successors(Some(start), next)
                    .take_while(|&c| !ends[c])
                    .take(cells + 1)
                    .collect();
                assert!(course.len() <= cells, "{:?} loops at {start}", patch.id);
                course.into_iter().for_each(|c| ends[c] = true);
            }
        }
    }

    /// A lake ends halfway to the cells beside it, and the nearer of two lakes sets the level.
    #[test]
    fn lakes_end_halfway_to_their_neighbors() {
        let hydro = Hydrology {
            lake: vec![1, 0, 0, 2],
            lake_level: vec![300.0, 0.0, 0.0, 500.0],
            ..Default::default()
        };
        assert_eq!(
            lake_level(&hydro, [0, 1, 2], [0.51, 0.49, 0.0]),
            Some(300.0)
        );
        assert_eq!(lake_level(&hydro, [0, 1, 2], [0.49, 0.0, 0.51]), None);
        assert_eq!(lake_level(&hydro, [0, 1, 3], [0.3, 0.3, 0.4]), Some(500.0));
        assert_eq!(lake_level(&hydro, [1, 2, 1], [1.0, 0.0, 0.0]), None);
    }

    /// The ground beside a lake stands at least as high as its water, and only a river that
    /// leaves the lake lies lower. Behind the shore the ground falls gently.
    #[test]
    fn lakes_stay_within_their_shores() {
        let world = small_world();
        let hydro = world.hydro.as_ref().unwrap();
        let mut wet: Vec<usize> = (0..world.mesh.len())
            .filter(|&c| hydro.lake[c] != 0)
            .collect();
        wet.sort_by(|&a, &b| {
            world.relief()[b]
                .total_cmp(&world.relief()[a])
                .then(a.cmp(&b))
        });
        let points: Vec<Vec3> = wet.iter().take(12).map(|&c| world.mesh.points[c]).collect();
        let cascade = two_small_levels(10.0);
        let mut cache = CascadeCache::default();
        ensure_cascade(&world, &cascade, 1, &points, &mut cache);
        let (mut shores, mut water) = (0, 0);
        for (prm, set) in cascade.levels.iter().zip(&cache.sets) {
            let grid = CubeGrid::new(world.radius_km(), prm.res_km);
            for patch in set.values() {
                let cells = patch.height.len();
                let trunks = cache.coarse.as_ref().unwrap().trunks.rasterize(
                    &grid,
                    patch.id.face,
                    patch.i0,
                    patch.j0,
                    patch.nx,
                    patch.ny,
                    prm.res_km * 900.0,
                );
                let rivers: std::collections::BTreeSet<usize> =
                    trunks.cells.iter().map(|cell| cell.0).collect();
                let level = |c: usize| {
                    let (x, y) = ((c % patch.nx) as f64, (c / patch.nx) as f64);
                    let (x, y) = (patch.i0 as f64 + x + 0.5, patch.j0 as f64 + y + 0.5);
                    let (t, w, _) = world.mesh.locate(grid.point(patch.id.face, x, y), None);
                    lake_level(hydro, t, w)
                };
                for (c, level) in (0..cells).filter_map(|c| level(c).map(|level| (c, level))) {
                    water += 1;
                    assert_eq!(patch.height[c], level as f32);
                    for (_, beside) in solver::neighbors(c, patch.nx, cells) {
                        let free = patch.dir[beside] != solver::NO_DIR;
                        if free && !rivers.contains(&beside) {
                            shores += 1;
                            let lip = patch.height[beside] - level as f32;
                            assert!(lip >= -OUTLET_DEPTH_M, "{:?}: {lip} m", patch.id);
                        }
                    }
                }
            }
        }
        assert!(
            shores > 500 && water > 500,
            "{shores} shores, {water} cells"
        );
    }

    /// Land drains to the level of the sea and not to its floor.
    #[test]
    fn no_land_is_carved_below_the_sea() {
        let world = small_world();
        let cells = trunk_cells(&Coarse::new(&world, &ReliefModel::default()));
        let points: Vec<Vec3> = cells.iter().map(|&c| world.mesh.points[c]).collect();
        let mut cache = CascadeCache::default();
        ensure_cascade(&world, &two_small_levels(40.0), 1, &points, &mut cache);
        let patches = || cache.sets.iter().flat_map(|set| set.values());
        let sea = |patch: &&Arc<Patch>| patch.height.iter().any(|&height| height < -100.0);
        assert!(patches().filter(sea).count() > 3);
        for patch in patches() {
            for (&height, &dir) in patch.height.iter().zip(&patch.dir) {
                assert!(dir == solver::NO_DIR || height >= 0.0, "{height} m");
            }
        }
    }

    /// In the patches too, a trunk ends in the lake or the sea it flows to.
    #[test]
    fn trunks_reach_the_water_in_every_patch() {
        let world = small_world();
        let hydro = world.hydro.as_ref().unwrap();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let pieces = coarse.trunks.pieces.iter();
        let last = pieces.filter(|piece| piece.down == trunks::NONE);
        let to = |cell: u32| hydro.flow_to[cell as usize] as usize;
        let points: Vec<Vec3> = last
            .map(|piece| to(piece.cell))
            .filter(|&c| hydro.lake[c] != 0 || world.elevation[c] < 0.0)
            .map(|c| world.mesh.points[c])
            .collect();
        let cascade = two_small_levels(20.0);
        let mut cache = CascadeCache::default();
        ensure_cascade(&world, &cascade, 1, &points[..40], &mut cache);
        let (mut reached, mut short) = (0, 0);
        for (prm, set) in cascade.levels.iter().zip(&cache.sets) {
            let grid = CubeGrid::new(world.radius_km(), prm.res_km);
            for patch in set.values() {
                let (i0, j0, nx, ny) = (patch.i0, patch.j0, patch.nx, patch.ny);
                let cell_m = prm.res_km * 1000.0;
                let trunks = coarse
                    .trunks
                    .rasterize(&grid, patch.id.face, i0, j0, nx, ny, cell_m);
                for way in trunks.mouths.iter().filter(|way| !way.is_empty()) {
                    let (x, y) = (way[0] % nx, way[0] / nx);
                    if x.min(y).min(nx - 1 - x).min(ny - 1 - y) < 3 {
                        continue;
                    }
                    let offset = |c: usize| solver::OFFS.get(usize::from(patch.dir[c]));
                    let next = |&c: &usize| {
                        offset(c).map(|&(x, y)| (c as isize + y * nx as isize + x) as usize)
                    };
                    let end = std::iter::successors(Some(way[0]), next).last().unwrap();
                    let (x, y) = ((end % nx) as f64, (end / nx) as f64);
                    let p = grid.point(patch.id.face, i0 as f64 + x + 0.5, j0 as f64 + y + 0.5);
                    let (t, w, _) = world.mesh.locate(p, None);
                    let water = patch.height[end] < 0.0 || lake_level(hydro, t, w).is_some();
                    let (x, y) = (end % nx, end / nx);
                    if !water && x.min(y).min(nx - 1 - x).min(ny - 1 - y) < 1 {
                        continue;
                    }
                    *(if water { &mut reached } else { &mut short }) += 1;
                }
            }
        }
        assert!(
            reached > 200 && short * 10 < reached,
            "{reached} reached, {short} short"
        );
    }

    /// A trunk that flows to the sea is drawn as far as the coast and
    /// not on into the sea.
    #[test]
    fn trunks_end_at_the_water() {
        let world = small_world();
        let hydro = world.hydro.as_ref().unwrap();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let mut sampler = Sampler::new(&world);
        let trunks = &coarse.trunks;
        let mut ends = Vec::new();
        let (mut drawn, mut in_sea) = (0, 0);
        for (i, piece) in trunks.pieces.iter().enumerate() {
            let to = hydro.flow_to[piece.cell as usize] as usize;
            if piece.down != trunks::NONE || world.elevation[to] >= 0.0 {
                continue;
            }
            let (line, _) = trunks.polylines(i, 1e6);
            let Some((&end, inland)) = line.split_last() else {
                continue;
            };
            let wet = |p: Vec3, sampler: &mut Sampler| sampler.elevation(p) < 0.0;
            let (fine, _) = trunks.polylines(i, 3000.0);
            drawn += fine.len();
            in_sea += fine.iter().filter(|&&p| wet(p, &mut sampler)).count();
            let at_sea = inland.iter().filter(|&&p| wet(p, &mut sampler)).count();
            assert!(
                at_sea * 10 <= inland.len(),
                "piece {i}: {at_sea} of {}",
                inland.len()
            );
            let (east, north) = math::tangent_basis(end);
            let beside = |k: u32| {
                let angle = f64::from(k % 16) * math::PI / 8.0;
                let way = math::add(
                    math::scale(east, math::cos(angle)),
                    math::scale(north, math::sin(angle)),
                );
                let reach = 0.05 * world.mesh.spacing * math::pow(0.5, f64::from(k / 16));
                math::normalize(math::add(end, math::scale(way, reach)))
            };
            let coast = (0..128).any(|k| wet(beside(k), &mut sampler));
            let shown = wet(crate::hydro::sea_in(&world, to), &mut sampler);
            assert!(coast || !shown, "piece {i} ends inland");
            ends.push(coast);
        }
        assert!(in_sea * 25 < drawn, "{in_sea} of {drawn} points");
        let coasts = ends.iter().filter(|&&coast| coast).count();
        assert!(
            coasts > 10 && coasts * 20 >= ends.len() * 19,
            "{coasts} of {}",
            ends.len()
        );
    }

    /// A river that gets nearly all its water from one source, much more than its ground
    /// gives, is known as its trunk at every level: the level above adds no water to it.
    #[test]
    fn trunks_get_no_water_from_the_level_above() {
        let mut world = small_world();
        let cells = trunk_cells(&Coarse::new(&world, &ReliefModel::default()));
        let hydro = world.hydro.as_mut().unwrap();
        let course = |&c: &usize| {
            let next = |&c: &usize| Some(hydro.flow_to[c] as usize);
            let on_trunk = |c: &usize| cells.contains(c);
            std::iter::successors(Some(c), next)
                .take_while(on_trunk)
                .collect::<Vec<_>>()
        };
        let river = cells.iter().map(course).max_by_key(Vec::len).unwrap();
        assert!(river.len() > 5);
        hydro.runoff_mm.fill(0.0);
        hydro.ground_runoff_mm.fill(0.0);
        let source = river[0];
        (hydro.runoff_mm[source], hydro.melt_mm[source]) = (1e6, 1e6);
        let points: Vec<Vec3> = river.iter().map(|&c| world.mesh.points[c]).collect();
        let cascade = two_small_levels(10.0);
        let mut cache = CascadeCache::default();
        ensure_cascade(&world, &cascade, 1, &points, &mut cache);
        let coarse = cache.coarse.as_ref().unwrap();
        let water = coarse.area_m2[source] * 1e-6;
        let mouth = coarse.area_m2[river[river.len() - 1]] * 1e-6;
        assert!(mouth < 1.1 * water, "{mouth} of {water} km²");
        for (prm, set) in cascade.levels.iter().zip(&cache.sets) {
            let grid = CubeGrid::new(world.radius_km(), prm.res_km);
            let mut entered = 0;
            for patch in set.values() {
                let (nx, ny) = (patch.nx, patch.ny);
                let cell_m = prm.res_km * 1000.0;
                let (face, i0, j0) = (patch.id.face, patch.i0, patch.j0);
                let trunks = coarse.trunks.rasterize(&grid, face, i0, j0, nx, ny, cell_m);
                let brought = trunks.inflow.iter().map(|&(_, a)| a * 1e-6).sum::<f64>();
                let areas = (0..nx * ny).map(|k| patch.areas.water(k));
                let most = f64::from(areas.fold(0.0, f32::max));
                assert!(
                    most < 1.2 * brought.max(0.1 * water),
                    "{:?}: {most} of {brought} km²",
                    patch.id
                );
                entered += usize::from(most > 0.9 * water && brought < 1.2 * water);
            }
            assert!(entered > 2, "{entered} patches at {} km", prm.res_km);
        }
    }

    /// A trunk enters a patch with the piece that crosses the rim, and not once more with the
    /// piece before it that ends just outside.
    #[test]
    fn trunks_cross_the_rim_with_one_piece() {
        let world = small_world();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let prm = two_small_levels(20.0).levels[1];
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let side = grid.patches_per_side(prm.patch);
        let (mut rivers, mut twice) = (0, 0);
        for k in 0..6 * side * side {
            let id = PatchId {
                face: (k / (side * side)) as u8,
                pi: k / side % side,
                pj: k % side,
            };
            let (i0, j0, nx, ny) = domain(&grid, &prm, id);
            let cell_m = prm.res_km * 1000.0;
            let trunks = coarse
                .trunks
                .rasterize(&grid, id.face, i0, j0, nx, ny, cell_m);
            for (k, &(c, area)) in trunks.inflow.iter().enumerate() {
                rivers += 1;
                let again = trunks.inflow[..k].iter().any(|&(other, water)| {
                    let apart = (c % nx)
                        .abs_diff(other % nx)
                        .max((c / nx).abs_diff(other / nx));
                    apart <= 3 && (area / water - 1.0).abs() < 0.05
                });
                twice += usize::from(again);
            }
        }
        assert!(rivers > 300 && twice * 50 < rivers, "{twice} of {rivers}");
    }

    /// A river that runs along the edge of a patch gets its water once, also where the straight
    /// line between its mesh cells crosses that edge.
    #[test]
    fn rivers_beside_the_rim_carry_their_water_once() {
        let world = small_world();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let (mut cells, mut twice) = (0, 0);
        for res_km in [7.0, 8.0, 9.0, 10.0] {
            let prm = two_small_levels(res_km).levels[0];
            let grid = CubeGrid::new(world.radius_km(), prm.res_km);
            let side = grid.patches_per_side(prm.patch);
            for k in 0..6 * side * side {
                let id = PatchId {
                    face: (k / (side * side)) as u8,
                    pi: k / side % side,
                    pj: k % side,
                };
                let patch = solve_patch(&world, &coarse, &grid, &prm, None, id);
                let (i0, j0, nx, ny) = (patch.i0, patch.j0, patch.nx, patch.ny);
                let cell_m = prm.res_km * 1000.0;
                let trunks = &coarse.trunks;
                let chans = trunks.rasterize(&grid, id.face, i0, j0, nx, ny, cell_m);
                let on: BTreeMap<usize, (u32, f64)> = chans
                    .cells
                    .iter()
                    .map(|&(c, _, next, area)| (c, (next, area)))
                    .collect();
                for (&c, _) in on.iter().filter(|(_, river)| river.1 > 2e11) {
                    let next = |c: &usize| on.contains_key(c).then(|| on[c].0 as usize);
                    let past_confluence = std::iter::successors(Some(c), next).take(4);
                    let river: Vec<_> = past_confluence.filter_map(|c| on.get(&c)).collect();
                    if river.len() < 4 {
                        continue;
                    }
                    let area = river.iter().map(|river| river.1).fold(0.0, f64::max);
                    cells += 1;
                    twice += usize::from(f64::from(patch.areas.water(c)) * 1e6 > 1.7 * area);
                }
            }
        }
        assert!(cells > 1000 && twice == 0, "{twice} of {cells}");
    }

    /// The water of a lake enters a patch once where its river starts close to the rim.
    #[test]
    fn lakes_beside_the_rim_give_their_water_once() {
        let world = small_world();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let pieces = coarse.trunks.pieces.iter().enumerate();
        let sources: Vec<(Vec3, f64)> = pieces
            .filter(|(_, piece)| piece.lake_in > 5e10)
            .map(|(i, piece)| (coarse.trunks.axis(i, 0.0), piece.lake_in))
            .collect();
        let mut starts = 0;
        for res_km in [16.0, 20.0] {
            let mut cascade = two_small_levels(res_km);
            cascade.levels.truncate(1);
            let prm = cascade.levels[0];
            let grid = CubeGrid::new(world.radius_km(), prm.res_km);
            let side = grid.patches_per_side(prm.patch);
            for k in 0..6 * side * side {
                let id = PatchId {
                    face: (k / (side * side)) as u8,
                    pi: k / side % side,
                    pj: k % side,
                };
                let (i0, j0, nx, ny) = domain(&grid, &prm, id);
                let by_rim: Vec<(usize, f64)> = sources
                    .iter()
                    .filter_map(|&(p, water)| {
                        let (x, y) = grid.coords(id.face, p)?;
                        let (x, y) = (x - i0 as f64, y - j0 as f64);
                        let rim = x.min(y).min(nx as f64 - x).min(ny as f64 - y);
                        (1.0..3.0)
                            .contains(&rim)
                            .then(|| (y as usize * nx + x as usize, water))
                    })
                    .collect();
                if by_rim.is_empty() {
                    continue;
                }
                let middle = grid.point(
                    id.face,
                    f64::from(id.pi * prm.patch) + 1.0,
                    f64::from(id.pj * prm.patch) + 1.0,
                );
                let mut cache = CascadeCache::default();
                ensure_cascade(&world, &cascade, 0, &[middle], &mut cache);
                let patch = &cache.sets[0][&id];
                for (c, water) in by_rim {
                    let share = f64::from(patch.areas.water(c)) * 1e6 / water;
                    assert!(share < 1.6, "{id:?} at {res_km} km: {share} times");
                    starts += 1;
                }
            }
        }
        assert!(starts > 5, "{starts}");
    }

    /// A river along the edge of a patch that leaves it and comes back brings only the water that
    /// its channels in the patch do not carry yet.
    #[test]
    fn rivers_along_the_rim_bring_their_water_once() {
        let world = small_world();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let trunks = &coarse.trunks;
        let prm = two_small_levels(20.0).levels[1];
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let (nx, ny) = (40, 40);
        let (mut again, mut least, mut most) = (0, f64::INFINITY, 0.0f64);
        for i in (0..trunks.pieces.len()).filter(|&i| trunks.pieces[i].len_m > 1e5) {
            let (face, x, y) = grid.cell_of(trunks.axis(i, 0.5));
            for edge in -3..=3 {
                for (i0, j0) in [
                    (i64::from(x) + edge, i64::from(y) - 20),
                    (i64::from(x) - 20, i64::from(y) + edge),
                ] {
                    let chans = trunks.rasterize(&grid, face, i0, j0, nx, ny, 20_000.0);
                    let next: BTreeMap<usize, u32> = chans
                        .cells
                        .iter()
                        .map(|&(c, _, next, _)| (c, next))
                        .collect();
                    let down = |c: usize| {
                        let next = next.get(&c).filter(|&&next| next != trunks::NONE);
                        next.map(|&next| next as usize)
                    };
                    let inflows = &chans.entries;
                    let added = trunks.added(inflows, down);
                    for here in inflows.iter().filter(|here| !here.extra) {
                        let reach = |water: &dyn Fn(usize) -> f64| -> f64 {
                            let own = inflows.iter().enumerate().filter(|(_, other)| {
                                let path = std::iter::successors(Some(other.cell), |&c| down(c));
                                let meets = path.into_iter().any(|c| c == here.cell);
                                trunks.leads(other.place, here.place) && meets
                            });
                            own.map(|(k, _)| water(k)).sum()
                        };
                        again += usize::from(reach(&|k| inflows[k].area) > 1.5 * here.area);
                        let share = reach(&|k| added[k]) / here.area;
                        (least, most) = (least.min(share), most.max(share));
                    }
                }
            }
        }
        assert!(again > 20, "{again} rivers come back");
        assert!(
            least > 0.99 && most < 1.05,
            "{least} to {most} times the water"
        );
    }

    /// A lake or melting ice further down a river adds its water to what the river brings there.
    #[test]
    fn sources_along_a_river_add_their_water() {
        let world = small_world();
        let trunks = Coarse::new(&world, &ReliefModel::default()).trunks;
        let next = |c: usize| (c < 3).then_some(c + 1);
        let mut rivers = 0;
        for (i, piece) in trunks.pieces.iter().enumerate() {
            if piece.down == trunks::NONE {
                continue;
            }
            let inflow = |cell, piece, s, extra, share: f64| {
                let place = trunks::Place { piece, s };
                let area = share * trunks.carried(place);
                trunks::Inflow {
                    cell,
                    area,
                    place,
                    extra,
                }
            };
            let inflows = [
                inflow(0, i as u32, 0.0, true, 0.3),
                inflow(1, piece.down, 0.0, true, 0.2),
                inflow(3, piece.down, 1.0, false, 1.0),
            ];
            let added = trunks.added(&inflows, next);
            let (first, second, whole) = (inflows[0].area, inflows[1].area, inflows[2].area);
            assert_eq!(added[..2], [first, second]);
            assert_eq!(added[2], whole - (first + second));
            rivers += 1;
        }
        assert!(rivers > 100);
    }

    /// The channel cells past a confluence carry the water of all the rivers that meet there, also
    /// those claimed by the end of one of them.
    #[test]
    fn cells_past_a_confluence_carry_all_the_water() {
        let world = small_world();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let trunks = &coarse.trunks;
        let prm = two_small_levels(10.0).levels[1];
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let cell_m = prm.res_km * 1000.0;
        let mut cells = 0;
        for piece in trunks.pieces.iter().filter(|piece| piece.trib) {
            let Some(down) = trunks.pieces.get(piece.down as usize) else {
                continue;
            };
            let past = |cells: f64| trunks.axis(piece.down as usize, cells * cell_m / down.len_m);
            let (face, x, y) = grid.cell_of(past(0.0));
            let (i0, j0) = (i64::from(x) - 20, i64::from(y) - 20);
            let chans = trunks.rasterize(&grid, face, i0, j0, 40, 40, cell_m);
            let start = trunks::Place {
                piece: piece.down,
                s: 0.0,
            };
            let meeting = |i: u32| trunks.pieces[i as usize].down == piece.down;
            for away in [1.5, 1.8, 2.1, 2.4] {
                let Some((x, y)) = grid.coords(face, past(away)) else {
                    continue;
                };
                let cell = (y.floor() as i64 - j0) * 40 + x.floor() as i64 - i0;
                let claimed = chans.cells.iter().position(|claim| claim.0 as i64 == cell);
                let Some(place) = claimed.map(|k| chans.places[k]) else {
                    continue;
                };
                if place.piece == piece.down || meeting(place.piece) {
                    cells += 1;
                    let (here, all) = (trunks.carried(place), trunks.carried(start));
                    assert!(here > 0.99 * all, "{here} of {all} m²");
                }
            }
        }
        assert!(cells > 100, "{cells}");
    }

    /// A lake narrower than a cell leaves the channels into it and out of it joined. Its water is
    /// that of the river into it, and comes once.
    #[test]
    fn rivers_through_a_narrow_lake_keep_their_water() {
        let world = small_world();
        let trunks = Coarse::new(&world, &ReliefModel::default()).trunks;
        let next = |c: usize| (c < 1).then_some(c + 1);
        let mut lakes = 0;
        for (i, piece) in trunks.pieces.iter().enumerate() {
            let Some(beyond) = trunks.beyond(i) else {
                continue;
            };
            let into = trunks::Place {
                piece: i as u32,
                s: 1.0,
            };
            let river = trunks::Inflow {
                cell: 0,
                area: trunks.carried(into),
                place: into,
                extra: false,
            };
            let out = trunks::Place {
                piece: beyond,
                s: 0.0,
            };
            let lake = trunks::Inflow {
                cell: 1,
                area: trunks.pieces[beyond as usize].lake_in,
                place: out,
                extra: true,
            };
            assert!(piece.down == trunks::NONE && lake.area > 0.9 * river.area);
            let added = trunks.added(&[river, lake], next);
            assert_eq!(added, [river.area, (lake.area - river.area).max(0.0)]);
            lakes += 1;
        }
        assert!(lakes > 5, "{lakes}");
    }

    /// Rivers that cross the edge of a patch just before they meet bring their own water each, and
    /// not the water of the river they make together.
    #[test]
    fn rivers_that_meet_at_the_rim_bring_their_own_water() {
        let world = small_world();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let trunks = &coarse.trunks;
        let prm = two_small_levels(20.0).levels[1];
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let (mut met, mut most) = (0, 0.0f64);
        for (i, piece) in trunks.pieces.iter().enumerate().filter(|(_, p)| p.trib) {
            let (face, x, y) = grid.cell_of(trunks.axis(i, 0.97));
            for (left, below) in [(0, 20), (39, 20), (20, 0), (20, 39)] {
                let (i0, j0) = (i64::from(x) - left, i64::from(y) - below);
                let chans = trunks.rasterize(&grid, face, i0, j0, 40, 40, 20_000.0);
                let siblings: Vec<f64> = chans
                    .entries
                    .iter()
                    .filter(|entry| !entry.extra)
                    .filter(|entry| trunks.pieces[entry.place.piece as usize].n1 == piece.n1)
                    .map(|entry| entry.area)
                    .collect();
                if siblings.len() == 2 {
                    met += 1;
                    let together = trunks.nodes[piece.n1 as usize].area;
                    most = most.max(siblings.iter().sum::<f64>() / together);
                }
            }
        }
        assert!(met > 20, "{met} pairs");
        assert!(most < 1.01, "{most} times the water");
    }

    /// A river that leaves a lake starts at its shore and stays below its water.
    #[test]
    fn rivers_leave_lakes_at_the_shore() {
        let world = small_world();
        let hydro = world.hydro.as_ref().unwrap();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let pieces = coarse.trunks.pieces.iter().enumerate();
        let out: Vec<(usize, usize)> = pieces
            .filter_map(|(i, piece)| {
                let from = piece.donor as usize;
                (piece.donor != trunks::NONE && hydro.lake[from] != 0).then_some((i, from))
            })
            .collect();
        let feeds = |&c: &usize| hydro.lake[c] != 0 && coarse.area_m2[c] >= trunks::TRUNK_AREA_M2;
        let on_land = |&c: &usize| {
            let to = hydro.flow_to[c];
            to != crate::hydro::NO_FLOW
                && hydro.lake[to as usize] == 0
                && world.elevation[to as usize] >= 0.0
        };
        let lakes = (0..world.mesh.len()).filter(feeds).filter(on_land);
        for lake in lakes {
            assert!(
                out.iter().any(|&(_, from)| from == lake),
                "lake cell {lake}"
            );
        }
        let share = |p: Vec3| -> f64 {
            let (t, w, _) = world.mesh.locate(p, None);
            (0..3)
                .filter(|&k| hydro.lake[t[k] as usize] != 0)
                .map(|k| w[k])
                .sum()
        };
        let starts: Vec<Vec3> = out
            .iter()
            .map(|&(i, _)| coarse.trunks.axis(i, 0.0))
            .collect();
        for &start in &starts {
            assert!((share(start) - 0.5).abs() < 0.01, "{}", share(start));
        }
        let cascade = two_small_levels(10.0);
        let mut cache = CascadeCache::default();
        ensure_cascade(
            &world,
            &cascade,
            1,
            &starts[..starts.len().min(20)],
            &mut cache,
        );
        let mut channels = 0;
        for (prm, set) in cascade.levels.iter().zip(&cache.sets) {
            let grid = CubeGrid::new(world.radius_km(), prm.res_km);
            for &(i, from) in &out {
                let level = hydro.lake_level[from];
                for k in 0..40 {
                    let p = coarse.trunks.axis(i, f64::from(k) * 0.005);
                    let (id, _, x, y) = patch_weights(&grid, prm, p)[0];
                    let Some(patch) = set.get(&id) else {
                        continue;
                    };
                    let (x, y) = (
                        (x - patch.i0 as f64) as usize,
                        (y - patch.j0 as f64) as usize,
                    );
                    let c = y * patch.nx + x;
                    if patch.dir[c] != solver::NO_DIR {
                        channels += 1;
                        let height = patch.height[c];
                        assert!(
                            height < level + 0.01,
                            "{height} m below a lake at {level} m"
                        );
                    }
                }
            }
        }
        assert!(channels > 50, "{channels}");
    }

    /// A world whose lakes all stand at `level` above land no higher than 200 m.
    fn world_with_high_lakes(level: f32) -> (World, Vec<u32>) {
        let mut world = small_world();
        let hydro = world.hydro.as_ref().unwrap();
        let lake = hydro.lake.clone();
        for (c, e) in world.elevation.iter_mut().enumerate() {
            *e = if lake[c] != 0 {
                level - 50.0
            } else {
                e.min(200.0)
            };
        }
        world.elevation_changed();
        let hydro = world.hydro.as_mut().unwrap();
        for (height, _) in hydro.lake_level.iter_mut().zip(&lake).filter(|l| *l.1 != 0) {
            *height = level;
        }
        (world, lake)
    }

    /// Behind the shore a river that leaves a lake cuts into the ground that falls away from it, and
    /// does not run on a ridge.
    #[test]
    fn rivers_from_lakes_run_in_ravines() {
        let (world, lake) = world_with_high_lakes(3000.0);
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let prm = two_small_levels(5.0).levels[1];
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let (mut cells, mut ridges) = (0, 0);
        for (i, piece) in coarse.trunks.pieces.iter().enumerate() {
            if piece.donor == trunks::NONE || lake[piece.donor as usize] == 0 {
                continue;
            }
            let id = patch_weights(&grid, &prm, coarse.trunks.axis(i, 0.0))[0].0;
            let patch = solve_patch(&world, &coarse, &grid, &prm, None, id);
            let (nx, n) = (patch.nx, patch.nx * patch.ny);
            for k in 0..60 {
                let p = coarse.trunks.axis(i, f64::from(k) / 60.0);
                let Some((x, y)) = grid.coords(id.face, p) else {
                    continue;
                };
                let (x, y) = (x.floor() as i64 - patch.i0, y.floor() as i64 - patch.j0);
                if x < 1 || y < 1 || x >= nx as i64 - 1 || y >= patch.ny as i64 - 1 {
                    continue;
                }
                let c = y as usize * nx + x as usize;
                let beside: Vec<usize> = solver::neighbors(c, nx, n).map(|(_, j)| j).collect();
                if beside
                    .iter()
                    .chain([&c])
                    .any(|&j| patch.dir[j] == solver::NO_DIR)
                {
                    continue;
                }
                let free = beside.iter().filter(|&&j| patch.areas.water(j) < 1e4);
                let land: Vec<f32> = free.map(|&j| patch.height[j]).collect();
                let mean = land.iter().sum::<f32>() / land.len().max(1) as f32;
                cells += 1;
                ridges += usize::from(!land.is_empty() && patch.height[c] > mean + 20.0);
            }
        }
        assert!(cells > 200 && ridges == 0, "{ridges} of {cells}");
    }

    /// The ground beside a lake is shaped as if its water were land: its bed does not count.
    #[test]
    fn lakes_stand_for_their_bed() {
        let world = small_world();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let prm = two_small_levels(40.0).levels[1];
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let mut deep = 0;
        for face in 0..6 {
            let side = grid.n as usize;
            let model = ReliefModel::default();
            let s = sample_inputs(&world, &coarse, &model, &grid, None, face, 0, 0, side, side);
            let mut sampler = Sampler::new(&world);
            for &c in &s.lakes {
                let (x, y) = ((c % side) as f64 + 0.5, (c / side) as f64 + 0.5);
                let bed = sampler.elevation(grid.point(face, x, y));
                assert_eq!(s.target[c], s.base_h[c]);
                deep += usize::from(bed < s.base_h[c] - 20.0);
            }
        }
        assert!(deep > 20, "{deep}");
    }

    /// Behind the shore of a lake the ground falls by at most a tenth of the way, for 16 cells.
    #[test]
    fn ground_behind_a_shore_falls_gently() {
        let cells = 30;
        let mut kind = vec![solver::FREE; cells];
        kind[0] = solver::BASE;
        let sampled = Sampled {
            target: Vec::new(),
            base_h: vec![500.0; cells],
            lakes: vec![0],
            kind,
            weight: Vec::new(),
            water_weight: Vec::new(),
            smax: Vec::new(),
            a_crit: Vec::new(),
            sigma: Vec::new(),
        };
        let least = lake_rims(&sampled, cells, (100.0, 100.0));
        for (away, &height) in least.iter().enumerate().take(17).skip(1) {
            let gentle = 500.0 - 10.0 * (away as f32 - 1.0);
            assert!(
                (height - gentle).abs() < 0.01,
                "{height} m, {away} cells away"
            );
        }
        assert!(
            least[17..]
                .iter()
                .all(|&height| height == f32::NEG_INFINITY)
        );
    }

    /// Farther from the shore the ground goes on down to the land below, however high the lake
    /// stands, and does not end in a cliff.
    #[test]
    fn ground_below_a_high_lake_has_no_cliff() {
        let (world, lake) = world_with_high_lakes(5000.0);
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let prm = two_small_levels(1.0).levels[1];
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let (mut patches, mut steepest) = (0, 0.0f32);
        for (i, piece) in coarse.trunks.pieces.iter().enumerate() {
            if piece.donor == trunks::NONE || lake[piece.donor as usize] == 0 {
                continue;
            }
            let id = patch_weights(&grid, &prm, coarse.trunks.axis(i, 0.2))[0].0;
            let patch = solve_patch(&world, &coarse, &grid, &prm, None, id);
            let (nx, n) = (patch.nx, patch.nx * patch.ny);
            patches += 1;
            for c in (0..n).filter(|&c| patch.dir[c] != solver::NO_DIR) {
                let beside = solver::neighbors(c, nx, n).map(|(_, j)| j);
                for j in beside.filter(|&j| patch.dir[j] != solver::NO_DIR) {
                    steepest = steepest.max(patch.height[c] - patch.height[j]);
                }
            }
        }
        assert!(patches > 5, "{patches}");
        assert!(steepest < 1250.0, "{steepest} m in one step of 1 km");
    }

    /// A tile has every step of a river that it shows, with both ends inside its margin.
    #[test]
    fn drawn_rivers_fit_the_margin_of_a_tile() {
        let world = small_world();
        let trunks = Coarse::new(&world, &ReliefModel::default()).trunks;
        for zoom in 5..=12 {
            let px_m = crate::detail_rivers::vector_pixel_m(world.radius_km(), zoom);
            for i in 0..trunks.pieces.len() {
                let (line, _) = trunks.polylines(i, px_m);
                let steps = line.windows(2).map(|w| math::angle(w[0], w[1]));
                let longest = steps.fold(0.0, f64::max) * trunks.radius_m() / px_m;
                assert!(longest < 0.08 * 512.0, "zoom {zoom}: {longest} pixels");
            }
        }
    }

    /// Near the sea a river is drawn with points as close as elsewhere, so every map tile that it
    /// passes has some of them.
    #[test]
    fn rivers_reach_the_coast_in_small_steps() {
        let world = small_world();
        let trunks = Coarse::new(&world, &ReliefModel::default()).trunks;
        for px_m in [1000.0, 100.0] {
            let (mut inland, mut coast, mut mouths) = (0.0f64, 0.0f64, 0);
            for (i, piece) in trunks.pieces.iter().enumerate() {
                let (line, _) = trunks.polylines(i, px_m);
                let steps = line.windows(2).map(|w| math::angle(w[0], w[1]));
                let longest = steps.fold(0.0, f64::max);
                if piece.down == trunks::NONE {
                    coast = coast.max(longest);
                    mouths += 1;
                } else {
                    inland = inland.max(longest);
                }
            }
            assert!(mouths > 10);
            assert!(coast < 1.5 * inland, "{coast} at mouths, {inland} inland");
        }
    }

    /// Meltwater enters a patch even where the ground upstream is too small to matter.
    #[test]
    fn meltwater_from_a_small_basin_enters_the_patch() {
        let mut world = small_world();
        let mut prm = DetailParams::new(40.0);
        (prm.patch, prm.margin, prm.blend) = (32, 10, 8);
        prm.rivers_first = false;
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let within = |id: PatchId, c: usize, rim: f64| {
            let (i0, j0, nx, ny) = domain(&grid, &prm, id);
            let at = grid.coords(id.face, world.mesh.points[c]);
            at.is_some_and(|(x, y)| {
                let (x, y) = (x - i0 as f64, y - j0 as f64);
                x > rim && y > rim && x < nx as f64 - rim && y < ny as f64 - rim
            })
        };
        let coarse = Coarse::new(&world, &prm.relief);
        let least = 20.0 * (prm.res_km * 1000.0).powi(2);
        let hydro = world.hydro.as_ref().unwrap();
        let small = |&c: &usize| {
            let d = hydro.flow_to[c];
            let on_land = d != crate::hydro::NO_FLOW && world.is_land(d as usize);
            on_land && world.is_land(c) && coarse.shape_m2[c] < 0.5 * least
        };
        let side = grid.patches_per_side(prm.patch);
        let entered = |c: usize| {
            let d = hydro.flow_to[c] as usize;
            let mut ids = (0..6 * side * side).map(|k| PatchId {
                face: (k / (side * side)) as u8,
                pi: k % side,
                pj: k / side % side,
            });
            ids.find(|&id| within(id, d, 3.0) && !within(id, c, 0.0))
                .map(|id| (c, id))
        };
        let (c, id) = (0..world.mesh.len())
            .filter(small)
            .find_map(entered)
            .unwrap();
        let hydro = world.hydro.as_mut().unwrap();
        hydro.under_ice.fill(true);
        hydro.runoff_mm.fill(0.0);
        hydro.under_ice[c] = false;
        (hydro.runoff_mm[c], hydro.melt_mm[c]) = (8000.0, 8000.0);
        let coarse = Coarse::new(&world, &prm.relief);
        assert!(coarse.area_m2[c] > 2.0 * least);
        let patch = solve_patch(&world, &coarse, &grid, &prm, None, id);
        let water = (0..patch.height.len()).map(|k| patch.areas.water(k));
        let most = f64::from(water.fold(0.0, f32::max)) * 1e6;
        assert!(most > 0.9 * coarse.area_m2[c], "{most} m²");
    }

    /// A trunk that comes out from under the ice starts with the water it brings.
    #[test]
    fn trunks_start_with_the_water_from_under_the_ice() {
        let mut world = small_world();
        let cells = trunk_cells(&Coarse::new(&world, &ReliefModel::default()));
        let hydro = world.hydro.as_mut().unwrap();
        let below = |c: usize| hydro.flow_to[c];
        let c = cells
            .iter()
            .copied()
            .find(|&c| below(c) != crate::hydro::NO_FLOW && cells.contains(&(below(c) as usize)))
            .unwrap();
        let out = below(c);
        hydro.under_ice[c] = true;
        hydro.runoff_mm[c] = 0.0;
        let coarse = Coarse::new(&world, &ReliefModel::default());
        assert!(coarse.area_m2[c] > trunks::TRUNK_AREA_M2);
        assert!(
            coarse
                .trunks
                .nodes
                .iter()
                .all(|node| node.cell as usize != c)
        );
        let mut pieces = coarse
            .trunks
            .pieces
            .iter()
            .filter(|piece| piece.cell == out);
        assert!(pieces.any(|piece| piece.lake_in >= coarse.area_m2[c]));
    }

    #[test]
    fn cascade_independent_of_request_order() {
        let cfg = WorldConfig {
            seed: "detail".into(),
            quality: Quality::Draft,
            ..Default::default()
        };
        let world = crate::terrain::noise_world(&cfg);
        let mut cascade = Cascade::with_top(40.0, 160.0);
        assert_eq!(cascade.levels.len(), 2);
        for (k, l) in cascade.levels.iter_mut().enumerate() {
            (l.patch, l.margin, l.blend) = if k == 0 { (24, 8, 6) } else { (32, 10, 8) };
            l.solver.iterations = 8;
        }
        let a = GeoBox {
            lat_min: 10.0,
            lat_max: 30.0,
            lon_min: 40.0,
            lon_max: 60.0,
        };
        let b = GeoBox {
            lat_min: 20.0,
            lat_max: 40.0,
            lon_min: 50.0,
            lon_max: 70.0,
        };
        let probe: Vec<Vec3> = (0..20)
            .map(|i| math::from_lat_lon(21.0 + 0.4 * f64::from(i), 51.0 + 0.37 * f64::from(i)))
            .collect();
        let fine = cascade.finest().res_km;
        let sample_via = |bx: GeoBox| {
            let (w, h) = bx.raster(fine, world.radius_km());
            let pts: Vec<Vec3> = (0..w * h).map(|i| bx.pixel(w, h, i % w, i / w)).collect();
            let mut cache = CascadeCache::default();
            ensure_cascade(&world, &cascade, 1, &pts, &mut cache);
            ensure_cascade(&world, &cascade, 1, &probe, &mut cache);
            probe
                .iter()
                .map(|&p| sample(&world, cascade.finest(), &cache.sets[1], p).0)
                .collect::<Vec<_>>()
        };
        let (va, vb) = (sample_via(a), sample_via(b));
        assert_eq!(va, vb);
        assert!(va.iter().all(|v| v.is_finite()));
    }

    /// Rivers first: the trunk tree is continuous and falls downstream, patches crossed by a
    /// trunk carry it as a fixed channel, and results do not depend on request order.
    #[test]
    fn trunks_continuous_and_order_independent() {
        let cfg = WorldConfig {
            seed: "trunks".into(),
            quality: Quality::Draft,
            ..Default::default()
        };
        let mut world = crate::terrain::noise_world(&cfg);
        crate::hydro::simulate(&mut world, &crate::progress::Ctx::silent()).unwrap();
        let coarse = Coarse::new(&world, &ReliefModel::default());
        let t = coarse.trunks.clone();
        assert!(t.pieces.len() > 10, "{} trunk pieces", t.pieces.len());
        let r = t.radius_m();
        for (i, p) in t.pieces.iter().enumerate() {
            // Heights strictly fall downstream along the piece and match at the joint.
            let mut prev = f64::INFINITY;
            for k in 0..=20 {
                let h = t.height(i, f64::from(k) / 20.0);
                assert!(h < prev || k == 0, "piece {i} rises");
                prev = h;
            }
            if p.down != trunks::NONE {
                let d = p.down as usize;
                assert!(
                    math::angle(t.axis(i, 1.0), t.axis(d, 0.0)) * r < 1.0,
                    "axis gap"
                );
                assert!((t.height(i, 1.0) - t.height(d, 0.0)).abs() < 1e-3);
                let pd = &t.pieces[d];
                let gap = math::angle(
                    t.planform(i, p.psi0 + p.dpsi, 0.0),
                    t.planform(d, pd.psi0, 0.0),
                ) * r;
                // A tributary joins inside the main stem's channel, whose frame it does not share.
                let tolerance = if p.trib {
                    0.25 * t.nodes[p.n1 as usize].w
                } else {
                    1.0
                };
                assert!(gap < tolerance, "planform gap {gap} m at piece {i}");
            }
        }
        // A cascade around the largest trunk node.
        let ni = (0..t.nodes.len())
            .max_by(|&a, &b| t.nodes[a].area.total_cmp(&t.nodes[b].area))
            .unwrap();
        let centre = world.mesh.points[t.nodes[ni].cell as usize];
        let mut cascade = Cascade::with_top(40.0, 160.0);
        for (k, l) in cascade.levels.iter_mut().enumerate() {
            (l.patch, l.margin, l.blend) = if k == 0 { (24, 8, 6) } else { (32, 10, 8) };
            l.solver.iterations = 8;
        }
        let ring = |d: f64| -> Vec<Vec3> {
            (0..12)
                .map(|k| {
                    let (e, n) = math::tangent_basis(centre);
                    let a = f64::from(k) * math::PI / 6.0;
                    math::normalize(math::add(
                        centre,
                        math::add(
                            math::scale(e, d * math::cos(a)),
                            math::scale(n, d * math::sin(a)),
                        ),
                    ))
                })
                .collect()
        };
        let probe = ring(0.01);
        let run = |first: Vec<Vec3>| {
            let mut cache = CascadeCache::default();
            ensure_cascade(&world, &cascade, 1, &first, &mut cache);
            ensure_cascade(&world, &cascade, 1, &probe, &mut cache);
            probe
                .iter()
                .map(|&p| sample(&world, cascade.finest(), &cache.sets[1], p))
                .collect::<Vec<_>>()
        };
        let a = run(ring(0.05));
        let b = run(ring(0.002));
        assert_eq!(a, b);
        // The trunk is a fixed channel in its patch.
        let prm = cascade.levels[0];
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let (f, i, j) = grid.cell_of(centre);
        let id = PatchId {
            face: f,
            pi: i / prm.patch,
            pj: j / prm.patch,
        };
        let (i0, j0, nx, ny) = domain(&grid, &prm, id);
        let ch = t.rasterize(&grid, f, i0, j0, nx, ny, prm.res_km * 1000.0);
        assert!(!ch.cells.is_empty(), "no trunk cells in the patch");
    }
}
