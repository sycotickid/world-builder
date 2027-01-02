//! Patches of large high-detail areas, kept until the user removes the area
//! (`docs/design/region-detail.md`, "Large areas"). The desktop keeps them as files beside the
//! tile patches; the web keeps them compressed in memory.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::patchcache::{self, PatchStore};
use crate::sync::MutexExt;

/// Most bytes all large areas may take on disk.
pub const AREA_DISK_BYTES: u64 = 32 << 30;
/// Disk space areas always leave free.
pub const DISK_RESERVE_BYTES: u64 = 10 << 30;
/// Most bytes all large areas may take in the web version's memory.
pub const AREA_MEMORY_BYTES: u64 = 512 << 20;

/// Typical size (bytes) of a stored patch per level, over a few hundred solved patches.
pub const FILE_BYTES: [u64; 4] = [840_000, 1_520_000, 1_450_000, 1_400_000];

/// A [`PatchStore`] that can also hold whole areas: their patches are never evicted.
/// Keys that are not [`patchcache::patch_level`] names are ignored.
pub trait AreaStore: PatchStore {
    /// A name no area has had.
    fn new_area(&self) -> String;
    /// Bytes areas can still take.
    fn room(&self) -> u64;
    /// Bytes the protected patches that are not stored yet will take, about.
    fn promised(&self) -> u64;
    /// Bytes `files` will take, about, leaving out those some area protects.
    fn added(&self, files: &[String]) -> u64;
    /// Protects `files` (stored or still to come) from eviction for `area`.
    fn protect(&self, area: &str, files: Vec<String>);
    /// Stores a patch of an area. Returns whether it is there now.
    fn keep(&self, key: &str, bytes: &[u8]) -> bool;
    /// Whether a patch is stored and begins like one (emptied or overwritten files do not).
    fn whole(&self, key: &str) -> bool;
    /// Forgets a patch that cannot be read, so it is solved again.
    fn discard(&self, key: &str);
    /// Deletes an area's record, and its patches that no other area needs.
    fn release(&self, area: &str);
    /// Bytes stored for an area (patches shared with other areas included).
    fn held(&self, area: &str) -> u64;
    /// Whether areas outlive the process, with the record saved for each.
    fn persists(&self) -> bool {
        false
    }
    /// Saves an area's record. Returns whether it is there now.
    fn write_record(&self, _area: &str, _json: &[u8]) -> bool {
        true
    }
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

    pub fn stored(&mut self, key: &str, bytes: u64) {
        if let Some(entry) = self.files.get_mut(key) {
            entry.bytes = bytes;
        }
    }

    pub fn total(&self) -> u64 {
        self.files.values().map(|e| e.bytes).sum()
    }

    pub fn promised(&self) -> u64 {
        let missing = self.files.iter().filter(|(_, e)| e.bytes == 0);
        missing.map(|(key, _)| typical_bytes(key)).sum()
    }

    pub fn added(&self, files: &[String]) -> u64 {
        let new = files.iter().filter(|key| !self.contains(key));
        new.map(|key| typical_bytes(key)).sum()
    }

    /// The bytes stored once `size` bytes are kept under `key`.
    fn total_with(&self, key: &str, size: u64) -> u64 {
        self.total() - self.files.get(key).map_or(0, |e| e.bytes) + size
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

fn typical_bytes(key: &str) -> u64 {
    patchcache::patch_level(key).map_or(0, |level| FILE_BYTES[level])
}

/// Compressed area patches in memory, for hosts without a disk.
pub struct MemoryStore {
    cap_bytes: u64,
    files: Mutex<HashMap<String, Vec<u8>>>,
    protected: Mutex<Protected>,
    names: AtomicU64,
}

impl MemoryStore {
    pub fn new(cap_bytes: u64) -> Self {
        Self {
            cap_bytes,
            files: Mutex::default(),
            protected: Mutex::default(),
            names: AtomicU64::new(0),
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
    fn new_area(&self) -> String {
        format!("{:016x}", self.names.fetch_add(1, Ordering::Relaxed))
    }

    fn room(&self) -> u64 {
        self.cap_bytes.saturating_sub(self.protected.lck().total())
    }

    fn promised(&self) -> u64 {
        self.protected.lck().promised()
    }

    fn added(&self, files: &[String]) -> u64 {
        self.protected.lck().added(files)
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
        if !protected.contains(key) || protected.total_with(key, size) > self.cap_bytes {
            return false;
        }
        protected.stored(key, size);
        files.insert(key.to_string(), bytes.to_vec());
        true
    }

    fn whole(&self, key: &str) -> bool {
        self.contains(key)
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
