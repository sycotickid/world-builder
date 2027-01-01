//! In-memory registry of projects, worlds and jobs served to the UI.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::progress::{Ctx, StageResult};
use worldcore::world::World;

use crate::store::BranchOp;
use crate::sync::{MutexExt, RwLockExt};
use worldcore::population::chronicle::ChronicleEdits;

/// A finished world listed in a reopened project file, not yet rebuilt. Finished worlds are
/// pure functions of (engine version, config, seed, branch, time), so they are re-finished
/// on first open (`api::finish_world`) under this reserved id instead of eagerly on load.
#[derive(Clone, Debug)]
pub struct StoredFinished {
    pub world_id: String,
    pub branch: u32,
    pub time_myr: f64,
    /// Phase F config the world was finished with (`None` in older files: the branch config).
    pub config: Option<WorldConfig>,
}

/// Lazy history replay of a reopened project (SPEC §6.3): branch operations are replayed
/// on first access to a branch rather than all at once on open.
pub struct Replay {
    /// Saved branch operations, sorted by id (parents first).
    pub ops: Vec<BranchOp>,
    /// Per op: simulated to its saved end.
    done: Vec<AtomicBool>,
    /// Number of ops (an id-order prefix) that exist as branches in the history. Held for
    /// the whole of a replay step, which serialises replays.
    created: Mutex<usize>,
    /// Thumbnail from the file, reused until the main branch is replayed.
    pub thumbnail: Option<String>,
}

impl Replay {
    pub fn new(mut ops: Vec<BranchOp>, thumbnail: Option<String>) -> Self {
        ops.sort_by_key(|b| b.id);
        let done = ops.iter().map(|_| AtomicBool::new(false)).collect();
        // The root branch exists from `History::new`.
        let created = usize::from(ops.first().is_some_and(|o| o.parent.is_none()));
        Self {
            ops,
            done,
            created: Mutex::new(created),
            thumbnail,
        }
    }

    pub fn empty() -> Self {
        Self::new(Vec::new(), None)
    }

    fn index(&self, id: u32) -> Option<usize> {
        self.ops.iter().position(|o| o.id == id)
    }

    /// Saved op of a branch that has not been replayed to its end yet.
    pub fn pending_op(&self, id: u32) -> Option<&BranchOp> {
        self.index(id)
            .filter(|&i| !self.done[i].load(Ordering::Acquire))
            .map(|i| &self.ops[i])
    }

    pub fn is_done(&self, id: u32) -> bool {
        self.pending_op(id).is_none()
    }
}

/// History chunk length for replays (the history lock is released between chunks so other
/// branches stay readable).
const REPLAY_CHUNK_MYR: f64 = 25.0;

/// Where a registered world came from (for re-running stages and the branch list).
#[derive(Clone, Debug)]
pub struct WorldMeta {
    pub project: Option<String>,
    pub branch: u32,
    pub time_myr: f64,
    /// Finished (Phase F) world, as opposed to a history frame or preview.
    pub finished: bool,
}

pub struct Project {
    pub id: String,
    pub name: RwLock<String>,
    pub config: WorldConfig,
    pub history: RwLock<History>,
    /// GeoJSON FeatureCollection (user annotations), shared by all worlds of the project.
    pub annotations: Mutex<String>,
    pub path: Mutex<Option<PathBuf>>,
    /// Lazy replay state (empty for projects created in this session).
    pub replay: Replay,
    /// Finished worlds from the project file that have not been rebuilt yet.
    pub stored_finished: Mutex<Vec<StoredFinished>>,
    /// Chronicle renames and notes per finished world (`chronicle::world_key`).
    pub chronicle_edits: Mutex<std::collections::BTreeMap<String, ChronicleEdits>>,
}

impl Project {
    /// Runs `branch` to at least `t` in chunks (no-op when already there).
    fn run_to(&self, branch: u32, t: f64, ctx: &Ctx) -> StageResult<()> {
        loop {
            let mut h = self.history.wr();
            let end = h.branch(branch).map_or(t, |b| b.end_myr());
            if end + 1e-9 >= t {
                return Ok(());
            }
            h.run(branch, (end + REPLAY_CHUNK_MYR).min(t), ctx)?;
            let now = h.branch(branch).map_or(t, |b| b.end_myr());
            drop(h);
            ctx.report("replay", if t > 0.0 { (now / t).min(1.0) } else { 1.0 });
            if now <= end + 1e-12 {
                return Ok(());
            }
        }
    }

    /// Creates saved branches (forks) in id order up to op index `upto` (inclusive).
    fn create_upto(&self, created: &mut usize, upto: usize, ctx: &Ctx) -> StageResult<()> {
        while *created <= upto && *created < self.replay.ops.len() {
            let op = &self.replay.ops[*created];
            if let Some(parent) = op.parent {
                self.run_to(parent, op.fork_myr, ctx)?;
                let id =
                    self.history
                        .wr()
                        .fork(parent, op.fork_myr, op.config.clone(), op.name.clone());
                if id != op.id {
                    // Ids are sequential; a mismatch means a corrupted file.
                    eprintln!("branch id {} replayed as {id}", op.id);
                }
            }
            *created += 1;
        }
        Ok(())
    }

    /// Makes sure `branch` has been replayed to its saved end (lazy replay, SPEC §6.3).
    /// Branches created in this session, or already replayed, return at once.
    pub fn ensure(&self, branch: u32, ctx: &Ctx) -> StageResult<()> {
        let Some(i) = self.replay.index(branch) else {
            return Ok(());
        };
        if self.replay.done[i].load(Ordering::Acquire) {
            return Ok(());
        }
        let mut created = self.replay.created.lck();
        if self.replay.done[i].load(Ordering::Acquire) {
            return Ok(());
        }
        self.create_upto(&mut created, i, ctx)?;
        self.run_to(branch, self.replay.ops[i].end_myr, ctx)?;
        self.replay.done[i].store(true, Ordering::Release);
        Ok(())
    }

    /// Creates every saved branch (needed before a new fork so branch ids stay sequential).
    pub fn ensure_created(&self, ctx: &Ctx) -> StageResult<()> {
        let n = self.replay.ops.len();
        if n == 0 {
            return Ok(());
        }
        let mut created = self.replay.created.lck();
        self.create_upto(&mut created, n - 1, ctx)
    }

    /// Branch operations as they will be saved: replayed branches from the history, pending
    /// ones from the file (so saving an untouched project round-trips exactly).
    pub fn branch_ops(&self) -> Vec<BranchOp> {
        let h = self.history.rd();
        let mut v = crate::store::branch_ops(&h);
        drop(h);
        for op in &mut v {
            if let Some(saved) = self.replay.pending_op(op.id) {
                op.end_myr = saved.end_myr;
            }
        }
        for op in &self.replay.ops {
            if !v.iter().any(|b| b.id == op.id) {
                v.push(op.clone());
            }
        }
        v.sort_by_key(|b| b.id);
        v
    }
}

/// See [`AppState::start_rebuild`].
pub struct RebuildGuard<'a>(&'a AppState, String);

impl Drop for RebuildGuard<'_> {
    fn drop(&mut self) {
        self.0.rebuilding.lck().remove(&self.1);
    }
}

pub const EMPTY_ANNOTATIONS: &str = r#"{"type":"FeatureCollection","features":[]}"#;

/// Why a finished world is unloaded.
#[derive(Clone, Copy)]
enum Unload {
    /// The UI released it: its high-detail regions go with it.
    Released,
    /// Making room for newer worlds: its regions stay listed as failed, so the user sees them lost.
    FreeMemory,
}

/// Finished worlds kept in memory; older ones that can be rebuilt bit-identically are
/// demoted to [`StoredFinished`] (listed as pending, re-finished on open) (HOST-02).
pub const MAX_RESIDENT_FINISHED: usize = if cfg!(target_arch = "wasm32") { 2 } else { 4 };
/// History frame worlds kept per project, and preview worlds kept in total.
pub const MAX_FRAMES_PER_PROJECT: usize = 8;
pub const MAX_PREVIEWS: usize = 2;

struct Entry {
    world: Arc<World>,
    meta: WorldMeta,
    /// Last access (`AppState::clock`), for LRU eviction of finished worlds.
    used: AtomicU64,
    /// Re-finishing (`finish_world` with its config) reproduces this world exactly, so it
    /// may be evicted and rebuilt on demand.
    exact: bool,
}

#[derive(Default)]
pub struct AppState {
    worlds: RwLock<HashMap<String, Entry>>,
    projects: RwLock<HashMap<String, Arc<Project>>>,
    jobs: Mutex<HashMap<String, Arc<AtomicBool>>>,
    next: AtomicU64,
    clock: AtomicU64,
    /// Detail-erosion patches for deep-zoom tiles (background solver + cache).
    pub detail: crate::detail::DetailService,
    /// Generated chronicles by world id (pure functions of the world and its history).
    pub chronicles: Mutex<crate::chronicle::ChronicleCache>,
    /// Pending finished worlds being rebuilt right now (HOST-37).
    rebuilding: Mutex<std::collections::HashSet<String>>,
}

impl AppState {
    fn id(&self, prefix: &str) -> String {
        format!("{prefix}{}", self.next.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// Starts id numbering at `base` (the desktop passes a per-launch value so world ids,
    /// and with them tile URLs served with immutable caching, never repeat across launches).
    pub fn set_id_base(&self, base: u64) {
        self.next.fetch_max(base, Ordering::Relaxed);
    }

    fn touch(&self, e: &Entry) {
        e.used.store(
            self.clock.fetch_add(1, Ordering::Relaxed) + 1,
            Ordering::Relaxed,
        );
    }

    /// Reserves a world id (for finished worlds restored lazily from a project file).
    pub fn reserve_world_id(&self) -> String {
        self.id("w")
    }

    pub fn insert_world(&self, world: World, meta: WorldMeta) -> String {
        let id = self.id("w");
        self.insert_world_as(id.clone(), world, meta);
        id
    }

    /// Registers a world under a (reserved) id.
    pub fn insert_world_as(&self, id: String, world: World, meta: WorldMeta) {
        self.insert_entry(id, world, meta, false);
    }

    /// Registers a finished world that `finish_world` can rebuild exactly, then demotes the
    /// least recently used such worlds above [`MAX_RESIDENT_FINISHED`].
    pub fn insert_exact(&self, id: Option<String>, world: World, meta: WorldMeta) -> String {
        let id = id.unwrap_or_else(|| self.id("w"));
        self.insert_entry(id.clone(), world, meta, true);
        self.evict_finished(MAX_RESIDENT_FINISHED, &id);
        id
    }

    fn insert_entry(&self, id: String, world: World, meta: WorldMeta, exact: bool) {
        let e = Entry {
            world: Arc::new(world),
            meta,
            used: AtomicU64::new(0),
            exact,
        };
        self.touch(&e);
        let (world, finished) = (Arc::clone(&e.world), e.meta.finished);
        // Drop whatever was cached for a previous world under this id (re-finish); its
        // failed high-detail areas stay listed for "Generate again".
        self.chronicles.lck().remove(&id);
        self.detail.replace_world(&id);
        self.worlds.wr().insert(id.clone(), e);
        self.detail.attach_world(&id, &world, finished);
    }

    /// Drops per-world caches (chronicle, detail patches) of a world id.
    fn forget(&self, id: &str) {
        self.chronicles.lck().remove(id);
        self.detail.release_world(id);
    }

    /// Frame and preview worlds are cheap and numerous: keep only the latest few per
    /// project (and a couple of previews).
    pub fn prune_frames(&self, keep: &str) {
        let mut removed = Vec::new();
        {
            let mut w = self.worlds.wr();
            let mut groups: HashMap<Option<String>, Vec<(u64, String)>> = HashMap::new();
            for (k, e) in w.iter() {
                if e.meta.finished {
                    continue;
                }
                if let Some(n) = k.get(1..).and_then(|n| n.parse::<u64>().ok()) {
                    groups
                        .entry(e.meta.project.clone())
                        .or_default()
                        .push((n, k.clone()));
                }
            }
            for (project, mut frames) in groups {
                let cap = if project.is_some() {
                    MAX_FRAMES_PER_PROJECT
                } else {
                    MAX_PREVIEWS
                };
                frames.sort();
                let excess = frames.len().saturating_sub(cap);
                for (_, k) in frames.into_iter().take(excess) {
                    if k != keep {
                        w.remove(&k);
                        removed.push(k);
                    }
                }
            }
        }
        for k in removed {
            self.forget(&k);
        }
    }

    /// Demotes exact finished worlds above `cap` to pending [`StoredFinished`] entries of
    /// their project (never `keep`): worlds without high-detail regions first, each group
    /// least recently used first. A demoted world's regions are listed as failed with the
    /// reason ([`crate::detail::DetailService::unload_world`]). Returns the demoted ids.
    pub fn evict_finished(&self, cap: usize, keep: &str) -> Vec<String> {
        let mut cands: Vec<(bool, u64, String)> = {
            let w = self.worlds.rd();
            let total = w.values().filter(|e| e.meta.finished).count();
            if total <= cap {
                return Vec::new();
            }
            // `finish_world` finds a pending world by (branch, time): a world sharing both
            // with another finished world of its project stays resident, so the rebuild is
            // never ambiguous.
            let key = |p: &str, b: u32, t: f64| (p.to_string(), b, t.to_bits());
            let mut seen: HashMap<(String, u32, u64), usize> = HashMap::new();
            for e in w.values().filter(|e| e.meta.finished) {
                if let Some(p) = &e.meta.project {
                    *seen
                        .entry(key(p, e.meta.branch, e.meta.time_myr))
                        .or_default() += 1;
                }
            }
            let projects: Vec<Arc<Project>> = self.projects.rd().values().cloned().collect();
            for p in &projects {
                for s in p.stored_finished.lck().iter() {
                    *seen.entry(key(&p.id, s.branch, s.time_myr)).or_default() += 1;
                }
            }
            let unique = |e: &Entry| {
                e.meta
                    .project
                    .as_deref()
                    .is_some_and(|p| seen.get(&key(p, e.meta.branch, e.meta.time_myr)) == Some(&1))
            };
            let mut c: Vec<(bool, u64, String)> = w
                .iter()
                .filter(|(k, e)| e.exact && e.meta.finished && unique(e) && k.as_str() != keep)
                .map(|(k, e)| {
                    (
                        self.detail.has_regions(k),
                        e.used.load(Ordering::Relaxed),
                        k.clone(),
                    )
                })
                .collect();
            c.sort();
            c.truncate(total - cap);
            c
        };
        cands.retain(|(_, _, id)| self.demote(id, Unload::FreeMemory));
        cands.into_iter().map(|(_, _, id)| id).collect()
    }

    /// Unloads a finished project world, keeping it listed as pending (rebuilt on open).
    fn demote(&self, id: &str, why: Unload) -> bool {
        let Some(e) = self.worlds.wr().remove(id) else {
            return false;
        };
        if let Some(p) = e
            .meta
            .project
            .as_deref()
            .and_then(|pid| self.project(pid).ok())
        {
            let mut list = p.stored_finished.lck();
            if !list.iter().any(|s| s.world_id == id) {
                list.push(StoredFinished {
                    world_id: id.to_string(),
                    branch: e.meta.branch,
                    time_myr: e.meta.time_myr,
                    config: Some(e.world.config.clone()),
                });
            }
        }
        match why {
            Unload::Released => self.forget(id),
            Unload::FreeMemory => {
                self.chronicles.lck().remove(id);
                self.detail.unload_world(id);
            }
        }
        true
    }

    /// Releases a world (HOST-02). Frames and previews are dropped; finished project worlds
    /// are unloaded but stay listed as pending (re-finished on open, like worlds of a
    /// reopened project file). Unknown ids are ignored.
    pub fn release_world(&self, id: &str) {
        let finished = match self.worlds.rd().get(id) {
            Some(e) => e.meta.finished && e.meta.project.is_some(),
            None => return,
        };
        if finished {
            self.demote(id, Unload::Released);
        } else {
            self.worlds.wr().remove(id);
            self.forget(id);
        }
    }

    /// Closes a project: drops it with all its worlds, chronicles and detail caches.
    pub fn close_project(&self, project_id: &str) {
        self.projects.wr().remove(project_id);
        let ids: Vec<String> = {
            let mut w = self.worlds.wr();
            let ids: Vec<String> = w
                .iter()
                .filter(|(_, e)| e.meta.project.as_deref() == Some(project_id))
                .map(|(k, _)| k.clone())
                .collect();
            for k in &ids {
                w.remove(k);
            }
            ids
        };
        for k in ids {
            self.forget(&k);
        }
    }

    /// Number of registered (in-memory) worlds.
    pub fn world_count(&self) -> usize {
        self.worlds.rd().len()
    }

    pub fn get(&self, id: &str) -> Option<Arc<World>> {
        let w = self.worlds.rd();
        let e = w.get(id)?;
        self.touch(e);
        Some(e.world.clone())
    }

    pub fn meta(&self, id: &str) -> Option<WorldMeta> {
        self.worlds.rd().get(id).map(|e| e.meta.clone())
    }

    /// Finished worlds of a project: (world id, branch, time).
    pub fn finished_worlds(&self, project: &str) -> Vec<(String, u32, f64)> {
        let mut v: Vec<(String, u32, f64)> = self
            .worlds
            .rd()
            .iter()
            .filter(|(_, e)| e.meta.finished && e.meta.project.as_deref() == Some(project))
            .map(|(k, e)| (k.clone(), e.meta.branch, e.meta.time_myr))
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// Marks a pending world as being rebuilt; `None` when another call already is (a
    /// double click must not run Phase F twice). The guard unmarks it when dropped.
    pub fn start_rebuild(&self, id: &str) -> Option<RebuildGuard<'_>> {
        self.rebuilding
            .lck()
            .insert(id.to_string())
            .then(|| RebuildGuard(self, id.to_string()))
    }

    /// Config of a registered world (does not count as a use for LRU eviction).
    pub fn world_config(&self, id: &str) -> Option<WorldConfig> {
        self.worlds.rd().get(id).map(|e| e.world.config.clone())
    }

    pub fn add_project(&self, name: String, config: WorldConfig, history: History) -> Arc<Project> {
        self.add_project_with(name, config, history, Replay::empty())
    }

    /// Registers a project with lazy replay state (a reopened project file).
    pub fn add_project_with(
        &self,
        name: String,
        config: WorldConfig,
        history: History,
        replay: Replay,
    ) -> Arc<Project> {
        let id = self.id("p");
        let p = Arc::new(Project {
            id: id.clone(),
            name: RwLock::new(name),
            config,
            history: RwLock::new(history),
            annotations: Mutex::new(EMPTY_ANNOTATIONS.into()),
            path: Mutex::new(None),
            replay,
            stored_finished: Mutex::new(Vec::new()),
            chronicle_edits: Mutex::new(Default::default()),
        });
        self.projects.wr().insert(id, p.clone());
        p
    }

    pub fn project(&self, id: &str) -> Result<Arc<Project>, String> {
        self.projects
            .rd()
            .get(id)
            .cloned()
            .ok_or_else(|| format!("unknown project {id}"))
    }

    pub fn new_job(&self) -> (String, Arc<AtomicBool>) {
        let id = self.id("j");
        let flag = Arc::new(AtomicBool::new(false));
        self.jobs.lck().insert(id.clone(), flag.clone());
        (id, flag)
    }

    pub fn end_job(&self, id: &str) {
        self.jobs.lck().remove(id);
    }

    pub fn cancel(&self, id: &str) {
        if let Some(f) = self.jobs.lck().get(id) {
            f.store(true, Ordering::Relaxed);
        }
    }
}
