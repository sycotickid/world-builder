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
use worldcore::population::chronicle::{Chronicle, ChronicleEdits};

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
            let mut h = self.history.write().expect("lock");
            let end = h.branch(branch).map_or(t, |b| b.end_myr());
            if end + 1e-9 >= t {
                return Ok(());
            }
            h.run(branch, (end + REPLAY_CHUNK_MYR).min(t), ctx)?;
            let now = h.branch(branch).map_or(t, |b| b.end_myr());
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
                let id = self.history.write().expect("lock").fork(
                    parent,
                    op.fork_myr,
                    op.config.clone(),
                    op.name.clone(),
                );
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
        let mut created = self.replay.created.lock().expect("lock");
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
        let mut created = self.replay.created.lock().expect("lock");
        self.create_upto(&mut created, n - 1, ctx)
    }

    /// Branch operations as they will be saved: replayed branches from the history, pending
    /// ones from the file (so saving an untouched project round-trips exactly).
    pub fn branch_ops(&self) -> Vec<BranchOp> {
        let h = self.history.read().expect("lock");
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

pub const EMPTY_ANNOTATIONS: &str = r#"{"type":"FeatureCollection","features":[]}"#;

#[derive(Default)]
pub struct AppState {
    worlds: RwLock<HashMap<String, (Arc<World>, WorldMeta)>>,
    projects: RwLock<HashMap<String, Arc<Project>>>,
    jobs: Mutex<HashMap<String, Arc<AtomicBool>>>,
    next: AtomicU64,
    /// Detail-erosion patches for deep-zoom tiles (background solver + cache).
    pub detail: crate::detail::DetailService,
    /// Generated chronicles by world id (pure functions of the world and its history).
    pub chronicles: Mutex<HashMap<String, Arc<Chronicle>>>,
}

impl AppState {
    fn id(&self, prefix: &str) -> String {
        format!("{prefix}{}", self.next.fetch_add(1, Ordering::Relaxed) + 1)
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
        self.worlds
            .write()
            .expect("lock")
            .insert(id, (Arc::new(world), meta));
    }

    /// Frame worlds are cheap and numerous: keep only the latest few per project.
    pub fn prune_frames(&self, keep: &str) {
        let mut w = self.worlds.write().expect("lock");
        let mut frames: Vec<(u64, String)> = w
            .iter()
            .filter(|(_, (_, m))| !m.finished && m.project.is_some())
            .filter_map(|(k, _)| k[1..].parse::<u64>().ok().map(|n| (n, k.clone())))
            .collect();
        frames.sort();
        let excess = frames.len().saturating_sub(8);
        for (_, k) in frames.into_iter().take(excess) {
            if k != keep {
                w.remove(&k);
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<Arc<World>> {
        self.worlds
            .read()
            .expect("lock")
            .get(id)
            .map(|(w, _)| w.clone())
    }

    pub fn meta(&self, id: &str) -> Option<WorldMeta> {
        self.worlds
            .read()
            .expect("lock")
            .get(id)
            .map(|(_, m)| m.clone())
    }

    /// Finished worlds of a project: (world id, branch, time).
    pub fn finished_worlds(&self, project: &str) -> Vec<(String, u32, f64)> {
        let mut v: Vec<(String, u32, f64)> = self
            .worlds
            .read()
            .expect("lock")
            .iter()
            .filter(|(_, (_, m))| m.finished && m.project.as_deref() == Some(project))
            .map(|(k, (_, m))| (k.clone(), m.branch, m.time_myr))
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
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
        self.projects.write().expect("lock").insert(id, p.clone());
        p
    }

    pub fn project(&self, id: &str) -> Result<Arc<Project>, String> {
        self.projects
            .read()
            .expect("lock")
            .get(id)
            .cloned()
            .ok_or_else(|| format!("unknown project {id}"))
    }

    pub fn new_job(&self) -> (String, Arc<AtomicBool>) {
        let id = self.id("j");
        let flag = Arc::new(AtomicBool::new(false));
        self.jobs
            .lock()
            .expect("lock")
            .insert(id.clone(), flag.clone());
        (id, flag)
    }

    pub fn end_job(&self, id: &str) {
        self.jobs.lock().expect("lock").remove(id);
    }

    pub fn cancel(&self, id: &str) {
        if let Some(f) = self.jobs.lock().expect("lock").get(id) {
            f.store(true, Ordering::Relaxed);
        }
    }
}
