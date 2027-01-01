//! Patches of large high-detail areas, kept until the user removes the area
//! (`docs/design/region-detail.md`, "Large areas"). The desktop keeps them as files beside the
//! tile patches; the web keeps them compressed in memory.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::patchcache::PatchStore;
use crate::sync::MutexExt;

/// Most bytes all large areas may take on disk.
pub const AREA_DISK_BYTES: u64 = 32 << 30;
/// Disk space areas always leave free.
pub const DISK_RESERVE_BYTES: u64 = 10 << 30;
/// Most bytes all large areas may take in the web version's memory.
pub const AREA_MEMORY_BYTES: u64 = 512 << 20;

/// A [`PatchStore`] that can also hold whole areas: their patches are never evicted.
pub trait AreaStore: PatchStore {
    /// Bytes areas can still take.
    fn room(&self) -> u64;
    /// Protects `files` (stored or still to come) from eviction for `area`.
    fn protect(&self, area: &str, files: Vec<String>);
    /// Stores a patch of an area. Returns whether it is there now.
    fn keep(&self, key: &str, bytes: &[u8]) -> bool;
    /// Forgets a patch that cannot be read, so it is solved again.
    fn discard(&self, key: &str);
    /// Deletes an area's patches that no other area protects, and its record.
    fn release(&self, area: &str);
    /// Bytes stored for an area (patches shared with other areas included).
    fn held(&self, area: &str) -> u64;
    /// Whether areas outlive the process, with the record saved for each.
    fn persists(&self) -> bool {
        false
    }
    fn write_record(&self, _area: &str, _json: &[u8]) {}
    /// Names and contents of all saved records.
    fn records(&self) -> Vec<(String, Vec<u8>)> {
        Vec::new()
    }
    fn write_note(&self, _name: &str, _json: &[u8]) {}
    fn read_note(&self, _name: &str) -> Option<Vec<u8>> {
        None
    }
}

/// Which patches each area protects, and the sizes of those stored.
#[derive(Default)]
pub struct Protected {
    areas: HashMap<String, Vec<String>>,
    files: HashMap<String, Entry>,
}

#[derive(Default)]
struct Entry {
    areas: u32,
    bytes: u64,
}

impl Protected {
    pub fn contains(&self, key: &str) -> bool {
        self.files.contains_key(key)
    }

    pub fn is_empty(&self) -> bool {
        self.areas.is_empty()
    }

    pub fn stored(&mut self, key: &str, bytes: u64) {
        if let Some(entry) = self.files.get_mut(key) {
            entry.bytes = bytes;
        }
    }

    pub fn total(&self) -> u64 {
        self.files.values().map(|e| e.bytes).sum()
    }

    pub fn held(&self, area: &str) -> u64 {
        self.areas
            .get(area)
            .into_iter()
            .flatten()
            .filter_map(|key| self.files.get(key))
            .map(|e| e.bytes)
            .sum()
    }

    /// Adds an area; `size` gives the bytes already stored under a key.
    pub fn add(&mut self, area: &str, files: Vec<String>, size: impl Fn(&str) -> u64) {
        self.remove(area);
        for key in &files {
            let entry = self.files.entry(key.clone()).or_insert_with(|| Entry {
                areas: 0,
                bytes: size(key),
            });
            entry.areas += 1;
        }
        self.areas.insert(area.to_string(), files);
    }

    /// Removes an area and returns the patches nothing protects any more.
    pub fn remove(&mut self, area: &str) -> Vec<String> {
        let mut free = Vec::new();
        for key in self.areas.remove(area).into_iter().flatten() {
            let Some(entry) = self.files.get_mut(&key) else {
                continue;
            };
            entry.areas -= 1;
            if entry.areas == 0 {
                self.files.remove(&key);
                free.push(key);
            }
        }
        free
    }
}

/// Compressed area patches in memory, for hosts without a disk.
pub struct MemoryStore {
    cap_bytes: u64,
    files: Mutex<HashMap<String, Vec<u8>>>,
    protected: Mutex<Protected>,
}

impl MemoryStore {
    pub fn new(cap_bytes: u64) -> Self {
        Self {
            cap_bytes,
            files: Mutex::default(),
            protected: Mutex::default(),
        }
    }
}

impl PatchStore for MemoryStore {
    fn load(&self, key: &str) -> Option<Vec<u8>> {
        self.files.lck().get(key).cloned()
    }

    fn contains(&self, key: &str) -> bool {
        self.files.lck().contains_key(key)
    }

    /// Only areas are kept: other patches are cheap to have in the patch cache only.
    fn save(&self, key: &str, bytes: &[u8]) {
        self.keep(key, bytes);
    }

    fn areas(&self) -> Option<&dyn AreaStore> {
        Some(self)
    }
}

impl AreaStore for MemoryStore {
    fn room(&self) -> u64 {
        self.cap_bytes.saturating_sub(self.protected.lck().total())
    }

    fn protect(&self, area: &str, files: Vec<String>) {
        let have = self.files.lck();
        self.protected.lck().add(area, files, |key| {
            have.get(key).map_or(0, |bytes| bytes.len() as u64)
        });
    }

    fn keep(&self, key: &str, bytes: &[u8]) -> bool {
        let mut files = self.files.lck();
        let mut protected = self.protected.lck();
        let size = bytes.len() as u64;
        if !protected.contains(key) || protected.total() + size > self.cap_bytes {
            return false;
        }
        protected.stored(key, size);
        files.insert(key.to_string(), bytes.to_vec());
        true
    }

    fn discard(&self, key: &str) {
        self.files.lck().remove(key);
        self.protected.lck().stored(key, 0);
    }

    fn release(&self, area: &str) {
        let mut files = self.files.lck();
        for key in self.protected.lck().remove(area) {
            files.remove(&key);
        }
    }

    fn held(&self, area: &str) -> u64 {
        self.protected.lck().held(area)
    }
}
