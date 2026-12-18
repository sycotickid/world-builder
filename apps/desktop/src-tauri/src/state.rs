//! In-memory registry of worlds served to the UI. Persistence (project store) arrives with M3.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use worldcore::world::World;

#[derive(Default)]
pub struct AppState {
    worlds: RwLock<HashMap<String, Arc<World>>>,
    next: AtomicU64,
}

impl AppState {
    pub fn insert(&self, world: World) -> String {
        let id = format!("w{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        self.worlds
            .write()
            .expect("lock")
            .insert(id.clone(), Arc::new(world));
        id
    }

    pub fn get(&self, id: &str) -> Option<Arc<World>> {
        self.worlds.read().expect("lock").get(id).cloned()
    }
}
