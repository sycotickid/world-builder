//! The chronicle of a finished world (SPEC §6.10.1): generation with the plate-history
//! backdrop, caching, and the user's renames and notes (stored per finished world in the
//! project, applied to map labels, the inspector and exports).

use std::sync::Arc;

use worldcore::population::chronicle::{
    self, BackdropInput, Chronicle, ChronicleEdits, NameOverrides,
};
use worldcore::world::World;

use crate::api::R;
use crate::state::{AppState, WorldMeta};

/// FNV-1a 64.
fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Key of a finished world's chronicle edits in the project file: its branch, time and a
/// fingerprint of the config it was finished with (re-runs with a patched config produce a
/// different world, with its own edits).
pub fn world_key(meta: &WorldMeta, world: &World) -> String {
    let cfg = serde_json::to_vec(&world.config).unwrap_or_default();
    format!("{}@{}#{:016x}", meta.branch, meta.time_myr, fnv(&cfg))
}

/// The user's edits for a world (empty for worlds without a project), with the names
/// regenerated from civilization edits resolved (`ChronicleEdits::derived`).
pub fn edits(state: &AppState, world_id: &str) -> ChronicleEdits {
    let (Some(meta), Some(w)) = (state.meta(world_id), state.get(world_id)) else {
        return ChronicleEdits::default();
    };
    let Some(pid) = meta.project.clone() else {
        return ChronicleEdits::default();
    };
    let Ok(p) = state.project(&pid) else {
        return ChronicleEdits::default();
    };
    let mut e = p
        .chronicle_edits
        .lock()
        .expect("lock")
        .get(&world_key(&meta, &w))
        .cloned()
        .unwrap_or_default();
    if let Some(people) = &w.people {
        e.resolve_derived(people);
    }
    e
}

/// Renamed settlements, regions and peoples of a world.
pub fn overrides(state: &AppState, world_id: &str) -> NameOverrides {
    edits(state, world_id).overrides()
}

pub fn get_edits(state: &AppState, world_id: &str) -> R<String> {
    state.meta(world_id).ok_or("unknown world")?;
    serde_json::to_string(&edits(state, world_id)).map_err(|e| e.to_string())
}

pub fn save_edits(state: &AppState, world_id: &str, json: &str) -> R<()> {
    let e: ChronicleEdits =
        serde_json::from_str(json).map_err(|e| format!("invalid chronicle edits: {e}"))?;
    let meta = state.meta(world_id).ok_or("unknown world")?;
    let w = state.get(world_id).ok_or("unknown world")?;
    let pid = meta
        .project
        .clone()
        .ok_or("chronicle edits need a project world")?;
    let p = state.project(&pid)?;
    let key = world_key(&meta, &w);
    let e = e.normalized();
    let mut all = p.chronicle_edits.lock().expect("lock");
    if e.is_empty() {
        all.remove(&key);
    } else {
        all.insert(key, e);
    }
    Ok(())
}

/// Plate history of the world's branch up to its time (frame metrics and markers).
fn backdrop_input(state: &AppState, meta: &WorldMeta) -> Option<BackdropInput> {
    let pid = meta.project.as_ref()?;
    let p = state.project(pid).ok()?;
    let h = p.history.read().expect("lock");
    h.branch(meta.branch)?;
    let t = meta.time_myr + 1e-9;
    let metrics = h
        .frames(meta.branch)
        .iter()
        .filter(|f| f.time_myr <= t)
        .map(|f| f.metrics.clone())
        .collect();
    let markers = h
        .markers(meta.branch)
        .into_iter()
        .filter(|m| m.time_myr <= t)
        .collect();
    Some(BackdropInput {
        end_myr: meta.time_myr,
        metrics,
        markers,
    })
}

/// The (cached) chronicle of a world.
pub fn doc(state: &AppState, world_id: &str) -> R<Arc<Chronicle>> {
    if let Some(d) = state.chronicles.lock().expect("lock").get(world_id) {
        return Ok(d.clone());
    }
    let w = state.get(world_id).ok_or("unknown world")?;
    let meta = state.meta(world_id).ok_or("unknown world")?;
    let people = w
        .people
        .as_ref()
        .filter(|p| p.eras.is_some())
        .ok_or("this world has no population history")?;
    let input = backdrop_input(state, &meta);
    let d = Arc::new(chronicle::build(&w, people, input.as_ref()));
    let mut cache = state.chronicles.lock().expect("lock");
    if cache.len() > 8 {
        cache.clear();
    }
    cache.insert(world_id.to_string(), d.clone());
    Ok(d)
}

pub fn doc_json(state: &AppState, world_id: &str) -> R<String> {
    serde_json::to_string(&*doc(state, world_id)?).map_err(|e| e.to_string())
}

/// Markdown with renames and notes.
pub fn markdown(state: &AppState, world_id: &str) -> R<String> {
    let d = doc(state, world_id)?;
    Ok(chronicle::markdown::render(&d, &edits(state, world_id)))
}

/// JSON export: the document and the edits.
pub fn json_export(state: &AppState, world_id: &str) -> R<String> {
    #[derive(serde::Serialize)]
    struct Export<'a> {
        format: u32,
        engine_version: &'a str,
        chronicle: &'a Chronicle,
        edits: &'a ChronicleEdits,
    }
    let d = doc(state, world_id)?;
    let e = edits(state, world_id);
    serde_json::to_string_pretty(&Export {
        format: 1,
        engine_version: worldcore::ENGINE_VERSION,
        chronicle: &d,
        edits: &e,
    })
    .map_err(|e| e.to_string())
}

/// Printable history book (PDF).
pub fn book(state: &AppState, world_id: &str, progress: &(dyn Fn(f64) + Sync)) -> R<Vec<u8>> {
    let w = state.get(world_id).ok_or("unknown world")?;
    let d = doc(state, world_id)?;
    let e = edits(state, world_id);
    Ok(worldexport::book::render(&w, &d, &e, progress))
}

/// Applies renames to an inspector result (names are unique world-wide).
pub fn rename_cell_info(
    world: &World,
    names: &NameOverrides,
    info: &mut worldcore::inspect::CellInfo,
) {
    let Some(p) = &world.people else {
        return;
    };
    if names.is_empty() {
        return;
    }
    if let Some(r) = info.region.as_mut()
        && let Some(g) = p.regions.iter().find(|g| g.name == *r)
    {
        *r = names.region(p, g.id).to_string();
    }
    if let Some(s) = info.nearest_settlement.as_mut()
        && let Some(x) = p.settlements.iter().find(|x| x.name == s.name)
    {
        s.name = names.settlement(p, x.id).to_string();
    }
}
