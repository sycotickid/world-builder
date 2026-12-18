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
use std::sync::{Arc, Condvar, Mutex, RwLock, Weak};

use rayon::prelude::*;
use serde::Serialize;
use worldcore::detail::{
    Cascade, CascadeCache, CubeGrid, Patch, PatchId, PatchSet, patches_at, plan_cascade,
    solve_patch,
};
use worldcore::detail_view::{self, PatchSource};
use worldcore::math::{self, Vec3};
use worldcore::render::{self, Layer};
use worldcore::world::World;

/// Finest level served on map tiles (web stops at 1 km: ~25 MB of solver scratch per patch).
// 250 m (level 2) is off until the solver stops showing D8 herringbone at that scale.
pub const MAX_LEVEL: usize = 1;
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
    /// Patches cached, and their size in bytes.
    pub patches: usize,
    pub bytes: usize,
    /// Patches solved so far, and the wall time (ms) of the last solved batch (desktop).
    pub solved: u64,
    pub last_batch_ms: u64,
    pub max_level: usize,
}

struct WorldDetail {
    cache: RwLock<CascadeCache>,
    /// Last use (global tick) of each `(level, patch)`.
    stamps: Mutex<HashMap<(usize, PatchId), u64>>,
    world: Weak<World>,
    baked: std::sync::atomic::AtomicBool,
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
    worker: bool,
}

struct Shared {
    cascade: Cascade,
    worlds: Mutex<HashMap<String, Arc<WorldDetail>>>,
    queue: Mutex<Queue>,
    wake: Condvar,
    version: AtomicU64,
    tick: AtomicU64,
    solved: AtomicU64,
    last_batch_ms: AtomicU64,
    /// Serialises solving (the desktop thread and `drain`/`step` callers), so a level is
    /// never started before its parents are inserted.
    solving: Mutex<()>,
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
                last_batch_ms: AtomicU64::new(0),
                solving: Mutex::new(()),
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
        let mut m = self.shared.worlds.lock().expect("lock");
        m.entry(id.to_string())
            .or_insert_with(|| {
                let mut cache = CascadeCache::default();
                cache
                    .sets
                    .resize_with(self.shared.cascade.levels.len(), PatchSet::new);
                Arc::new(WorldDetail {
                    cache: RwLock::new(cache),
                    stamps: Mutex::default(),
                    world: Arc::downgrade(world),
                    baked: false.into(),
                })
            })
            .clone()
    }

    fn tick(&self) -> u64 {
        self.shared.tick.fetch_add(1, Ordering::Relaxed) + 1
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
            let cache = wd.cache.read().expect("lock");
            let src = PatchSource::new(prm, cache.sets.get(level));
            let rgba = render::render_tile_with(world, layer, z, x, y, size, Some(&src));
            (rgba, src.take_missing())
        };
        // Mark the patches under this tile (and their parents' area) as recently used.
        let now = self.tick();
        {
            let grid = tile_grid(z, x, y, 5);
            let mut st = wd.stamps.lock().expect("lock");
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
        let mut q = self.shared.queue.lock().expect("lock");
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
        let mut q = self.shared.queue.lock().expect("lock");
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
                    let did = match &pool {
                        Some(p) => p.install(|| svc.step_batch(usize::MAX)),
                        None => svc.step_batch(usize::MAX),
                    };
                    if !did {
                        let q = svc.shared.queue.lock().expect("lock");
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
        self.step_batch(1);
        self.status().pending > 0
    }

    /// Solves up to `max` patches of the current level of the active job (starting the
    /// next job if none). Returns false when there was nothing to do.
    fn step_batch(&self, max: usize) -> bool {
        self.step_batch_with(max, true)
    }

    fn step_batch_with(&self, max: usize, prefetch: bool) -> bool {
        let _solving = self.shared.solving.lock().expect("lock");
        // Pick the work under the queue lock; solve without it.
        let (wd, world, level, ids) = {
            let mut q = self.shared.queue.lock().expect("lock");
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
                    let plan = {
                        let c = wd.cache.read().expect("lock");
                        plan_cascade(&world, &self.shared.cascade, job.level, &job.points, &c)
                    };
                    q.active_left = plan.iter().map(Vec::len).sum();
                    q.active = Some(Active {
                        job,
                        plan,
                        level: 0,
                    });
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
        let solved: Vec<Patch> = {
            let c = wd.cache.read().expect("lock");
            let cascade = &self.shared.cascade;
            let prm = &cascade.levels[level];
            let grid = CubeGrid::new(world.radius_km(), prm.res_km);
            let parent = (level > 0).then(|| (&cascade.levels[level - 1], &c.sets[level - 1]));
            ids.par_iter()
                .filter(|id| !c.sets[level].contains_key(id))
                .map(|&id| solve_patch(&world, &grid, prm, parent, id))
                .collect()
        };
        #[cfg(not(target_arch = "wasm32"))]
        self.shared
            .last_batch_ms
            .store(t0.elapsed().as_millis() as u64, Ordering::Relaxed);
        let n = solved.len();
        let now = self.tick();
        {
            let mut c = wd.cache.write().expect("lock");
            let mut st = wd.stamps.lock().expect("lock");
            for p in solved {
                st.insert((level, p.id), now);
                c.sets[level].insert(p.id, p);
            }
        }
        self.shared.solved.fetch_add(n as u64, Ordering::Relaxed);
        {
            let mut q = self.shared.queue.lock().expect("lock");
            q.active_left = q.active_left.saturating_sub(ids.len());
        }
        if n > 0 {
            self.shared.version.fetch_add(1, Ordering::Relaxed);
        }
        self.evict();
        true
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
            let mut m = self.shared.worlds.lock().expect("lock");
            m.retain(|_, wd| wd.world.strong_count() > 0);
            m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
        };
        let size = |wd: &WorldDetail| -> usize {
            let c = wd.cache.read().expect("lock");
            c.sets
                .iter()
                .flat_map(|s| s.values())
                .map(Patch::bytes)
                .sum()
        };
        let mut total: usize = worlds.iter().map(|(_, wd)| size(wd)).sum();
        if total <= CAP_BYTES {
            return;
        }
        let busy = {
            let q = self.shared.queue.lock().expect("lock");
            q.active.as_ref().map(|a| a.job.world_id.clone())
        };
        let mut cands: Vec<(u64, usize, usize, PatchId)> = Vec::new();
        for (k, (id, wd)) in worlds.iter().enumerate() {
            if busy.as_deref() == Some(id.as_str()) {
                // Keep the active world's coarser levels; its finest may still go.
                let st = wd.stamps.lock().expect("lock");
                let c = wd.cache.read().expect("lock");
                let finest = c.sets.len() - 1;
                for &pid in c.sets[finest].keys() {
                    cands.push((st.get(&(finest, pid)).copied().unwrap_or(0), k, finest, pid));
                }
                continue;
            }
            let st = wd.stamps.lock().expect("lock");
            let c = wd.cache.read().expect("lock");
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
            if let Some(p) = wd.cache.write().expect("lock").sets[lvl].remove(&pid) {
                total = total.saturating_sub(p.bytes());
                wd.stamps.lock().expect("lock").remove(&(lvl, pid));
            }
        }
    }

    pub fn status(&self) -> DetailStatus {
        let (patches, bytes) = {
            let m = self.shared.worlds.lock().expect("lock");
            m.values().fold((0, 0), |(n, b), wd| {
                let c = wd.cache.read().expect("lock");
                (
                    n + c.patches(),
                    b + c
                        .sets
                        .iter()
                        .flat_map(|s| s.values())
                        .map(Patch::bytes)
                        .sum::<usize>(),
                )
            })
        };
        let q = self.shared.queue.lock().expect("lock");
        let pending = q.queued.len().max(q.active_left) + q.bake.len();
        DetailStatus {
            version: self.shared.version.load(Ordering::Relaxed),
            pending,
            patches,
            bytes,
            solved: self.shared.solved.load(Ordering::Relaxed),
            last_batch_ms: self.shared.last_batch_ms.load(Ordering::Relaxed),
            max_level: MAX_LEVEL,
        }
    }

    /// Drops queued work (e.g. when the user turns detail off). Cached patches stay.
    pub fn clear_queue(&self) {
        let mut q = self.shared.queue.lock().expect("lock");
        q.jobs.clear();
        q.bake.clear();
        let active = q.active.take();
        q.queued.clear();
        q.active_left = 0;
        drop(active);
    }

    /// Solves everything tiles have requested (not the low-priority prefetch), on the
    /// calling thread's pool (tests, benchmarks).
    pub fn drain(&self) {
        while self.step_batch_with(usize::MAX, false) {}
    }
}
