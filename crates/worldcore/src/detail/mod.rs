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

pub mod solver;

use std::collections::BTreeMap;

use rayon::prelude::*;

use crate::math::{self, Vec3};
use crate::noise;
use crate::render::Sampler;
use crate::rng::Key;
use crate::world::World;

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
                max_slope: 0.75,
                blur: 0,
                u0: 150.0,
                gain: 0.6,
                smooth: 1,
                d8_jitter: 0.6,
                a_crit: 5e5,
            },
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
    /// Runoff-weighted drainage area (km²) of the solution, for overlays.
    pub area_km2: Vec<f32>,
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

    fn patches_per_side(&self, patch: u32) -> u32 {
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
    target: Vec<f64>,
    fixed_h: Vec<Option<f64>>,
    weight: Vec<f64>,
}

/// Parent level used as target: its parameters and solved patches.
pub type Parent<'a> = Option<(&'a DetailParams, &'a PatchSet)>;

#[allow(clippy::too_many_arguments)]
fn sample_inputs(
    world: &World,
    grid: &CubeGrid,
    parent: Parent,
    face: u8,
    i0: i64,
    j0: i64,
    nx: usize,
    ny: usize,
) -> Sampled {
    let n = nx * ny;
    let mut target = Vec::with_capacity(n);
    let mut fixed_h = Vec::with_capacity(n);
    let mut weight = Vec::with_capacity(n);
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
            target.push(e);
            let (t, w, c) = world.mesh.locate(p, hint);
            hint = Some(c);
            let c = c as usize;
            let mut fh = if e < 0.0 { Some(e) } else { None };
            let mut wr = 1.0;
            if let Some(h) = hy {
                if h.lake[c] != 0 {
                    fh = Some(f64::from(h.lake_level[c]));
                }
                let r = (0..3)
                    .map(|k| f64::from(h.runoff_mm[t[k] as usize]).max(0.0) * w[k])
                    .sum::<f64>();
                wr = (r + 50.0) / 400.0;
            }
            fixed_h.push(fh);
            weight.push(wr.clamp(0.1, 6.0));
        }
    }
    Sampled {
        target,
        fixed_h,
        weight,
    }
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

/// Solves one patch. Pure function of its arguments; sequential inside.
pub fn solve_patch(
    world: &World,
    grid: &CubeGrid,
    prm: &DetailParams,
    parent: Parent,
    id: PatchId,
) -> Patch {
    let (i0, j0, nx, ny) = domain(grid, prm, id);
    let s = sample_inputs(world, grid, parent, id.face, i0, j0, nx, ny);
    // Physical cell size at the patch centre.
    let (cx, cy) = (i0 as f64 + nx as f64 * 0.5, j0 as f64 + ny as f64 * 0.5);
    let r_m = grid.radius_km * 1000.0;
    let pc = grid.point(id.face, cx, cy);
    let dx = math::angle(pc, grid.point(id.face, cx + 1.0, cy)) * r_m;
    let dy = math::angle(pc, grid.point(id.face, cx, cy + 1.0)) * r_m;
    // Fine-scale perturbation seeds the first network; evaluated in 3D so it is identical
    // across patches and faces.
    let seed = detail_seed(world);
    let freq = grid.radius_km / (6.0 * prm.res_km);
    let mut init = Vec::with_capacity(nx * ny);
    let mut fixed = Vec::with_capacity(nx * ny);
    let jkey = Key(seed).derive("d8");
    let jitter: Vec<u64> = (0..nx * ny)
        .map(|c| {
            let (i, j) = (i0 + (c % nx) as i64, j0 + (c / nx) as i64);
            jkey.hash(u64::from(id.face), i as u64, j as u64)
        })
        .collect();
    for y in 0..ny {
        for x in 0..nx {
            let c = y * nx + x;
            let rim = x == 0 || y == 0 || x == nx - 1 || y == ny - 1;
            match s.fixed_h[c] {
                Some(h) => {
                    init.push(h);
                    fixed.push(true);
                }
                None => {
                    let p = grid.point(
                        id.face,
                        (i0 + x as i64) as f64 + 0.5,
                        (j0 + y as i64) as f64 + 0.5,
                    );
                    let nz = noise::fbm(seed, math::scale(p, freq), 3, 2.0, 0.5);
                    let e = s.target[c];
                    let amp = if parent.is_some() {
                        3.0 + 0.005 * e.max(0.0)
                    } else {
                        10.0 + 0.02 * e.max(0.0)
                    };
                    init.push(if rim { e } else { e + nz * amp });
                    fixed.push(rim);
                }
            }
        }
    }
    let lp_km = prm
        .constraint_km
        .unwrap_or(world.mesh.spacing * grid.radius_km);
    let mut sp = prm.solver;
    sp.blur = ((0.5 * lp_km / prm.res_km).round() as usize).max(1);
    let inp = solver::PatchInput {
        nx,
        ny,
        dx,
        dy,
        target: s.target,
        init,
        fixed,
        weight: s.weight,
        jitter,
    };
    let (h, area, stats) = solver::solve(&inp, &sp);
    Patch {
        id,
        i0,
        j0,
        nx,
        ny,
        height: h.iter().map(|&v| v as f32).collect(),
        area_km2: area.iter().map(|&v| (v * 1e-6) as f32).collect(),
        stats,
    }
}

impl Patch {
    /// Bilinear sample of `field` at continuous face coordinates.
    fn bilinear(&self, field: &[f32], x: f64, y: f64) -> f64 {
        let lx = (x - self.i0 as f64 - 0.5).clamp(0.0, (self.nx - 1) as f64);
        let ly = (y - self.j0 as f64 - 0.5).clamp(0.0, (self.ny - 1) as f64);
        let (xi, yi) = (
            (lx.floor() as usize).min(self.nx - 2),
            (ly.floor() as usize).min(self.ny - 2),
        );
        let (fx, fy) = (lx - xi as f64, ly - yi as f64);
        let at = |i: usize, j: usize| f64::from(field[j * self.nx + i]);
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

/// Solved patches by id. Callers may keep one across requests: entries never change.
pub type PatchSet = BTreeMap<PatchId, Patch>;
/// Solves every patch of one level needed for `points` that `cache` lacks (in parallel,
/// in a fixed order) and inserts them. `parent` must already cover these patches'
/// domains (see [`ensure_cascade`]).
pub fn ensure_patches(
    world: &World,
    prm: &DetailParams,
    parent: Parent,
    points: &[Vec3],
    cache: &mut PatchSet,
) {
    let need = needed(world, prm, points, cache);
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let solved: Vec<Patch> = need
        .par_iter()
        .map(|&id| solve_patch(world, &grid, prm, parent, id))
        .collect();
    for p in solved {
        cache.insert(p.id, p);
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

/// Eroded height (and drainage area) at `p` from solved patches of one level.
pub fn sample(world: &World, prm: &DetailParams, patches: &PatchSet, p: Vec3) -> (f32, f32) {
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let (mut h, mut a) = (0.0, 0.0);
    for (id, w, x, y) in patch_weights(&grid, prm, p) {
        let patch = &patches[&id];
        h += w * patch.bilinear(&patch.height, x, y);
        a += w * patch.bilinear(&patch.area_km2, x, y);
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

/// Per-level patch caches of a cascade.
#[derive(Clone, Debug, Default)]
pub struct CascadeCache {
    pub sets: Vec<PatchSet>,
}

impl CascadeCache {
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
    let prm = &cascade.levels[level];
    let need = needed(world, prm, points, &cache.sets[level]);
    if need.is_empty() {
        return;
    }
    if level > 0 {
        // Parent coverage of the new patches' whole domains. Parent blend bands are
        // ≥ 4 parent cells wide, so sampling every 8 child cells (≤ 2 parent cells at a
        // 4× ratio) plus the rim finds every parent patch with non-zero weight.
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let mut pts = Vec::new();
        for &id in &need {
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
        }
        ensure_cascade(world, cascade, level - 1, &pts, cache);
    }
    let (above, rest) = cache.sets.split_at_mut(level);
    let parent = if level > 0 {
        Some((&cascade.levels[level - 1], &above[level - 1]))
    } else {
        None
    };
    ensure_patches(world, prm, parent, points, &mut rest[0]);
}

/// Eroded heights for a lat/lon box at the cascade's finest resolution.
pub fn erode_region(world: &World, bbox: GeoBox, cascade: &Cascade) -> HeightGrid {
    let prm = cascade.finest();
    let (w, h) = bbox.raster(prm.res_km, world.radius_km());
    let pts: Vec<Vec3> = (0..w * h).map(|i| bbox.pixel(w, h, i % w, i / w)).collect();
    let mut cache = CascadeCache::default();
    let last = cascade.levels.len() - 1;
    ensure_cascade(world, cascade, last, &pts, &mut cache);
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
        h += w * patch.bilinear(&patch.height, x, y);
    }
    Some(h as f32)
}

/// Read-only counterpart of [`ensure_cascade`]: the patches it would solve, per level
/// (index = level, coarsest first). Lets a host solve them off a shared cache that tile
/// readers keep using meanwhile (solve level `k` with [`solve_patch`] against the cache's
/// level `k - 1`, in order). Mirrors `ensure_cascade`'s parent-coverage sampling.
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
    if need.is_empty() {
        return plan;
    }
    if level > 0 {
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let mut pts = Vec::new();
        for &id in &need {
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
        }
        let above = plan_cascade(world, cascade, level - 1, &pts, cache);
        for (k, ids) in above.into_iter().enumerate() {
            plan[k] = ids;
        }
    }
    plan[level] = need;
    plan
}

/// Patch ids of `level` with non-zero weight at any of `points` (sorted, deduplicated).
pub fn patches_at(world: &World, prm: &DetailParams, points: &[Vec3]) -> Vec<PatchId> {
    needed(world, prm, points, &PatchSet::new())
}

impl Patch {
    /// Approximate heap size in bytes.
    pub fn bytes(&self) -> usize {
        (self.height.capacity() + self.area_km2.capacity()) * std::mem::size_of::<f32>()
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
        h += w * patch.bilinear(&patch.height, x, y);
        a += w * patch.bilinear(&patch.area_km2, x, y);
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
}
