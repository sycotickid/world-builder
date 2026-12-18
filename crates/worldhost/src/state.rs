//! In-memory registry of projects, worlds and jobs served to the UI.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::world::World;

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
}

impl AppState {
    fn id(&self, prefix: &str) -> String {
        format!("{prefix}{}", self.next.fetch_add(1, Ordering::Relaxed) + 1)
    }

    pub fn insert_world(&self, world: World, meta: WorldMeta) -> String {
        let id = self.id("w");
        self.worlds
            .write()
            .expect("lock")
            .insert(id.clone(), (Arc::new(world), meta));
        id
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
        let id = self.id("p");
        let p = Arc::new(Project {
            id: id.clone(),
            name: RwLock::new(name),
            config,
            history: RwLock::new(history),
            annotations: Mutex::new(EMPTY_ANNOTATIONS.into()),
            path: Mutex::new(None),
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
