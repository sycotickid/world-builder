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
    Cascade, CascadeCache, DetailParams, PatchId, PatchSet, ensure_cascade, patches_at, try_sample,
};
use crate::math::{self, Vec3};
use crate::render::ElevationDetail;
#[cfg(doc)]
use crate::render::Sampler;
use crate::world::World;

/// Finest cascade resolution (km). Levels: 4 km → 1 km → 250 m.
pub const FINEST_KM: f64 = 0.25;
/// Pixels coarser than this (km) never use detail erosion.
pub const MAX_PIXEL_KM: f64 = 2.6;

/// The product cascade (4 km → 1 km → 250 m). Patches of level `k` are identical
/// whichever finest level a request goes down to.
pub fn cascade() -> Cascade {
    Cascade::new(FINEST_KM)
}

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
    } else {
        2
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
        }
    }

    pub fn level(&self) -> usize {
        self.level
    }

    pub fn res_km(&self) -> f64 {
        self.cascade.levels[self.level].res_km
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
        let before: Vec<usize> = c.sets.iter().map(|s| s.len()).collect();
        let had: Vec<std::collections::BTreeSet<PatchId>> = (0..self.level.min(c.sets.len()))
            .map(|l| c.sets[l].keys().copied().collect())
            .collect();
        ensure_cascade(world, &self.cascade, self.level, points, &mut c);
        // Coarser parent patches solved for this chunk count as used now, so eviction does
        // not treat them as the oldest and re-solve them chunk after chunk (audit M8).
        let mut st = self.stamps.lock().expect("lock");
        let now = st.0;
        for l in 0..self.level.min(c.sets.len()) {
            if c.sets[l].len() == before.get(l).copied().unwrap_or(0) {
                continue;
            }
            let empty = std::collections::BTreeSet::new();
            let old = had.get(l).unwrap_or(&empty);
            for id in c.sets[l].keys() {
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
    }

    #[test]
    fn cascade_levels() {
        let c = cascade();
        let r: Vec<f64> = c.levels.iter().map(|l| l.res_km).collect();
        assert_eq!(r, vec![4.0, 1.0, 0.25]);
    }
}
