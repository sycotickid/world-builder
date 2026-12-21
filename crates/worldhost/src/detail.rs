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
    Cascade, CascadeCache, CubeGrid, Patch, PatchId, patches_at, plan_cascade,
    solve_patch_interruptible,
};
use worldcore::detail_rivers::{CoarseRivers, tile_rivers};
use worldcore::detail_view::{self, PatchSource};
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
}

/// A job being worked through level by level.
struct Active {
    job: Job,
    plan: Vec<Vec<PatchId>>,
    level: usize,
}

#[derive(Default)]
struct Queue {
    jobs: Vec<Job>,
    /// Low priority: the 4 km level over a world's mountains, baked after the first deep
    /// zoom so later requests only solve finer levels.
    bake: Vec<Job>,
    queued: BTreeSet<(String, usize, PatchId)>,
    active: Option<Active>,
    /// Patches of the active plan still to solve.
    active_left: usize,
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
}

/// Background detail-erosion solver and patch cache shared by every world.
pub struct DetailService {
    shared: Arc<Shared>,
}

impl Default for DetailService {
    fn default() -> Self {
        Self {
            shared: Arc::new(Shared {
                cascade: detail_view::cascade(),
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
            }),
        }
    }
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
        if q.active.as_ref().is_some_and(|a| a.job.world_id == id) {
            q.active = None;
            q.active_left = 0;
            self.shared.interrupts.fetch_add(1, Ordering::Relaxed);
        }
        drop(q);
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
        let wd = self.world_detail(world_id, world);
        let prm = &self.shared.cascade.levels[level];
        let (rgba, missing) = {
            let cache = wd.cache.rd();
            let src = PatchSource::new(prm, cache.sets.get(level));
            let rgba = render::render_tile_with(world, layer, z, x, y, size, Some(&src));
            (rgba, src.take_missing())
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
                        if q.jobs.is_empty() && q.bake.is_empty() && q.active.is_none() {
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
        let (wd, world, level, ids) = {
            let mut q = self.shared.queue.lck();
            loop {
                if q.active.is_none() {
                    let next = q
                        .jobs
                        .pop()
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
                    q = self.shared.queue.lck();
                    let released = !self
                        .shared
                        .worlds
                        .lck()
                        .get(&job.world_id)
                        .is_some_and(|cur| Arc::ptr_eq(cur, &wd));
                    if q.generation != generation || released {
                        // Cleared meanwhile (detail turned off) or the world was released.
                        Self::finish(&mut q, &job);
                        continue;
                    }
                    q.active_left = plan.iter().map(Vec::len).sum();
                    q.active = Some(Active {
                        job,
                        plan,
                        level: 0,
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
                    continue;
                }
                let world = world.expect("live");
                let take = max.min(a.plan[a.level].len());
                let ids: Vec<PatchId> = a.plan[a.level].drain(..take).collect();
                let level = a.level;
                let wd = self.world_detail(&a.job.world_id, &world);
                break (wd, world, level, ids);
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
        let mut unsolved = Vec::new();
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
        {
            let mut q = self.shared.queue.lck();
            q.active_left = q.active_left.saturating_sub(ids.len() - unsolved.len());
            // Interrupted by the caller (not by a clear): the active job is still the one
            // these patches came from (steps are serialised), so they are solved next.
            if !unsolved.is_empty()
                && !dropped()
                && let Some(a) = q.active.as_mut().filter(|a| a.level == level)
            {
                a.plan[level].splice(0..0, unsolved);
            }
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
        }
        q.active_left = 0;
    }

    fn finish(q: &mut Queue, job: &Job) {
        for &id in &job.ids {
            q.queued.remove(&(job.world_id.clone(), job.level, id));
        }
        q.active_left = 0;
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
        let mut cands: Vec<(u64, usize, usize, PatchId)> = Vec::new();
        for (k, (id, wd)) in worlds.iter().enumerate() {
            if busy.as_deref() == Some(id.as_str()) {
                // Keep the active world's coarser levels; its finest may still go.
                let c = wd.cache.rd();
                let st = wd.stamps.lck();
                let finest = c.sets.len() - 1;
                for &pid in c.sets[finest].keys() {
                    cands.push((st.get(&(finest, pid)).copied().unwrap_or(0), k, finest, pid));
                }
                continue;
            }
            let c = wd.cache.rd();
            let st = wd.stamps.lck();
            for (lvl, set) in c.sets.iter().enumerate() {
                for &pid in set.keys() {
                    cands.push((st.get(&(lvl, pid)).copied().unwrap_or(0), k, lvl, pid));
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

    pub fn status(&self) -> DetailStatus {
        let (patches, bytes) = {
            let m = self.shared.worlds.lck();
            m.values().fold((0, 0), |(n, b), wd| {
                let patches = wd.cache.rd().patches();
                (n + patches, b + wd.patch_bytes() + wd.coarse_bytes())
            })
        };
        let q = self.shared.queue.lck();
        let pending = q.queued.len().max(q.active_left) + q.bake.len();
        DetailStatus {
            version: self.shared.version.load(Ordering::Relaxed),
            pending,
            patches,
            bytes,
            solved: self.shared.solved.load(Ordering::Relaxed),
            last_batch_ms: self.shared.last_batch_ms.load(Ordering::Relaxed),
            max_level: MAX_LEVEL,
            loaded: self.shared.loaded.load(Ordering::Relaxed),
        }
    }

    /// Drops queued work (e.g. when the user turns detail off). Cached patches stay.
    pub fn clear_queue(&self) {
        let mut q = self.shared.queue.lck();
        q.jobs.clear();
        q.bake.clear();
        let active = q.active.take();
        q.queued.clear();
        q.active_left = 0;
        q.generation += 1;
        self.shared.interrupts.fetch_add(1, Ordering::Relaxed);
        drop(active);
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
}
