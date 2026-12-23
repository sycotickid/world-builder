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
//!   f32 fields, deflated. Lossless: a loaded patch is bit-identical to a recomputed one
//!   (test `loaded_patches_are_bit_identical`).
//! - **Store**: [`PatchStore`] is host-provided. Desktop: [`DirStore`], files in the app cache
//!   directory with a byte cap and least-recently-used eviction (by modification time, touched
//!   on read). Web: none yet (IndexedDB is asynchronous; see the design note).

use worldcore::detail::{Cascade, CubeGrid, DetailParams, Patch, PatchId, SolveStats, solve_patch};
use worldcore::hashing::Fingerprint;
use worldcore::world::World;

/// Bump when the file format changes.
const FORMAT: u32 = 2;
const MAGIC: &[u8; 4] = b"TCDP";

/// Host storage for encoded patches (keys are file-name safe).
pub trait PatchStore: Send + Sync {
    fn load(&self, key: &str) -> Option<Vec<u8>>;
    fn save(&self, key: &str, bytes: &[u8]);
    /// Whether an entry exists (for estimates; a later `load` may still miss).
    fn contains(&self, key: &str) -> bool {
        self.load(key).is_some()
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
        f.f32s(&h.runoff_mm).u32s(&h.lake).f32s(&h.lake_level);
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
    f.f64s(&coarse.area_m2);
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
    f.f32s(&probe.height)
        .f32s(&probe.area_km2)
        .bytes(&probe.dir);
    f.finish()
}

/// Cache key (file name) of one patch.
pub fn patch_key(world_key: u64, level: usize, prm: &DetailParams, id: PatchId) -> String {
    key_of(world_key, level, &format!("{prm:?}"), id)
}

/// Key of a patch of `level` of `cascade`: [`patch_key`], with the lowland model added for
/// the lowland layer (so retuning it never reads stale patches).
pub fn level_key(world_key: u64, cascade: &Cascade, level: usize, id: PatchId) -> String {
    let prm = cascade.params(level);
    match cascade.lowland.filter(|_| cascade.is_lowland(level)) {
        Some(model) => key_of(world_key, level, &format!("{prm:?} {model:?}"), id),
        None => patch_key(world_key, level, prm, id),
    }
}

fn key_of(world_key: u64, level: usize, params: &str, id: PatchId) -> String {
    let mut f = Fingerprint::default();
    f.bytes(&world_key.to_le_bytes())
        .bytes(&(level as u64).to_le_bytes())
        .bytes(params.as_bytes())
        .bytes(&[id.face])
        .u32s(&[id.pi, id.pj]);
    format!("{}-{}.tcdp", f.hex(), level)
}

fn checksum(a: &[f32], b: &[f32], d: &[u8]) -> u64 {
    Fingerprint::default().f32s(a).f32s(b).bytes(d).finish()
}

/// Byte-plane shuffle: all first bytes, then all second bytes, … (f32 fields compress far
/// better this way: exponents and high mantissa bytes are smooth).
fn shuffle(v: &[f32], out: &mut Vec<u8>) {
    let bytes: Vec<[u8; 4]> = v.iter().map(|x| x.to_le_bytes()).collect();
    for k in 0..4 {
        out.extend(bytes.iter().map(|b| b[k]));
    }
}

fn unshuffle(b: &[u8], n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| f32::from_le_bytes([b[i], b[n + i], b[2 * n + i], b[3 * n + i]]))
        .collect()
}

/// Encodes a patch (lossless).
pub fn encode(p: &Patch, key_hash: u64) -> Vec<u8> {
    let mut raw = Vec::with_capacity(p.height.len() * 9);
    shuffle(&p.height, &mut raw);
    shuffle(&p.area_km2, &mut raw);
    raw.extend_from_slice(&p.dir);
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
    out.extend_from_slice(&checksum(&p.height, &p.area_km2, &p.dir).to_le_bytes());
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
    let raw = miniz_oxide::inflate::decompress_to_vec_with_limit(r.0, n * 9).ok()?;
    if raw.len() != n * 9 {
        return None;
    }
    let height = unshuffle(&raw[..n * 4], n);
    let area_km2 = unshuffle(&raw[n * 4..n * 8], n);
    let dir = raw[n * 8..].to_vec();
    if checksum(&height, &area_km2, &dir) != sum {
        return None;
    }
    Some(Patch {
        id,
        i0,
        j0,
        nx,
        ny,
        height,
        area_km2,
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

#[cfg(not(target_arch = "wasm32"))]
pub use dir::DirStore;

#[cfg(not(target_arch = "wasm32"))]
mod dir {
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::SystemTime;

    use super::PatchStore;

    /// Files in one directory, capped at `cap_bytes` (least recently used evicted).
    pub struct DirStore {
        dir: PathBuf,
        cap_bytes: u64,
        writes: AtomicU64,
        prune: Mutex<()>,
    }

    impl DirStore {
        pub fn new(dir: PathBuf, cap_bytes: u64) -> Self {
            let s = Self {
                dir,
                cap_bytes,
                writes: AtomicU64::new(0),
                prune: Mutex::new(()),
            };
            s.prune();
            s
        }

        /// (entries, bytes) currently stored.
        pub fn usage(&self) -> (usize, u64) {
            let e = self.entries();
            (e.len(), e.iter().map(|x| x.1).sum())
        }

        /// Deletes `.tmp` files left by a crash between write and rename (HOST-27).
        fn remove_stale_tmp(&self) {
            let Ok(rd) = std::fs::read_dir(&self.dir) else {
                return;
            };
            let now = SystemTime::now();
            for e in rd.filter_map(Result::ok) {
                let path = e.path();
                let old = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| now.duration_since(t).ok())
                    .is_some_and(|d| d.as_secs() > 60);
                if old && path.extension().is_some_and(|x| x == "tmp") {
                    let _ = std::fs::remove_file(path);
                }
            }
        }

        fn entries(&self) -> Vec<(SystemTime, u64, PathBuf)> {
            let Ok(rd) = std::fs::read_dir(&self.dir) else {
                return Vec::new();
            };
            rd.filter_map(Result::ok)
                .filter(|e| e.path().extension().is_some_and(|x| x == "tcdp"))
                .filter_map(|e| {
                    let m = e.metadata().ok()?;
                    Some((m.modified().ok()?, m.len(), e.path()))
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
            let path = self.dir.join(key);
            let b = std::fs::read(&path).ok()?;
            // Touch: eviction is by modification time.
            if let Ok(f) = std::fs::File::options().write(true).open(&path) {
                let _ = f.set_modified(SystemTime::now());
            }
            Some(b)
        }

        fn contains(&self, key: &str) -> bool {
            self.dir.join(key).is_file()
        }

        fn save(&self, key: &str, bytes: &[u8]) {
            if std::fs::create_dir_all(&self.dir).is_err() {
                return;
            }
            // Write then rename, so readers never see a partial file.
            let tmp = self.dir.join(format!("{key}.tmp"));
            if std::fs::write(&tmp, bytes).is_ok()
                && std::fs::rename(&tmp, self.dir.join(key)).is_err()
            {
                let _ = std::fs::remove_file(&tmp);
            }
            if self.writes.fetch_add(1, Ordering::Relaxed) % 16 == 15 {
                self.prune();
            }
        }
    }
}
