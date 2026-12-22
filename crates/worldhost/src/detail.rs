//! Detail-erosion map tiles (SPEC §7.4): ridge-and-spur relief from the
//! `worldcore::detail` cascade on deep-zoom tiles, solved off the request path.
//!
//! - A tile request never waits for a solve. It renders from whatever patches are cached;
//!   pixels whose patches are missing use the plain sampler and the missing patches are
//!   queued. When a batch of patches lands, [`DetailService::status`]'s `version` goes up
//!   and the UI re-requests its tiles with the new version in the URL (tiles are served
//!   with immutable caching, so the version must be part of the URL).
//! - Patches are kept per world in one `CascadeCache` behind an `RwLock`: tile renders and
//!   the solver only read it; inserting a solved batch takes the write lock briefly.
//!   Least-recently-used patches are evicted above a byte cap (smaller on the web).
//! - Desktop: one background thread solves queued patches on its own rayon pool (half the
//!   cores), so tile rendering on the global pool stays responsive. Web (single-threaded):
//!   the worker calls [`DetailService::step`] between messages, one patch at a time.
//! - Determinism: a patch is a pure function of `(world, cascade, level, PatchId)`; a tile
//!   rendered once all its patches exist is identical whatever was requested before.
//!   Keyed by world id (ids are never reused within a session, and one process runs one
//!   engine version), so the cache key is effectively `(engine, world, level, patch)`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock, Weak};

use rayon::prelude::*;
use serde::Serialize;
use worldcore::detail::{
    Cascade, CascadeCache, CubeGrid, GeoBox, Patch, PatchId, PatchSet, patches_at, plan_cascade,
    solve_patch_interruptible,
};
use worldcore::detail_rivers::{CoarseRivers, tile_rivers};
use worldcore::detail_view::{self, KnownPatches, PatchSource, RegionSource};
use worldcore::math::{self, Vec3};
use worldcore::render::{self, Layer};
use worldcore::world::World;

use crate::mvt::{LineFeature, Value};
use crate::patchcache::{self, PatchStore};
use crate::sync::{MutexExt, RwLockExt};

/// Finest level served on map tiles (web stops at 1 km: ~30 MB of solver scratch per patch).
pub const MAX_LEVEL: usize = if cfg!(target_arch = "wasm32") { 1 } else { 2 };
/// Memory cap for cached patches across worlds.
pub const CAP_BYTES: usize = if cfg!(target_arch = "wasm32") {
    96 << 20
} else {
    640 << 20
};
/// Queued jobs beyond this are dropped (oldest first); their tiles re-queue on refresh.
const MAX_JOBS: usize = 48;

/// Finest level of high-detail regions (62.5 m; `docs/design/region-detail.md`).
pub const REGION_LEVEL: usize = detail_view::REGION_LEVEL;
/// Longest side (km) of one high-detail region.
pub const REGION_MAX_KM: f64 = if cfg!(target_arch = "wasm32") {
    100.0
} else {
    200.0
};
/// Memory held by all high-detail regions' own patches (levels finer than tiles solve).
pub const REGION_CAP_BYTES: usize = if cfg!(target_arch = "wasm32") {
    192 << 20
} else {
    640 << 20
};
/// Most regions kept at once (oldest are removed first).
const MAX_REGIONS: usize = 8;
/// Region solves go in batches of at most this many patches per pool thread, so progress
/// and cancelling stay responsive and tile jobs can run between batches.
const REGION_BATCH_PER_THREAD: usize = 1;
/// Single-core solve time (s) of one patch per level (measured with the `region_bench`
/// example; see the design note), for the time estimate shown before generating.
const PATCH_SECONDS: [f64; 4] = [2.4, 5.0, 5.5, 5.5];
/// Slow-down of the wasm build against native code, for the web estimate.
const WASM_SLOWDOWN: f64 = 1.6;

/// Progress of background detail solving, polled by the UI.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailStatus {
    /// Bumped whenever solved patches become available; part of tile URLs.
    pub version: u64,
    /// Patches queued or being solved.
    pub pending: usize,
    /// Patches cached, and bytes held (patches plus per-world coarse fields).
    pub patches: usize,
    pub bytes: usize,
    /// Patches solved so far, and the wall time (ms) of the last solved batch (desktop).
    pub solved: u64,
    pub last_batch_ms: u64,
    pub max_level: usize,
    /// Patches read back from the persistent patch cache instead of solved.
    pub loaded: u64,
    /// High-detail regions, oldest first.
    pub regions: Vec<RegionStatus>,
}

/// Lifecycle of a high-detail region.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RegionState {
    Queued,
    Solving,
    Ready,
}

/// One high-detail region (`EngineAPI.detailStatus().regions`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionStatus {
    pub id: u64,
    pub world_id: String,
    /// `[west, south, east, north]` degrees, as requested.
    pub bounds: [f64; 4],
    /// Finest resolution solved inside the region (m).
    pub res_m: f64,
    pub state: RegionState,
    /// Patches to solve (all levels), and how many are done.
    pub total: usize,
    pub done: usize,
}

/// What generating a region would take (`EngineAPI.detailRegionPlan`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionPlan {
    pub width_km: f64,
    pub height_km: f64,
    pub max_km: f64,
    pub res_m: f64,
    /// Patches still to solve per level (coarsest first), and patches already held.
    pub patches: Vec<usize>,
    pub cached: usize,
    /// Rough wall time (s) on this host.
    pub estimate_seconds: f64,
    /// Memory the region's own finest patches will hold (bytes).
    pub bytes: usize,
    /// Why the region cannot be generated (`None` = it can).
    pub refused: Option<String>,
}

struct Region {
    status: RegionStatus,
    /// Every patch the region needs per level (whether or not already held): pinned
    /// against eviction while the region exists (all levels while it is being solved,
    /// levels finer than tiles afterwards), and handed to exports.
    needs: Vec<BTreeSet<PatchId>>,
}

struct WorldDetail {
    cache: RwLock<CascadeCache>,
    /// Last use (global tick) of each `(level, patch)`.
    stamps: Mutex<HashMap<(usize, PatchId), u64>>,
    world: Weak<World>,
    baked: std::sync::atomic::AtomicBool,
    /// Coarse river network for river tiles.
    coarse: OnceLock<Arc<CoarseRivers>>,
    /// Persistent-cache identity of the world (`patchcache::world_key`).
    key: OnceLock<u64>,
    /// Last use (global tick), for dropping whole idle worlds above the cap.
    used: AtomicU64,
}

impl WorldDetail {
    /// Bytes of solved patches.
    fn patch_bytes(&self) -> usize {
        let c = self.cache.rd();
        c.sets
            .iter()
            .flat_map(|s| s.values())
            .map(Patch::bytes)
            .sum()
    }

    /// Bytes of the per-world coarse fields (`Coarse`, `CoarseRivers`), which live as long
    /// as the world's detail state and count towards the cap (HOST-02).
    fn coarse_bytes(&self) -> usize {
        let c = self.cache.rd();
        let coarse = c.coarse.as_ref().map_or(0, |c| {
            c.area_m2.len() * 8
                + c.relief.len() * std::mem::size_of::<worldcore::detail::ReliefInputs>()
                + c.sinks.len() * 4
        });
        let rivers = self.coarse.get().map_or(0, |r| {
            r.lines
                .iter()
                .map(|l| l.pts.len() * std::mem::size_of::<Vec3>() + 64)
                .sum::<usize>()
        });
        coarse + rivers
    }
}

struct Job {
    world_id: String,
    world: Weak<World>,
    level: usize,
    /// One point per missing patch (enough for `plan_cascade` to find it).
    points: Vec<Vec3>,
    ids: Vec<PatchId>,
    /// The high-detail region this job solves (`None` = tiles or prefetch).
    region: Option<u64>,
}

/// A job being worked through level by level.
struct Active {
    job: Job,
    plan: Vec<Vec<PatchId>>,
    level: usize,
    /// Patches of the plan not yet solved.
    left: usize,
}

#[derive(Default)]
struct Queue {
    jobs: Vec<Job>,
    /// Low priority: the 4 km level over a world's mountains, baked after the first deep
    /// zoom so later requests only solve finer levels.
    bake: Vec<Job>,
    queued: BTreeSet<(String, usize, PatchId)>,
    active: Option<Active>,
    /// High-detail region jobs, oldest first (after tile jobs, before the prefetch).
    regions: Vec<Job>,
    /// A region job set aside while tile jobs run (resumed when they are done).
    parked: Option<Active>,
    /// Desktop: the background solver thread is running (the web has none).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    worker: bool,
    /// Bumped by `clear_queue`, so a job popped before a clear is not started (HOST-24).
    generation: u64,
}

struct Shared {
    cascade: Cascade,
    worlds: Mutex<HashMap<String, Arc<WorldDetail>>>,
    queue: Mutex<Queue>,
    wake: Condvar,
    version: AtomicU64,
    tick: AtomicU64,
    solved: AtomicU64,
    loaded: AtomicU64,
    last_batch_ms: AtomicU64,
    /// Persistent patch cache (desktop: files in the app cache directory).
    store: RwLock<Option<Arc<dyn PatchStore>>>,
    /// Serialises solving (the desktop thread and `drain`/`step` callers), so a level is
    /// never started before its parents are inserted.
    solving: Mutex<()>,
    /// Bumped when queued or active work is dropped (`clear_queue`, `release_world`): a
    /// solve in progress polls it and stops instead of finishing patches nobody wants.
    interrupts: AtomicU64,
    /// High-detail regions, oldest first.
    regions: Mutex<Vec<Region>>,
    next_region: AtomicU64,
}

/// Background detail-erosion solver and patch cache shared by every world.
pub struct DetailService {
    shared: Arc<Shared>,
}

impl Default for DetailService {
    fn default() -> Self {
        Self::with_cascade(detail_view::cascade())
    }
}

impl DetailService {
    /// A service over another cascade with the product's levels (tests and benchmarks use
    /// small patches); the product uses [`DetailService::default`].
    pub fn with_cascade(cascade: Cascade) -> Self {
        assert!(
            cascade.levels.len() > REGION_LEVEL,
            "the cascade needs the region level"
        );
        Self {
            shared: Arc::new(Shared {
                cascade,
                worlds: Mutex::default(),
                queue: Mutex::default(),
                wake: Condvar::new(),
                version: AtomicU64::new(0),
                tick: AtomicU64::new(0),
                solved: AtomicU64::new(0),
                loaded: AtomicU64::new(0),
                last_batch_ms: AtomicU64::new(0),
                store: RwLock::new(None),
                solving: Mutex::new(()),
                interrupts: AtomicU64::new(0),
                regions: Mutex::default(),
                next_region: AtomicU64::new(1),
            }),
        }
    }
}

/// Bytes one patch of `level` holds once solved (height, area, direction per cell).
fn patch_bytes(cascade: &Cascade, level: usize) -> usize {
    let prm = &cascade.levels[level];
    let n = (prm.patch + 2 * prm.margin) as usize;
    n * n * 9
}

/// Points sampling a tile on a `k × k` grid (corners included).
fn tile_grid(z: u8, x: u32, y: u32, k: u32) -> Vec<Vec3> {
    let mut v = Vec::with_capacity((k * k) as usize);
    for j in 0..k {
        let lat = worldcore::tile::tile_y_to_lat(f64::from(y) + f64::from(j) / f64::from(k - 1), z);
        for i in 0..k {
            let lon =
                worldcore::tile::tile_x_to_lon(f64::from(x) + f64::from(i) / f64::from(k - 1), z);
            v.push(math::from_lat_lon(lat, lon));
        }
    }
    v
}

impl DetailService {
    /// Cascade level for tiles at zoom `z` of `world` (`None` = plain tiles).
    pub fn level_for_zoom(world: &World, z: u8) -> Option<usize> {
        detail_view::level_for_pixel_km(detail_view::tile_pixel_km(world.radius_km(), z), MAX_LEVEL)
    }

    fn world_detail(&self, id: &str, world: &Arc<World>) -> Arc<WorldDetail> {
        let same = |wd: &WorldDetail| std::ptr::eq(wd.world.as_ptr(), Arc::as_ptr(world));
        if let Some(wd) = self
            .shared
            .worlds
            .lck()
            .get(id)
            .filter(|wd| same(wd))
            .cloned()
        {
            wd.used.store(self.tick(), Ordering::Relaxed);
            return wd;
        }
        // The whole-mesh coarse fields are built without the global lock (HOST-25), so
        // other worlds' tiles keep rendering; racing builders agree and the first wins.
        let cache = CascadeCache::for_world(world, &self.shared.cascade);
        let fresh = Arc::new(WorldDetail {
            cache: RwLock::new(cache),
            stamps: Mutex::default(),
            world: Arc::downgrade(world),
            baked: false.into(),
            coarse: OnceLock::new(),
            key: OnceLock::new(),
            used: AtomicU64::new(0),
        });
        let mut m = self.shared.worlds.lck();
        let wd = match m.get(id) {
            Some(wd) if same(wd) => wd.clone(),
            // New, or a stale entry of an earlier world under this id.
            _ => {
                m.insert(id.to_string(), fresh.clone());
                fresh
            }
        };
        drop(m);
        wd.used.store(self.tick(), Ordering::Relaxed);
        wd
    }

    /// Drops a world's detail state (patches, coarse fields) and its queued work.
    pub fn release_world(&self, id: &str) {
        let removed = self.shared.worlds.lck().remove(id);
        let mut q = self.shared.queue.lck();
        q.jobs.retain(|j| j.world_id != id);
        q.bake.retain(|j| j.world_id != id);
        q.queued.retain(|(w, _, _)| w != id);
        q.regions.retain(|j| j.world_id != id);
        if q.parked.as_ref().is_some_and(|a| a.job.world_id == id) {
            q.parked = None;
        }
        if q.active.as_ref().is_some_and(|a| a.job.world_id == id) {
            q.active = None;
            self.shared.interrupts.fetch_add(1, Ordering::Relaxed);
        }
        drop(q);
        self.shared
            .regions
            .lck()
            .retain(|r| r.status.world_id != id);
        drop(removed);
    }

    fn tick(&self) -> u64 {
        self.shared.tick.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Sets (or removes) the persistent patch cache. Solved patches are written to it and
    /// read back instead of solving (see [`crate::patchcache`]).
    pub fn set_store(&self, store: Option<Arc<dyn PatchStore>>) {
        *self.shared.store.wr() = store;
    }

    fn store(&self) -> Option<Arc<dyn PatchStore>> {
        self.shared.store.rd().clone()
    }

    fn world_key(wd: &WorldDetail, world: &World, cascade: &Cascade) -> u64 {
        if let Some(&k) = wd.key.get() {
            return k;
        }
        let _ = wd.key.set(patchcache::world_key(world, &cascade.levels[0]));
        *wd.key.get().expect("just set")
    }

    fn load_patch(
        store: &dyn PatchStore,
        world_key: u64,
        level: usize,
        prm: &worldcore::detail::DetailParams,
        id: PatchId,
    ) -> Option<Patch> {
        let key = patchcache::patch_key(world_key, level, prm, id);
        let bytes = store.load(&key)?;
        patchcache::decode(&bytes, patchcache::key_hash(&key), id)
    }

    /// Reads a job's own patches from the persistent cache before planning it, so stored
    /// patches do not pull in their (unneeded) parents.
    fn preload(&self, wd: &WorldDetail, world: &World, job: &Job) {
        let Some(store) = self.store() else { return };
        let prm = &self.shared.cascade.levels[job.level];
        let ids: Vec<PatchId> = {
            let c = wd.cache.rd();
            patches_at(world, prm, &job.points)
                .into_iter()
                .filter(|id| !c.sets[job.level].contains_key(id))
                .collect()
        };
        if ids.is_empty() {
            return;
        }
        let wk = Self::world_key(wd, world, &self.shared.cascade);
        let got: Vec<Patch> = ids
            .iter()
            .filter_map(|&id| Self::load_patch(store.as_ref(), wk, job.level, prm, id))
            .collect();
        if got.is_empty() {
            return;
        }
        self.shared
            .loaded
            .fetch_add(got.len() as u64, Ordering::Relaxed);
        let now = self.tick();
        let mut c = wd.cache.wr();
        let mut st = wd.stamps.lck();
        for p in got {
            st.insert((job.level, p.id), now);
            c.sets[job.level].insert(p.id, p);
        }
        drop((c, st));
        self.shared.version.fetch_add(1, Ordering::Relaxed);
    }

    /// Coarse river network of a world, indexed for tile queries (built once per world).
    fn coarse_rivers(wd: &WorldDetail, world: &World) -> Arc<CoarseRivers> {
        if let Some(c) = wd.coarse.get() {
            return c.clone();
        }
        // Built outside `get_or_init` (it may run parallel work; racing threads agree).
        let trunks = wd
            .cache
            .read()
            .expect("lock")
            .coarse
            .as_ref()
            .map(|c| c.trunks.clone());
        let rivers = match trunks {
            Some(t) => CoarseRivers::with_trunks(world, t),
            None => CoarseRivers::new(world),
        };
        let _ = wd.coarse.set(Arc::new(rivers));
        wd.coarse.get().expect("just set").clone()
    }

    /// River lines of tile `(z, x, y)` as an MVT tile (layer `rivers`; properties `order`,
    /// `detail`, `river`, `discharge`). With `detail`, at zooms with detail relief, lines
    /// follow the solved patches' valleys (`worldcore::detail_rivers`); missing patches are
    /// queued like raster tiles', and until they land the tile shows the coarse network.
    ///
    /// Zoom offset: MapLibre loads 512-px vector tiles at `floor(m)` for map zoom `m` but
    /// 256-px rasters at `round(m + 1)`, i.e. one or two levels deeper. The cascade level is
    /// that of raster zoom `z + 2` (so lines never run along coarser valleys than the relief
    /// shows; L1 valleys refine L0 ones, so the other way round still sits in the broad
    /// valleys) and the channel threshold that of `z + 1`.
    pub fn render_rivers(
        &self,
        world_id: &str,
        world: &Arc<World>,
        z: u8,
        x: u32,
        y: u32,
        detail: bool,
    ) -> Vec<u8> {
        let wd = self.world_detail(world_id, world);
        let coarse = Self::coarse_rivers(&wd, world);
        let zr = z.saturating_add(1);
        let level = detail
            .then(|| Self::level_for_zoom(world, z.saturating_add(2)))
            .flatten();
        let feats = match level {
            Some(level) => {
                let prm = &self.shared.cascade.levels[level];
                let amin = worldcore::detail_rivers::min_area_km2(zr, prm.res_km);
                let (feats, missing) = {
                    let cache = wd.cache.rd();
                    tile_rivers(
                        world,
                        Some((prm, &cache.sets[level], amin)),
                        &coarse,
                        z,
                        x,
                        y,
                    )
                };
                if !missing.is_empty() {
                    self.enqueue(world_id, world, level, missing);
                    let c = tile_grid(z, x, y, 3)[4];
                    self.bake_once(world_id, world, &wd, c);
                }
                feats
            }
            None => tile_rivers(world, None, &coarse, z, x, y).0,
        };
        let lines: Vec<LineFeature> = feats
            .into_iter()
            .map(|f| LineFeature {
                lonlat: f.lonlat,
                props: vec![
                    ("order", Value::Int(i64::from(f.order))),
                    ("detail", Value::Bool(f.detail)),
                    ("river", Value::Int(f.river.map_or(-1, i64::from))),
                    ("discharge", Value::Float(f64::from(f.discharge).round())),
                ],
            })
            .collect();
        crate::mvt::encode_lines("rivers", z, x, y, &lines)
    }

    /// Renders a tile with detail erosion where available; queues missing patches.
    /// Returns `None` when the zoom is too coarse or the layer does not use elevation.
    #[allow(clippy::too_many_arguments)]
    pub fn render_tile(
        &self,
        world_id: &str,
        world: &Arc<World>,
        layer: Layer,
        z: u8,
        x: u32,
        y: u32,
        size: u32,
    ) -> Option<Vec<u8>> {
        if !layer.uses_elevation() {
            return None;
        }
        let level = Self::level_for_zoom(world, z)?;
        let want = detail_view::level_for_pixel_km(
            detail_view::tile_pixel_km(world.radius_km(), z),
            REGION_LEVEL,
        )
        .unwrap_or(level);
        let wd = self.world_detail(world_id, world);
        let prm = &self.shared.cascade.levels[level];
        let (rgba, missing) = {
            let cache = wd.cache.rd();
            let base = PatchSource::new(prm, cache.sets.get(level));
            // Inside high-detail regions: the finest region level the zoom calls for.
            let finer = (level + 1..=want)
                .rev()
                .find(|&l| cache.sets.get(l).is_some_and(|s| !s.is_empty()));
            match finer {
                Some(f) => {
                    let src =
                        RegionSource::new(base, &self.shared.cascade.levels[f], &cache.sets[f]);
                    let rgba = render::render_tile_with(world, layer, z, x, y, size, Some(&src));
                    (rgba, src.take_missing())
                }
                None => {
                    let rgba = render::render_tile_with(world, layer, z, x, y, size, Some(&base));
                    (rgba, base.take_missing())
                }
            }
        };
        // Mark the patches under this tile (and their parents' area) as recently used.
        let now = self.tick();
        {
            let grid = tile_grid(z, x, y, 5);
            let mut st = wd.stamps.lck();
            for (lvl, prm) in self
                .shared
                .cascade
                .levels
                .iter()
                .enumerate()
                .take(level + 1)
            {
                for id in patches_at(world, prm, &grid) {
                    st.insert((lvl, id), now);
                }
            }
        }
        if !missing.is_empty() {
            self.enqueue(world_id, world, level, missing);
            let c = tile_grid(z, x, y, 3)[4];
            self.bake_once(world_id, world, &wd, c);
        }
        Some(rgba)
    }

    fn enqueue(
        &self,
        world_id: &str,
        world: &Arc<World>,
        level: usize,
        missing: BTreeMap<PatchId, Vec3>,
    ) {
        let mut q = self.shared.queue.lck();
        let mut ids = Vec::new();
        let mut points = Vec::new();
        for (id, p) in missing {
            if q.queued.insert((world_id.to_string(), level, id)) {
                ids.push(id);
                points.push(p);
            }
        }
        if ids.is_empty() {
            return;
        }
        q.jobs.push(Job {
            world_id: world_id.to_string(),
            world: Arc::downgrade(world),
            level,
            points,
            ids,
            region: None,
        });
        if q.jobs.len() > MAX_JOBS {
            let old = q.jobs.remove(0);
            for id in old.ids {
                q.queued.remove(&(old.world_id.clone(), old.level, id));
            }
        }
        self.start_worker(&mut q);
        self.shared.wake.notify_one();
    }

    /// On a world's first deep zoom, queues (low priority) the 4 km level over rugged
    /// land within ~1500 km of that tile, so panning around finds its coarse level ready.
    fn bake_once(&self, world_id: &str, world: &Arc<World>, wd: &WorldDetail, centre: Vec3) {
        if wd.baked.swap(true, Ordering::Relaxed) {
            return;
        }
        let relief = world.relief();
        let max_angle = 1500.0 / world.radius_km();
        let points: Vec<Vec3> = (0..world.mesh.len())
            .filter(|&c| {
                world.elevation[c] > 50.0
                    && f64::from(relief[c]) >= render::DETAIL_RELIEF_M.0
                    && math::angle(world.mesh.points[c], centre) <= max_angle
            })
            .map(|c| world.mesh.points[c])
            .collect();
        if points.is_empty() {
            return;
        }
        let mut q = self.shared.queue.lck();
        q.bake.push(Job {
            world_id: world_id.to_string(),
            world: Arc::downgrade(world),
            level: 0,
            points,
            ids: Vec::new(),
            region: None,
        });
        self.start_worker(&mut q);
        self.shared.wake.notify_one();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start_worker(&self, q: &mut Queue) {
        if q.worker {
            return;
        }
        q.worker = true;
        let shared = Arc::downgrade(&self.shared);
        let threads = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).max(1))
            .unwrap_or(2);
        let _ = std::thread::Builder::new()
            .name("detail-erosion".into())
            .spawn(move || {
                let pool = rayon::ThreadPoolBuilder::new()
                    .num_threads(threads)
                    .thread_name(|i| format!("detail-{i}"))
                    .build()
                    .ok();
                loop {
                    let Some(s) = shared.upgrade() else { return };
                    let svc = DetailService { shared: s };
                    // A panicking solve must not kill the worker (HOST-05): drop the job
                    // and keep serving the queue.
                    let did = match crate::sync::catch("detail worker", || match &pool {
                        Some(p) => p.install(|| svc.step_batch(usize::MAX)),
                        None => svc.step_batch(usize::MAX),
                    }) {
                        Ok(did) => did,
                        Err(e) => {
                            eprintln!("{e}");
                            svc.drop_active();
                            true
                        }
                    };
                    if !did {
                        let q = svc.shared.queue.lck();
                        if q.jobs.is_empty()
                            && q.bake.is_empty()
                            && q.regions.is_empty()
                            && q.parked.is_none()
                            && q.active.is_none()
                        {
                            // Wake on new work; re-check periodically so a dropped
                            // service lets the thread exit.
                            let _ = svc
                                .shared
                                .wake
                                .wait_timeout(q, std::time::Duration::from_secs(2));
                        }
                    }
                }
            });
    }

    #[cfg(target_arch = "wasm32")]
    fn start_worker(&self, _q: &mut Queue) {}

    /// Solves up to one patch (web worker idle loop). Returns whether work remains.
    pub fn step(&self) -> bool {
        self.step_interruptible(&|| false)
    }

    /// One unit of web work: starting the next job (persistent-cache reads and planning)
    /// or solving one patch. The solve gives up as soon as `stop` returns true (UI2-11: the
    /// page has posted a call), and the patch goes back to the front of the plan.
    /// Returns whether work remains.
    pub fn step_interruptible(&self, stop: &(dyn Fn() -> bool + Sync)) -> bool {
        self.step_batch_with(1, true, true, stop);
        self.status().pending > 0
    }

    /// Solves up to `max` patches of the current level of the active job (starting the
    /// next job if none). Returns false when there was nothing to do.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn step_batch(&self, max: usize) -> bool {
        self.step_batch_with(max, true, false, &|| false)
    }

    /// With `plan_alone`, starting a job is a step of its own (no patch is solved in it).
    fn step_batch_with(
        &self,
        max: usize,
        prefetch: bool,
        plan_alone: bool,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> bool {
        let _solving = self.shared.solving.lck();
        let interrupts = self.shared.interrupts.load(Ordering::Relaxed);
        // Pick the work under the queue lock; solve without it.
        let (wd, world, level, ids, region) = {
            let mut q = self.shared.queue.lck();
            loop {
                // Tile jobs go first: a region being solved waits between batches.
                if !q.jobs.is_empty()
                    && q.parked.is_none()
                    && q.active.as_ref().is_some_and(|a| a.job.region.is_some())
                {
                    q.parked = q.active.take();
                }
                if q.active.is_none() && q.jobs.is_empty() && q.parked.is_some() {
                    q.active = q.parked.take();
                }
                if q.active.is_none() {
                    let next = q
                        .jobs
                        .pop()
                        .or_else(|| (!q.regions.is_empty()).then(|| q.regions.remove(0)))
                        .or_else(|| if prefetch { q.bake.pop() } else { None });
                    let Some(job) = next else {
                        return false;
                    };
                    let Some(world) = job.world.upgrade() else {
                        Self::finish(&mut q, &job);
                        continue;
                    };
                    let wd = self.world_detail(&job.world_id, &world);
                    // Disk reads and planning without the queue lock (tile requests keep
                    // enqueueing meanwhile).
                    let generation = q.generation;
                    drop(q);
                    self.preload(&wd, &world, &job);
                    let plan = {
                        let c = wd.cache.rd();
                        plan_cascade(&world, &self.shared.cascade, job.level, &job.points, &c)
                    };
                    let left = plan.iter().map(Vec::len).sum();
                    if let Some(id) = job.region {
                        self.region_started(id, left);
                    }
                    q = self.shared.queue.lck();
                    let released = !self
                        .shared
                        .worlds
                        .lck()
                        .get(&job.world_id)
                        .is_some_and(|cur| Arc::ptr_eq(cur, &wd));
                    if q.generation != generation || released {
                        // Cleared meanwhile (detail turned off) or the world was released.
                        // A region job only stops with its world (or `remove_region`).
                        Self::finish(&mut q, &job);
                        if job.region.is_some() && !released {
                            q.regions.insert(0, job);
                        }
                        continue;
                    }
                    if job.region.is_some_and(|id| !self.region_live(id)) {
                        continue;
                    }
                    q.active = Some(Active {
                        job,
                        plan,
                        level: 0,
                        left,
                    });
                    if plan_alone {
                        return true;
                    }
                }
                let a = q.active.as_mut().expect("active");
                while a.level < a.plan.len() && a.plan[a.level].is_empty() {
                    a.level += 1;
                }
                let world = a.job.world.upgrade();
                if a.level >= a.plan.len() || world.is_none() {
                    let a = q.active.take().expect("active");
                    Self::finish(&mut q, &a.job);
                    if let (Some(id), true) = (a.job.region, world.is_some()) {
                        self.region_ready(id);
                    }
                    continue;
                }
                let world = world.expect("live");
                let max = if a.job.region.is_some() {
                    max.min(rayon::current_num_threads().max(1) * REGION_BATCH_PER_THREAD)
                } else {
                    max
                };
                let take = max.min(a.plan[a.level].len());
                let ids: Vec<PatchId> = a.plan[a.level].drain(..take).collect();
                let level = a.level;
                let region = a.job.region;
                let wd = self.world_detail(&a.job.world_id, &world);
                break (wd, world, level, ids, region);
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = std::time::Instant::now();
        let store = self.store();
        let loaded0 = self.shared.loaded.load(Ordering::Relaxed);
        let wkey = store
            .as_ref()
            .map(|_| Self::world_key(&wd, &world, &self.shared.cascade));
        let dropped = || self.shared.interrupts.load(Ordering::Relaxed) != interrupts;
        let halt = || dropped() || stop();
        let results: Vec<Option<Patch>> = {
            let c = wd.cache.rd();
            let cascade = &self.shared.cascade;
            let prm = &cascade.levels[level];
            let grid = CubeGrid::new(world.radius_km(), prm.res_km);
            let parent = (level > 0).then(|| (&cascade.levels[level - 1], &c.sets[level - 1]));
            let coarse = c.coarse.as_ref().expect("built with the cache");
            ids.par_iter()
                .map(|&id| {
                    if c.sets[level].contains_key(&id) {
                        return None;
                    }
                    if let (Some(s), Some(wk)) = (&store, wkey) {
                        if let Some(p) = Self::load_patch(s.as_ref(), wk, level, prm, id) {
                            self.shared.loaded.fetch_add(1, Ordering::Relaxed);
                            return Some(p);
                        }
                        let p = solve_patch_interruptible(
                            &world, coarse, &grid, prm, parent, id, &halt,
                        )?;
                        let key = patchcache::patch_key(wk, level, prm, id);
                        s.save(&key, &patchcache::encode(&p, patchcache::key_hash(&key)));
                        return Some(p);
                    }
                    solve_patch_interruptible(&world, coarse, &grid, prm, parent, id, &halt)
                })
                .collect()
        };
        let mut unsolved: Vec<PatchId> = Vec::new();
        let mut solved = Vec::with_capacity(results.len());
        {
            let c = wd.cache.rd();
            for (&id, r) in ids.iter().zip(results) {
                match r {
                    Some(p) => solved.push(p),
                    None if !c.sets[level].contains_key(&id) => unsolved.push(id),
                    None => {}
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.shared
            .last_batch_ms
            .store(t0.elapsed().as_millis() as u64, Ordering::Relaxed);
        let n = solved.len();
        let now = self.tick();
        {
            let mut c = wd.cache.wr();
            let mut st = wd.stamps.lck();
            for p in solved {
                st.insert((level, p.id), now);
                c.sets[level].insert(p.id, p);
            }
        }
        // `solve_patch` runs only for patches the store did not have (step calls are serialised).
        let read = self.shared.loaded.load(Ordering::Relaxed) - loaded0;
        self.shared
            .solved
            .fetch_add(n as u64 - read, Ordering::Relaxed);
        let unsolved_count = unsolved.len();
        {
            let mut q = self.shared.queue.lck();
            let done = ids.len() - unsolved_count;
            let regional = region.is_some();
            // The job these patches came from: still active (steps are serialised), or a
            // region job parked by `clear_queue` meanwhile. Unsolved patches go back to the
            // front of its plan, so the next level never starts without them. A job that
            // was dropped is in neither slot.
            let Queue { active, parked, .. } = &mut *q;
            let job = [active.as_mut(), parked.as_mut()]
                .into_iter()
                .flatten()
                .find(|a| {
                    a.level == level
                        && a.job.region == region
                        && (regional || !dropped())
                        && std::ptr::eq(a.job.world.as_ptr(), Arc::as_ptr(&world))
                });
            if let Some(a) = job {
                a.left = a.left.saturating_sub(done);
                if !unsolved.is_empty() {
                    a.plan[level].splice(0..0, unsolved);
                }
            }
        }
        if let Some(id) = region {
            self.region_progress(id, ids.len() - unsolved_count);
        }
        if n > 0 {
            self.shared.version.fetch_add(1, Ordering::Relaxed);
        }
        self.evict();
        true
    }

    /// Abandons the job in progress (after a panic in its solve).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn drop_active(&self) {
        let mut q = self.shared.queue.lck();
        if let Some(a) = q.active.take() {
            Self::finish(&mut q, &a.job);
            if let Some(id) = a.job.region {
                drop(q);
                self.remove_region(id);
            }
        }
    }

    fn finish(q: &mut Queue, job: &Job) {
        for &id in &job.ids {
            q.queued.remove(&(job.world_id.clone(), job.level, id));
        }
    }

    /// Drops caches of discarded worlds, then least-recently-used patches above the cap
    /// (never patches of the job in progress, which its next level may need).
    fn evict(&self) {
        let worlds: Vec<(String, Arc<WorldDetail>)> = {
            let mut m = self.shared.worlds.lck();
            m.retain(|_, wd| wd.world.strong_count() > 0);
            m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
        };
        let mut total: usize = worlds
            .iter()
            .map(|(_, wd)| wd.patch_bytes() + wd.coarse_bytes())
            .sum();
        if total <= CAP_BYTES {
            return;
        }
        let busy = {
            let q = self.shared.queue.lck();
            q.active.as_ref().map(|a| a.job.world_id.clone())
        };
        let pins = self.pins();
        let mut cands: Vec<(u64, usize, usize, PatchId)> = Vec::new();
        for (k, (id, wd)) in worlds.iter().enumerate() {
            let c = wd.cache.rd();
            let st = wd.stamps.lck();
            let pinned = |lvl: usize, pid: &PatchId| {
                pins.get(&(id.clone(), lvl))
                    .is_some_and(|p| p.contains(pid))
            };
            // Keep the active world's coarser levels; its tile level may still go.
            let first = if busy.as_deref() == Some(id.as_str()) {
                MAX_LEVEL
            } else {
                0
            };
            for (lvl, set) in c.sets.iter().enumerate().skip(first) {
                for pid in set.keys().filter(|pid| !pinned(lvl, pid)) {
                    cands.push((st.get(&(lvl, *pid)).copied().unwrap_or(0), k, lvl, *pid));
                }
            }
        }
        // Oldest first; among equals, finer levels first.
        cands.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.2.cmp(&a.2)).then(a.3.cmp(&b.3)));
        for (_, k, lvl, pid) in cands {
            if total <= CAP_BYTES {
                break;
            }
            let wd = &worlds[k].1;
            let removed = wd.cache.wr().sets[lvl].remove(&pid);
            if let Some(p) = removed {
                total = total.saturating_sub(p.bytes());
                wd.stamps.lck().remove(&(lvl, pid));
            }
        }
        if total <= CAP_BYTES {
            return;
        }
        // Still over: the coarse fields of idle worlds go too (rebuilt on their next deep
        // tile), least recently used first.
        let mut idle: Vec<(u64, &String, &Arc<WorldDetail>)> = worlds
            .iter()
            .filter(|(id, _)| busy.as_deref() != Some(id.as_str()))
            .map(|(id, wd)| (wd.used.load(Ordering::Relaxed), id, wd))
            .collect();
        idle.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(b.1)));
        let mut m = self.shared.worlds.lck();
        for (_, id, wd) in idle {
            if total <= CAP_BYTES {
                break;
            }
            if m.get(id).is_some_and(|cur| Arc::ptr_eq(cur, wd)) {
                m.remove(id);
                total = total.saturating_sub(wd.patch_bytes() + wd.coarse_bytes());
            }
        }
    }

    /// Patches pinned by high-detail regions, by `(world id, level)`: every level while a
    /// region is being solved (its next level needs them), afterwards the levels finer than
    /// tiles solve (nothing else would bring them back).
    fn pins(&self) -> HashMap<(String, usize), BTreeSet<PatchId>> {
        let mut out: HashMap<(String, usize), BTreeSet<PatchId>> = HashMap::new();
        for r in self.shared.regions.lck().iter() {
            let first = if r.status.state == RegionState::Ready {
                MAX_LEVEL + 1
            } else {
                0
            };
            for (lvl, ids) in r.needs.iter().enumerate().skip(first) {
                out.entry((r.status.world_id.clone(), lvl))
                    .or_default()
                    .extend(ids.iter().copied());
            }
        }
        out
    }

    fn region_live(&self, id: u64) -> bool {
        self.shared.regions.lck().iter().any(|r| r.status.id == id)
    }

    fn with_region(&self, id: u64, f: impl FnOnce(&mut RegionStatus)) {
        if let Some(r) = self
            .shared
            .regions
            .lck()
            .iter_mut()
            .find(|r| r.status.id == id)
        {
            f(&mut r.status);
        }
    }

    fn region_started(&self, id: u64, left: usize) {
        self.with_region(id, |r| {
            r.state = RegionState::Solving;
            r.total = r.done + left;
        });
    }

    fn region_progress(&self, id: u64, done: usize) {
        self.with_region(id, |r| r.done = (r.done + done).min(r.total));
    }

    fn region_ready(&self, id: u64) {
        self.with_region(id, |r| {
            r.state = RegionState::Ready;
            r.done = r.total;
        });
        self.shared.version.fetch_add(1, Ordering::Relaxed);
    }

    /// Every patch per level that a region over `bbox` needs, and the sample points that
    /// find its finest patches.
    fn region_needs(&self, world: &World, bbox: GeoBox) -> (Vec<Vec3>, Vec<Vec<PatchId>>) {
        let cascade = &self.shared.cascade;
        let prm = &cascade.levels[REGION_LEVEL];
        // Every few finest cells: far closer than a patch's blend band.
        let points = bbox.cover_points(prm.res_km * f64::from(prm.blend) / 4.0, world.radius_km());
        let plan = plan_cascade(
            world,
            cascade,
            REGION_LEVEL,
            &points,
            &CascadeCache::default(),
        );
        (points, plan)
    }

    /// What generating a high-detail region over `bounds` (`[west, south, east, north]`
    /// degrees) would take, or why it is refused.
    pub fn plan_region(&self, world_id: &str, world: &Arc<World>, bounds: [f64; 4]) -> RegionPlan {
        let bbox = GeoBox::from_bounds(bounds);
        let (w, h) = bbox.size_km(world.radius_km());
        let cascade = &self.shared.cascade;
        let res_m = cascade.levels[REGION_LEVEL].res_km * 1000.0;
        let mut plan = RegionPlan {
            width_km: w,
            height_km: h,
            max_km: REGION_MAX_KM,
            res_m,
            patches: vec![0; REGION_LEVEL + 1],
            cached: 0,
            estimate_seconds: 0.0,
            bytes: 0,
            refused: None,
        };
        if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
            plan.refused = Some("The area is empty.".into());
            return plan;
        }
        if w.max(h) > REGION_MAX_KM {
            plan.refused = Some(format!(
                "The area is {:.0} km across; high detail covers at most {REGION_MAX_KM:.0} km. Zoom in further.",
                w.max(h)
            ));
            return plan;
        }
        let (_, needs) = self.region_needs(world, bbox);
        let wd = self.world_detail(world_id, world);
        let store = self.store();
        let wkey = store.as_ref().map(|_| Self::world_key(&wd, world, cascade));
        let c = wd.cache.rd();
        let mut seconds = 0.0;
        for (lvl, ids) in needs.iter().enumerate() {
            let prm = &cascade.levels[lvl];
            for &id in ids {
                let stored = || match (&store, wkey) {
                    (Some(s), Some(k)) => s.contains(&patchcache::patch_key(k, lvl, prm, id)),
                    _ => false,
                };
                if c.sets[lvl].contains_key(&id) || stored() {
                    plan.cached += 1;
                } else {
                    plan.patches[lvl] += 1;
                    seconds += PATCH_SECONDS[lvl.min(PATCH_SECONDS.len() - 1)];
                }
            }
        }
        drop(c);
        let threads = if cfg!(target_arch = "wasm32") {
            1.0 / WASM_SLOWDOWN
        } else {
            std::thread::available_parallelism()
                .map(|n| (n.get() / 2).max(1))
                .unwrap_or(2) as f64
        };
        // Levels run one after another, so a level with fewer patches than threads idles some.
        plan.estimate_seconds = seconds
            / threads
                .min(needs.iter().map(Vec::len).max().unwrap_or(1) as f64)
                .max(1.0 / WASM_SLOWDOWN);
        plan.bytes = needs[REGION_LEVEL].len() * patch_bytes(cascade, REGION_LEVEL);
        let held = self.region_bytes();
        if held + plan.bytes > REGION_CAP_BYTES {
            plan.refused = Some(format!(
                "High-detail regions would hold {} MB (at most {} MB). Remove a region first.",
                (held + plan.bytes) >> 20,
                REGION_CAP_BYTES >> 20
            ));
        }
        plan
    }

    /// Memory the existing regions' own finest patches hold (bytes).
    fn region_bytes(&self) -> usize {
        let per = patch_bytes(&self.shared.cascade, REGION_LEVEL);
        let regions = self.shared.regions.lck();
        let mut ids: BTreeSet<(&str, PatchId)> = BTreeSet::new();
        for r in regions.iter() {
            for &id in &r.needs[REGION_LEVEL] {
                ids.insert((r.status.world_id.as_str(), id));
            }
        }
        ids.len() * per
    }

    /// Queues a high-detail region over `bounds` (`[west, south, east, north]` degrees):
    /// every patch of the region level whose blend window reaches into the box, plus the
    /// coarser patches they depend on. Values are those of the global cascade; the box only
    /// chooses which patches are solved.
    pub fn generate_region(
        &self,
        world_id: &str,
        world: &Arc<World>,
        bounds: [f64; 4],
    ) -> Result<RegionStatus, String> {
        let plan = self.plan_region(world_id, world, bounds);
        if let Some(why) = plan.refused {
            return Err(why);
        }
        let bbox = GeoBox::from_bounds(bounds);
        let (points, needs) = self.region_needs(world, bbox);
        let id = self.shared.next_region.fetch_add(1, Ordering::Relaxed);
        let status = RegionStatus {
            id,
            world_id: world_id.to_string(),
            bounds,
            res_m: plan.res_m,
            state: RegionState::Queued,
            total: plan.patches.iter().sum(),
            done: 0,
        };
        let removed: Vec<u64> = {
            let mut regions = self.shared.regions.lck();
            regions.push(Region {
                status: status.clone(),
                needs: needs.into_iter().map(|v| v.into_iter().collect()).collect(),
            });
            let extra = regions.len().saturating_sub(MAX_REGIONS);
            regions.iter().take(extra).map(|r| r.status.id).collect()
        };
        for old in removed {
            self.remove_region(old);
        }
        let mut q = self.shared.queue.lck();
        q.regions.push(Job {
            world_id: world_id.to_string(),
            world: Arc::downgrade(world),
            level: REGION_LEVEL,
            points,
            ids: Vec::new(),
            region: Some(id),
        });
        self.start_worker(&mut q);
        self.shared.wake.notify_one();
        Ok(status)
    }

    /// Cancels (if still solving) and removes a high-detail region. Its finest patches are
    /// dropped unless another region uses them; coarser ones stay cached like any other.
    pub fn remove_region(&self, id: u64) -> bool {
        let removed = {
            let mut regions = self.shared.regions.lck();
            let before = regions.len();
            regions.retain(|r| r.status.id != id);
            regions.len() != before
        };
        {
            let mut q = self.shared.queue.lck();
            q.regions.retain(|j| j.region != Some(id));
            if q.parked.as_ref().is_some_and(|a| a.job.region == Some(id)) {
                q.parked = None;
            }
            if q.active.as_ref().is_some_and(|a| a.job.region == Some(id)) {
                q.active = None;
                self.shared.interrupts.fetch_add(1, Ordering::Relaxed);
            }
        }
        self.prune_regions();
        if removed {
            self.shared.version.fetch_add(1, Ordering::Relaxed);
        }
        removed
    }

    /// Drops patches finer than tiles solve that no region needs any more.
    fn prune_regions(&self) {
        let pins = self.pins();
        let worlds: Vec<(String, Arc<WorldDetail>)> = self
            .shared
            .worlds
            .lck()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (id, wd) in worlds {
            let mut c = wd.cache.wr();
            for lvl in MAX_LEVEL + 1..c.sets.len() {
                let keep = pins.get(&(id.clone(), lvl));
                c.sets[lvl].retain(|pid, _| keep.is_some_and(|k| k.contains(pid)));
            }
        }
    }

    /// Patches held for the high-detail regions of `world_id` (all levels), for exports.
    /// `None` when the world has no region.
    pub fn known_patches(&self, world_id: &str) -> Option<Arc<KnownPatches>> {
        let needs: Vec<BTreeSet<PatchId>> = {
            let regions = self.shared.regions.lck();
            let mut needs: Vec<BTreeSet<PatchId>> = vec![BTreeSet::new(); REGION_LEVEL + 1];
            let mut any = false;
            for r in regions.iter().filter(|r| r.status.world_id == world_id) {
                any = true;
                for (lvl, ids) in r.needs.iter().enumerate() {
                    needs[lvl].extend(ids.iter().copied());
                }
            }
            if !any {
                return None;
            }
            needs
        };
        let wd = self.shared.worlds.lck().get(world_id).cloned()?;
        let c = wd.cache.rd();
        let sets: Vec<PatchSet> = needs
            .iter()
            .enumerate()
            .map(|(lvl, ids)| {
                ids.iter()
                    .filter_map(|id| c.sets.get(lvl)?.get(id).map(|p| (*id, p.clone())))
                    .collect()
            })
            .collect();
        Some(Arc::new(KnownPatches {
            cascade: self.shared.cascade.clone(),
            sets,
        }))
    }

    pub fn status(&self) -> DetailStatus {
        let (patches, bytes) = {
            let m = self.shared.worlds.lck();
            m.values().fold((0, 0), |(n, b), wd| {
                let patches = wd.cache.rd().patches();
                (n + patches, b + wd.patch_bytes() + wd.coarse_bytes())
            })
        };
        let regions: Vec<RegionStatus> = self
            .shared
            .regions
            .lck()
            .iter()
            .map(|r| r.status.clone())
            .collect();
        let queued_regions: usize = regions
            .iter()
            .filter(|r| r.state == RegionState::Queued)
            .map(|r| r.total.max(1))
            .sum();
        let q = self.shared.queue.lck();
        let active_left = q.active.as_ref().map_or(0, |a| a.left);
        let parked_left = q.parked.as_ref().map_or(0, |a| a.left);
        let pending = q.queued.len().max(active_left) + parked_left + q.bake.len() + queued_regions;
        DetailStatus {
            version: self.shared.version.load(Ordering::Relaxed),
            pending,
            patches,
            bytes,
            solved: self.shared.solved.load(Ordering::Relaxed),
            last_batch_ms: self.shared.last_batch_ms.load(Ordering::Relaxed),
            max_level: MAX_LEVEL,
            loaded: self.shared.loaded.load(Ordering::Relaxed),
            regions,
        }
    }

    /// Drops queued tile work (e.g. when the user turns detail off). Cached patches stay,
    /// and high-detail regions keep solving (the user asked for them explicitly).
    pub fn clear_queue(&self) {
        let mut q = self.shared.queue.lck();
        q.jobs.clear();
        q.bake.clear();
        let active = q.active.take();
        q.queued.clear();
        q.generation += 1;
        self.shared.interrupts.fetch_add(1, Ordering::Relaxed);
        match active {
            Some(a) if a.job.region.is_some() && q.parked.is_none() => q.parked = Some(a),
            Some(a) if a.job.region.is_some() => q.regions.insert(0, a.job),
            _ => {}
        }
    }

    /// Solves everything tiles have requested (not the low-priority prefetch), on the
    /// calling thread's pool (tests, benchmarks).
    pub fn drain(&self) {
        while self.step_batch_with(usize::MAX, false, false, &|| false) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use worldcore::config::{Quality, WorldConfig};
    use worldcore::detail::solve_patch;

    fn world() -> Arc<World> {
        let cfg = WorldConfig {
            seed: "detail-cache".into(),
            quality: Quality::Draft,
            ..Default::default()
        };
        Arc::new(worldcore::terrain::noise_world(&cfg))
    }

    /// z6 tile over the most rugged land cell.
    fn rugged_tile(w: &World) -> (u8, u32, u32) {
        let relief = w.relief();
        let c = (0..w.mesh.len())
            .filter(|&c| w.elevation[c] > 300.0)
            .max_by(|&a, &b| relief[a].total_cmp(&relief[b]).then(b.cmp(&a)))
            .expect("land");
        let (lat, lon) = math::to_lat_lon(w.mesh.points[c]);
        let n = 64.0;
        let x = ((lon + 180.0) / 360.0 * n) as u32;
        let lr = lat.to_radians();
        let y = ((1.0 - math::ln(math::tan(lr) + 1.0 / math::cos(lr)) / math::PI) * 0.5 * n) as u32;
        (6, x, y)
    }

    fn patches(svc: &DetailService, id: &str) -> Vec<Patch> {
        let wd = svc.shared.worlds.lck()[id].clone();
        let c = wd.cache.rd();
        c.sets.iter().flat_map(|s| s.values().cloned()).collect()
    }

    fn same(a: &Patch, b: &Patch) -> bool {
        let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        a.id == b.id
            && (a.i0, a.j0, a.nx, a.ny) == (b.i0, b.j0, b.nx, b.ny)
            && bits(&a.height) == bits(&b.height)
            && bits(&a.area_km2) == bits(&b.area_km2)
            && a.stats.lp_error_m.to_bits() == b.stats.lp_error_m.to_bits()
            && a.stats.reroute_frac.to_bits() == b.stats.reroute_frac.to_bits()
    }

    /// Patches written to the persistent cache and read back by a fresh service are
    /// bit-identical to the solved ones, and are loaded instead of solved.
    #[test]
    fn loaded_patches_are_bit_identical() {
        let w = world();
        let (z, x, y) = rugged_tile(&w);
        let dir = std::env::temp_dir().join(format!(
            "terracana-patch-test-{}-{}",
            std::process::id(),
            worldcore::hashing::Fingerprint::default()
                .bytes(b"loaded_patches_are_bit_identical")
                .hex()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let run = || {
            // No background solver: only `drain` (this thread) solves and saves, so every
            // patch is on disk before the second service starts and no prefetch patch
            // lands at a load-dependent moment.
            let svc = DetailService::default();
            svc.shared.queue.lock().expect("lock").worker = true;
            svc.set_store(Some(Arc::new(patchcache::DirStore::new(
                dir.clone(),
                1 << 30,
            ))));
            let a = svc.render_tile("w1", &w, Layer::Elevation, z, x, y, 64);
            svc.drain();
            let b = svc.render_tile("w1", &w, Layer::Elevation, z, x, y, 64);
            (svc.status(), patches(&svc, "w1"), a, b)
        };
        let (s1, p1, _, tile1) = run();
        assert!(!p1.is_empty(), "no patches were needed");
        assert_eq!(s1.loaded, 0);
        let (s2, p2, first2, tile2) = run();
        assert_eq!(
            s2.loaded as usize,
            p1.len(),
            "every patch read back from disk"
        );
        assert_eq!(p1.len(), p2.len());
        for a in &p1 {
            let b = p2
                .iter()
                .find(|b| b.id == a.id && b.nx == a.nx)
                .expect("same patch set");
            assert!(
                same(a, b),
                "patch {:?} differs after a disk round trip",
                a.id
            );
        }
        assert_eq!(tile1, tile2);
        // The second service only missed patches on its first render; with the disk
        // cache it never solved anything.
        assert!(first2.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encode_roundtrip_and_rejects_other_keys() {
        let w = world();
        let cascade = detail_view::cascade();
        let mut prm = cascade.levels[0];
        (prm.patch, prm.margin, prm.blend) = (40, 12, 8);
        prm.solver.iterations = 6;
        let grid = CubeGrid::new(w.radius_km(), prm.res_km);
        let id = PatchId {
            face: 2,
            pi: 3,
            pj: 5,
        };
        let coarse = worldcore::detail::Coarse::new(&w, &prm.relief);
        let p = solve_patch(&w, &coarse, &grid, &prm, None, id);
        let bytes = patchcache::encode(&p, 42);
        let q = patchcache::decode(&bytes, 42, id).expect("decodes");
        assert!(same(&p, &q));
        assert!(patchcache::decode(&bytes, 43, id).is_none());
        let other = PatchId { pi: 4, ..id };
        assert!(patchcache::decode(&bytes, 42, other).is_none());
        let mut bad = bytes.clone();
        let k = bad.len() - 3;
        bad[k] ^= 0x55;
        assert!(patchcache::decode(&bad, 42, id).is_none());
    }

    /// A solve stopped between iterations returns nothing; one never stopped matches
    /// `solve_patch` bit for bit.
    #[test]
    fn interruptible_solve_matches_or_gives_up() {
        let w = world();
        let cascade = detail_view::cascade();
        let mut prm = cascade.levels[0];
        (prm.patch, prm.margin, prm.blend) = (40, 12, 8);
        prm.solver.iterations = 6;
        let grid = CubeGrid::new(w.radius_km(), prm.res_km);
        let id = PatchId {
            face: 1,
            pi: 2,
            pj: 4,
        };
        let coarse = worldcore::detail::Coarse::new(&w, &prm.relief);
        let polls = AtomicUsize::new(0);
        let late_stop = || polls.fetch_add(1, Ordering::Relaxed) >= 3;
        assert!(
            solve_patch_interruptible(&w, &coarse, &grid, &prm, None, id, &late_stop).is_none()
        );
        let full = solve_patch_interruptible(&w, &coarse, &grid, &prm, None, id, &|| false)
            .expect("not stopped");
        assert!(same(
            &full,
            &solve_patch(&w, &coarse, &grid, &prm, None, id)
        ));
    }

    /// Web steps (UI2-11): starting a job is a step of its own, an interrupted solve keeps
    /// its patch queued, and the patches finally solved equal an uninterrupted drain.
    #[test]
    fn interrupted_steps_resume_to_identical_patches() {
        let w = world();
        let (z, x, y) = rugged_tile(&w);
        let quiet = || {
            let svc = DetailService::default();
            svc.shared.queue.lock().expect("lock").worker = true;
            svc
        };
        let reference = quiet();
        reference.render_tile("w1", &w, Layer::Elevation, z, x, y, 64);
        reference.drain();
        let expected = patches(&reference, "w1");
        assert!(!expected.is_empty());

        let svc = quiet();
        svc.render_tile("w1", &w, Layer::Elevation, z, x, y, 64);
        svc.shared.queue.lck().bake.clear();
        let pending = svc.status().pending;
        assert!(svc.step_interruptible(&|| false), "planning step");
        assert_eq!(patches(&svc, "w1").len(), 0, "planning solves nothing");
        assert!(svc.step_interruptible(&|| true));
        assert_eq!(
            patches(&svc, "w1").len(),
            0,
            "an interrupted solve inserts nothing"
        );
        assert!(svc.status().pending >= pending.min(1));
        let polls = AtomicUsize::new(0);
        let flaky = || polls.fetch_add(1, Ordering::Relaxed) % 200 == 7;
        let mut steps = 0;
        while svc.step_interruptible(&flaky) {
            steps += 1;
            assert!(steps < 10_000, "steps never finish");
        }
        let got = patches(&svc, "w1");
        assert_eq!(got.len(), expected.len());
        for a in &expected {
            let b = got
                .iter()
                .find(|b| b.id == a.id && b.nx == a.nx)
                .expect("same patch set");
            assert!(same(a, b), "patch {:?} differs after interruptions", a.id);
        }
    }

    /// Clearing the queue stops a solve in progress instead of finishing it (desktop).
    #[test]
    fn clear_interrupts_the_running_solve() {
        let w = world();
        let (z, x, y) = rugged_tile(&w);
        let svc = DetailService::default();
        svc.shared.queue.lock().expect("lock").worker = true;
        svc.render_tile("w1", &w, Layer::Elevation, z, x, y, 64);
        svc.shared.queue.lck().bake.clear();
        assert!(svc.step_interruptible(&|| false), "planning step");
        let cleared = AtomicUsize::new(0);
        let stop = || {
            if cleared.fetch_add(1, Ordering::Relaxed) == 1 {
                svc.clear_queue();
            }
            false
        };
        svc.step_batch_with(usize::MAX, true, false, &stop);
        assert_eq!(patches(&svc, "w1").len(), 0, "cleared work was finished");
        assert_eq!(svc.status().pending, 0);
    }

    #[test]
    fn river_tiles_are_mvt() {
        let w = world();
        let (z, x, y) = rugged_tile(&w);
        let svc = DetailService::default();
        let t = svc.render_rivers("w1", &w, z, x, y, true);
        // Tile.layers (field 3, length-delimited) named "rivers".
        assert_eq!(t[0], 0x1a);
        assert!(t.windows(6).any(|s| s == b"rivers"));
    }

    /// The product's levels with small patches and few iterations, so whole regions solve
    /// in well under a second. Level selection, planning and blending are the product's.
    fn small_cascade() -> Cascade {
        let mut c = detail_view::cascade();
        for p in &mut c.levels {
            (p.patch, p.margin, p.blend) = (40, 12, 8);
            p.solver.iterations = 6;
        }
        c
    }

    /// A service without its background thread: `drain` solves on this thread.
    fn small_service() -> DetailService {
        let svc = DetailService::with_cascade(small_cascade());
        svc.shared.queue.lck().worker = true;
        svc
    }

    /// `[west, south, east, north]` of a `km` box around the most rugged land cell.
    fn rugged_bounds(w: &World, km: f64, east_km: f64) -> [f64; 4] {
        let relief = w.relief();
        let c = (0..w.mesh.len())
            .filter(|&c| w.elevation[c] > 300.0)
            .max_by(|&a, &b| relief[a].total_cmp(&relief[b]).then(b.cmp(&a)))
            .expect("land");
        let (lat, lon) = math::to_lat_lon(w.mesh.points[c]);
        let shift = east_km / (w.radius_km() * math::cos(lat.to_radians())) * 180.0 / math::PI;
        let b = GeoBox::around(lat, lon + shift, km, w.radius_km());
        [b.lon_min, b.lat_min, b.lon_max, b.lat_max]
    }

    fn level_set(svc: &DetailService, id: &str, level: usize) -> PatchSet {
        let wd = svc.shared.worlds.lck()[id].clone();
        let c = wd.cache.rd();
        c.sets[level].clone()
    }

    fn assert_same_sets(a: &PatchSet, b: &PatchSet, what: &str) -> usize {
        let mut common = 0;
        for (id, p) in a {
            if let Some(q) = b.get(id) {
                assert!(same(p, q), "{what}: patch {id:?} differs");
                common += 1;
            }
        }
        common
    }

    /// A region's patches are those of the global cascade: identical to a direct cascade
    /// solve, to the patches map tiles solve, and whatever other region came first.
    #[test]
    fn region_patches_are_pure_functions_of_the_world() {
        let w = world();
        let bounds = rugged_bounds(&w, 4.0, 0.0);
        let a = small_service();
        let st = a.generate_region("w1", &w, bounds).expect("region");
        assert_eq!(st.state, RegionState::Queued);
        a.drain();
        let status = a.status();
        let r = &status.regions[0];
        assert_eq!(r.state, RegionState::Ready);
        assert!(r.total > 0 && r.done == r.total, "{r:?}");
        let finest = level_set(&a, "w1", REGION_LEVEL);
        assert!(!finest.is_empty());

        let cascade = small_cascade();
        let mut direct = CascadeCache::for_world(&w, &cascade);
        let points = GeoBox::from_bounds(bounds).cover_points(
            cascade.levels[REGION_LEVEL].res_km * f64::from(cascade.levels[REGION_LEVEL].blend)
                / 4.0,
            w.radius_km(),
        );
        worldcore::detail::ensure_cascade(&w, &cascade, REGION_LEVEL, &points, &mut direct);
        assert_eq!(
            finest.keys().collect::<Vec<_>>(),
            direct.sets[REGION_LEVEL].keys().collect::<Vec<_>>()
        );
        for lvl in 0..=REGION_LEVEL {
            let n = assert_same_sets(
                &level_set(&a, "w1", lvl),
                &direct.sets[lvl],
                "region vs direct",
            );
            assert!(n > 0, "level {lvl} has no patch in common");
        }

        // Tiles over the region's centre at the 250 m level solve some of the same patches.
        let b = small_service();
        let mid = math::from_lat_lon(0.5 * (bounds[1] + bounds[3]), 0.5 * (bounds[0] + bounds[2]));
        let (lat, lon) = math::to_lat_lon(mid);
        let z = 10;
        let n = f64::from(1u32 << z);
        let x = ((lon + 180.0) / 360.0 * n) as u32;
        let lr = lat.to_radians();
        let y = ((1.0 - math::ln(math::tan(lr) + 1.0 / math::cos(lr)) / math::PI) * 0.5 * n) as u32;
        assert_eq!(DetailService::level_for_zoom(&w, z), Some(2));
        b.render_tile("w1", &w, Layer::Elevation, z, x, y, 64);
        b.drain();
        assert!(
            level_set(&b, "w1", REGION_LEVEL).is_empty(),
            "tiles never solve the region level"
        );
        let common = assert_same_sets(
            &level_set(&a, "w1", 2),
            &level_set(&b, "w1", 2),
            "region vs tile",
        );
        assert!(common > 0, "no 250 m patch in common");

        // Another, overlapping region first: same patches.
        let c = small_service();
        c.generate_region("w1", &w, rugged_bounds(&w, 4.0, 2.5))
            .expect("first");
        c.drain();
        c.generate_region("w1", &w, bounds).expect("second");
        c.drain();
        let all = level_set(&c, "w1", REGION_LEVEL);
        assert!(all.len() > finest.len());
        assert_eq!(
            assert_same_sets(&finest, &all, "region order"),
            finest.len()
        );
    }

    /// Deep tiles use the region level inside a region and stay continuous across its
    /// edge (a partition-of-unity cross-fade into the 250 m level), and removing the region
    /// returns them to the 250 m tiles.
    #[test]
    fn region_edge_is_continuous_and_tiles_use_it() {
        let w = world();
        let bounds = rugged_bounds(&w, 3.0, 0.0);
        let svc = small_service();
        svc.generate_region("w1", &w, bounds).expect("region");
        svc.drain();
        let cascade = small_cascade();
        let (p2, p3) = (&cascade.levels[2], &cascade.levels[REGION_LEVEL]);
        let box_ = GeoBox::from_bounds(bounds);
        let lat = 0.5 * (box_.lat_min + box_.lat_max);
        // Transect from the box centre eastwards, well past the region's patches.
        let (w_km, _) = box_.size_km(w.radius_km());
        let deg_km = 180.0 / math::PI / (w.radius_km() * math::cos(lat.to_radians()));
        let lon0 = 0.5 * (box_.lon_min + box_.lon_max);
        let along = |km: f64| math::from_lat_lon(lat, lon0 + km * deg_km);
        let span = 0.5 * w_km + 4.0 * f64::from(p3.patch) * p3.res_km;
        let coarse_step = p3.res_km;
        let pts: Vec<Vec3> = (0..=((span / coarse_step * 4.0) as usize))
            .map(|i| along(i as f64 * coarse_step * 0.25))
            .collect();
        // The base level under the whole transect.
        let mut base = CascadeCache::for_world(&w, &cascade);
        worldcore::detail::ensure_cascade(&w, &cascade, 2, &pts, &mut base);
        let finer = level_set(&svc, "w1", REGION_LEVEL);
        let h = |p: Vec3| {
            detail_view::blend_finer(&w, p3, &finer, p, || {
                worldcore::detail::try_sample(&w, p2, &base.sets[2], p)
            })
            .expect("base solved") as f64
        };
        let blended: Vec<f64> = pts.iter().map(|&p| h(p)).collect();
        let partial: Vec<usize> = (0..pts.len())
            .filter(|&i| {
                let (_, m) = worldcore::detail::partial_sample(&w, p3, &finer, pts[i]);
                m > 0.0 && m < 1.0
            })
            .collect();
        assert!(
            !partial.is_empty(),
            "the transect never crosses the region edge"
        );
        assert!(
            worldcore::detail::partial_sample(&w, p3, &finer, pts[0]).1 == 0.0,
            "the box centre is fully covered"
        );
        assert!(
            worldcore::detail::partial_sample(&w, p3, &finer, *pts.last().expect("pts")).1
                >= 1.0 - 1e-9,
            "the transect ends outside the region"
        );
        let differs = partial.iter().any(|&i| {
            let only2 =
                worldcore::detail::try_sample(&w, p2, &base.sets[2], pts[i]).expect("base") as f64;
            (blended[i] - only2).abs() > 1.0
        });
        assert!(
            differs,
            "the region level equals the base level at its edge; the test proves nothing"
        );
        // Lipschitz check over the edge zone: halving the sample spacing twice shrinks the
        // largest step, which a jump (hard switch between levels) would not.
        let lo = partial[0].saturating_sub(8);
        let hi = (partial[partial.len() - 1] + 8).min(pts.len() - 1);
        let max_step = |stride: usize| {
            (lo..hi.saturating_sub(stride))
                .step_by(stride)
                .map(|i| (blended[i + stride] - blended[i]).abs())
                .fold(0.0, f64::max)
        };
        let (s4, s1) = (max_step(4), max_step(1));
        assert!(s4 > 0.0);
        assert!(
            s1 <= 0.6 * s4,
            "step at 1/4 cell {s1:.2} m vs at 1 cell {s4:.2} m: a seam"
        );

        // Across levels: the region level keeps the 250 m level's mean over the box.
        let inside: Vec<Vec3> = box_.cover_points(p3.res_km, w.radius_km());
        let (mut d, mut lo2, mut hi2) = (0.0, f64::MAX, f64::MIN);
        for &p in &inside {
            let b2 = worldcore::detail::try_sample(&w, p2, &base.sets[2], p);
            let Some(b2) = b2.map(f64::from) else {
                continue;
            };
            d += h(p) - b2;
            lo2 = lo2.min(b2);
            hi2 = hi2.max(b2);
        }
        let mean_diff = d / inside.len() as f64;
        assert!(
            mean_diff.abs() <= 0.15 * (hi2 - lo2) + 10.0,
            "mean 62.5 m − 250 m difference {mean_diff:.1} m over a {:.0} m range",
            hi2 - lo2
        );

        // Deep tiles inside the region use it; removing the region restores 250 m tiles.
        let (tlat, tlon) = (lat, lon0);
        let z = 13;
        let n = f64::from(1u32 << z);
        let x = ((tlon + 180.0) / 360.0 * n) as u32;
        let lr = tlat.to_radians();
        let y = ((1.0 - math::ln(math::tan(lr) + 1.0 / math::cos(lr)) / math::PI) * 0.5 * n) as u32;
        let warr = Arc::new(World::clone(&w));
        let render = || {
            let _first = svc.render_tile("w2", &warr, Layer::Elevation, z, x, y, 64);
            svc.drain();
            svc.render_tile("w2", &warr, Layer::Elevation, z, x, y, 64)
                .expect("detail tile")
        };
        svc.generate_region("w2", &warr, bounds).expect("region w2");
        svc.drain();
        let with_region = render();
        let id = svc
            .status()
            .regions
            .iter()
            .find(|r| r.world_id == "w2")
            .expect("w2")
            .id;
        assert!(svc.remove_region(id));
        assert!(
            level_set(&svc, "w2", REGION_LEVEL).is_empty(),
            "region patches dropped"
        );
        let without = render();
        assert_ne!(
            with_region, without,
            "the region level made no difference to the tile"
        );
    }

    /// Exports at ≤ 87.5 m/px take the region level from the host's patches; coarser ones
    /// keep their own level (seeded patches only save solves).
    #[test]
    fn exports_use_region_patches() {
        use worldcore::project::Projection;
        use worldexport::raster::{RasterSpec, with_known_patches};
        let w = world();
        let bounds = rugged_bounds(&w, 3.0, 0.0);
        let svc = small_service();
        assert!(
            svc.known_patches("w1").is_none(),
            "no region, nothing handed to exports"
        );
        svc.generate_region("w1", &w, bounds).expect("region");
        svc.drain();
        let known = svc.known_patches("w1").expect("known");
        assert!(!known.sets[REGION_LEVEL].is_empty());
        let crop = worldexport::raster::crop_from_bounds(Projection::Equirectangular, bounds)
            .expect("crop");
        let fine = RasterSpec::new(Projection::Equirectangular, 128, 128).with_crop(Some(crop));
        let mut spec = fine.clone();
        let km = with_known_patches(Some(known.clone()), || spec.enable_detail(&w));
        assert_eq!(km, Some(0.0625));
        let d = spec.detail.as_ref().expect("detail");
        let cascade = small_cascade();
        let p = spec.point(64.0, 64.0).expect("centre");
        let want = worldcore::detail::try_sample(
            &w,
            &cascade.levels[REGION_LEVEL],
            &known.sets[REGION_LEVEL],
            p,
        );
        assert_eq!(
            worldcore::render::ElevationDetail::eroded(d.0.as_ref(), &w, p).map(f32::to_bits),
            want.map(f32::to_bits)
        );
        let mut coarse = RasterSpec::new(Projection::Equirectangular, 16, 16).with_crop(Some(crop));
        let km = with_known_patches(Some(known), || coarse.enable_detail(&w));
        assert_eq!(km, Some(0.25), "{:?}", coarse.pixel_km(&w));
    }
}
