//! Render/export-time use of the detail-erosion cascade (`crate::detail`, SPEC §7.4/§8):
//! level selection by pixel size, a tile-time height source over already-solved patches,
//! and a streaming source for exports that solves patches chunk by chunk.
//!
//! None of this changes world generation: it only feeds [`Sampler::with_detail`]
//! (`crate::render`). A pixel's value is a pure function of `(world, level, position)`
//! once its patches exist, because every patch is a pure function of
//! `(world, cascade, PatchId)` (see `docs/design/detail-erosion.md`).

use std::collections::BTreeMap;
use std::sync::{Mutex, RwLock};

use crate::detail::{
    Cascade, CascadeCache, DetailParams, PatchId, PatchSet, ensure_cascade, partial_sample,
    patches_at, try_sample,
};
use crate::math::{self, Vec3};
use crate::render::{ElevationDetail, Sampler};
use crate::world::World;

/// Finest cascade resolution (km) solved on demand for map tiles and exports anywhere on
/// the planet. Levels: 4 km → 1 km → 250 m.
pub const FINEST_KM: f64 = 0.25;
/// Finest resolution (km) of high-detail regions: one more 4× level below [`FINEST_KM`],
/// solved only inside areas the user picks (`docs/design/region-detail.md`).
pub const REGION_FINEST_KM: f64 = 0.0625;
/// Cascade level of [`REGION_FINEST_KM`].
pub const REGION_LEVEL: usize = 3;
/// Pixels coarser than this (km) never use detail erosion.
pub const MAX_PIXEL_KM: f64 = 2.6;

/// The product cascade (4 km → 1 km → 250 m → 62.5 m). Patches of level `k` are identical
/// whichever finest level a request goes down to, so adding the region level left the
/// first three levels (and their persisted patches) unchanged.
pub fn cascade() -> Cascade {
    let mut c = Cascade::new(REGION_FINEST_KM);
    c.levels[REGION_LEVEL].solver.smooth = REGION_SMOOTH_PASSES;
    c.lowland = Some(crate::detail::lowland::LowlandModel::default());
    c
}

/// The lowland layer's level in [`cascade`] (after the region level).
pub const LOWLAND_LEVEL: usize = REGION_LEVEL + 1;

/// Hillslope-diffusion passes on the region level's final surface (one on coarser levels).
/// Each pass is explicit linear diffusion with `D·dt = 0.05 cell²`, so 12 passes relax
/// features to a Gaussian σ of ≈ 1.1 cells (≈ 70 m): the lateral soil creep that keeps
/// real valleys V-shaped and a few hundred metres apart (Perron et al. 2009), which the
/// along-flow steady-state solve does not model. Without it, 62.5 m relief shows one-cell
/// notches and parallel streaks on planar slopes.
pub const REGION_SMOOTH_PASSES: u32 = 12;

/// Cascade level for a pixel of `px_km`, capped at `max_level` (`None` = too coarse).
/// The level's cells are at most ~3× the pixel size, so zooming in refines relief in
/// steps instead of magnifying one level.
pub fn level_for_pixel_km(px_km: f64, max_level: usize) -> Option<usize> {
    if px_km.is_nan() || px_km <= 0.0 || px_km > MAX_PIXEL_KM {
        return None;
    }
    let level = if px_km > 0.9 {
        0
    } else if px_km > 0.35 {
        1
    } else if px_km > 0.0875 {
        2
    } else {
        3
    };
    Some(level.min(max_level))
}

/// Equatorial ground size (km) of one pixel of a 256 px XYZ tile at zoom `z`. Level choice
/// uses this zoom-only size, so neighbouring tiles never pick different levels.
pub fn tile_pixel_km(radius_km: f64, z: u8) -> f64 {
    2.0 * math::PI * radius_km / (256.0 * f64::from(1u32 << z.min(30)))
}

/// Records, for each missing patch, one point that needs it.
#[derive(Default)]
struct Missing(Mutex<BTreeMap<PatchId, Vec3>>);

impl Missing {
    fn record(&self, world: &World, prm: &DetailParams, have: Option<&PatchSet>, p: Vec3) {
        let ids = patches_at(world, prm, &[p]);
        let mut m = self.0.lock().expect("lock");
        for id in ids {
            if !have.is_some_and(|s| s.contains_key(&id)) {
                m.entry(id).or_insert(p);
            }
        }
    }

    fn take(&self) -> BTreeMap<PatchId, Vec3> {
        std::mem::take(&mut *self.0.lock().expect("lock"))
    }
}

/// Height source over one level's already-solved patches (map tiles). Points whose
/// patches are missing fall back to the plain sampler and are recorded, so the host can
/// solve them and re-render.
pub struct PatchSource<'a> {
    prm: &'a DetailParams,
    set: Option<&'a PatchSet>,
    missing: Missing,
}

impl<'a> PatchSource<'a> {
    pub fn new(prm: &'a DetailParams, set: Option<&'a PatchSet>) -> Self {
        Self {
            prm,
            set,
            missing: Missing::default(),
        }
    }

    /// Missing patches, each with one point that needs it.
    pub fn take_missing(&self) -> BTreeMap<PatchId, Vec3> {
        self.missing.take()
    }
}

impl ElevationDetail for PatchSource<'_> {
    fn eroded(&self, world: &World, p: Vec3) -> Option<f32> {
        if let Some(set) = self.set
            && let Some(h) = try_sample(world, self.prm, set, p)
        {
            return Some(h);
        }
        self.missing.record(world, self.prm, self.set, p);
        None
    }
}

/// One finer cascade level's parameters and solved patches (a high-detail region's level).
pub type FinerLevel<'a> = (&'a DetailParams, &'a PatchSet);

/// Height from finer levels' solved patches, finest first, each cross-faded into the next
/// coarser one and the last into `base` (the source level's height) over that level's patch
/// blend band where only some of its patches exist. Where every patch of a level with
/// weight at `p` exists, the result is that level's height alone (identical to
/// [`try_sample`]); where none does, the next level's. So the surface is continuous across
/// the edge of a high-detail region, and a region solved only to 250 m keeps its 250 m
/// next to a region solved to 62.5 m.
pub fn blend_finer<'a>(
    world: &World,
    mut finer: impl Iterator<Item = FinerLevel<'a>>,
    p: Vec3,
    base: impl FnOnce() -> Option<f32>,
) -> Option<f32> {
    let Some((prm, set)) = finer.next() else {
        return base();
    };
    if set.is_empty() {
        return blend_finer(world, finer, p, base);
    }
    let (h, missing) = partial_sample(world, prm, set, p);
    if missing <= 0.0 {
        return Some(h as f32);
    }
    let below = blend_finer(world, finer, p, base);
    if missing >= 1.0 - 1e-9 {
        return below;
    }
    below.map(|b| (h + missing * f64::from(b)) as f32)
}

/// The lowland surface at `p` from a lowland layer's patches, cross-faded into the plain
/// elevation `plain` over the patch blend band where only some of its patches exist (so it
/// meets the plain surface without a step at the edge of a high-detail region); `None`
/// where none exists.
pub fn lowland_height(
    world: &World,
    prm: &DetailParams,
    set: &PatchSet,
    p: Vec3,
    plain: f32,
) -> Option<f32> {
    if set.is_empty() {
        return None;
    }
    let (h, missing) = partial_sample(world, prm, set, p);
    if missing >= 1.0 - 1e-9 {
        return None;
    }
    Some((h + missing * f64::from(plain)) as f32)
}

/// Share (0–1) of the lowland layer's patches with weight at `p` that exist.
fn lowland_cover(world: &World, lowland: Option<FinerLevel<'_>>, p: Vec3) -> f64 {
    lowland.map_or(0.0, |(prm, set)| {
        if set.is_empty() {
            0.0
        } else {
            1.0 - partial_sample(world, prm, set, p).1
        }
    })
}

/// Index into `finer` (finest first) of the first level whose patches fully cover `p`, or
/// `finer.len()` when none does (the source's own level supplies the height).
pub fn covering_level(world: &World, finer: &[FinerLevel<'_>], p: Vec3) -> usize {
    finer
        .iter()
        .position(|&(prm, set)| !set.is_empty() && partial_sample(world, prm, set, p).1 <= 1e-9)
        .unwrap_or(finer.len())
}

/// Map-tile height source inside high-detail regions: the region levels where their
/// patches exist ([`blend_finer`]), the tile level's [`PatchSource`] elsewhere. Region
/// patches are never queued from tiles (only the base level's missing patches are).
pub struct RegionSource<'a> {
    base: PatchSource<'a>,
    finer: Vec<FinerLevel<'a>>,
    lowland: Option<FinerLevel<'a>>,
}

impl<'a> RegionSource<'a> {
    /// `finer`: the region levels to blend in, finest first.
    pub fn new(base: PatchSource<'a>, finer: Vec<FinerLevel<'a>>) -> Self {
        Self {
            base,
            finer,
            lowland: None,
        }
    }

    /// Adds the lowland layer's patches (see [`lowland_height`]).
    pub fn with_lowland(mut self, lowland: Option<FinerLevel<'a>>) -> Self {
        self.lowland = lowland;
        self
    }

    /// Missing base-level patches, each with one point that needs it.
    pub fn take_missing(&self) -> BTreeMap<PatchId, Vec3> {
        self.base.take_missing()
    }
}

impl ElevationDetail for RegionSource<'_> {
    fn eroded(&self, world: &World, p: Vec3) -> Option<f32> {
        blend_finer(world, self.finer.iter().copied(), p, || {
            self.base.eroded(world, p)
        })
    }

    fn lowland(&self, world: &World, p: Vec3, plain: f32) -> Option<f32> {
        let (prm, set) = self.lowland?;
        lowland_height(world, prm, set, p, plain)
    }
}

/// Patches a host already holds, handed to an export so it neither re-solves them nor
/// misses the high-detail regions the user generated: levels up to the export's level seed
/// its cache, and finer levels are blended in where they exist (see [`blend_finer`]).
/// Patches are shared with the host (`Arc`), not copied.
pub struct KnownPatches {
    /// The cascade that solved them ([`cascade`] in the product).
    pub cascade: Cascade,
    /// Solved patches by level (index = level of `cascade`).
    pub sets: Vec<PatchSet>,
}

impl KnownPatches {
    /// Levels above `level` and at most `max_level` that have patches, finest first.
    pub fn finer_levels(&self, level: usize, max_level: usize) -> Vec<usize> {
        (level + 1..self.sets.len().min(max_level + 1))
            .rev()
            .filter(|&l| !self.sets[l].is_empty() && !self.cascade.is_lowland(l))
            .collect()
    }

    /// The lowland layer's patches, for a raster or tile whose pixel size calls for levels
    /// up to `max_level`: only where that reaches the cascade's finest level (the lowland
    /// layer's grid) and the layer has patches.
    pub fn lowland(&self, max_level: usize) -> Option<FinerLevel<'_>> {
        let l = self.cascade.lowland_level()?;
        let set = self.sets.get(l).filter(|s| !s.is_empty())?;
        (max_level + 1 >= self.cascade.levels.len()).then(|| (self.cascade.params(l), set))
    }
}

/// Which detail resolutions an export's relief really has: for each level (finest first)
/// the eroded share, the mean over the pixels whose relief comes from that level of their
/// detail-erosion weight (the gate of [`crate::render::detail_gate`]); and the plain
/// share, the rest (low relief, low land, water, and the uneroded part of gently gated
/// pixels). Shares sum to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct DetailCoverage {
    pub levels: Vec<(f64, f64)>,
    /// The lowland layer's resolution (km) and share: the mean, over pixels it covers, of
    /// its weight ([`crate::detail::lowland::LowlandModel::weight_at`]) times what the gate
    /// leaves; `None` without lowland detail.
    pub lowland: Option<(f64, f64)>,
    pub plain: f64,
}

impl DetailCoverage {
    /// The coarsest resolution (km) any detail-eroded pixel has; `None` when no pixel is
    /// detail eroded.
    pub fn coarsest_km(&self) -> Option<f64> {
        self.levels
            .iter()
            .filter(|l| l.1 > 0.0)
            .map(|l| l.0)
            .reduce(f64::max)
    }
}

/// Chunk counter, and the last chunk each `(level, patch)` was used in.
type Stamps = (u64, BTreeMap<(usize, PatchId), u64>);

/// Streaming height source for exports: one [`CascadeCache`] shared by every row chunk,
/// filled on demand, with least-recently-used patches evicted above `cap_bytes` (finest
/// level first; never patches touched by the current chunk).
///
/// Drive it with [`StreamingDetail::passes`]: a chunk is rendered, missing patches are
/// solved, and the chunk is rendered again until a pass completes with no miss. Only
/// that pass is kept, so output never depends on chunk order or cache history.
pub struct StreamingDetail {
    cascade: Cascade,
    level: usize,
    cap_bytes: usize,
    cache: RwLock<CascadeCache>,
    missing: Missing,
    /// Chunk counter and last chunk each patch was used in.
    stamps: Mutex<Stamps>,
    /// Finer levels' already-solved patches (high-detail regions) blended over `level`:
    /// their levels, finest first, and the patches.
    finer: Option<(Vec<usize>, std::sync::Arc<KnownPatches>)>,
    /// High-detail regions' lowland layer (see [`StreamingDetail::with_lowland`]).
    lowland: Option<std::sync::Arc<KnownPatches>>,
}

impl StreamingDetail {
    pub fn new(level: usize, cap_bytes: usize) -> Self {
        let cascade = cascade();
        let level = level.min(cascade.levels.len() - 1);
        Self {
            cascade,
            level,
            cap_bytes,
            cache: RwLock::new(CascadeCache::default()),
            missing: Missing::default(),
            stamps: Mutex::new((0, BTreeMap::new())),
            finer: None,
            lowland: None,
        }
    }

    /// Uses `known`'s lowland layer where it has patches, when the export's pixel size calls
    /// for levels up to `max_level` and that reaches the lowland layer's grid
    /// ([`KnownPatches::lowland`]).
    pub fn with_lowland(mut self, known: std::sync::Arc<KnownPatches>, max_level: usize) -> Self {
        self.lowland = known.lowland(max_level).is_some().then_some(known);
        self
    }

    fn lowland_layer(&self) -> Option<FinerLevel<'_>> {
        self.lowland
            .as_ref()
            .and_then(|k| k.lowland(k.cascade.levels.len()))
    }

    /// Seeds the cache with `known`'s patches of levels up to this source's level (patches
    /// are pure functions of the world, so seeding never changes output, only saves solves)
    /// and blends in `known`'s patches of the `finer` levels (finest first) where they
    /// exist. Levels not above this source's level, or without patches, are ignored.
    pub fn with_known(mut self, known: std::sync::Arc<KnownPatches>, finer: &[usize]) -> Self {
        if known.cascade.levels.len() == self.cascade.levels.len() {
            self.cascade = known.cascade.clone();
        }
        {
            let c = self.cache.get_mut().expect("lock");
            if c.sets.len() < self.cascade.levels.len() {
                c.sets.resize_with(self.cascade.levels.len(), PatchSet::new);
            }
            for (l, set) in known.sets.iter().enumerate().take(self.level + 1) {
                for (id, p) in set {
                    c.sets[l].entry(*id).or_insert_with(|| p.clone());
                }
            }
        }
        let levels: Vec<usize> = finer
            .iter()
            .copied()
            .filter(|&f| {
                f > self.level
                    && f < self.cascade.levels.len()
                    && known.sets.get(f).is_some_and(|s| !s.is_empty())
            })
            .collect();
        self.finer = (!levels.is_empty()).then_some((levels, known));
        self
    }

    pub fn level(&self) -> usize {
        self.level
    }

    /// Resolution (km) of the source's own level (what pixels outside every region get).
    pub fn res_km(&self) -> f64 {
        self.cascade.levels[self.level].res_km
    }

    fn finer_levels(&self) -> impl Iterator<Item = FinerLevel<'_>> + '_ {
        self.finer.iter().flat_map(|(levels, known)| {
            levels
                .iter()
                .map(|&f| (&self.cascade.levels[f], &known.sets[f]))
        })
    }

    /// Classes of [`StreamingDetail::tally`]: the levels (finest region level first, the
    /// source's own level last), then the lowland layer, then the plain surface.
    pub fn tally_classes(&self) -> usize {
        self.finer_levels().count() + 3
    }

    /// Adds, for each point, its detail-erosion weight (the gate of
    /// [`crate::render::detail_gate`], 0–1) to the level its relief comes from, of the rest
    /// the lowland weight where lowland patches exist to the lowland class, and what is left
    /// to the plain surface, so `sums` measures how much of the image's relief is eroded at
    /// each level or built by the lowland layer (see [`DetailCoverage`]).
    pub fn tally(&self, world: &World, points: impl IntoIterator<Item = Vec3>, sums: &mut [f64]) {
        let finer: Vec<FinerLevel<'_>> = self.finer_levels().collect();
        let lowland_class = finer.len() + 1;
        let plain = finer.len() + 2;
        let lowland = self.lowland_layer();
        let model = self.cascade.lowland.unwrap_or_default();
        let mut sampler = Sampler::new(world);
        for p in points {
            let inputs = lowland.map(|_| sampler.detail_inputs(p));
            let weight = inputs.map_or_else(|| sampler.detail_gate(p), |i| i.gate);
            if weight > 0.0 {
                sums[covering_level(world, &finer, p)] += weight;
            }
            let low = match inputs {
                Some(i) => lowland_cover(world, lowland, p) * model.share_of(&i),
                None => 0.0,
            };
            sums[lowland_class] += low;
            sums[plain] += 1.0 - weight - low;
        }
    }

    /// Shares from [`StreamingDetail::tally`] sums.
    pub fn coverage(&self, sums: &[f64]) -> DetailCoverage {
        let plain = sums.len() - 1;
        let lowland = sums.len() - 2;
        let n = sums.iter().sum::<f64>().max(f64::MIN_POSITIVE);
        let levels: Vec<(f64, f64)> = self
            .finer_levels()
            .map(|(prm, _)| prm.res_km)
            .chain(std::iter::once(self.res_km()))
            .zip(sums.iter().copied())
            .filter(|&(_, c)| c > 0.0)
            .map(|(km, c)| (km, c / n))
            .collect();
        DetailCoverage {
            levels,
            lowland: (sums[lowland] > 0.0)
                .then(|| (self.cascade.finest().res_km, sums[lowland] / n)),
            plain: sums[plain] / n,
        }
    }

    /// Solved patches currently held, and their size in bytes.
    pub fn held(&self) -> (usize, usize) {
        let c = self.cache.read().expect("lock");
        let n = c.patches();
        let b = c
            .sets
            .iter()
            .flat_map(|s| s.values())
            .map(|p| p.bytes())
            .sum();
        (n, b)
    }

    fn ensure(&self, world: &World, points: &[Vec3]) {
        if points.is_empty() {
            return;
        }
        let prm = &self.cascade.levels[self.level];
        let ids = patches_at(world, prm, points);
        {
            let mut st = self.stamps.lock().expect("lock");
            let now = st.0;
            for id in ids {
                st.1.insert((self.level, id), now);
            }
        }
        let mut c = self.cache.write().expect("lock");
        let had: Vec<std::collections::BTreeSet<PatchId>> = c
            .sets
            .iter()
            .take(self.level)
            .map(|s| s.keys().copied().collect())
            .collect();
        ensure_cascade(world, &self.cascade, self.level, points, &mut c);
        // Coarser parent patches solved for this chunk count as used now, so eviction does
        // not treat them as the oldest and re-solve them chunk after chunk (audit M8).
        let mut st = self.stamps.lock().expect("lock");
        let now = st.0;
        let empty = std::collections::BTreeSet::new();
        for (l, set) in c.sets.iter().enumerate().take(self.level) {
            let old = had.get(l).unwrap_or(&empty);
            if set.len() == old.len() {
                continue;
            }
            for id in set.keys() {
                if !old.contains(id) {
                    st.1.insert((l, *id), now);
                }
            }
        }
    }

    /// Starts a chunk: solves the patches under `points` (a sparse sample of the chunk),
    /// then evicts old patches above the memory cap.
    pub fn prepare(&self, world: &World, points: &[Vec3]) {
        self.stamps.lock().expect("lock").0 += 1;
        self.ensure(world, points);
        self.evict();
    }

    /// Solves the patches missed by the last pass; returns how many were missing.
    pub fn resolve(&self, world: &World) -> usize {
        let miss = self.missing.take();
        let pts: Vec<Vec3> = miss.values().copied().collect();
        self.ensure(world, &pts);
        miss.len()
    }

    /// Runs `render` until a pass has no missing patch (at most a few passes: a pass
    /// queries the same points as the one before it) and returns that pass's result.
    pub fn passes<T>(&self, world: &World, sparse: &[Vec3], mut render: impl FnMut() -> T) -> T {
        self.prepare(world, sparse);
        // Each pass queries the same points, so two or three passes settle. The cap guards
        // against a hang if a missed patch were never produced (audit M8); the last pass is
        // returned (its missing samples use the coarse fallback).
        const MAX_PASSES: usize = 6;
        let mut r = render();
        for _ in 1..MAX_PASSES {
            if self.resolve(world) == 0 {
                return r;
            }
            r = render();
        }
        let _ = self.resolve(world);
        r
    }

    fn evict(&self) {
        let mut c = self.cache.write().expect("lock");
        let mut bytes: usize = c
            .sets
            .iter()
            .flat_map(|s| s.values())
            .map(|p| p.bytes())
            .sum();
        if bytes <= self.cap_bytes {
            return;
        }
        let mut st = self.stamps.lock().expect("lock");
        let now = st.0;
        // Finest level first, then coarser; oldest first within a level.
        for lvl in (0..c.sets.len()).rev() {
            let mut cands: Vec<(u64, PatchId)> = c.sets[lvl]
                .keys()
                .map(|&id| (st.1.get(&(lvl, id)).copied().unwrap_or(0), id))
                .filter(|&(t, _)| t < now)
                .collect();
            cands.sort_unstable();
            for (_, id) in cands {
                if bytes <= self.cap_bytes {
                    return;
                }
                if let Some(p) = c.sets[lvl].remove(&id) {
                    bytes = bytes.saturating_sub(p.bytes());
                    st.1.remove(&(lvl, id));
                }
            }
        }
    }
}

impl ElevationDetail for StreamingDetail {
    fn eroded(&self, world: &World, p: Vec3) -> Option<f32> {
        if self.finer.is_none() {
            return self.base_eroded(world, p);
        }
        blend_finer(world, self.finer_levels(), p, || self.base_eroded(world, p))
    }

    fn lowland(&self, world: &World, p: Vec3, plain: f32) -> Option<f32> {
        let (prm, set) = self.lowland_layer()?;
        lowland_height(world, prm, set, p, plain)
    }
}

impl StreamingDetail {
    fn base_eroded(&self, world: &World, p: Vec3) -> Option<f32> {
        let prm = &self.cascade.levels[self.level];
        let h = {
            let c = self.cache.read().expect("lock");
            c.sets
                .get(self.level)
                .and_then(|s| try_sample(world, prm, s, p))
        };
        if h.is_none() {
            let c = self.cache.read().expect("lock");
            self.missing.record(world, prm, c.sets.get(self.level), p);
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_by_pixel_size() {
        assert_eq!(level_for_pixel_km(5.0, 2), None);
        assert_eq!(level_for_pixel_km(2.0, 2), Some(0));
        assert_eq!(level_for_pixel_km(0.6, 2), Some(1));
        assert_eq!(level_for_pixel_km(0.15, 2), Some(2));
        assert_eq!(level_for_pixel_km(0.15, 1), Some(1));
        let px = |z| tile_pixel_km(6371.0, z);
        assert_eq!(level_for_pixel_km(px(6), 2), Some(0));
        assert_eq!(level_for_pixel_km(px(5), 2), None);
        assert_eq!(level_for_pixel_km(px(8), 2), Some(1));
        assert_eq!(level_for_pixel_km(px(10), 2), Some(2));
        assert_eq!(level_for_pixel_km(px(11), 2), Some(2));
        assert_eq!(level_for_pixel_km(px(10), REGION_LEVEL), Some(2));
        assert_eq!(level_for_pixel_km(px(11), REGION_LEVEL), Some(3));
        assert_eq!(level_for_pixel_km(0.03, REGION_LEVEL), Some(3));
    }

    #[test]
    fn cascade_levels() {
        let c = cascade();
        let r: Vec<f64> = c.levels.iter().map(|l| l.res_km).collect();
        assert_eq!(r, vec![4.0, 1.0, 0.25, 0.0625]);
        let tile = Cascade::new(FINEST_KM);
        for (a, b) in tile.levels.iter().zip(&c.levels) {
            assert_eq!(a.res_km, b.res_km);
            assert_eq!(a.patch, b.patch);
            assert_eq!(a.margin, b.margin);
            assert_eq!(a.blend, b.blend);
            assert_eq!(a.constraint_km, b.constraint_km);
            assert_eq!(format!("{:?}", a.solver), format!("{:?}", b.solver));
        }
    }
}
