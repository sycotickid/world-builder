//! Persistent cache of solved detail-erosion patches (SPEC §7.4; reasoning and numbers in
//! `docs/design/detail-erosion.md`, "Persisting solved patches").
//!
//! A level-1 patch takes ~4 s of one core to solve and ~1.3 MB to store, and reading one back
//! takes a few milliseconds, so re-opening a project (or revisiting a range after the
//! in-memory LRU dropped it) is ~1000× cheaper from disk. Patches are never part of the
//! `.terracana` project file: they are a pure function of the world and the engine and can
//! always be recomputed.
//!
//! - **Key**: `(engine version, world fingerprint, solver probe, level parameters, patch)`.
//!   The world fingerprint hashes every world field the solve reads (config, elevation,
//!   runoff, lakes). The solver probe is the hash of a tiny real patch solve on that world, so
//!   a change to the solver code invalidates old entries even without an engine version bump.
//! - **Format**: header (ids, domain, stats, key and payload checksums) + byte-plane-shuffled
//!   fields, deflated. Lossless: a loaded patch is bit-identical to a recomputed one
//!   (test `loaded_patches_are_bit_identical`).
//! - **Store**: [`PatchStore`] is host-provided. Desktop: [`DirStore`], files in the app cache
//!   directory with a byte cap and least-recently-used eviction (by modification time, touched
//!   on read); patches of high-detail areas are in its `areas` folder, which eviction never
//!   looks into, also not that of another running app. Web: none yet (IndexedDB is asynchronous; see the design note).

use worldcore::detail::{Areas, CubeGrid, DetailParams, Patch, PatchId, SolveStats, solve_patch};
use worldcore::hashing::Fingerprint;
use worldcore::world::World;

use crate::areafiles::AreaStore;

/// Bump when the file format changes.
const FORMAT: u32 = 4;
const MAGIC: &[u8; 4] = b"TCDP";
/// Last byte of the payload: which [`Areas`] it holds.
const ONE_AREA: u8 = 1;
const TWO_AREAS: u8 = 2;

/// Host storage for encoded patches (keys are file-name safe).
pub trait PatchStore: Send + Sync {
    fn load(&self, key: &str) -> Option<Vec<u8>>;
    fn save(&self, key: &str, bytes: &[u8]);
    /// Whether an entry exists (for estimates; a later `load` may still miss).
    fn contains(&self, key: &str) -> bool {
        self.load(key).is_some()
    }
    /// Evicts what is over the cap, if the host's store has one.
    fn prune(&self) {}
    /// The same store as a keeper of whole areas, if it can be one.
    fn areas(&self) -> Option<&dyn AreaStore> {
        None
    }
}

/// Identity of a world for the patch cache: engine version, the world fields detail
/// erosion reads, and a probe solve (catches solver changes).
pub fn world_key(world: &World, probe_prm: &DetailParams) -> u64 {
    let mut f = Fingerprint::default();
    f.bytes(worldcore::ENGINE_VERSION.as_bytes());
    f.bytes(&FORMAT.to_le_bytes());
    // Serialized config (stable, field-order deterministic), not Debug output (HOST-28).
    f.bytes(&serde_json::to_vec(&world.config).unwrap_or_default());
    f.f64s(&[world.time_myr, world.mesh.spacing]);
    f.bytes(&(world.mesh.len() as u64).to_le_bytes());
    f.f32s(&world.elevation);
    if let Some(h) = world.hydro.as_ref() {
        f.f32s(&h.runoff_mm)
            .f32s(&h.ground_runoff_mm)
            .u32s(&h.lake)
            .f32s(&h.lake_level)
            .bytes(&h.under_ice.iter().map(|&b| u8::from(b)).collect::<Vec<_>>());
    }
    if let Some(g) = world.geology.as_ref() {
        f.f32s(&g.erodibility)
            .f32s(&g.uplift_recent_m)
            .f32s(&g.uplift);
    }
    // Probe: a tiny patch of the real world through the real solver.
    let mut prm = *probe_prm;
    (prm.patch, prm.margin, prm.blend) = (12, 4, 2);
    prm.solver.iterations = 3;
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let coarse = worldcore::detail::Coarse::new(world, &prm.relief);
    f.f64s(&coarse.area_m2).f64s(&coarse.shape_m2);
    let probe = solve_patch(
        world,
        &coarse,
        &grid,
        &prm,
        None,
        PatchId {
            face: 0,
            pi: 0,
            pj: 0,
        },
    );
    f.f32s(&probe.height).bytes(&probe.dir);
    match &probe.areas {
        Areas::Same(areas) => f.f32s(areas),
        Areas::NearIce { shape, water } => f
            .bytes(&shuffled(shape, u16::to_le_bytes))
            .bytes(&shuffled(water, u16::to_le_bytes)),
    };
    f.finish()
}

/// Cache key (file name) of one patch.
pub fn patch_key(world_key: u64, level: usize, prm: &DetailParams, id: PatchId) -> String {
    let mut f = Fingerprint::default();
    f.bytes(&world_key.to_le_bytes())
        .bytes(&(level as u64).to_le_bytes())
        .bytes(format!("{prm:?}").as_bytes())
        .bytes(&[id.face])
        .u32s(&[id.pi, id.pj]);
    format!("{}-{}.tcdp", f.hex(), level)
}

/// The level in a name of exactly the form [`patch_key`] gives; `None` for any other text, so a
/// name read from a file can never be a path.
pub fn patch_level(key: &str) -> Option<usize> {
    let (hash, level) = key.strip_suffix(".tcdp")?.split_once('-')?;
    let level = match level.as_bytes() {
        [digit @ b'0'..=b'3'] => usize::from(digit - b'0'),
        _ => return None,
    };
    is_hash(hash).then_some(level)
}

/// Whether a text is a [`Fingerprint`] as written in file names.
pub fn is_hash(text: &str) -> bool {
    text.len() == 16 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Bytes of a file before its compressed fields.
pub const HEADER_BYTES: usize = 105;
/// Where the key hash is in the header.
const KEY_HASH_AT: usize = 89;

/// Whether `start`, the first [`HEADER_BYTES`] of a file, begins a patch stored under `key`.
pub fn is_header_of(start: &[u8], key: &str) -> bool {
    start.len() == HEADER_BYTES
        && start[..4] == *MAGIC
        && start[4..8] == FORMAT.to_le_bytes()
        && start[KEY_HASH_AT..KEY_HASH_AT + 8] == key_hash(key).to_le_bytes()
}

fn checksum(raw: &[u8]) -> u64 {
    Fingerprint::default().bytes(raw).finish()
}

/// Byte-plane shuffle: all first bytes, then all second bytes, … (the fields compress far
/// better this way: exponents and high mantissa bytes are smooth).
fn shuffled<T: Copy, const N: usize>(values: &[T], to_bytes: fn(T) -> [u8; N]) -> Vec<u8> {
    let bytes: Vec<[u8; N]> = values.iter().map(|&value| to_bytes(value)).collect();
    (0..N)
        .flat_map(|plane| bytes.iter().map(move |b| b[plane]))
        .collect()
}

fn unshuffled<T, const N: usize>(bytes: &[u8], from_bytes: fn([u8; N]) -> T) -> Vec<T> {
    let n = bytes.len() / N;
    (0..n)
        .map(|k| from_bytes(std::array::from_fn(|plane| bytes[plane * n + k])))
        .collect()
}

/// Encodes a patch (lossless).
pub fn encode(p: &Patch, key_hash: u64) -> Vec<u8> {
    let mut raw = shuffled(&p.height, f32::to_le_bytes);
    raw.extend_from_slice(&p.dir);
    match &p.areas {
        Areas::Same(areas) => {
            raw.extend(shuffled(areas, f32::to_le_bytes));
            raw.push(ONE_AREA);
        }
        Areas::NearIce { shape, water } => {
            raw.extend(shuffled(shape, u16::to_le_bytes));
            raw.extend(shuffled(water, u16::to_le_bytes));
            raw.push(TWO_AREAS);
        }
    }
    let body = miniz_oxide::deflate::compress_to_vec(&raw, 4);
    let mut out = Vec::with_capacity(body.len() + 80);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT.to_le_bytes());
    out.push(p.id.face);
    out.extend_from_slice(&p.id.pi.to_le_bytes());
    out.extend_from_slice(&p.id.pj.to_le_bytes());
    out.extend_from_slice(&p.i0.to_le_bytes());
    out.extend_from_slice(&p.j0.to_le_bytes());
    out.extend_from_slice(&(p.nx as u32).to_le_bytes());
    out.extend_from_slice(&(p.ny as u32).to_le_bytes());
    out.extend_from_slice(&p.stats.lp_error_m.to_le_bytes());
    out.extend_from_slice(&p.stats.reroute_frac.to_le_bytes());
    for v in [
        p.stats.relief_ratio,
        p.stats.inflow_km2,
        p.stats.inflow_leak_km2,
        p.stats.capped_frac,
    ] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&key_hash.to_le_bytes());
    out.extend_from_slice(&checksum(&raw).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (a, b) = self.0.split_at_checked(N)?;
        self.0 = b;
        a.try_into().ok()
    }
}

/// Decodes a patch written by [`encode`]; `None` if it is corrupt or for another key/patch.
pub fn decode(b: &[u8], key_hash: u64, id: PatchId) -> Option<Patch> {
    let mut r = Reader(b);
    if &r.take::<4>()? != MAGIC || u32::from_le_bytes(r.take()?) != FORMAT {
        return None;
    }
    let face = r.take::<1>()?[0];
    let pi = u32::from_le_bytes(r.take()?);
    let pj = u32::from_le_bytes(r.take()?);
    let i0 = i64::from_le_bytes(r.take()?);
    let j0 = i64::from_le_bytes(r.take()?);
    let nx = u32::from_le_bytes(r.take()?) as usize;
    let ny = u32::from_le_bytes(r.take()?) as usize;
    let lp_error_m = f64::from_le_bytes(r.take()?);
    let reroute_frac = f64::from_le_bytes(r.take()?);
    let relief_ratio = f64::from_le_bytes(r.take()?);
    let inflow_km2 = f64::from_le_bytes(r.take()?);
    let inflow_leak_km2 = f64::from_le_bytes(r.take()?);
    let capped_frac = f64::from_le_bytes(r.take()?);
    let kh = u64::from_le_bytes(r.take()?);
    let sum = u64::from_le_bytes(r.take()?);
    // Checked: on 32-bit targets a corrupt header could wrap the product past the limit.
    let n = nx.checked_mul(ny)?;
    if (PatchId { face, pi, pj }) != id || kh != key_hash || n == 0 || n > 1 << 24 {
        return None;
    }
    let raw = miniz_oxide::inflate::decompress_to_vec_with_limit(r.0, n * 9 + 1).ok()?;
    if checksum(&raw) != sum || raw.len() != n * 9 + 1 {
        return None;
    }
    let height = unshuffled(&raw[..n * 4], f32::from_le_bytes);
    let dir = raw[n * 4..n * 5].to_vec();
    let areas = match raw[n * 9] {
        ONE_AREA => Areas::Same(unshuffled(&raw[n * 5..n * 9], f32::from_le_bytes)),
        TWO_AREAS => Areas::NearIce {
            shape: unshuffled(&raw[n * 5..n * 7], u16::from_le_bytes),
            water: unshuffled(&raw[n * 7..n * 9], u16::from_le_bytes),
        },
        _ => return None,
    };
    Some(Patch {
        id,
        i0,
        j0,
        nx,
        ny,
        height,
        areas,
        dir,
        stats: SolveStats {
            lp_error_m,
            reroute_frac,
            relief_ratio,
            inflow_km2,
            inflow_leak_km2,
            capped_frac,
        },
    })
}

/// Hash of a key string (stored in the file to reject renamed / colliding entries).
pub fn key_hash(key: &str) -> u64 {
    Fingerprint::default().bytes(key.as_bytes()).finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldcore::config::{Quality, WorldConfig};
    use worldcore::hydro::Hydrology;

    fn world() -> World {
        let mut world = worldcore::terrain::noise_world(&WorldConfig {
            quality: Quality::Draft,
            ..Default::default()
        });
        worldcore::hydro::simulate(&mut world, &worldcore::progress::Ctx::silent()).unwrap();
        let hydro = world.hydro.as_mut().unwrap();
        hydro.runoff_mm.fill(5000.0);
        hydro.melt_mm.fill(1000.0);
        hydro.ground_runoff_mm.fill(4000.0);
        world
    }

    /// Settings as the app sends them, long fractions too, keep a world's key when its project
    /// is saved and opened.
    #[test]
    fn settings_read_from_json_keep_their_key() {
        for lon in [
            "12.246913578000001",
            "13.444444431299999",
            "-77.03712345678901",
        ] {
            let sent = format!(
                r#"{{"quality":"draft","tectonics":{{"continentalSeeds":[{{"lat":1.1500000000000001,"lon":{lon}}}]}}}}"#
            );
            let read: WorldConfig = serde_json::from_str(&sent).unwrap();
            assert_eq!(read.tectonics.continental_seeds.len(), 1);
            let saved = serde_json::to_vec(&read).unwrap();
            let opened: WorldConfig = serde_json::from_slice(&saved).unwrap();
            assert_eq!(serde_json::to_vec(&opened).unwrap(), saved, "{lon}");
        }
    }

    /// Every field of the water balance that the detailed ground reads is part of the key.
    #[test]
    fn the_key_covers_water_and_ice() {
        let mut world = world();
        let prm = DetailParams::new(160.0);
        let before = world_key(&world, &prm);
        assert_eq!(before, world_key(&world, &prm));
        let c = (0..world.mesh.len()).find(|&c| world.is_land(c)).unwrap();
        let changes: [fn(&mut Hydrology, usize); 4] = [
            |hydro, c| hydro.runoff_mm[c] += 1.0,
            |hydro, c| hydro.melt_mm[c] += 1.0,
            |hydro, c| hydro.ground_runoff_mm[c] += 1.0,
            |hydro, c| hydro.under_ice[c] ^= true,
        ];
        for (k, change) in changes.into_iter().enumerate() {
            let water = world.hydro.clone();
            change(world.hydro.as_mut().unwrap(), c);
            assert_ne!(world_key(&world, &prm), before, "change {k}");
            world.hydro = water;
        }
    }

    /// Only names of the form the app gives its patches count as patches.
    #[test]
    fn a_path_is_no_patch_name() {
        let id = PatchId {
            face: 0,
            pi: 1,
            pj: 1,
        };
        let key = patch_key(7, 2, &DetailParams::new(4.0), id);
        assert_eq!(patch_level(&key), Some(2));
        for other in [
            format!("../{key}"),
            format!("/{key}"),
            format!("..\\{key}"),
            key.to_uppercase(),
            key.replace("-2", "-4"),
            key.replace("-2", "-12"),
            format!("{key}.json"),
            key[1..].to_string(),
            "world.terracana".to_string(),
            String::new(),
        ] {
            assert_eq!(patch_level(&other), None, "{other}");
        }
    }

    /// Patches near ice carry a second drainage area, which the file keeps.
    #[test]
    fn a_patch_near_ice_is_read_back_whole() {
        let mut world = world();
        let hydro = world.hydro.as_mut().unwrap();
        hydro.under_ice.fill(true);
        let mut prm = DetailParams::new(160.0);
        (prm.patch, prm.margin, prm.blend) = (12, 4, 2);
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let coarse = worldcore::detail::Coarse::new(&world, &prm.relief);
        let id = PatchId {
            face: 0,
            pi: 1,
            pj: 1,
        };
        let patch = solve_patch(&world, &coarse, &grid, &prm, None, id);
        let file = encode(&patch, 7);
        let read = decode(&file, 7, id).unwrap();
        assert!(matches!(patch.areas, Areas::NearIce { .. }));
        assert_eq!(read.areas, patch.areas);
        let key = patch_key(7, 0, &prm, id);
        let named = encode(&patch, key_hash(&key));
        assert_eq!((read.height, read.dir), (patch.height, patch.dir));
        assert!(is_header_of(&named[..HEADER_BYTES], &key));
        assert!(!is_header_of(
            &named[..HEADER_BYTES],
            &patch_key(8, 0, &prm, id)
        ));
        assert!(!is_header_of(&[0; HEADER_BYTES], &key));
        let mut broken = file;
        let last = broken.len() - 1;
        broken[last] ^= 1;
        assert!(decode(&broken, 7, id).is_none());
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use dir::DirStore;

#[cfg(not(target_arch = "wasm32"))]
mod dir {
    use std::collections::HashSet;
    use std::io::{Read, Write};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::SystemTime;

    use super::{HEADER_BYTES, PatchStore, is_hash, is_header_of, patch_level};
    use crate::areafiles::{AREA_DISK_BYTES, AreaStore, DISK_RESERVE_BYTES, Protected};
    use crate::sync::MutexExt;

    /// Folder of the areas' patches and records, and the extensions of patches, records
    /// (notes too) and files being written.
    const AREAS: &str = "areas";
    const PATCH: &str = "tcdp";
    const JSON: &str = "json";
    const TEMPORARY: &str = "tmp";

    /// Files in one directory, capped at `cap_bytes` (least recently used evicted). Patches of
    /// areas ([`AreaStore`]) are in a folder of their own, never evicted, and do not count
    /// towards that cap.
    pub struct DirStore {
        dir: PathBuf,
        cap_bytes: u64,
        writes: AtomicU64,
        names: AtomicU64,
        prune: Mutex<()>,
        protected: Mutex<Protected>,
        /// Free disk space (bytes) where the files are; tests replace it.
        free: Box<dyn Fn() -> u64 + Send + Sync>,
        /// Most bytes that the files of all areas may take.
        area_limit: u64,
    }

    /// The part of an area's record that says which patches it needs.
    #[derive(serde::Deserialize)]
    struct RecordedFiles {
        files: Vec<String>,
    }

    impl DirStore {
        pub fn new(dir: PathBuf, cap_bytes: u64) -> Self {
            let root = dir.clone();
            let free = Box::new(move || free_bytes(&root));
            Self::with_free_space(dir, cap_bytes, free)
        }

        /// [`DirStore::new`] with another measure of the free disk space (bytes).
        pub fn with_free_space(
            dir: PathBuf,
            cap_bytes: u64,
            free: Box<dyn Fn() -> u64 + Send + Sync>,
        ) -> Self {
            let s = Self {
                dir,
                cap_bytes,
                writes: AtomicU64::new(0),
                names: AtomicU64::new(0),
                prune: Mutex::new(()),
                protected: Mutex::default(),
                free,
                area_limit: AREA_DISK_BYTES,
            };
            s.return_orphans();
            s.prune();
            s
        }

        #[cfg(test)]
        pub fn with_area_limit(mut self, bytes: u64) -> Self {
            self.area_limit = bytes;
            self
        }

        fn area_path(&self, key: &str) -> PathBuf {
            self.dir.join(AREAS).join(key)
        }

        fn record_path(&self, area: &str) -> PathBuf {
            self.area_path(area).with_extension(JSON)
        }

        fn record_paths(&self) -> Vec<(String, PathBuf)> {
            files_with(&self.dir.join(AREAS), JSON)
                .into_iter()
                .filter_map(|path| {
                    let name = path.file_stem()?.to_str()?.to_string();
                    is_hash(&name).then_some((name, path))
                })
                .collect()
        }

        /// Every patch some record on disk names, those of other running apps too. `None` if a
        /// record cannot be read: then nothing is known to be free.
        fn recorded(&self) -> Option<HashSet<String>> {
            let mut all = HashSet::new();
            for (_, path) in self.record_paths() {
                let record = match std::fs::read(&path) {
                    Ok(json) => serde_json::from_slice::<RecordedFiles>(&json).ok()?,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(_) => return None,
                };
                all.extend(record.files);
            }
            Some(all)
        }

        /// Hands area patches no record names (left by a crash) to the evictable ones.
        fn return_orphans(&self) {
            let patches = files_with(&self.dir.join(AREAS), PATCH);
            if patches.is_empty() {
                return;
            }
            let Some(recorded) = self.recorded() else {
                return;
            };
            for path in patches {
                if let Some(name) = path.file_name().and_then(|name| name.to_str())
                    && !recorded.contains(name)
                {
                    let _ = std::fs::rename(&path, self.dir.join(name));
                }
            }
        }

        /// Writes to a temporary file, then renames it, so readers never see a partial file;
        /// with `durable`, not after a power cut either.
        fn write(&self, path: &Path, bytes: &[u8], durable: bool) -> bool {
            let Some(parent) = path.parent() else {
                return false;
            };
            if std::fs::create_dir_all(parent).is_err() {
                return false;
            }
            let mut temporary = path.as_os_str().to_owned();
            temporary.push(format!(".{}.{TEMPORARY}", std::process::id()));
            let temporary = PathBuf::from(temporary);
            let written = std::fs::File::create(&temporary).and_then(|mut file| {
                file.write_all(bytes)?;
                if durable { file.sync_all() } else { Ok(()) }
            });
            let done = written.is_ok() && std::fs::rename(&temporary, path).is_ok();
            if !done {
                let _ = std::fs::remove_file(&temporary);
            }
            done
        }

        /// (entries, bytes) currently stored for tiles.
        pub fn usage(&self) -> (usize, u64) {
            let e = self.entries();
            (e.len(), e.iter().map(|x| x.1).sum())
        }

        /// Deletes `.tmp` files left by a crash between write and rename (HOST-27).
        fn remove_stale_tmp(&self) {
            let now = SystemTime::now();
            for path in files_with(&self.dir, TEMPORARY)
                .into_iter()
                .chain(files_with(&self.dir.join(AREAS), TEMPORARY))
            {
                let old = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| now.duration_since(t).ok())
                    .is_some_and(|d| d.as_secs() > 60);
                if old {
                    let _ = std::fs::remove_file(path);
                }
            }
        }

        fn entries(&self) -> Vec<(SystemTime, u64, PathBuf)> {
            files_with(&self.dir, PATCH)
                .into_iter()
                .filter_map(|path| {
                    let m = std::fs::metadata(&path).ok()?;
                    Some((m.modified().ok()?, m.len(), path))
                })
                .collect()
        }

        /// Deletes least-recently-used entries until under 90 % of the cap.
        pub fn prune(&self) {
            let Ok(_g) = self.prune.try_lock() else {
                return;
            };
            self.remove_stale_tmp();
            let mut e = self.entries();
            let mut total: u64 = e.iter().map(|x| x.1).sum();
            if total <= self.cap_bytes {
                return;
            }
            e.sort();
            let goal = self.cap_bytes / 10 * 9;
            for (_, len, path) in e {
                if total <= goal {
                    break;
                }
                if std::fs::remove_file(&path).is_ok() {
                    total = total.saturating_sub(len);
                }
            }
        }
    }

    impl PatchStore for DirStore {
        fn load(&self, key: &str) -> Option<Vec<u8>> {
            patch_level(key)?;
            if let Ok(bytes) = std::fs::read(self.area_path(key)) {
                return Some(bytes);
            }
            let path = self.dir.join(key);
            let b = std::fs::read(&path).ok()?;
            // Touch: eviction is by modification time.
            if let Ok(f) = std::fs::File::options().write(true).open(&path) {
                let _ = f.set_modified(SystemTime::now());
            }
            Some(b)
        }

        fn contains(&self, key: &str) -> bool {
            patch_level(key).is_some()
                && (self.area_path(key).is_file() || self.dir.join(key).is_file())
        }

        fn save(&self, key: &str, bytes: &[u8]) {
            if patch_level(key).is_none() {
                return;
            }
            if self.protected.lck().contains(key) {
                self.keep(key, bytes);
                return;
            }
            self.write(&self.dir.join(key), bytes, false);
            if self.writes.fetch_add(1, Ordering::Relaxed) % 16 == 15 {
                self.prune();
            }
        }

        fn prune(&self) {
            DirStore::prune(self);
        }

        fn areas(&self) -> Option<&dyn AreaStore> {
            Some(self)
        }
    }

    impl AreaStore for DirStore {
        fn new_area(&self) -> String {
            loop {
                let now = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos());
                let mut hash = worldcore::hashing::Fingerprint::default();
                hash.bytes(&now.to_le_bytes())
                    .bytes(&std::process::id().to_le_bytes())
                    .bytes(&self.names.fetch_add(1, Ordering::Relaxed).to_le_bytes());
                let name = hash.hex();
                if !self.record_path(&name).exists() {
                    return name;
                }
            }
        }

        fn room(&self) -> u64 {
            self.area_limit
                .saturating_sub(self.protected.lck().total())
                .min((self.free)().saturating_sub(DISK_RESERVE_BYTES))
        }

        fn promised(&self) -> u64 {
            self.protected.lck().promised()
        }

        fn added(&self, files: &[String]) -> u64 {
            self.protected.lck().added(files)
        }

        fn protect(&self, area: &str, mut files: Vec<String>) {
            files.retain(|key| patch_level(key).is_some());
            let _ = std::fs::create_dir_all(self.dir.join(AREAS));
            // Patches solved for tiles join the area's.
            let size = |key: &str| {
                let path = self.area_path(key);
                let there = std::fs::metadata(&path).or_else(|_| {
                    std::fs::rename(self.dir.join(key), &path)?;
                    std::fs::metadata(&path)
                });
                there.map_or(0, |metadata| metadata.len())
            };
            self.protected.lck().add(area, files, size);
        }

        fn keep(&self, key: &str, bytes: &[u8]) -> bool {
            let size = bytes.len() as u64;
            if !self.protected.lck().contains(key) || self.room() < size {
                return false;
            }
            let path = self.area_path(key);
            if !self.write(&path, bytes, true) {
                return false;
            }
            let mut protected = self.protected.lck();
            protected.stored(key, size);
            let wanted = protected.contains(key);
            if !wanted {
                // Its area was removed during the write.
                let _ = std::fs::remove_file(path);
            }
            wanted
        }

        fn whole(&self, key: &str) -> bool {
            let begins_well = |path: PathBuf| {
                let mut start = [0; HEADER_BYTES];
                std::fs::File::open(path)
                    .and_then(|mut file| file.read_exact(&mut start))
                    .is_ok()
                    && is_header_of(&start, key)
            };
            patch_level(key).is_some()
                && (begins_well(self.area_path(key)) || begins_well(self.dir.join(key)))
        }

        fn discard(&self, key: &str) {
            if patch_level(key).is_none() {
                return;
            }
            let _ = std::fs::remove_file(self.area_path(key));
            let _ = std::fs::remove_file(self.dir.join(key));
            self.protected.lck().stored(key, 0);
        }

        fn release(&self, area: &str) {
            if is_hash(area) {
                let _ = std::fs::remove_file(self.record_path(area));
            }
            let recorded = self.recorded();
            let mut protected = self.protected.lck();
            for key in protected.remove(area) {
                if recorded.as_ref().is_some_and(|all| !all.contains(&key)) {
                    let _ = std::fs::remove_file(self.area_path(&key));
                }
            }
        }

        fn held(&self, area: &str) -> u64 {
            self.protected.lck().held(area)
        }

        fn persists(&self) -> bool {
            true
        }

        fn write_record(&self, area: &str, json: &[u8]) -> bool {
            is_hash(area) && self.write(&self.record_path(area), json, true)
        }

        fn records(&self) -> Vec<(String, Vec<u8>)> {
            self.record_paths()
                .into_iter()
                .filter_map(|(name, path)| Some((name, std::fs::read(path).ok()?)))
                .collect()
        }

        fn write_note(&self, name: &str, json: &[u8]) {
            self.write(&self.dir.join(name).with_extension(JSON), json, false);
        }

        fn read_note(&self, name: &str) -> Option<Vec<u8>> {
            std::fs::read(self.dir.join(name).with_extension(JSON)).ok()
        }
    }

    fn files_with(dir: &Path, extension: &str) -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|path| path.extension().is_some_and(|x| x == extension))
            .collect()
    }

    /// Free bytes on the disk holding `dir` (or its closest existing parent); all there can be
    /// where the system does not say, as a failed write pauses an area too.
    fn free_bytes(dir: &Path) -> u64 {
        dir.ancestors()
            .find(|path| path.exists())
            .and_then(|path| fs4::available_space(path).ok())
            .unwrap_or(u64::MAX)
    }
}
