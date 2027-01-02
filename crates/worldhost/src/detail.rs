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

mod areas;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock, Weak};

use rayon::prelude::*;
use serde::Serialize;
use worldcore::detail::{
    Cascade, CascadeCache, CubeGrid, GeoBox, Patch, PatchId, PatchSet, cover::DetailCover,
    patches_at, plan_for_ids, solve_patch_interruptible,
};
use worldcore::detail_rivers::{CoarseRivers, grid_tile_rivers};
use worldcore::detail_view::{self, KnownPatches, PatchSource, RegionSource};
use worldcore::math::{self, Vec3};
use worldcore::render::{self, Layer};
use worldcore::tile::TileGrid;
use worldcore::world::World;

use crate::mvt::{LineFeature, Value};
use crate::patchcache::{self, PatchStore};
use crate::sync::{MutexExt, RwLockExt};

pub use areas::{AreaOption, NearestRugged};
use areas::{Needs, PatchTimes, StoredArea};

/// Finest level served on map tiles (web stops at 1 km: ~34 MB of solver scratch per patch).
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
const WEB_REGION_MAX_KM: f64 = 100.0;
const WEB_REGION_CAP_BYTES: usize = 192 << 20;
/// Longest side (km) of a high-detail region held in memory; larger ones live in the area store
/// ([`areas`]).
pub const REGION_MAX_KM: f64 = if cfg!(target_arch = "wasm32") {
    WEB_REGION_MAX_KM
} else {
    200.0
};
/// Memory held by all high-detail regions' own patches (levels finer than tiles solve).
pub const REGION_CAP_BYTES: usize = if cfg!(target_arch = "wasm32") {
    WEB_REGION_CAP_BYTES
} else {
    640 << 20
};
/// Most regions of open worlds kept at once (generating another is refused until one is
/// removed).
const MAX_REGIONS: usize = 8;
/// Region solves go in batches of at most this many patches per pool thread, so progress
/// and cancelling stay responsive and tile jobs can run between batches.
const REGION_BATCH_PER_THREAD: usize = 1;
/// Single-core solve time (s) of one patch per level (measured with the `region_bench`
/// example; see the design note), for the time estimate shown before generating.
const PATCH_SECONDS: [f64; 4] = [2.4, 5.0, 5.5, 5.5];
/// Slow-down of the wasm build against native code, for the web estimate (a 95 × 50 km
/// region took 17 s per patch in the web build against 5.5–6.7 s native on the same machine).
const WASM_SLOWDOWN: f64 = 2.8;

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
    /// Solving failed (`RegionStatus::error` says why); nothing is pinned or exported.
    Failed,
    /// Solving stopped, by the user or for lack of space (`RegionStatus::error`); solved
    /// patches are kept.
    Paused,
    /// Stored for a world that is not open (`RegionStatus::world_id` is empty).
    Saved,
    /// Solved by another engine version: its patches are gone, and it has to be generated again.
    Outdated,
}

/// One high-detail region (`EngineAPI.detailStatus().regions`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionStatus {
    pub id: u64,
    pub world_id: String,
    /// `[west, south, east, north]` degrees, as requested.
    pub bounds: [f64; 4],
    /// Finest level and resolution (m) solved inside the region.
    pub level: usize,
    pub res_m: f64,
    pub state: RegionState,
    /// Patches to solve (all levels), and how many are done.
    pub total: usize,
    pub done: usize,
    /// Why solving failed (state `Failed`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// What an unfinished region waits for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting: Option<String>,
    /// What the world of a stored region is recognized by (its seed and time).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_label: Option<String>,
    /// How much of the box's relief detail erosion reshapes ([`RegionPlan::benefit`]).
    pub benefit: f64,
    /// Ground size (km) on the region's world, as [`RegionPlan`] gives it.
    pub width_km: f64,
    pub height_km: f64,
    /// Whether its patches live in the area store, and the bytes it holds there or in memory.
    pub stored: bool,
    pub stored_bytes: u64,
}

/// What generating a region would take (`EngineAPI.detailRegionPlan`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionPlan {
    pub width_km: f64,
    pub height_km: f64,
    /// The suggested (or requested) level and its resolution (m); the fields below are this
    /// level's.
    pub level: usize,
    pub res_m: f64,
    /// Patches still to solve per level (coarsest first), and patches already held.
    pub patches: Vec<usize>,
    pub cached: usize,
    /// Rough wall time (s) on this host.
    pub estimate_seconds: f64,
    /// Memory the region adds to all regions' patches (every level, patches other regions
    /// already hold counted once) (bytes), or what it takes in the area store when `stored`.
    pub bytes: usize,
    pub stored: bool,
    /// How much of the box's relief detail erosion reshapes, 0–1: the mean detail-erosion
    /// weight ([`render::detail_gate`]) over the box. At 0 the plan is refused.
    pub benefit: f64,
    /// Every resolution, coarsest first.
    pub options: Vec<AreaOption>,
    /// Detail erosion would change nothing in the box, and the closest place where it would.
    pub flat: bool,
    pub nearest: Option<NearestRugged>,
    /// Why the region cannot be generated (`None` = it can).
    pub refused: Option<String>,
}

struct Region {
    status: RegionStatus,
    world: Weak<World>,
    /// Every patch the region needs per level (whether or not already held): pinned
    /// against eviction while the region exists (all levels while it is being solved,
    /// levels finer than tiles afterwards), and handed to exports.
    needs: Vec<BTreeSet<PatchId>>,
    /// Whether the region is being solved again after losing patches: if that solve ends
    /// without them too, the region fails instead of queueing once more.
    retried: bool,
    /// Where its patches are, for areas too large for the patch cache.
    stored: Option<StoredArea>,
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
    /// Where detail erosion changes the surface, for planning large areas.
    cover: OnceLock<Arc<DetailCover>>,
}

impl WorldDetail {
    /// Bytes of solved patches.
    fn patch_bytes(&self) -> usize {
        let c = self.cache.rd();
        c.sets
            .iter()
            .flat_map(|s| s.values())
            .map(|p| p.bytes())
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
        coarse + rivers + self.cover.get().map_or(0, |c| c.bytes())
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

/// What a job is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum JobKind {
    Tiles,
    Region,
    /// Low priority ([`Queue::bake`]).
    Prefetch,
}

impl Job {
    fn kind(&self) -> JobKind {
        match self.region {
            Some(_) => JobKind::Region,
            None if self.ids.is_empty() => JobKind::Prefetch,
            None => JobKind::Tiles,
        }
    }
}

/// A job being worked through level by level.
struct Active {
    job: Job,
    plan: Vec<Vec<PatchId>>,
    level: usize,
    /// Patches of the plan not yet solved.
    left: usize,
}

impl Active {
    fn is(&self, kind: JobKind) -> bool {
        self.job.kind() == kind
    }
}

#[derive(Default)]
struct Queue {
    jobs: Vec<Job>,
    /// Low priority: the 4 km level over a world's mountains, baked after the first deep
    /// zoom so later requests only solve finer levels.
    bake: Vec<Job>,
    queued: BTreeSet<(String, usize, PatchId)>,
    active: Option<Active>,
    /// High-detail region jobs, oldest first (in turns with tile jobs, before the prefetch).
    regions: Vec<Job>,
    /// The tile or region job set aside while the other kind has its turn.
    parked: Option<Active>,
    /// The prefetch job set aside while there is other work.
    resting: Option<Active>,
    /// The last batch was for tiles, so a waiting region has the next one.
    region_turn: bool,
    /// Desktop: the background solver thread is running (the web has none).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    worker: bool,
    /// Bumped by `clear_queue`, so a job popped before a clear is not started (HOST-24).
    generation: u64,
}

impl Queue {
    fn slots(&self) -> impl Iterator<Item = &Active> {
        [&self.active, &self.parked, &self.resting]
            .into_iter()
            .flatten()
    }

    /// Patches left of the jobs of a kind that were started.
    fn left(&self, kind: JobKind) -> usize {
        self.slots().filter(|a| a.is(kind)).map(|a| a.left).sum()
    }

    fn has(&self, kind: JobKind) -> bool {
        let waiting = match kind {
            JobKind::Tiles => &self.jobs,
            JobKind::Region => &self.regions,
            JobKind::Prefetch => &self.bake,
        };
        !waiting.is_empty() || self.slots().any(|a| a.is(kind))
    }

    /// Drops the started jobs that `gone` picks. Returns whether one was being solved.
    fn drop_started(&mut self, gone: impl Fn(&Job) -> bool) -> bool {
        for slot in [&mut self.parked, &mut self.resting] {
            slot.take_if(|a| gone(&a.job));
        }
        self.active.take_if(|a| gone(&a.job)).is_some()
    }

    /// What an unfinished region waits for, in the user's words.
    fn why_waiting(&self, region: &RegionStatus) -> Option<String> {
        let unfinished = matches!(region.state, RegionState::Queued | RegionState::Solving);
        let first = self
            .slots()
            .find_map(|a| a.job.region)
            .or_else(|| self.regions.first()?.region);
        if !unfinished {
            None
        } else if first.is_some_and(|id| id != region.id) {
            Some("Waits for another area to finish.".into())
        } else if self.has(JobKind::Tiles) {
            Some("Takes turns with the map you are looking at, so it takes longer.".into())
        } else {
            None
        }
    }

    /// Tiles and regions take turns, so the map stays quick and an area the user asked for
    /// still gets on; the prefetch waits for both.
    fn turn(&self) -> JobKind {
        match (self.has(JobKind::Tiles), self.has(JobKind::Region)) {
            (true, true) if self.region_turn => JobKind::Region,
            (true, _) => JobKind::Tiles,
            (false, true) => JobKind::Region,
            (false, false) => JobKind::Prefetch,
        }
    }

    /// Makes the started job whose turn it is the active one. At most one job of each kind is
    /// started, so each has its own slot.
    fn give_turn(&mut self) {
        let turn = self.turn();
        let started = [self.active.take(), self.parked.take(), self.resting.take()];
        for job in started.into_iter().flatten() {
            let slot = match job.job.kind() {
                kind if kind == turn => &mut self.active,
                JobKind::Prefetch => &mut self.resting,
                JobKind::Tiles | JobKind::Region => &mut self.parked,
            };
            *slot = Some(job);
        }
    }

    /// Takes the next waiting job of the kind whose turn it is.
    fn next_job(&mut self, prefetch: bool) -> Option<Job> {
        match self.turn() {
            JobKind::Tiles => self.jobs.pop(),
            JobKind::Region => (!self.regions.is_empty()).then(|| self.regions.remove(0)),
            JobKind::Prefetch => prefetch.then(|| self.bake.pop()).flatten(),
        }
    }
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
    /// Budget for patches no region pins ([`CAP_BYTES`]), and for every patch regions pin
    /// ([`REGION_CAP_BYTES`]); tests lower them.
    patch_cap: AtomicUsize,
    region_cap: AtomicUsize,
    /// Finest level tiles solve themselves ([`MAX_LEVEL`]; tests lower it to the web's).
    max_level: AtomicUsize,
    times: Mutex<PatchTimes>,
    clock: OnceLock<fn() -> f64>,
    #[cfg(not(target_arch = "wasm32"))]
    started: std::time::Instant,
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
                patch_cap: AtomicUsize::new(CAP_BYTES),
                region_cap: AtomicUsize::new(REGION_CAP_BYTES),
                max_level: AtomicUsize::new(MAX_LEVEL),
                times: Mutex::default(),
                clock: OnceLock::new(),
                #[cfg(not(target_arch = "wasm32"))]
                started: std::time::Instant::now(),
            }),
        }
    }
}

/// Bytes one patch of `level` holds once solved (height, drainage areas, direction per cell).
fn patch_bytes(cascade: &Cascade, level: usize) -> usize {
    let prm = &cascade.levels[level];
    let n = (prm.patch + 2 * prm.margin) as usize;
    n * n * 9
}

/// Points sampling a tile on a `k × k` grid (corners included).
fn tile_grid(grid: TileGrid, z: u8, x: u32, y: u32, k: u32) -> Vec<Vec3> {
    let mut v = Vec::with_capacity((k * k) as usize);
    for j in 0..k {
        let lat = grid.row_lat(f64::from(y) + f64::from(j) / f64::from(k - 1), z);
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
    pub fn level_for_zoom(&self, world: &World, z: u8) -> Option<usize> {
        detail_view::level_for_pixel_km(
            detail_view::tile_pixel_km(world.radius_km(), z),
            self.max_level(),
        )
    }

    fn max_level(&self) -> usize {
        self.shared.max_level.load(Ordering::Relaxed)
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
            cover: OnceLock::new(),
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
        self.detach_world(id);
        self.drop_world(id);
        self.shared
            .regions
            .lck()
            .retain(|r| r.status.world_id != id);
    }

    /// Drops a world unloaded to free memory, like [`DetailService::release_world`], but
    /// keeps its high-detail regions listed as failed with the reason, so the user sees what
    /// was lost. Returns how many regions were ready or solving.
    pub fn unload_world(&self, id: &str) -> usize {
        self.detach_world(id);
        let mut lost = 0;
        for r in self
            .shared
            .regions
            .lck()
            .iter_mut()
            .filter(|r| r.status.world_id == id)
        {
            if r.status.state != RegionState::Failed {
                lost += 1;
            }
            r.status.state = RegionState::Failed;
            r.status.error = Some(
                "Dropped: the world was unloaded to free memory. Open it again and generate \
                 this area again."
                    .into(),
            );
            r.needs = Vec::new();
        }
        // Marked failed before the world's jobs go, so a batch that ends meanwhile keeps them.
        self.drop_world(id);
        if lost > 0 {
            eprintln!("Unloaded world {id} and dropped its {lost} high-detail regions.");
            self.shared.version.fetch_add(1, Ordering::Relaxed);
        }
        lost
    }

    /// Lists a ready region over `bounds` without solving anything (tests of the host).
    #[cfg(test)]
    pub(crate) fn add_ready_region(&self, world_id: &str, world: &Arc<World>, bounds: [f64; 4]) {
        let mut regions = self.shared.regions.lck();
        let id = regions.iter().map(|r| r.status.id).max().unwrap_or(0) + 1;
        regions.push(Region {
            status: RegionStatus {
                id,
                world_id: world_id.to_string(),
                bounds,
                level: REGION_LEVEL,
                res_m: 62.5,
                state: RegionState::Ready,
                total: 0,
                done: 0,
                error: None,
                waiting: None,
                world_label: None,
                benefit: 1.0,
                width_km: 0.0,
                height_km: 0.0,
                stored: false,
                stored_bytes: 0,
            },
            world: Arc::downgrade(world),
            needs: Vec::new(),
            retried: false,
            stored: None,
        });
    }

    /// Drops the caches of a world id that is being replaced by a new world (reopened or
    /// finished again), like [`DetailService::release_world`], but keeps its failed regions
    /// listed, so the user can still see them and generate them again.
    pub fn replace_world(&self, id: &str) {
        self.detach_world(id);
        self.drop_world(id);
        self.shared
            .regions
            .lck()
            .retain(|r| r.status.world_id != id || r.status.state == RegionState::Failed);
    }

    /// Whether a world has high-detail regions that are ready or still solving.
    pub fn has_regions(&self, id: &str) -> bool {
        self.shared
            .regions
            .lck()
            .iter()
            .any(|r| r.status.world_id == id && r.status.state != RegionState::Failed)
    }

    fn drop_world(&self, id: &str) {
        let removed = self.shared.worlds.lck().remove(id);
        let mut q = self.shared.queue.lck();
        q.jobs.retain(|j| j.world_id != id);
        q.bake.retain(|j| j.world_id != id);
        q.queued.retain(|(w, _, _)| w != id);
        q.regions.retain(|j| j.world_id != id);
        if q.drop_started(|job| job.world_id == id) {
            self.shared.interrupts.fetch_add(1, Ordering::Relaxed);
        }
        drop(q);
        drop(removed);
    }

    fn tick(&self) -> u64 {
        self.shared.tick.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Sets (or removes) the persistent patch cache. Solved patches are written to it and
    /// read back instead of solving (see [`crate::patchcache`]). Areas an earlier session
    /// saved in it are listed again.
    pub fn set_store(&self, store: Option<Arc<dyn PatchStore>>) {
        *self.shared.store.wr() = store;
        self.load_saved_areas();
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

    /// The patches of a job's own level: a region's (planned once, see
    /// [`DetailService::region_needs`]), or those under a tile job's points.
    fn job_ids(&self, world: &World, job: &Job) -> Vec<PatchId> {
        match job.region {
            Some(id) => self
                .shared
                .regions
                .lck()
                .iter()
                .find(|r| r.status.id == id)
                .and_then(|r| r.needs.get(job.level))
                .map(|ids| ids.iter().copied().collect())
                .unwrap_or_default(),
            None => patches_at(world, &self.shared.cascade.levels[job.level], &job.points),
        }
    }

    /// Reads a job's own patches from the persistent cache before planning it, so stored
    /// patches do not pull in their (unneeded) parents.
    fn preload(&self, wd: &WorldDetail, world: &World, job: &Job) {
        let Some(store) = self.store_for(&job.world_id) else {
            return;
        };
        let prm = &self.shared.cascade.levels[job.level];
        let ids: Vec<PatchId> = {
            let wanted = self.job_ids(world, job);
            let c = wd.cache.rd();
            wanted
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
            c.sets[job.level].insert(p.id, Arc::new(p));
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
        self.render_grid_rivers(world_id, world, TileGrid::Globe, z, x, y, detail)
    }

    /// [`Self::render_rivers`] for a tile of either grid.
    #[allow(clippy::too_many_arguments)]
    pub fn render_grid_rivers(
        &self,
        world_id: &str,
        world: &Arc<World>,
        tiles: TileGrid,
        z: u8,
        x: u32,
        y: u32,
        detail: bool,
    ) -> Vec<u8> {
        let wd = self.world_detail(world_id, world);
        let coarse = Self::coarse_rivers(&wd, world);
        let zr = z.saturating_add(1);
        let level = detail
            .then(|| self.level_for_zoom(world, z.saturating_add(2)))
            .flatten();
        let feats = match level {
            Some(level) => {
                let prm = &self.shared.cascade.levels[level];
                let amin = worldcore::detail_rivers::min_area_km2(zr, prm.res_km);
                let (feats, missing) = {
                    let cache = wd.cache.rd();
                    grid_tile_rivers(
                        world,
                        Some((prm, &cache.sets[level], amin)),
                        &coarse,
                        tiles,
                        z,
                        x,
                        y,
                    )
                };
                if !missing.is_empty() {
                    self.enqueue(world_id, world, level, missing);
                    let c = tile_grid(tiles, z, x, y, 3)[4];
                    self.bake_once(world_id, world, &wd, c);
                }
                feats
            }
            None => grid_tile_rivers(world, None, &coarse, tiles, z, x, y).0,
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
        crate::mvt::encode_lines("rivers", tiles, z, x, y, &lines)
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
        self.render_grid_tile(world_id, world, TileGrid::Globe, layer, z, x, y, size)
    }

    /// [`Self::render_tile`] for a tile of either grid.
    #[allow(clippy::too_many_arguments)]
    pub fn render_grid_tile(
        &self,
        world_id: &str,
        world: &Arc<World>,
        tiles: TileGrid,
        layer: Layer,
        z: u8,
        x: u32,
        y: u32,
        size: u32,
    ) -> Option<Vec<u8>> {
        if !layer.uses_elevation() {
            return None;
        }
        let level = self.level_for_zoom(world, z)?;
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
            // Inside high-detail regions: every region level the zoom calls for, finest
            // first, each falling back to the next where its patches end.
            let finer: Vec<detail_view::FinerLevel<'_>> = (level + 1..=want)
                .rev()
                .filter_map(|l| {
                    let set = cache.sets.get(l).filter(|s| !s.is_empty())?;
                    Some((&self.shared.cascade.levels[l], set))
                })
                .collect();
            if finer.is_empty() {
                let rgba =
                    render::render_grid_tile(world, tiles, layer, z, x, y, size, Some(&base));
                (rgba, base.take_missing())
            } else {
                let src = RegionSource::new(base, finer);
                let rgba = render::render_grid_tile(world, tiles, layer, z, x, y, size, Some(&src));
                (rgba, src.take_missing())
            }
        };
        // Mark the patches under this tile (and their parents' area) as recently used.
        let now = self.tick();
        {
            let grid = tile_grid(tiles, z, x, y, 5);
            let mut st = wd.stamps.lck();
            for (lvl, prm) in self.shared.cascade.levels.iter().enumerate().take(want + 1) {
                for id in patches_at(world, prm, &grid) {
                    st.insert((lvl, id), now);
                }
            }
        }
        if !missing.is_empty() {
            self.enqueue(world_id, world, level, missing);
            let c = tile_grid(tiles, z, x, y, 3)[4];
            self.bake_once(world_id, world, &wd, c);
        }
        for finer in level + 1..=want {
            let points = tile_grid(tiles, z, x, y, 9);
            let wanted = self.stored_patches_at(world_id, world, &wd, finer, &points);
            if !wanted.is_empty() {
                self.enqueue(world_id, world, finer, wanted);
            }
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
    /// and high land within ~1500 km of that tile, so panning around finds its coarse level ready.
    fn bake_once(&self, world_id: &str, world: &Arc<World>, wd: &WorldDetail, centre: Vec3) {
        if wd.baked.swap(true, Ordering::Relaxed) {
            return;
        }
        let relief = world.relief();
        let max_angle = 1500.0 / world.radius_km();
        let points: Vec<Vec3> = (0..world.mesh.len())
            .filter(|&c| {
                world.elevation[c] > 50.0
                    && world.erodible_relief(f64::from(relief[c]), world.elevation[c])
                        >= render::DETAIL_RELIEF_M.0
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
                            svc.drop_active(&e);
                            true
                        }
                    };
                    if !did {
                        let q = svc.shared.queue.lck();
                        if q.jobs.is_empty()
                            && q.bake.is_empty()
                            && q.regions.is_empty()
                            && q.slots().next().is_none()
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
        let (wd, world, level, ids, region, world_id, top) = {
            let mut q = self.shared.queue.lck();
            loop {
                q.give_turn();
                if q.active.is_none() {
                    let Some(job) = q.next_job(prefetch) else {
                        return false;
                    };
                    let Some(world) = job.world.upgrade() else {
                        Self::finish(&mut q, &job);
                        if let Some(id) = job.region {
                            drop(q);
                            self.remove_orphan_region(id);
                            q = self.shared.queue.lck();
                        }
                        continue;
                    };
                    if job.region.is_some_and(|id| !self.region_live(id)) {
                        continue;
                    }
                    let wd = self.world_detail(&job.world_id, &world);
                    // Disk reads and planning without the queue lock (tile requests keep
                    // enqueueing meanwhile).
                    let generation = q.generation;
                    drop(q);
                    // A panic here is outside the active slot the worker's handler clears, so
                    // the job's region is failed here.
                    let area = job.region.and_then(|id| self.stored_area(id));
                    let planned = crate::sync::catch("detail planning", || {
                        if let (Some(_), Some(id)) = (&area, job.region) {
                            return self.plan_stored(&world, &wd, id);
                        }
                        self.preload(&wd, &world, &job);
                        let ids = self.job_ids(&world, &job);
                        let c = wd.cache.rd();
                        plan_for_ids(&world, &self.shared.cascade, job.level, ids, &c)
                    });
                    let plan = match planned {
                        Ok(plan) => plan,
                        Err(error) => {
                            eprintln!("{error}");
                            q = self.shared.queue.lck();
                            Self::finish(&mut q, &job);
                            if let Some(id) = job.region {
                                drop(q);
                                self.region_failed(id, &error);
                                q = self.shared.queue.lck();
                            }
                            continue;
                        }
                    };
                    let left = plan.iter().map(Vec::len).sum();
                    q = self.shared.queue.lck();
                    let released = !self
                        .shared
                        .worlds
                        .lck()
                        .get(&job.world_id)
                        .is_some_and(|cur| Arc::ptr_eq(cur, &wd));
                    if released {
                        Self::finish(&mut q, &job);
                        if let Some(id) = job.region {
                            drop(q);
                            self.remove_orphan_region(id);
                            q = self.shared.queue.lck();
                        }
                        continue;
                    }
                    if let Some(id) = job.region {
                        // Paused or removed while it was planned; resumed since, it has a new
                        // job.
                        let again = q.regions.iter().any(|j| j.region == job.region);
                        if again || !self.region_live(id) {
                            drop(q);
                            self.prune_regions();
                            q = self.shared.queue.lck();
                            continue;
                        }
                    }
                    if q.generation != generation {
                        // Cleared meanwhile (detail turned off). A region job only stops with
                        // its world, or when the user stops it.
                        Self::finish(&mut q, &job);
                        if job.region.is_some() {
                            q.regions.insert(0, job);
                        }
                        continue;
                    }
                    if let Some(id) = job.region
                        && !self.region_started(id, left)
                    {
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
                    if let Some(id) = a.job.region {
                        drop(q);
                        if world.is_some() {
                            self.region_ready(id);
                        } else {
                            self.remove_orphan_region(id);
                        }
                        q = self.shared.queue.lck();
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
                break (
                    wd,
                    world,
                    level,
                    ids,
                    region,
                    a.job.world_id.clone(),
                    a.job.level,
                );
            }
        };
        let store = self.store_for(&world_id);
        let area = region.and_then(|id| self.stored_area(id));
        let areas = area
            .as_ref()
            .and_then(|_| store.as_ref().and_then(|s| s.areas()));
        if let (Some(id), Some(area), Some(areas)) = (region, &area, areas) {
            let batch_bytes = (ids.len() * patch_bytes(&self.shared.cascade, level)) as u64;
            if areas.room() < batch_bytes {
                self.pause_for_space(id, areas.persists());
                return true;
            }
            if level > 0 && !self.load_parents(&world, &wd, area.world_key, level, &ids) {
                eprintln!("High-detail region {id} lost files it needs; solving them again.");
                self.unqueue_region(id);
                self.queue_region(id, &world_id, &world, top);
                return true;
            }
        }
        let started = self.now_seconds();
        let loaded0 = self.shared.loaded.load(Ordering::Relaxed);
        let wkey = store
            .as_ref()
            .map(|_| Self::world_key(&wd, &world, &self.shared.cascade));
        let dropped = || self.shared.interrupts.load(Ordering::Relaxed) != interrupts;
        let halt = || dropped() || stop();
        // Solve from a snapshot (shared patches and coarse fields), holding no cache lock, so
        // tiles, status, region removal and eviction never wait for a batch.
        let (have, parent_set, coarse) = {
            let c = wd.cache.rd();
            let have: PatchSet = ids
                .iter()
                .filter_map(|id| Some((*id, c.sets[level].get(id)?.clone())))
                .collect();
            let parent_set = (level > 0).then(|| c.sets[level - 1].clone());
            let coarse = c.coarse.clone().expect("built with the cache");
            (have, parent_set, coarse)
        };
        let full = std::sync::atomic::AtomicBool::new(false);
        let results: Vec<Option<Patch>> = {
            let cascade = &self.shared.cascade;
            let prm = &cascade.levels[level];
            let grid = CubeGrid::new(world.radius_km(), prm.res_km);
            let parent = parent_set
                .as_ref()
                .map(|set| (&cascade.levels[level - 1], set));
            let coarse = coarse.as_ref();
            ids.par_iter()
                .map(|&id| {
                    let keep = |patch: &Patch| {
                        let (Some(s), Some(wk)) = (&store, wkey) else {
                            return;
                        };
                        let key = patchcache::patch_key(wk, level, prm, id);
                        let bytes = patchcache::encode(patch, patchcache::key_hash(&key));
                        match areas {
                            Some(areas) if !areas.keep(&key, &bytes) => {
                                full.store(true, Ordering::Relaxed);
                            }
                            Some(_) => {}
                            None => s.save(&key, &bytes),
                        }
                    };
                    if let Some(patch) = have.get(&id) {
                        if areas.is_some() {
                            keep(patch);
                        }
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
                        keep(&p);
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
        let batch_seconds = self.now_seconds() - started;
        self.shared
            .last_batch_ms
            .store((batch_seconds * 1000.0) as u64, Ordering::Relaxed);
        let n = solved.len();
        let now = self.tick();
        {
            let mut c = wd.cache.wr();
            let mut st = wd.stamps.lck();
            for p in solved {
                st.insert((level, p.id), now);
                c.sets[level].insert(p.id, Arc::new(p));
            }
        }
        // `solve_patch` runs only for patches the store did not have (step calls are serialised).
        let read = self.shared.loaded.load(Ordering::Relaxed) - loaded0;
        self.shared
            .solved
            .fetch_add(n as u64 - read, Ordering::Relaxed);
        let unsolved_count = unsolved.len();
        if batch_seconds > 0.0 && n > 0 && read == 0 && n == ids.len() {
            let busy = rayon::current_num_threads().min(n) as f64;
            self.add_timing(level, batch_seconds * busy / n as f64, n as u32);
        }
        {
            let mut q = self.shared.queue.lck();
            let done = ids.len() - unsolved_count;
            let regional = region.is_some();
            if done > 0 {
                q.region_turn = !regional;
            }
            // The job these patches came from: still active (steps are serialised), unless it
            // was dropped. Unsolved patches go back to the front of its plan, so the next level
            // never starts without them.
            let job = q.active.as_mut().filter(|a| {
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
        if let (true, Some(id), Some(areas)) = (full.into_inner(), region, areas) {
            self.pause_for_space(id, areas.persists());
        }
        if level > self.max_level() {
            // A region removed while this batch solved: its patches go now.
            self.prune_regions();
        }
        if n > 0 {
            self.shared.version.fetch_add(1, Ordering::Relaxed);
        }
        self.evict();
        self.check_regions();
        true
    }

    fn pause_for_space(&self, id: u64, on_disk: bool) {
        let why = if on_disk {
            "The disk is too full to go on. Free some space, then resume; what is solved is kept."
        } else {
            "The memory for detailed areas is full. Remove an area, then resume."
        };
        eprintln!("High-detail region {id} is paused: {why}");
        self.pause_with(id, Some(why.into()));
    }

    /// Seconds on the host's clock, for timing solves (0 until a web host sets one).
    fn now_seconds(&self) -> f64 {
        if let Some(clock) = self.shared.clock.get() {
            return clock();
        }
        #[cfg(not(target_arch = "wasm32"))]
        return self.shared.started.elapsed().as_secs_f64();
        #[cfg(target_arch = "wasm32")]
        0.0
    }

    /// Sets the clock (seconds) on hosts where the standard library has none.
    pub fn set_clock(&self, clock: fn() -> f64) {
        let _ = self.shared.clock.set(clock);
    }

    /// Abandons the job in progress (after a panic in its solve); a region it was solving
    /// is marked failed with `error`, so the user sees why it stopped.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn drop_active(&self, error: &str) {
        let mut q = self.shared.queue.lck();
        if let Some(a) = q.active.take() {
            Self::finish(&mut q, &a.job);
            if let Some(id) = a.job.region {
                drop(q);
                self.region_failed(id, error);
            }
        }
    }

    fn region_failed(&self, id: u64, error: &str) {
        eprintln!("High-detail region {id} failed: {error}");
        self.with_region(id, |r| {
            r.state = RegionState::Failed;
            r.error = Some(format!("Solving failed: {error}"));
        });
        self.prune_regions();
        self.shared.version.fetch_add(1, Ordering::Relaxed);
    }

    fn finish(q: &mut Queue, job: &Job) {
        for &id in &job.ids {
            q.queued.remove(&(job.world_id.clone(), job.level, id));
        }
    }

    /// Drops caches of discarded worlds, then least-recently-used patches above the cap
    /// (never patches of the job in progress, which its next level may need). Patches that
    /// high-detail regions pin have their own budget ([`REGION_CAP_BYTES`], enforced when a
    /// region is planned) and never count towards this cap or get evicted, and a world
    /// with regions is never dropped whole.
    fn evict(&self) {
        let worlds: Vec<(String, Arc<WorldDetail>)> = {
            let mut m = self.shared.worlds.lck();
            m.retain(|_, wd| wd.world.strong_count() > 0);
            m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
        };
        let cap = self.shared.patch_cap.load(Ordering::Relaxed);
        let pins = self.pins();
        let pinned = |id: &str, lvl: usize, pid: &PatchId| {
            pins.get(&(id.to_string(), lvl))
                .is_some_and(|p| p.contains(pid))
        };
        let unpinned_bytes = |id: &str, wd: &WorldDetail| -> usize {
            let c = wd.cache.rd();
            let patches: usize = c
                .sets
                .iter()
                .enumerate()
                .flat_map(|(lvl, set)| set.iter().map(move |(pid, p)| (lvl, pid, p)))
                .filter(|(lvl, pid, _)| !pinned(id, *lvl, pid))
                .map(|(_, _, p)| p.bytes())
                .sum();
            drop(c);
            patches + wd.coarse_bytes()
        };
        let mut total: usize = worlds.iter().map(|(id, wd)| unpinned_bytes(id, wd)).sum();
        if total <= cap {
            return;
        }
        // A stored area reads its parents back from the store, and the prefetch has none, so
        // only tiles and regions in memory need coarser levels kept.
        let (busy, needs_parents): (BTreeSet<String>, BTreeSet<String>) = {
            let q = self.shared.queue.lck();
            let world = |a: &Active| a.job.world_id.clone();
            let needs = |a: &&Active| match a.job.region {
                Some(id) => self.stored_area(id).is_none(),
                None => a.is(JobKind::Tiles),
            };
            (
                q.slots().map(world).collect(),
                q.slots().filter(needs).map(world).collect(),
            )
        };
        let mut cands: Vec<(u64, usize, usize, PatchId)> = Vec::new();
        for (k, (id, wd)) in worlds.iter().enumerate() {
            let c = wd.cache.rd();
            let st = wd.stamps.lck();
            // Keep the active world's coarser levels; its tile level may still go.
            let first = if needs_parents.contains(id) {
                self.max_level()
            } else {
                0
            };
            for (lvl, set) in c.sets.iter().enumerate().skip(first) {
                for pid in set.keys().filter(|pid| !pinned(id, lvl, pid)) {
                    cands.push((st.get(&(lvl, *pid)).copied().unwrap_or(0), k, lvl, *pid));
                }
            }
        }
        // Oldest first; among equals, finer levels first.
        cands.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.2.cmp(&a.2)).then(a.3.cmp(&b.3)));
        for (_, k, lvl, pid) in cands {
            if total <= cap {
                break;
            }
            let wd = &worlds[k].1;
            let removed = wd.cache.wr().sets[lvl].remove(&pid);
            if let Some(p) = removed {
                total = total.saturating_sub(p.bytes());
                wd.stamps.lck().remove(&(lvl, pid));
            }
        }
        if total <= cap {
            return;
        }
        // Still over: the coarse fields of idle worlds without regions go too (rebuilt on
        // their next deep tile), least recently used first.
        let with_regions: BTreeSet<String> = self
            .shared
            .regions
            .lck()
            .iter()
            .map(|r| r.status.world_id.clone())
            .collect();
        let mut idle: Vec<(u64, &String, &Arc<WorldDetail>)> = worlds
            .iter()
            .filter(|(id, _)| !busy.contains(id) && !with_regions.contains(id))
            .map(|(id, wd)| (wd.used.load(Ordering::Relaxed), id, wd))
            .collect();
        idle.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(b.1)));
        let sizes: Vec<usize> = idle
            .iter()
            .map(|(_, id, wd)| unpinned_bytes(id, wd))
            .collect();
        let mut m = self.shared.worlds.lck();
        for ((_, id, wd), size) in idle.into_iter().zip(sizes) {
            if total <= cap {
                break;
            }
            if m.get(id).is_some_and(|cur| Arc::ptr_eq(cur, wd)) {
                m.remove(id);
                total = total.saturating_sub(size);
            }
        }
    }

    /// Patches pinned by high-detail regions, by `(world id, level)`: every level while a
    /// region is being solved (its next level needs them), afterwards the levels finer than
    /// tiles solve (nothing else would bring them back). Failed regions pin nothing.
    fn pins(&self) -> HashMap<(String, usize), BTreeSet<PatchId>> {
        Self::pins_of(&self.shared.regions.lck(), self.max_level())
    }

    fn pins_of(
        regions: &[Region],
        max_level: usize,
    ) -> HashMap<(String, usize), BTreeSet<PatchId>> {
        let mut out: HashMap<(String, usize), BTreeSet<PatchId>> = HashMap::new();
        for r in regions.iter().filter(|r| r.stored.is_none()) {
            let first = match r.status.state {
                RegionState::Failed | RegionState::Saved | RegionState::Outdated => continue,
                RegionState::Ready => (max_level + 1).min(r.status.level),
                RegionState::Queued | RegionState::Solving | RegionState::Paused => 0,
            };
            for (lvl, ids) in r.needs.iter().enumerate().skip(first) {
                out.entry((r.status.world_id.clone(), lvl))
                    .or_default()
                    .extend(ids.iter().copied());
            }
        }
        out
    }

    /// Lowers the memory budgets (tests).
    #[cfg(test)]
    fn set_caps(&self, patches: usize, regions: usize) {
        self.shared.patch_cap.store(patches, Ordering::Relaxed);
        self.shared.region_cap.store(regions, Ordering::Relaxed);
    }

    /// Lowers the finest level tiles solve themselves (tests: the web's on desktop).
    #[cfg(test)]
    fn set_max_level(&self, level: usize) {
        self.shared.max_level.store(level, Ordering::Relaxed);
    }

    fn region_live(&self, id: u64) -> bool {
        self.shared.regions.lck().iter().any(|r| {
            r.status.id == id
                && matches!(
                    r.status.state,
                    RegionState::Queued | RegionState::Solving | RegionState::Ready
                )
        })
    }

    /// Updates a region that has not failed: a failed region (e.g. dropped with its
    /// world) keeps its state and reason whatever a batch still in flight reports.
    fn with_region(&self, id: u64, f: impl FnOnce(&mut RegionStatus)) {
        if let Some(r) = self.shared.regions.lck().iter_mut().find(|r| {
            r.status.id == id
                && !matches!(
                    r.status.state,
                    RegionState::Failed | RegionState::Saved | RegionState::Outdated
                )
        }) {
            f(&mut r.status);
        }
    }

    /// Marks a region as being solved, unless it was stopped. Returns whether it is now.
    fn region_started(&self, id: u64, left: usize) -> bool {
        let mut started = false;
        self.with_region(id, |r| {
            if r.state != RegionState::Paused {
                r.state = RegionState::Solving;
                if r.stored {
                    // Patches whose write failed are left again.
                    r.total = r.total.max(left);
                    r.done = r.total - left;
                } else {
                    r.total = r.done + left;
                }
                started = true;
            }
        });
        started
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
        self.check_regions();
    }

    /// Keeps every region's state true to the cache: a region whose world is gone (or was
    /// replaced under its id) is removed, and a ready region missing any of its pinned
    /// patches is queued again, so `Ready` always means its patches are there.
    fn check_regions(&self) {
        let max_level = self.max_level();
        let mut requeue: Vec<(u64, String, Weak<World>, usize)> = Vec::new();
        let mut gone: Vec<u64> = Vec::new();
        let mut failed: Vec<u64> = Vec::new();
        let worlds = self.shared.worlds.lck().clone();
        {
            let mut regions = self.shared.regions.lck();
            for r in regions.iter_mut() {
                if matches!(
                    r.status.state,
                    RegionState::Failed | RegionState::Saved | RegionState::Outdated
                ) {
                    continue;
                }
                let Some(world) = r.world.upgrade() else {
                    gone.push(r.status.id);
                    continue;
                };
                let wd = worlds
                    .get(&r.status.world_id)
                    .filter(|wd| std::ptr::eq(wd.world.as_ptr(), Arc::as_ptr(&world)));
                if r.status.state != RegionState::Ready {
                    if wd.is_none() && worlds.contains_key(&r.status.world_id) {
                        gone.push(r.status.id);
                    }
                    continue;
                }
                if r.stored.is_some() {
                    continue;
                }
                let first = (max_level + 1).min(r.status.level);
                let complete = wd.is_some_and(|wd| {
                    let c = wd.cache.rd();
                    r.needs
                        .iter()
                        .enumerate()
                        .skip(first)
                        .all(|(lvl, ids)| ids.iter().all(|id| c.sets[lvl].contains_key(id)))
                });
                if complete {
                    r.retried = false;
                    continue;
                }
                if wd.is_none() && worlds.contains_key(&r.status.world_id) {
                    gone.push(r.status.id);
                    continue;
                }
                if r.retried {
                    failed.push(r.status.id);
                    continue;
                }
                eprintln!(
                    "High-detail region {} lost patches; solving it again.",
                    r.status.id
                );
                r.retried = true;
                r.status.state = RegionState::Queued;
                r.status.done = 0;
                requeue.push((
                    r.status.id,
                    r.status.world_id.clone(),
                    r.world.clone(),
                    r.status.level,
                ));
            }
        }
        for id in gone {
            eprintln!("High-detail region {id} belongs to a world that is gone; removing it.");
            self.remove_region(id);
        }
        for id in failed {
            self.region_failed(id, "its patches could not be kept after solving it again");
        }
        if requeue.is_empty() {
            return;
        }
        let jobs: Vec<Job> = requeue
            .into_iter()
            .filter_map(|(id, world_id, weak, level)| {
                weak.upgrade()?;
                Some(Job {
                    world_id,
                    world: weak,
                    level,
                    points: Vec::new(),
                    ids: Vec::new(),
                    region: Some(id),
                })
            })
            .collect();
        let mut q = self.shared.queue.lck();
        for job in jobs {
            if !q.regions.iter().any(|j| j.region == job.region) {
                q.regions.push(job);
            }
        }
        self.start_worker(&mut q);
        self.shared.wake.notify_one();
    }

    /// Sample points that find every finest patch with non-zero weight at any point of the
    /// box. A patch's support is an open rectangle on its cube face, at least a core wide;
    /// a point of the box inside it has a square of side `L` of the support at its corner
    /// (any `L` up to the core), and a lattice of spacing `s` < `L` / 2.5 puts a point in
    /// every such square (cells are at least half the level's resolution). So: the box
    /// every few finest cells (`s₁`), whose squares fit for points more than `4 s₁` inside
    /// it, and every cell (`s₂`) in a band from `4 (s₁ + s₂)` inside the edges to `4 s₂`
    /// outside them, where the squares of points near the edges fit.
    fn region_points(
        world: &World,
        prm: &worldcore::detail::DetailParams,
        bbox: &GeoBox,
    ) -> Vec<Vec3> {
        let radius = world.radius_km();
        let coarse = prm.res_km * f64::from(prm.blend) / 4.0;
        let fine = prm.res_km;
        let inside = 4.0 * (coarse + fine);
        let outside = 4.0 * fine;
        let mut points = bbox.cover_points(coarse, radius);
        let deg_lat = |km: f64| km / radius * 180.0 / math::PI;
        let pole = bbox.lat_min.abs().max(bbox.lat_max.abs()) + deg_lat(outside);
        let deg_lon = |km: f64| deg_lat(km) / math::cos(pole.min(89.0).to_radians());
        let (lat_in, lon_in) = (deg_lat(inside), deg_lon(inside));
        let (lat_out, lon_out) = (deg_lat(outside), deg_lon(outside));
        let outer = GeoBox {
            lat_min: (bbox.lat_min - lat_out).max(-89.95),
            lat_max: (bbox.lat_max + lat_out).min(89.95),
            lon_min: bbox.lon_min - lon_out,
            lon_max: bbox.lon_max + lon_out,
        };
        let strip = |lat_min: f64, lat_max: f64, lon_min: f64, lon_max: f64| GeoBox {
            lat_min,
            lat_max: lat_max.max(lat_min),
            lon_min,
            lon_max: lon_max.max(lon_min),
        };
        for band in [
            strip(
                outer.lat_min,
                (bbox.lat_min + lat_in).min(outer.lat_max),
                outer.lon_min,
                outer.lon_max,
            ),
            strip(
                (bbox.lat_max - lat_in).max(outer.lat_min),
                outer.lat_max,
                outer.lon_min,
                outer.lon_max,
            ),
            strip(
                outer.lat_min,
                outer.lat_max,
                outer.lon_min,
                (bbox.lon_min + lon_in).min(outer.lon_max),
            ),
            strip(
                outer.lat_min,
                outer.lat_max,
                (bbox.lon_max - lon_in).max(outer.lon_min),
                outer.lon_max,
            ),
        ] {
            points.extend(band.cover_points(fine, radius));
        }
        points
    }

    /// Why a region whose relief detail erosion would reshape only `benefit` of is refused
    /// (`None`: it is worth solving).
    fn benefit_refusal(benefit: f64) -> Option<String> {
        (benefit <= 0.0).then(|| {
            format!(
                "None of this area is rugged or high land: detail erosion changes only high land and land \
                 with more than {:.0} m of local relief, so high detail would change nothing here.",
                render::DETAIL_RELIEF_M.0
            )
        })
    }

    /// How much of the box's relief detail erosion reshapes: the mean over a 64 × 64 grid
    /// of the detail-erosion weight ([`render::detail_gate`], 0 on low relief, low land and
    /// water, 1 on fully rugged or high land). Export reports use the same measure
    /// (`worldcore::detail_view::DetailCoverage`).
    fn region_benefit(world: &World, bbox: &GeoBox) -> f64 {
        const N: usize = 64;
        let mut weight = 0.0;
        let mut sampler = render::Sampler::new(world);
        for y in 0..N {
            let lat = bbox.lat_min + (bbox.lat_max - bbox.lat_min) * (y as f64 + 0.5) / N as f64;
            for x in 0..N {
                let lon =
                    bbox.lon_min + (bbox.lon_max - bbox.lon_min) * (x as f64 + 0.5) / N as f64;
                weight += sampler.detail_gate(math::from_lat_lon(lat, lon));
            }
        }
        weight / (N * N) as f64
    }

    /// What generating a high-detail region over `bounds` (`[west, south, east, north]`
    /// degrees) would take at each resolution, or why it is refused.
    pub fn plan_region(&self, world_id: &str, world: &Arc<World>, bounds: [f64; 4]) -> RegionPlan {
        self.plan_with_needs(world_id, world, bounds, None).0
    }

    /// Memory every region's patches (all levels, overlaps counted once) hold, with
    /// `extra` (a new region of `world_id`) added (bytes). Failed and stored regions hold
    /// nothing.
    fn region_bytes(&self, world_id: &str, extra: Option<&[Vec<PatchId>]>) -> usize {
        let cascade = &self.shared.cascade;
        let regions = self.shared.regions.lck();
        let mut ids: BTreeSet<(&str, usize, PatchId)> = BTreeSet::new();
        for r in regions
            .iter()
            .filter(|r| r.status.state != RegionState::Failed && r.stored.is_none())
        {
            for (lvl, set) in r.needs.iter().enumerate() {
                ids.extend(set.iter().map(|&id| (r.status.world_id.as_str(), lvl, id)));
            }
        }
        for (lvl, set) in extra.into_iter().flatten().enumerate() {
            ids.extend(set.iter().map(|&id| (world_id, lvl, id)));
        }
        ids.iter()
            .map(|&(_, lvl, _)| patch_bytes(cascade, lvl))
            .sum()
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
        self.generate_region_at(world_id, world, bounds, None)
    }

    /// [`DetailService::generate_region`] at a given level (`None` = the suggested one).
    pub fn generate_region_at(
        &self,
        world_id: &str,
        world: &Arc<World>,
        bounds: [f64; 4],
        level: Option<usize>,
    ) -> Result<RegionStatus, String> {
        let (plan, needs) = self.plan_with_needs(world_id, world, bounds, level);
        if let Some(why) = plan.refused {
            return Err(why);
        }
        let needs: Needs = needs.expect("accepted plans carry their patches");
        let id = self.shared.next_region.fetch_add(1, Ordering::Relaxed);
        let status = RegionStatus {
            id,
            world_id: world_id.to_string(),
            bounds,
            level: needs.level,
            res_m: plan.res_m,
            state: RegionState::Queued,
            total: plan.patches.iter().sum(),
            done: 0,
            error: None,
            waiting: None,
            world_label: None,
            benefit: plan.benefit,
            width_km: plan.width_km,
            height_km: plan.height_km,
            stored: needs.stored,
            stored_bytes: 0,
        };
        let region = Region {
            status: status.clone(),
            world: Arc::downgrade(world),
            needs: needs
                .patches
                .into_iter()
                .map(|v| v.into_iter().collect())
                .collect(),
            retried: false,
            stored: needs
                .stored
                .then(|| self.new_stored_area(world_id, world))
                .flatten(),
        };
        self.store_area(&region)?;
        {
            let mut regions = self.shared.regions.lck();
            if areas::in_use(&regions) >= MAX_REGIONS {
                drop(regions);
                self.release_area(region.stored.as_ref());
                return Err(format!(
                    "At most {MAX_REGIONS} high-detail areas are kept. Remove one first."
                ));
            }
            regions.push(region);
        }
        self.queue_region(id, world_id, world, status.level);
        Ok(status)
    }

    /// Removes a region whose world is gone, unless it is listed as failed to tell the user
    /// it was lost ([`DetailService::unload_world`]).
    fn remove_orphan_region(&self, id: u64) {
        let reported = self
            .shared
            .regions
            .lck()
            .iter()
            .any(|r| r.status.id == id && r.status.state == RegionState::Failed);
        if !reported {
            self.remove_region(id);
        }
    }

    /// Cancels (if still solving) and removes a high-detail region. Its finest patches are
    /// dropped unless another region uses them; coarser ones stay cached like any other.
    pub fn remove_region(&self, id: u64) -> bool {
        let (removed, stored) = {
            let mut regions = self.shared.regions.lck();
            let before = regions.len();
            let stored = regions
                .iter()
                .find(|r| r.status.id == id)
                .and_then(|r| r.stored.clone());
            regions.retain(|r| r.status.id != id);
            (regions.len() != before, stored)
        };
        self.unqueue_region(id);
        self.release_area(stored.as_ref());
        self.prune_regions();
        if removed {
            self.shared.version.fetch_add(1, Ordering::Relaxed);
        }
        removed
    }

    /// Drops patches finer than tiles solve that no region needs any more. Holds the region
    /// list throughout, so a region added meanwhile never loses patches to an old snapshot.
    fn prune_regions(&self) {
        let regions = self.shared.regions.lck();
        let pins = Self::pins_of(&regions, self.max_level());
        let worlds: Vec<(String, Arc<WorldDetail>)> = self
            .shared
            .worlds
            .lck()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (id, wd) in worlds {
            let mut c = wd.cache.wr();
            for lvl in self.max_level() + 1..c.sets.len() {
                let keep = pins.get(&(id.clone(), lvl));
                let stored = Self::stored_ids(&regions, &id, lvl);
                c.sets[lvl]
                    .retain(|pid, _| keep.is_some_and(|k| k.contains(pid)) || stored.contains(pid));
            }
        }
        drop(regions);
    }

    /// Patches held for the ready high-detail regions of `world_id` (all levels, shared
    /// with the cache, not copied), for exports. Regions still solving contribute nothing,
    /// so an export never mixes a half-solved region into its file. `None` when the world
    /// has no ready region.
    pub fn known_patches(&self, world_id: &str) -> Option<Arc<KnownPatches>> {
        self.check_regions();
        let stored = self.stored_for_exports(world_id);
        let needs: Vec<BTreeSet<PatchId>> = {
            let regions = self.shared.regions.lck();
            let mut needs: Vec<BTreeSet<PatchId>> = vec![BTreeSet::new(); REGION_LEVEL + 1];
            let mut any = false;
            for r in regions
                .iter()
                .filter(|r| r.status.world_id == world_id && r.status.state == RegionState::Ready)
                .filter(|r| r.stored.is_none())
            {
                any = true;
                for (lvl, ids) in r.needs.iter().enumerate() {
                    needs[lvl].extend(ids.iter().copied());
                }
            }
            if !any && stored.is_none() {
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
                    .filter_map(|id| c.sets.get(lvl)?.get(id).map(|p| (*id, Arc::clone(p))))
                    .collect()
            })
            .collect();
        Some(Arc::new(KnownPatches {
            cascade: self.shared.cascade.clone(),
            sets,
            stored,
        }))
    }

    pub fn status(&self) -> DetailStatus {
        self.check_regions();
        let (patches, bytes) = {
            let m = self.shared.worlds.lck();
            m.values().fold((0, 0), |(n, b), wd| {
                let patches = wd.cache.rd().patches();
                (n + patches, b + wd.patch_bytes() + wd.coarse_bytes())
            })
        };
        let mut regions: Vec<RegionStatus> = self
            .shared
            .regions
            .lck()
            .iter()
            .map(|r| RegionStatus {
                stored_bytes: self.held_bytes(r),
                world_label: r.stored.as_ref().map(StoredArea::world_label),
                ..r.status.clone()
            })
            .collect();
        let queued_regions: usize = regions
            .iter()
            .filter(|r| r.state == RegionState::Queued)
            .map(|r| r.total.max(1))
            .sum();
        let q = self.shared.queue.lck();
        for r in &mut regions {
            r.waiting = q.why_waiting(r);
        }
        let pending = q.queued.len().max(q.left(JobKind::Tiles))
            + q.left(JobKind::Region)
            + q.left(JobKind::Prefetch)
            + q.bake.len()
            + queued_regions;
        DetailStatus {
            version: self.shared.version.load(Ordering::Relaxed),
            pending,
            patches,
            bytes,
            solved: self.shared.solved.load(Ordering::Relaxed),
            last_batch_ms: self.shared.last_batch_ms.load(Ordering::Relaxed),
            max_level: self.max_level(),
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
        q.drop_started(|job| job.region.is_none());
        q.queued.clear();
        q.generation += 1;
        self.shared.interrupts.fetch_add(1, Ordering::Relaxed);
    }

    /// Solves everything tiles have requested (not the low-priority prefetch), on the
    /// calling thread's pool (tests, benchmarks).
    pub fn drain(&self) {
        while self.step_batch_with(usize::MAX, false, false, &|| false) {}
    }
}

/// Small cascades, services and worlds shared by the detail and export tests.
#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use worldcore::config::{Quality, WorldConfig};

    pub(crate) fn world() -> Arc<World> {
        let cfg = WorldConfig {
            seed: "detail-cache".into(),
            quality: Quality::Draft,
            ..Default::default()
        };
        Arc::new(worldcore::terrain::noise_world(&cfg))
    }

    /// A world on the High mesh (about 28 km between cells), where sea and flat land lie far
    /// enough from rugged land for patches to be skipped.
    pub(crate) fn fine_world() -> Arc<World> {
        let cfg = WorldConfig {
            seed: "detail-cache".into(),
            quality: Quality::High,
            ..Default::default()
        };
        Arc::new(worldcore::terrain::noise_world(&cfg))
    }

    /// A wide level plateau in lower land: cells nowhere differ enough to open the gate, only
    /// height does.
    pub(crate) fn plateau_world() -> Arc<World> {
        let config = WorldConfig {
            quality: Quality::Draft,
            ..Default::default()
        };
        let mesh = worldcore::terrain::build_mesh(&config);
        let top = math::from_lat_lon(10.0, 30.0);
        let heights: Vec<f32> = mesh
            .points
            .iter()
            .map(|&p| {
                let away = math::smoothstep(0.25, 1.2, math::angle(top, p));
                (3500.0 - 2900.0 * away) as f32
            })
            .collect();
        let geology = worldcore::terrain::noise_geology(&heights);
        let mut world = World::new(config, std::sync::Arc::new(mesh), heights);
        world.geology = Some(geology);
        assert!(world.relief().iter().all(|&relief| relief < 350.0));
        Arc::new(world)
    }

    /// The product's levels with small patches and few iterations, so whole regions solve
    /// in well under a second. Level selection, planning and blending are the product's.
    pub(crate) fn small_cascade() -> Cascade {
        let mut c = detail_view::cascade();
        for p in &mut c.levels {
            (p.patch, p.margin, p.blend) = (40, 12, 8);
            p.solver.iterations = 6;
        }
        c
    }

    /// A service without its background thread: `drain` solves on this thread.
    pub(crate) fn small_service() -> DetailService {
        let svc = DetailService::with_cascade(small_cascade());
        svc.shared.queue.lck().worker = true;
        svc
    }

    /// `[west, south, east, north]` of a `km` box around the most rugged land cell.
    pub(crate) fn rugged_bounds(w: &World, km: f64, east_km: f64) -> [f64; 4] {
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

    /// `[west, south, east, north]` of a `km` box around a point.
    pub(crate) fn box_around(w: &World, p: Vec3, km: f64) -> [f64; 4] {
        let (lat, lon) = math::to_lat_lon(p);
        let b = GeoBox::around(lat, lon, km, w.radius_km());
        [b.lon_min, b.lat_min, b.lon_max, b.lat_max]
    }

    /// The first mesh cell whose own and neighbouring values pass `keep`.
    pub(crate) fn cell_where(w: &World, keep: impl Fn(usize) -> bool) -> Vec3 {
        let m = &w.mesh;
        let c = (0..m.len())
            .find(|&c| {
                keep(c)
                    && m.nbr[m.off[c] as usize..m.off[c + 1] as usize]
                        .iter()
                        .all(|&n| keep(n as usize))
            })
            .expect("a cell like that");
        m.points[c]
    }

    /// `[west, south, east, north]` of a `km` box on a coast below rugged land, where
    /// detail erosion applies to between a fifth and four fifths of the box.
    pub(crate) fn mixed_bounds(w: &World, km: f64) -> [f64; 4] {
        let relief = w.relief();
        let m = &w.mesh;
        for c in 0..m.len() {
            if w.elevation[c] < 400.0 || relief[c] < 800.0 {
                continue;
            }
            for &n in &m.nbr[m.off[c] as usize..m.off[c + 1] as usize] {
                if w.elevation[n as usize] >= 0.0 {
                    continue;
                }
                let (a, b) = (m.points[c], m.points[n as usize]);
                let along =
                    |t: f64| math::normalize(math::add(math::scale(a, 1.0 - t), math::scale(b, t)));
                let Some(k) = (0..=400)
                    .find(|&k| render::detail_gate_at(w, along(f64::from(k) / 400.0)) <= 0.0)
                else {
                    continue;
                };
                let bounds = box_around(w, along(f64::from(k) / 400.0), km);
                let share = DetailService::region_benefit(w, &GeoBox::from_bounds(bounds));
                if (0.2..0.8).contains(&share) {
                    return bounds;
                }
            }
        }
        panic!("no coast below rugged land");
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use worldcore::detail::{patch_weights, solve_patch};

    /// z6 tile over the most rugged land cell.
    fn rugged_tile(w: &World) -> (u8, u32, u32) {
        let relief = w.relief();
        let c = (0..w.mesh.len())
            .filter(|&c| w.elevation[c] > 300.0)
            .max_by(|&a, &b| relief[a].total_cmp(&relief[b]).then(b.cmp(&a)))
            .expect("land");
        let (lat, lon) = math::to_lat_lon(w.mesh.points[c]);
        tile_at(lat, lon, 6)
    }

    /// The Web Mercator tile at zoom `z` holding `lat`, `lon` (degrees).
    fn tile_at(lat: f64, lon: f64, z: u8) -> (u8, u32, u32) {
        let n = f64::from(1u32 << z);
        let x = ((lon + 180.0) / 360.0 * n) as u32;
        let lr = lat.to_radians();
        let y = ((1.0 - math::ln(math::tan(lr) + 1.0 / math::cos(lr)) / math::PI) * 0.5 * n) as u32;
        (z, x, y)
    }

    fn patches(svc: &DetailService, id: &str) -> Vec<Patch> {
        let wd = svc.shared.worlds.lck()[id].clone();
        let c = wd.cache.rd();
        c.sets
            .iter()
            .flat_map(|s| s.values().map(|p| (**p).clone()))
            .collect()
    }

    fn same(a: &Patch, b: &Patch) -> bool {
        let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        a.id == b.id
            && (a.i0, a.j0, a.nx, a.ny) == (b.i0, b.j0, b.nx, b.ny)
            && bits(&a.height) == bits(&b.height)
            && a.areas == b.areas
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

    #[test]
    fn prefetch_covers_level_high_ground() {
        for (height, prefetched) in [(3500.0, true), (600.0, false)] {
            let config = worldcore::config::WorldConfig {
                quality: worldcore::config::Quality::Draft,
                ..Default::default()
            };
            let mesh = worldcore::terrain::build_mesh(&config);
            let heights = vec![height; mesh.len()];
            let world = Arc::new(World::new(config, Arc::new(mesh), heights));
            let service = small_service();
            let detail = service.world_detail("w1", &world);
            let place = world.mesh.points[1000];
            service.bake_once("w1", &world, &detail, place);
            let queue = service.shared.queue.lck();
            let covers = |job: &Job| job.points.contains(&place);
            assert_eq!(queue.bake.iter().any(covers), prefetched, "at {height} m");
        }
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
        for (lvl, set) in direct.sets.iter().enumerate().take(REGION_LEVEL + 1) {
            let n = assert_same_sets(&level_set(&a, "w1", lvl), set, "region vs direct");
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
        assert_eq!(DetailService::default().level_for_zoom(&w, z), Some(2));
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
            detail_view::blend_finer(&w, std::iter::once((p3, &finer)), p, || {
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

    /// Exports at ≤ 87.5 m/px take the region level from the host's patches (shared, not
    /// copied) and report what each raster really contains; coarser ones keep their own
    /// level (seeded patches only save solves).
    #[test]
    fn exports_use_region_patches() {
        use worldcore::project::Projection;
        use worldexport::raster::{DetailShare, RasterSpec, with_known_patches};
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
        let held = level_set(&svc, "w1", REGION_LEVEL);
        let (id, p) = known.sets[REGION_LEVEL].iter().next().expect("patch");
        assert!(
            Arc::ptr_eq(p, &held[id]),
            "patches are shared with the cache"
        );
        let crop = worldexport::raster::crop_from_bounds(Projection::Equirectangular, bounds)
            .expect("crop");
        let fine = RasterSpec::new(Projection::Equirectangular, 128, 128).with_crop(Some(crop));
        let mut spec = fine.clone();
        let (km, report) = with_known_patches(Some(known.clone()), || {
            let km = spec.enable_detail(&w);
            spec.report_detail(&w);
            km
        });
        assert_eq!(km, Some(0.25), "the level the export solves itself");
        let report = report.expect("report");
        assert_eq!(report.km, Some(0.0625), "{report:?}");
        assert_eq!(
            report.levels,
            vec![DetailShare {
                km: Some(0.0625),
                share: 1.0
            }]
        );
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

        // A raster reaching far past the region: both levels, reported as such.
        let wide = [bounds[0] - 0.03, bounds[1], bounds[2] + 0.03, bounds[3]];
        let wide_crop =
            worldexport::raster::crop_from_bounds(Projection::Equirectangular, wide).expect("crop");
        let mut spec =
            RasterSpec::new(Projection::Equirectangular, 256, 128).with_crop(Some(wide_crop));
        assert!(spec.pixel_km(&w).expect("px") < 0.0875);
        let (_, report) = with_known_patches(Some(known.clone()), || {
            spec.enable_detail(&w);
            spec.report_detail(&w);
        });
        let report = report.expect("report");
        assert_eq!(report.km, Some(0.25), "{report:?}");
        assert_eq!(report.levels.len(), 2, "{report:?}");
        assert!(report.levels[0].km == Some(0.0625) && report.levels[0].share > 0.05);

        let mut coarse = RasterSpec::new(Projection::Equirectangular, 16, 16).with_crop(Some(crop));
        let km = with_known_patches(Some(known), || coarse.enable_detail(&w)).0;
        assert_eq!(km, Some(0.25), "{:?}", coarse.pixel_km(&w));
    }

    /// The detail report counts every pixel: a crop whose last few columns (fewer than a
    /// coverage cell, and never on a sparse sample grid) lie outside the region reports them.
    #[test]
    fn export_reports_count_the_last_columns() {
        use worldcore::project::Projection;
        use worldexport::raster::{RasterSpec, with_known_patches};
        let w = world();
        let bounds = rugged_bounds(&w, 3.0, 0.0);
        let svc = small_service();
        svc.generate_region("w1", &w, bounds).expect("region");
        svc.drain();
        let known = svc.known_patches("w1").expect("known");
        let cascade = small_cascade();
        let p3 = &cascade.levels[REGION_LEVEL];
        let covered = |lat: f64, lon: f64| {
            worldcore::detail::partial_sample(
                &w,
                p3,
                &known.sets[REGION_LEVEL],
                math::from_lat_lon(lat, lon),
            )
            .1 <= 1e-9
        };
        let lat = 0.5 * (bounds[1] + bounds[3]);
        let (south, north) = (lat - 0.002, lat + 0.002);
        let west = 0.5 * (bounds[0] + bounds[2]);
        // Where full coverage ends eastwards, on the crop's southern and northern rows.
        let edge = |lat: f64| {
            assert!(covered(lat, west));
            let (mut inside, mut outside) = (west, west + 0.01);
            while covered(lat, outside) {
                (inside, outside) = (outside, outside + 0.01);
            }
            for _ in 0..40 {
                let mid = 0.5 * (inside + outside);
                if covered(lat, mid) {
                    inside = mid
                } else {
                    outside = mid
                }
            }
            inside
        };
        let edge = edge(south).min(edge(north)).min(edge(lat));
        let (width, height) = (1000u32, 16u32);
        let east = west + (edge - west) * f64::from(width) / 996.0;
        let crop = worldexport::raster::crop_from_bounds(
            Projection::Equirectangular,
            [west, south, east, north],
        )
        .expect("crop");
        let mut spec =
            RasterSpec::new(Projection::Equirectangular, width, height).with_crop(Some(crop));
        let (_, report) = with_known_patches(Some(known.clone()), || {
            spec.enable_detail(&w);
            spec.report_detail(&w);
        });
        let report = report.expect("report");
        let mut outside = 0usize;
        for y in 0..height {
            for x in 0..width {
                let p = spec.point(f64::from(x), f64::from(y)).expect("point");
                let full = worldcore::detail::partial_sample(&w, p3, &known.sets[REGION_LEVEL], p)
                    .1
                    <= 1e-9;
                if !full {
                    assert!(x >= 990, "pixel {x},{y} outside the region");
                    outside += 1;
                }
            }
        }
        assert!(
            outside > 0,
            "the crop lies inside the region; the test proves nothing"
        );
        let total = f64::from(width * height);
        assert_eq!(report.levels.len(), 2, "{report:?}");
        assert_eq!(report.km, Some(0.25), "{report:?}");
        assert_eq!(report.levels[0].km, Some(0.0625));
        assert_eq!(
            report.levels[0].share,
            (total - outside as f64) / total,
            "{report:?}"
        );
        assert_eq!(report.levels[1].share, outside as f64 / total, "{report:?}");
    }

    /// A region still solving gives exports nothing (no patchwork of levels in a file), and
    /// the export says it is plain 250 m; once ready, the same export is at 62.5 m.
    #[test]
    fn partly_solved_regions_are_not_exported() {
        use worldcore::project::Projection;
        use worldexport::raster::{RasterSpec, with_known_patches};
        let w = world();
        let bounds = rugged_bounds(&w, 3.0, 0.0);
        let svc = small_service();
        svc.generate_region("w1", &w, bounds).expect("region");
        while level_set(&svc, "w1", REGION_LEVEL).is_empty() {
            assert!(svc.step_batch_with(1, false, false, &|| false));
        }
        let status = svc.status();
        assert_eq!(status.regions[0].state, RegionState::Solving);
        assert!(
            svc.known_patches("w1").is_none(),
            "nothing from a half-solved region"
        );
        let crop = worldexport::raster::crop_from_bounds(Projection::Equirectangular, bounds)
            .expect("crop");
        let mut spec = RasterSpec::new(Projection::Equirectangular, 96, 96).with_crop(Some(crop));
        let (_, report) = with_known_patches(svc.known_patches("w1"), || {
            spec.enable_detail(&w);
            spec.report_detail(&w)
        });
        assert_eq!(report.expect("report").km, Some(0.25));
        svc.drain();
        let (_, report) = with_known_patches(svc.known_patches("w1"), || {
            spec.enable_detail(&w);
            spec.report_detail(&w)
        });
        assert_eq!(report.expect("report").km, Some(0.0625));

        // Cancelled (removed) halfway: nothing is left to export either.
        let other = rugged_bounds(&w, 3.0, 6.0);
        let st = svc.generate_region("w1", &w, other).expect("second");
        assert!(svc.step_batch_with(1, false, false, &|| false));
        assert!(svc.remove_region(st.id));
        let known = svc.known_patches("w1").expect("first region still ready");
        let first = svc.status().regions[0].clone();
        assert_eq!(first.state, RegionState::Ready);
        assert!(known.sets[REGION_LEVEL].len() <= level_set(&svc, "w1", REGION_LEVEL).len());
    }

    /// With a tiny tile-patch budget, the region's pinned patches are never evicted, its
    /// world is never dropped, and solving terminates instead of re-solving evicted patches.
    #[test]
    fn eviction_keeps_pinned_region_patches() {
        let w = world();
        let bounds = rugged_bounds(&w, 3.0, 0.0);
        let svc = small_service();
        svc.set_caps(1, usize::MAX);
        let first = svc.generate_region("w1", &w, bounds).expect("region");
        let mut steps = 0;
        while svc.step_batch_with(usize::MAX, false, false, &|| false) {
            steps += 1;
            assert!(
                steps < 200,
                "solving never ends: evicted patches are solved again"
            );
        }
        let status = svc.status();
        assert_eq!(status.regions[0].state, RegionState::Ready);
        let finest = level_set(&svc, "w1", REGION_LEVEL);
        assert!(!finest.is_empty());

        // Another world's tiles push the cache over the cap: the region stays whole.
        let w2 = Arc::new(World::clone(&w));
        let (z, x, y) = rugged_tile(&w2);
        svc.render_tile("w2", &w2, Layer::Elevation, z, x, y, 64);
        svc.drain();
        // A second region started and cancelled must not drop the first one's world.
        let second = svc
            .generate_region("w1", &w, rugged_bounds(&w, 3.0, 6.0))
            .expect("second");
        assert!(svc.step_batch_with(1, false, false, &|| false));
        assert!(svc.remove_region(second.id));
        svc.evict();
        let status = svc.status();
        assert_eq!(status.regions.len(), 1);
        assert_eq!(status.regions[0].id, first.id);
        assert_eq!(status.regions[0].state, RegionState::Ready);
        assert!(
            svc.shared.worlds.lck().contains_key("w1"),
            "world with a region dropped"
        );
        let known = svc.known_patches("w1").expect("known");
        assert_eq!(
            known.sets[REGION_LEVEL].keys().collect::<Vec<_>>(),
            finest.keys().collect::<Vec<_>>()
        );
        let unpinned: usize = svc
            .shared
            .worlds
            .lck()
            .values()
            .map(|wd| {
                wd.cache.rd().sets[..=MAX_LEVEL]
                    .iter()
                    .map(PatchSet::len)
                    .sum::<usize>()
            })
            .sum();
        assert_eq!(unpinned, 0, "tile patches above the cap are evicted");
    }

    /// A ready region missing a patch (lost by any route) is queued and solved again.
    #[test]
    fn ready_regions_missing_patches_are_solved_again() {
        let w = world();
        let svc = small_service();
        svc.generate_region("w1", &w, rugged_bounds(&w, 3.0, 0.0))
            .expect("region");
        svc.drain();
        let before = level_set(&svc, "w1", REGION_LEVEL);
        let wd = svc.shared.worlds.lck()["w1"].clone();
        let lost = *before.keys().next().expect("patch");
        wd.cache.wr().sets[REGION_LEVEL].remove(&lost);
        assert_eq!(svc.status().regions[0].state, RegionState::Queued);
        assert!(svc.known_patches("w1").is_none());
        svc.drain();
        assert_eq!(svc.status().regions[0].state, RegionState::Ready);
        assert_eq!(level_set(&svc, "w1", REGION_LEVEL).len(), before.len());
    }

    /// Refusals: too large, already covered, over the memory budget (overlap counted
    /// once), and more than the most regions kept. Nothing is evicted to make room.
    #[test]
    fn region_limits_are_refusals() {
        let w = world();
        let svc = small_service();
        let big = rugged_bounds(&w, REGION_MAX_KM * 1.5, 0.0);
        assert_eq!(svc.plan_region("w1", &w, big).refused, None);

        let a = rugged_bounds(&w, 3.0, 0.0);
        let plan_a = svc.plan_region("w1", &w, a);
        assert!(plan_a.refused.is_none());
        svc.generate_region("w1", &w, a).expect("first");
        let inner = rugged_bounds(&w, 1.0, 0.0);
        let dup = svc
            .generate_region("w1", &w, inner)
            .expect_err("inside the first");
        assert!(dup.contains("already being solved"), "{dup}");
        let solved = small_service();
        solved.generate_region("w1", &w, a).expect("first");
        solved.drain();
        let dup = solved
            .generate_region("w1", &w, inner)
            .expect_err("inside a ready area");
        assert!(dup.contains("already has high detail"), "{dup}");
        assert!(
            svc.plan_region("w2", &w, inner).refused.is_none(),
            "other world"
        );

        let overlapping = rugged_bounds(&w, 3.0, 1.5);
        let plan_o = svc.plan_region("w1", &w, overlapping);
        let alone = small_service().plan_region("w1", &w, overlapping);
        assert!(
            plan_o.bytes < alone.bytes,
            "shared patches counted twice: {} vs {}",
            plan_o.bytes,
            alone.bytes
        );

        let held = svc.region_bytes("w1", None);
        svc.set_caps(CAP_BYTES, held + plan_o.bytes);
        assert!(svc.plan_region("w1", &w, overlapping).refused.is_none());
        svc.set_caps(CAP_BYTES, held + plan_o.bytes - 1);
        let over = svc
            .plan_region("w1", &w, overlapping)
            .refused
            .expect("over budget");
        assert!(over.contains("Remove an area first"), "{over}");

        svc.set_caps(CAP_BYTES, usize::MAX);
        for k in 1..MAX_REGIONS {
            svc.generate_region("w1", &w, rugged_bounds(&w, 1.0, 5.0 * k as f64))
                .expect("within the limit");
        }
        let ninth = svc
            .generate_region("w1", &w, rugged_bounds(&w, 1.0, -8.0))
            .expect_err("ninth");
        assert!(ninth.contains("Remove one first"), "{ninth}");
        assert_eq!(svc.status().regions.len(), MAX_REGIONS, "nothing evicted");
    }

    /// The largest region the web offers fits its memory everywhere, beside ice as well, and
    /// patches near ice hold no more than the size check counts.
    #[test]
    fn the_largest_web_region_fits_with_and_without_ice() {
        let mut open = World::clone(&world());
        worldcore::hydro::simulate(&mut open, &worldcore::progress::Ctx::silent()).unwrap();
        let mut iced = open.clone();
        let hydro = iced.hydro.as_mut().unwrap();
        hydro.ground_runoff_mm = hydro.runoff_mm.clone();
        hydro.under_ice = (0..hydro.lake.len()).map(|c| c % 2 == 0).collect();
        let relief = open.relief();
        let sites: Vec<Vec3> = (0..open.mesh.len())
            .filter(|&c| open.elevation[c] > 1000.0 && relief[c] > 600.0)
            .map(|c| open.mesh.points[c])
            .filter(|&p| math::to_lat_lon(p).0.abs() < 70.0)
            .step_by(7)
            .take(40)
            .collect();
        assert_eq!(sites.len(), 40);
        for w in [Arc::new(open), Arc::new(iced)] {
            let svc = DetailService::default();
            svc.set_caps(CAP_BYTES, WEB_REGION_CAP_BYTES);
            for &p in &sites {
                let plan = svc.plan_region("w", &w, box_around(&w, p, 0.999 * WEB_REGION_MAX_KM));
                assert!(plan.refused.is_none(), "{:?}", plan.refused);
                assert!(plan.bytes > 50 << 20, "{} bytes", plan.bytes);
            }
            let small = small_service();
            let bounds = box_around(&w, sites[0], 3.0);
            let counted = small.plan_region("w", &w, bounds).bytes;
            small.generate_region("w", &w, bounds).unwrap();
            small.drain();
            let held: usize = patches(&small, "w").iter().map(Patch::bytes).sum();
            assert_eq!(held, counted);
        }
    }

    /// Patch store for tests: in memory, with a hook run once by the first save of a
    /// patch of a given level (inside a solving batch), and loads that can be made to panic.
    type SaveHook = (usize, Box<dyn FnOnce() + Send>);

    #[derive(Default)]
    struct HookStore {
        files: Mutex<HashMap<String, Vec<u8>>>,
        on_save: Mutex<Option<SaveHook>>,
        panic_on_load: std::sync::atomic::AtomicBool,
    }

    impl HookStore {
        fn on_save(&self, level: usize, hook: impl FnOnce() + Send + 'static) {
            *self.on_save.lck() = Some((level, Box::new(hook)));
        }
    }

    impl PatchStore for HookStore {
        fn load(&self, key: &str) -> Option<Vec<u8>> {
            assert!(
                !self.panic_on_load.load(Ordering::Relaxed),
                "the patch store is unreadable"
            );
            self.files.lck().get(key).cloned()
        }
        fn save(&self, key: &str, bytes: &[u8]) {
            self.files.lck().insert(key.to_string(), bytes.to_vec());
            let hook = {
                let mut hook = self.on_save.lck();
                let due = hook
                    .as_ref()
                    .is_some_and(|(level, _)| key.ends_with(&format!("-{level}.tcdp")));
                if due { hook.take() } else { None }
            };
            if let Some((_, f)) = hook {
                f();
            }
        }
    }

    /// A region removed while a batch of its finest patches is solving (from inside that
    /// batch) leaves none of them behind.
    #[test]
    fn removing_a_region_mid_batch_leaves_no_patches() {
        let w = world();
        let store = Arc::new(HookStore::default());
        let svc = Arc::new(small_service());
        svc.set_store(Some(store.clone()));
        let st = svc
            .generate_region("w1", &w, rugged_bounds(&w, 3.0, 0.0))
            .expect("region");
        let weak = Arc::downgrade(&svc);
        let removed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = removed.clone();
        store.on_save(REGION_LEVEL, move || {
            if let Some(svc) = weak.upgrade() {
                flag.store(svc.remove_region(st.id), Ordering::Relaxed);
            }
        });
        svc.drain();
        assert!(
            removed.load(Ordering::Relaxed),
            "the region was never removed mid-batch"
        );
        assert!(svc.status().regions.is_empty());
        assert!(
            level_set(&svc, "w1", REGION_LEVEL).is_empty(),
            "patches of a removed region stayed"
        );
    }

    /// Removing a ready region, the status poll and a tile render return at once while
    /// another region's batch is solving (the solve holds no cache lock).
    #[test]
    fn region_commands_do_not_wait_for_a_batch() {
        let w = world();
        let store = Arc::new(HookStore::default());
        let svc = Arc::new(small_service());
        svc.set_store(Some(store.clone()));
        let ready = svc
            .generate_region("w1", &w, rugged_bounds(&w, 3.0, 0.0))
            .expect("ready region");
        svc.drain();
        let solving = svc
            .generate_region("w1", &w, rugged_bounds(&w, 3.0, 30.0))
            .expect("solving region");
        let (started, batch) = std::sync::mpsc::channel();
        let slow = std::time::Duration::from_millis(1500);
        store.on_save(REGION_LEVEL, move || {
            let _ = started.send(());
            std::thread::sleep(slow);
        });
        let worker = {
            let svc = svc.clone();
            std::thread::spawn(move || svc.drain())
        };
        batch
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("the batch started");
        let prompt = std::time::Duration::from_millis(500);
        let timed = |what: &str, f: &dyn Fn()| {
            let t = std::time::Instant::now();
            f();
            let took = t.elapsed();
            assert!(took < prompt, "{what} waited {took:?} for the batch");
        };
        timed("removing a ready region", &|| {
            assert!(svc.remove_region(ready.id));
        });
        timed("the status", &|| {
            svc.status();
        });
        let (z, x, y) = rugged_tile(&w);
        timed("a tile render", &|| {
            svc.render_tile("w1", &w, Layer::Elevation, z, x, y, 64);
        });
        worker.join().expect("worker");
        svc.drain();
        let status = svc.status();
        assert_eq!(status.regions.len(), 1);
        assert_eq!(status.regions[0].id, solving.id);
        assert_eq!(status.regions[0].state, RegionState::Ready);
    }

    /// A panic while a region's job is planned (persistent-cache reads) marks the region
    /// failed instead of leaving it queued forever.
    #[test]
    fn a_panic_while_planning_fails_the_region() {
        let w = world();
        let store = Arc::new(HookStore::default());
        let svc = small_service();
        svc.set_store(Some(store.clone()));
        svc.generate_region("w1", &w, rugged_bounds(&w, 3.0, 0.0))
            .expect("region");
        store.panic_on_load.store(true, Ordering::Relaxed);
        svc.drain();
        let r = svc.status().regions[0].clone();
        assert_eq!(r.state, RegionState::Failed);
        assert!(
            r.error
                .as_deref()
                .is_some_and(|e| e.contains("the patch store is unreadable")),
            "{r:?}"
        );
        assert_eq!(svc.status().pending, 0);
    }

    /// Heights and detail report of a `size` px export of `bounds` with `known` patches.
    fn export_box(
        w: &World,
        known: Option<Arc<KnownPatches>>,
        bounds: [f64; 4],
        size: u32,
    ) -> (Vec<f32>, worldexport::raster::DetailReport) {
        use worldcore::project::Projection;
        use worldexport::raster::{RasterSpec, height_rows, with_known_patches};
        let crop = worldexport::raster::crop_from_bounds(Projection::Equirectangular, bounds)
            .expect("crop");
        let mut spec =
            RasterSpec::new(Projection::Equirectangular, size, size).with_crop(Some(crop));
        let (heights, report) = with_known_patches(known, || {
            spec.enable_detail(w).expect("detail applies");
            spec.report_detail(w);
            height_rows(w, &spec, 0, i64::from(size))
        });
        (heights, report.expect("report"))
    }

    fn gate_shut_over(w: &World, bounds: [f64; 4]) -> bool {
        let b = GeoBox::from_bounds(bounds);
        b.cover_points(0.05, w.radius_km())
            .into_iter()
            .all(|p| render::detail_gate_at(w, p) <= 0.0)
    }

    /// Flat land and open sea get no detail erosion: their plan says so and is refused, and
    /// an export of them reports no detail-eroded pixel at all.
    #[test]
    fn flat_and_sea_areas_are_refused_and_reported_plain() {
        let w = fine_world();
        let relief = w.relief();
        let flat = box_around(
            &w,
            cell_where(&w, |c| w.elevation[c] > 60.0 && relief[c] < 300.0),
            5.0,
        );
        let sea = box_around(&w, cell_where(&w, |c| w.elevation[c] < -1500.0), 5.0);
        let svc = small_service();
        for (name, bounds) in [("flat", flat), ("sea", sea)] {
            assert!(
                gate_shut_over(&w, bounds),
                "{name}: the box has rugged or high land"
            );
            let plan = svc.plan_region("w1", &w, bounds);
            assert_eq!(plan.benefit, 0.0, "{name}");
            let why = plan.refused.expect("refused");
            assert!(why.contains("rugged or high land"), "{name}: {why}");
            assert_eq!(svc.generate_region("w1", &w, bounds).expect_err(name), why);
            let (_, report) = export_box(&w, None, bounds, 32);
            assert_eq!(report.km, None, "{name}: {report:?}");
            assert_eq!(
                report.levels,
                vec![worldexport::raster::DetailShare {
                    km: None,
                    share: 1.0
                }],
                "{name}"
            );
        }
    }

    /// Only an area without any rugged or high land is refused; a little is worth solving.
    #[test]
    fn plans_say_why_land_without_relief_is_refused() {
        let none = DetailService::benefit_refusal(0.0).expect("refused");
        assert!(
            none.starts_with("None of this area is rugged or high land"),
            "{none}"
        );
        assert_eq!(DetailService::benefit_refusal(0.0001), None);
    }

    /// A region dropped with its world stays failed with its reason, whatever a batch that
    /// was still in flight reports afterwards (started, progress, ready).
    #[test]
    fn dropped_regions_stay_failed() {
        let w = world();
        let svc = small_service();
        let st = svc
            .generate_region("w1", &w, rugged_bounds(&w, 3.0, 0.0))
            .expect("region");
        assert_eq!(svc.unload_world("w1"), 1);
        svc.region_started(st.id, 5);
        svc.region_progress(st.id, 2);
        svc.region_ready(st.id);
        svc.region_failed(st.id, "late");
        let r = svc.status().regions[0].clone();
        assert_eq!(r.state, RegionState::Failed, "{r:?}");
        assert!(
            r.error.as_deref().is_some_and(|e| e.starts_with("Dropped")),
            "{r:?}"
        );
        svc.replace_world("w1");
        assert_eq!(
            svc.status().regions.len(),
            1,
            "reopening the world kept the row"
        );
        svc.release_world("w1");
        assert!(
            svc.status().regions.is_empty(),
            "releasing the world removes it"
        );
    }

    /// A box half on rugged land and half on sea: the plan states the share that benefits,
    /// and the export report splits the file into 62.5 m pixels and plain ones in about that
    /// proportion, with the 62.5 m level as the coarsest detail it claims.
    #[test]
    fn mixed_areas_report_detail_and_plain_shares() {
        let w = world();
        let bounds = mixed_bounds(&w, 10.0);
        let svc = small_service();
        let plan = svc.plan_region("w1", &w, bounds);
        assert!(plan.refused.is_none(), "{plan:?}");
        assert!((0.2..0.8).contains(&plan.benefit), "{plan:?}");
        let status = svc.generate_region("w1", &w, bounds).expect("region");
        assert_eq!(status.benefit, plan.benefit);
        svc.drain();
        let (_, report) = export_box(&w, svc.known_patches("w1"), bounds, 160);
        assert_eq!(report.km, Some(0.0625), "{report:?}");
        assert_eq!(report.levels.len(), 2, "{report:?}");
        assert_eq!(report.levels[0].km, Some(0.0625));
        assert_eq!(report.levels[1].km, None);
        assert!(
            (report.levels[0].share - plan.benefit).abs() < 0.1,
            "{report:?} vs {plan:?}"
        );
        assert!((report.levels[0].share + report.levels[1].share - 1.0).abs() < 1e-12);
    }

    /// The sample points of a region find every finest patch with weight anywhere in the
    /// box, up to its edges and corners, for boxes of many sizes and places.
    #[test]
    fn region_points_find_every_patch_with_weight_in_the_box() {
        let w = world();
        let cascade = detail_view::cascade();
        let prm = &cascade.levels[REGION_LEVEL];
        let grid = CubeGrid::new(w.radius_km(), prm.res_km);
        let radius = w.radius_km();
        let mut checked = 0usize;
        for (k, km) in [0.7, 3.3, 11.0, 37.0, 100.0].into_iter().enumerate() {
            for (lat, lon) in [(3.0, 7.0), (41.3, -45.2), (-35.26, 135.0), (62.0, 100.0)] {
                let lon = lon + 1.7 * k as f64;
                let b = GeoBox::around(lat, lon, km, radius);
                let found: BTreeSet<PatchId> =
                    patches_at(&w, prm, &DetailService::region_points(&w, prm, &b))
                        .into_iter()
                        .collect();
                let step = prm.res_km / 8.0;
                let deg = |d: f64| d / radius * 180.0 / math::PI;
                let mut probe = |lat: f64, lon: f64| {
                    for (id, weight, _, _) in
                        patch_weights(&grid, prm, math::from_lat_lon(lat, lon))
                    {
                        assert!(
                            weight <= 0.0 || found.contains(&id),
                            "{km} km box at {lat},{lon}: patch {id:?} has weight {weight} at an unsampled place"
                        );
                    }
                    checked += 1;
                };
                let (h, wd) = (b.lat_max - b.lat_min, b.lon_max - b.lon_min);
                for depth_km in [
                    0.0,
                    prm.res_km / 4.0,
                    prm.res_km,
                    4.0 * prm.res_km,
                    1.0,
                    3.0,
                    5.0,
                ] {
                    let dl = deg(depth_km).min(h / 2.0);
                    let dw = (deg(depth_km) / math::cos(lat.to_radians())).min(wd / 2.0);
                    let along = (km / step).ceil() as usize;
                    for i in 0..=along {
                        let t = i as f64 / along as f64;
                        probe(b.lat_min + dl, b.lon_min + t * wd);
                        probe(b.lat_max - dl, b.lon_min + t * wd);
                        probe(b.lat_min + t * h, b.lon_min + dw);
                        probe(b.lat_min + t * h, b.lon_max - dw);
                    }
                }
            }
        }
        assert!(checked > 100_000);
    }

    /// A region that is still missing pinned patches after solving it again fails instead
    /// of being queued over and over (one web step at a time, or inside one desktop step).
    #[test]
    fn regions_fail_after_one_unsuccessful_retry() {
        let w = world();
        let svc = small_service();
        svc.generate_region("w1", &w, rugged_bounds(&w, 3.0, 0.0))
            .expect("region");
        let mut steps = 0;
        while svc.step_batch_with(usize::MAX, false, true, &|| false) {
            let wd = svc.shared.worlds.lck()["w1"].clone();
            wd.cache.wr().sets[REGION_LEVEL].clear();
            svc.check_regions();
            steps += 1;
            assert!(steps < 100, "the region is queued again forever");
        }
        let r = svc.status().regions[0].clone();
        assert_eq!(r.state, RegionState::Failed, "{r:?}");
        assert!(svc.pins().is_empty());
    }

    /// With a tile-patch budget that holds a tile's patches but not those and a region's,
    /// the region's patches do not count against it: rendering the tile again queues nothing.
    #[test]
    fn region_patches_do_not_push_tiles_out() {
        let w = world();
        let svc = small_service();
        let bounds = rugged_bounds(&w, 3.0, 0.0);
        svc.generate_region("w1", &w, bounds).expect("region");
        svc.drain();
        let (z, x, y) = tile_at(
            0.5 * (bounds[1] + bounds[3]),
            0.5 * (bounds[0] + bounds[2]),
            10,
        );
        svc.render_tile("w1", &w, Layer::Elevation, z, x, y, 64);
        svc.drain();
        let wd = svc.shared.worlds.lck()["w1"].clone();
        let bytes = |levels: std::ops::Range<usize>| -> usize {
            wd.cache.rd().sets[levels]
                .iter()
                .flat_map(|s| s.values())
                .map(|p| p.bytes())
                .sum()
        };
        let tiles = bytes(0..MAX_LEVEL + 1) + wd.coarse_bytes();
        let region = bytes(MAX_LEVEL + 1..REGION_LEVEL + 1);
        assert!(region > 0);
        svc.set_caps(tiles, usize::MAX);
        svc.evict();
        assert_eq!(
            bytes(0..MAX_LEVEL + 1) + wd.coarse_bytes(),
            tiles,
            "tile patches evicted"
        );
        svc.render_tile("w1", &w, Layer::Elevation, z, x, y, 64);
        let q = svc.shared.queue.lck();
        assert!(
            q.jobs.is_empty() && q.queued.is_empty(),
            "the tile's patches are solved again"
        );
    }

    /// Tiles inside a region use every region level the zoom calls for, finest first: with
    /// tiles solving only up to the web's level, the 250 m patches fill in where the 62.5 m
    /// ones end.
    #[test]
    fn tiles_chain_region_levels() {
        let w = world();
        let svc = small_service();
        svc.set_max_level(1);
        let bounds = rugged_bounds(&w, 3.0, 0.0);
        svc.generate_region("w1", &w, bounds).expect("region");
        svc.drain();
        let z = (0..20u8)
            .find(|&z| detail_view::tile_pixel_km(w.radius_km(), z) <= 0.0875)
            .expect("zoom");
        assert_eq!(svc.level_for_zoom(&w, z), Some(1));
        let (z, x, y) = tile_at(
            0.5 * (bounds[1] + bounds[3]),
            0.5 * (bounds[0] + bounds[2]),
            z,
        );
        let tile = svc
            .render_tile("w1", &w, Layer::Elevation, z, x, y, 64)
            .expect("tile");
        let cascade = small_cascade();
        let wd = svc.shared.worlds.lck()["w1"].clone();
        let c = wd.cache.rd();
        let render = |finer: Vec<detail_view::FinerLevel<'_>>| {
            let base = PatchSource::new(&cascade.levels[1], c.sets.get(1));
            let src = RegionSource::new(base, finer);
            render::render_tile_with(&w, Layer::Elevation, z, x, y, 64, Some(&src))
        };
        let (l2, l3) = (
            (&cascade.levels[2], &c.sets[2]),
            (&cascade.levels[3], &c.sets[3]),
        );
        assert!(
            tile == render(vec![l3, l2]),
            "the tile does not chain 62.5 m, 250 m, 1 km"
        );
        assert!(
            tile != render(vec![l3]),
            "the 250 m level changes nothing; the test proves nothing"
        );
    }

    /// Tile requests go before a region being solved: its job is parked between batches
    /// and resumes once the tiles are done.
    #[test]
    fn tile_jobs_go_before_a_region_batch() {
        let w = world();
        let svc = small_service();
        let bounds = rugged_bounds(&w, 3.0, 0.0);
        let st = svc.generate_region("w1", &w, bounds).expect("region");
        assert!(svc.step_batch_with(1, false, false, &|| false));
        assert_eq!(
            svc.shared
                .queue
                .lck()
                .active
                .as_ref()
                .and_then(|a| a.job.region),
            Some(st.id)
        );
        let (z, x, y) = tile_at(
            0.5 * (bounds[1] + bounds[3]),
            0.5 * (bounds[0] + bounds[2]),
            10,
        );
        svc.render_tile("w1", &w, Layer::Elevation, z, x, y, 64);
        assert!(
            !svc.shared.queue.lck().jobs.is_empty(),
            "the tile queued nothing"
        );
        assert!(svc.step_batch_with(1, false, false, &|| false));
        {
            let q = svc.shared.queue.lck();
            assert!(
                q.active.as_ref().is_some_and(|a| a.job.region.is_none()),
                "the tile job did not go first"
            );
            assert_eq!(q.parked.as_ref().and_then(|a| a.job.region), Some(st.id));
        }
        svc.drain();
        let status = svc.status();
        assert_eq!(status.regions[0].state, RegionState::Ready);
        let q = svc.shared.queue.lck();
        assert!(q.jobs.is_empty() && q.queued.is_empty() && q.parked.is_none());
        drop(q);
        assert!(svc.known_patches("w1").is_some());
    }

    /// Releasing the world, or dropping it, removes its regions instead of leaving them
    /// queued forever; a panicking solve marks the region failed with the reason.
    #[test]
    fn regions_end_with_their_world_and_report_failures() {
        let w = world();
        let svc = small_service();
        svc.generate_region("w1", &w, rugged_bounds(&w, 3.0, 0.0))
            .expect("region");
        assert!(svc.step_batch_with(1, false, true, &|| false));
        svc.release_world("w1");
        svc.drain();
        assert!(svc.status().regions.is_empty());

        let gone = Arc::new(World::clone(&w));
        svc.generate_region("w2", &gone, rugged_bounds(&w, 3.0, 0.0))
            .expect("region");
        drop(gone);
        svc.drain();
        assert!(svc.status().regions.is_empty(), "region of a dropped world");

        svc.generate_region("w1", &w, rugged_bounds(&w, 3.0, 0.0))
            .expect("region");
        assert!(svc.step_batch_with(1, false, true, &|| false));
        svc.drop_active("boom");
        let r = svc.status().regions[0].clone();
        assert_eq!(r.state, RegionState::Failed);
        assert_eq!(r.error.as_deref(), Some("Solving failed: boom"));
        assert!(svc.known_patches("w1").is_none());
        assert!(svc.pins().is_empty(), "a failed region pins nothing");
    }

    /// Levels chain: a point covered only by a region's 250 m patches keeps them even
    /// where another region has 62.5 m patches (it does not fall to the base level).
    #[test]
    fn region_levels_chain_finest_first() {
        let w = world();
        let svc = small_service();
        let a = rugged_bounds(&w, 3.0, 0.0);
        let b = rugged_bounds(&w, 3.0, 12.0);
        svc.generate_region("w1", &w, a).expect("a");
        svc.generate_region("w1", &w, b).expect("b");
        svc.drain();
        let cascade = small_cascade();
        let (p1, p2, p3) = (
            &cascade.levels[1],
            &cascade.levels[2],
            &cascade.levels[REGION_LEVEL],
        );
        let l3_a: PatchSet = {
            let all = level_set(&svc, "w1", REGION_LEVEL);
            let pa = GeoBox::from_bounds(a).cover_points(0.05, w.radius_km());
            let ids: BTreeSet<PatchId> =
                pa.iter().flat_map(|&p| patches_at(&w, p3, &[p])).collect();
            all.into_iter().filter(|(id, _)| ids.contains(id)).collect()
        };
        let l2 = level_set(&svc, "w1", 2);
        let l1 = level_set(&svc, "w1", 1);
        let gb = GeoBox::from_bounds(b);
        let centre = math::from_lat_lon(
            0.5 * (gb.lat_min + gb.lat_max),
            0.5 * (gb.lon_min + gb.lon_max),
        );
        assert!(worldcore::detail::partial_sample(&w, p3, &l3_a, centre).1 >= 1.0 - 1e-9);
        let chained =
            detail_view::blend_finer(&w, [(p3, &l3_a), (p2, &l2)].into_iter(), centre, || {
                worldcore::detail::try_sample(&w, p1, &l1, centre)
            });
        assert_eq!(
            chained.map(f32::to_bits),
            worldcore::detail::try_sample(&w, p2, &l2, centre).map(f32::to_bits)
        );
        assert_ne!(
            chained,
            worldcore::detail::try_sample(&w, p1, &l1, centre),
            "the test proves nothing"
        );
    }

    /// Boxes across the antimeridian and near a pole are measured on their widest parallel
    /// and are covered by their patches everywhere.
    #[test]
    fn antimeridian_and_polar_regions() {
        let w = world();
        let svc = small_service();
        let across = svc.plan_region("w1", &w, [179.98, 10.0, -179.98, 10.04]);
        assert!(across.refused.is_none(), "{:?}", across.refused);
        assert!(
            across.width_km < 6.0 && across.width_km > 3.0,
            "{}",
            across.width_km
        );
        let polar = GeoBox::from_bounds([10.0, 85.0, 30.0, 88.0]);
        let (pw, _) = polar.size_km(w.radius_km());
        assert!(
            (pw - 20.0 * w.radius_km() * math::PI / 180.0 * math::cos(85f64.to_radians())).abs()
                < 1e-6,
            "{pw}"
        );
        assert!(
            GeoBox::from_bounds([170.0, 0.0, -170.0, 5.0])
                .contains_box(&GeoBox::from_bounds([-179.0, 1.0, -175.0, 2.0]))
        );
        assert!(
            !GeoBox::from_bounds([170.0, 0.0, -170.0, 5.0])
                .contains_box(&GeoBox::from_bounds([-169.0, 1.0, -165.0, 2.0]))
        );
        let bounds = [179.99, 10.0, -179.99, 10.02];
        svc.generate_region("w1", &w, bounds).expect("across");
        svc.drain();
        let finest = level_set(&svc, "w1", REGION_LEVEL);
        let p3 = &small_cascade().levels[REGION_LEVEL];
        for p in GeoBox::from_bounds(bounds).cover_points(0.01, w.radius_km()) {
            assert!(worldcore::detail::partial_sample(&w, p3, &finest, p).1 <= 1e-9);
        }
    }
}
