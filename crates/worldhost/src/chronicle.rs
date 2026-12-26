//! The chronicle of a finished world (SPEC §6.10.1): generation with the plate-history
//! backdrop, caching, and the user's renames and notes (stored per finished world in the
//! project, applied to map labels, the inspector and exports).

use std::collections::HashMap;
use std::sync::Arc;

use worldcore::population::chronicle::{
    self, BackdropInput, Chronicle, ChronicleEdits, NameOverrides,
};
use worldcore::world::World;

use crate::api::R;
use crate::state::{AppState, WorldMeta};
use crate::sync::{MutexExt, RwLockExt};

/// Generated chronicles kept at once (least recently used dropped first, HOST-40).
pub const CACHED_CHRONICLES: usize = 8;
/// Longest accepted rename (characters) and note (characters), HOST-21.
pub const MAX_RENAME_CHARS: usize = 1_000;
pub const MAX_NOTE_CHARS: usize = 100_000;
/// Most renames, notes, civilization edits and names in one civilization's list.
pub const MAX_EDIT_ENTRIES: usize = 100_000;
/// Largest chronicle-edits JSON accepted from the UI.
pub const MAX_EDITS_BYTES: usize = 16 << 20;

/// Least-recently-used cache of generated chronicles by world id.
#[derive(Default)]
pub struct ChronicleCache {
    entries: HashMap<String, (Arc<Chronicle>, u64)>,
    tick: u64,
}

impl ChronicleCache {
    pub fn get(&mut self, world_id: &str) -> Option<Arc<Chronicle>> {
        self.tick += 1;
        let tick = self.tick;
        self.entries.get_mut(world_id).map(|(d, used)| {
            *used = tick;
            d.clone()
        })
    }

    /// Inserts a chronicle, evicting the least recently used ones above
    /// [`CACHED_CHRONICLES`].
    pub fn insert(&mut self, world_id: String, doc: Arc<Chronicle>) {
        self.tick += 1;
        self.entries.insert(world_id, (doc, self.tick));
        while self.entries.len() > CACHED_CHRONICLES {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }

    pub fn remove(&mut self, world_id: &str) -> Option<Arc<Chronicle>> {
        self.entries.remove(world_id).map(|(d, _)| d)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, world_id: &str) -> bool {
        self.entries.contains_key(world_id)
    }
}

/// Bounds of user-written chronicle edits (HOST-21): from the UI and in project files.
pub fn check_edits(e: &ChronicleEdits) -> R<()> {
    let too_long = |what: &str, key: &str, value: &str, max: usize| {
        if key.chars().count() > MAX_RENAME_CHARS {
            return Err(format!(
                "a chronicle {what} key is longer than {MAX_RENAME_CHARS} characters"
            ));
        }
        if value.chars().count() > max {
            return Err(format!(
                "the chronicle {what} for {key} is longer than {max} characters"
            ));
        }
        Ok(())
    };
    if e.renames.len() + e.notes.len() + e.civilizations.len() > MAX_EDIT_ENTRIES {
        return Err(format!(
            "more than {MAX_EDIT_ENTRIES} chronicle renames, notes and civilization edits"
        ));
    }
    for (k, v) in &e.renames {
        too_long("rename", k, v, MAX_RENAME_CHARS)?;
    }
    for (k, v) in &e.notes {
        too_long("note", k, v, MAX_NOTE_CHARS)?;
    }
    for (k, c) in &e.civilizations {
        too_long("civilization", k, "", 0)?;
        if c.names.len() > MAX_EDIT_ENTRIES {
            return Err(format!(
                "civilization {k} has more than {MAX_EDIT_ENTRIES} names"
            ));
        }
        for n in &c.names {
            too_long("civilization name", k, n, MAX_RENAME_CHARS)?;
        }
    }
    Ok(())
}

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
    format!("{}@{}#{}", meta.branch, meta.time_myr, fingerprint(&cfg))
}

pub(crate) fn fingerprint(config_json: &[u8]) -> String {
    format!("{:016x}", fnv(config_json))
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
        .lck()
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
    if json.len() > MAX_EDITS_BYTES {
        return Err(format!(
            "chronicle edits are larger than {} MB",
            MAX_EDITS_BYTES >> 20
        ));
    }
    let e: ChronicleEdits =
        serde_json::from_str(json).map_err(|e| format!("invalid chronicle edits: {e}"))?;
    check_edits(&e)?;
    let meta = state.meta(world_id).ok_or("unknown world")?;
    let w = state.get(world_id).ok_or("unknown world")?;
    let pid = meta
        .project
        .clone()
        .ok_or("chronicle edits need a project world")?;
    let p = state.project(&pid)?;
    let key = world_key(&meta, &w);
    let e = e.normalized();
    let mut all = p.chronicle_edits.lck();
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
    let h = p.history.rd();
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
    if let Some(d) = state.chronicles.lck().get(world_id) {
        return Ok(d);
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
    state
        .chronicles
        .lck()
        .insert(world_id.to_string(), d.clone());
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

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_doc() -> Arc<Chronicle> {
        Arc::new(Chronicle::default())
    }

    /// The cache drops the least recently used chronicle, not all of them (HOST-40).
    #[test]
    fn chronicle_cache_evicts_least_recently_used() {
        let mut cache = ChronicleCache::default();
        for index in 0..CACHED_CHRONICLES {
            cache.insert(format!("w{index}"), empty_doc());
        }
        assert!(cache.get("w0").is_some());
        cache.insert("new".into(), empty_doc());
        assert_eq!(cache.len(), CACHED_CHRONICLES);
        assert!(cache.contains("w0") && cache.contains("new"));
        assert!(!cache.contains("w1"), "the least recently used entry goes");
        assert!(cache.remove("w0").is_some() && !cache.contains("w0"));
    }

    #[test]
    fn edit_limits() {
        let mut e = ChronicleEdits::default();
        e.renames.insert("s:1".into(), "Fine".into());
        e.notes.insert("era:0".into(), "n".repeat(MAX_NOTE_CHARS));
        assert!(check_edits(&e).is_ok());
        e.notes
            .insert("era:1".into(), "n".repeat(MAX_NOTE_CHARS + 1));
        assert!(check_edits(&e).is_err());
        e.notes.remove("era:1");
        e.renames
            .insert("k".repeat(MAX_RENAME_CHARS + 1), "key too long".into());
        assert!(check_edits(&e).is_err());
    }
}
