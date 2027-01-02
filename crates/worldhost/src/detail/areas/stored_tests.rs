//! Stored areas when things go wrong: shared and damaged files, full disks, several running
//! apps, and areas stopped at any moment.

use std::path::PathBuf;
use std::sync::Mutex;

use worldcore::project::Projection;
use worldexport::raster::{DetailReport, RasterSpec, height_rows, with_known_patches};

use super::super::CAP_BYTES;
use super::super::test_support::{rugged_bounds, small_service, world};
use super::tests::{KM_1, TempDir, files, heights, only, plenty, with_dir};
use super::*;
use crate::areafiles::{AREA_DISK_BYTES, DISK_RESERVE_BYTES, MemoryStore};
use crate::patchcache::DirStore;

const KM_4: usize = 0;
const M_250: usize = 2;

type Hook = Box<dyn FnOnce() + Send>;

/// A [`DirStore`] that runs a hook at the next look at an area's file (areas look at all of
/// them while they are planned), and whose writes can fail.
struct HookStore {
    inner: DirStore,
    on_look: Mutex<Option<Hook>>,
    fails: std::sync::atomic::AtomicBool,
}

impl PatchStore for HookStore {
    fn load(&self, key: &str) -> Option<Vec<u8>> {
        self.inner.load(key)
    }
    fn save(&self, key: &str, bytes: &[u8]) {
        self.inner.save(key, bytes);
    }
    fn contains(&self, key: &str) -> bool {
        self.inner.contains(key)
    }
    fn areas(&self) -> Option<&dyn AreaStore> {
        Some(self)
    }
}

impl AreaStore for HookStore {
    fn new_area(&self) -> String {
        self.inner.new_area()
    }
    fn room(&self) -> u64 {
        self.inner.room()
    }
    fn promised(&self) -> u64 {
        self.inner.promised()
    }
    fn added(&self, files: &[String]) -> u64 {
        self.inner.added(files)
    }
    fn protect(&self, area: &str, files: Vec<String>) {
        self.inner.protect(area, files);
    }
    fn keep(&self, key: &str, bytes: &[u8]) -> bool {
        !self.fails.load(Ordering::Relaxed) && self.inner.keep(key, bytes)
    }
    fn whole(&self, key: &str) -> bool {
        let hook = self.on_look.lck().take();
        if let Some(hook) = hook {
            hook();
        }
        self.inner.whole(key)
    }
    fn discard(&self, key: &str) {
        self.inner.discard(key);
    }
    fn release(&self, area: &str) {
        self.inner.release(area);
    }
    fn held(&self, area: &str) -> u64 {
        self.inner.held(area)
    }
    fn persists(&self) -> bool {
        true
    }
    fn write_record(&self, area: &str, json: &[u8]) -> bool {
        self.inner.write_record(area, json)
    }
    fn records(&self) -> Vec<(String, Vec<u8>)> {
        self.inner.records()
    }
}

fn hooked(dir: &TempDir) -> (Arc<DetailService>, Arc<HookStore>) {
    let store = Arc::new(HookStore {
        inner: DirStore::with_free_space(dir.0.clone(), 0, Box::new(|| u64::MAX)),
        on_look: Mutex::default(),
        fails: false.into(),
    });
    let svc = Arc::new(small_service());
    svc.set_store(Some(store.clone()));
    (svc, store)
}

fn areas_dir(dir: &TempDir) -> PathBuf {
    dir.0.join("areas")
}

fn records(dir: &TempDir) -> Vec<PathBuf> {
    files(&areas_dir(dir), "json")
}

fn states(svc: &DetailService) -> Vec<RegionState> {
    svc.status().regions.iter().map(|r| r.state).collect()
}

/// Overwrites the area files of a level with `change` of their bytes.
fn damage(dir: &TempDir, level: usize, change: impl Fn(Vec<u8>) -> Vec<u8>) -> usize {
    let ending = format!("-{level}.tcdp");
    let hit: Vec<PathBuf> = files(&areas_dir(dir), "tcdp")
        .into_iter()
        .filter(|path| path.to_str().unwrap().ends_with(&ending))
        .collect();
    for path in &hit {
        std::fs::write(path, change(std::fs::read(path).unwrap())).unwrap();
    }
    hit.len()
}

fn half(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.truncate(bytes.len() / 2);
    bytes
}

/// Two areas over the same ground keep their own records, and a file stays as long as one of
/// them needs it: here the same world finished twice.
#[test]
fn areas_over_the_same_ground_share_files() {
    let (w, again) = (world(), world());
    let dir = TempDir::new("twins");
    let svc = with_dir(&dir, &plenty());
    let bounds = rugged_bounds(&w, 500.0, 0.0);
    let first = svc
        .generate_region_at("w1", &w, bounds, Some(KM_4))
        .unwrap();
    svc.drain();
    let solved = dir.patches();
    let second = svc
        .generate_region_at("w2", &again, bounds, Some(KM_4))
        .unwrap();
    svc.drain();
    assert_eq!(states(&svc), [RegionState::Ready; 2]);
    assert_eq!(records(&dir).len(), 2);
    assert_eq!(dir.patches(), solved, "solved once");

    let held = svc.status().regions[0].stored_bytes;
    svc.remove_region(second.id);
    assert_eq!(dir.patches(), solved);
    assert_eq!(only(&svc).stored_bytes, held, "the files still count");
    assert_eq!(svc.solve_lost_files("w1"), 0);
    assert_eq!(only(&svc).state, RegionState::Ready);
    drop(svc);
    let svc = with_dir(&dir, &plenty());
    svc.attach_world("w1", &w, true);
    assert_eq!(only(&svc).state, RegionState::Ready);
    assert_ne!(only(&svc).id, 0);
    assert_eq!(only(&svc).bounds, first.bounds);
    svc.remove_region(only(&svc).id);
    assert_eq!((dir.patches(), records(&dir).len()), (0, 0));
}

/// "Generate again" makes the new area before it removes the failed one.
#[test]
fn generating_again_keeps_the_new_area() {
    let w = world();
    let dir = TempDir::new("again");
    let svc = with_dir(&dir, &plenty());
    let bounds = rugged_bounds(&w, 500.0, 0.0);
    let failed = svc
        .generate_region_at("w1", &w, bounds, Some(KM_4))
        .unwrap();
    for _ in 0..3 {
        svc.step_batch(1);
    }
    svc.drop_active("out of luck");
    assert_eq!(only(&svc).state, RegionState::Failed);
    let solved = dir.patches();
    assert!(solved > 0);

    svc.generate_region_at("w1", &w, bounds, Some(KM_4))
        .unwrap();
    svc.remove_region(failed.id);
    assert_eq!(dir.patches(), solved, "what was solved is used again");
    svc.drain();
    let ready = only(&svc);
    assert_eq!(ready.state, RegionState::Ready);
    assert!(ready.stored_bytes > 0);
    drop(svc);
    let svc = with_dir(&dir, &plenty());
    svc.attach_world("w1", &w, true);
    assert_eq!(only(&svc).state, RegionState::Ready);
}

/// Pausing, resuming and removing work at any moment, also while an area is planned.
#[test]
fn areas_can_be_stopped_while_they_are_planned() {
    let w = world();
    let bounds = rugged_bounds(&w, 400.0, 0.0);
    let hook_with = |act: fn(&DetailService, u64)| {
        let dir = TempDir::new("planning");
        let (svc, store) = hooked(&dir);
        let id = svc
            .generate_region_at("w1", &w, bounds, Some(KM_4))
            .unwrap()
            .id;
        let hooked = svc.clone();
        *store.on_look.lck() = Some(Box::new(move || act(&hooked, id)));
        svc.drain();
        assert!(store.on_look.lck().is_none(), "never planned");
        (dir, svc)
    };

    let (dir, svc) = hook_with(|svc, id| assert!(svc.pause_region(id)));
    let paused = only(&svc);
    assert_eq!((paused.state, dir.patches()), (RegionState::Paused, 0));
    assert!(svc.resume_region(paused.id));
    svc.drain();
    assert_eq!(only(&svc).state, RegionState::Ready);

    let (dir, svc) = hook_with(|svc, id| assert!(svc.remove_region(id)));
    assert!(svc.status().regions.is_empty());
    assert_eq!((dir.patches(), records(&dir).len()), (0, 0));
    assert_eq!(svc.status().pending, 0);

    let (dir, svc) = hook_with(|svc, id| {
        assert!(svc.pause_region(id));
        assert!(svc.resume_region(id));
    });
    let ready = only(&svc);
    assert_eq!(ready.state, RegionState::Ready);
    assert_eq!((ready.done, dir.patches()), (ready.total, ready.total));
    assert_eq!(svc.status().solved as usize, ready.total, "solved once");
}

/// The same when a world with an unfinished area is opened.
#[test]
fn areas_can_be_stopped_while_their_world_opens() {
    let w = world();
    let bounds = rugged_bounds(&w, 400.0, 0.0);
    let open_with = |act: fn(&DetailService, u64)| {
        let dir = TempDir::new("opening");
        let (svc, store) = hooked(&dir);
        svc.generate_region_at("w1", &w, bounds, Some(KM_4))
            .unwrap();
        svc.step_batch(1);
        svc.release_world("w1");
        let id = only(&svc).id;
        let hooked = svc.clone();
        *store.on_look.lck() = Some(Box::new(move || act(&hooked, id)));
        svc.attach_world("w1", &w, true);
        svc.drain();
        (dir, svc)
    };
    let (_dir, svc) = open_with(|svc, id| assert!(svc.pause_region(id)));
    assert_eq!(only(&svc).state, RegionState::Paused);
    let (dir, svc) = open_with(|svc, id| assert!(svc.remove_region(id)));
    assert!(svc.status().regions.is_empty());
    assert_eq!((dir.patches(), svc.status().pending), (0, 0));
    let (_dir, svc) = open_with(|svc, _| svc.release_world("w1"));
    assert_eq!(only(&svc).state, RegionState::Saved);
}

/// A damaged or foreign record never makes the app touch anything but patches.
#[test]
fn records_cannot_name_other_files() {
    let w = world();
    let dir = TempDir::new("names");
    let svc = with_dir(&dir, &plenty());
    svc.generate_region_at("w1", &w, rugged_bounds(&w, 400.0, 0.0), Some(KM_4))
        .unwrap();
    drop(svc);
    let outside = dir.0.with_extension("terracana");
    let inside = dir.0.join("timings.json");
    let record = records(&dir).pop().unwrap();
    let text = std::fs::read(&record).unwrap();
    let name = outside.file_name().unwrap().to_str().unwrap();
    for version in [worldcore::ENGINE_VERSION, "0.0.1"] {
        std::fs::write(&outside, b"project").unwrap();
        std::fs::write(&inside, b"note").unwrap();
        let mut json: Value = serde_json::from_slice(&text).unwrap();
        json["engineVersion"] = version.into();
        json["files"][0] = format!("../../{name}").into();
        json["files"][1] = outside.to_str().unwrap().into();
        json["files"][2] = "../timings.json".into();
        std::fs::write(&record, serde_json::to_vec(&json).unwrap()).unwrap();
        let svc = with_dir(&dir, &plenty());
        svc.remove_region(only(&svc).id);
        assert!(outside.exists() && inside.exists(), "version {version}");
    }
    std::fs::remove_file(&outside).unwrap();

    let mut json: Value = serde_json::from_slice(&text).unwrap();
    json["patches"] = serde_json::json!([[], [], [], [], [[0, 0, 0]]]);
    std::fs::write(&record, serde_json::to_vec(&json).unwrap()).unwrap();
    let svc = with_dir(&dir, &plenty());
    svc.attach_world("w1", &w, true);
    assert!(
        svc.status().regions.is_empty(),
        "no cascade has five levels"
    );
}

/// A second running app neither evicts the first one's area files nor deletes those its own
/// areas share with them.
#[test]
fn two_running_apps_keep_each_others_files() {
    let w = world();
    let dir = TempDir::new("apps");
    let other = with_dir(&dir, &plenty());
    let svc = with_dir(&dir, &plenty());
    let bounds = rugged_bounds(&w, 400.0, 0.0);
    svc.generate_region_at("w1", &w, bounds, Some(KM_4))
        .unwrap();
    svc.drain();
    let solved = dir.patches();
    other.store().unwrap().prune();
    with_dir(&dir, &plenty()).store().unwrap().prune();
    assert_eq!(dir.patches(), solved);

    let theirs = other
        .generate_region_at("w1", &w, bounds, Some(KM_4))
        .unwrap();
    other.drain();
    assert_eq!(other.status().solved, 0, "found on disk");
    other.remove_region(theirs.id);
    assert_eq!((dir.patches(), svc.solve_lost_files("w1")), (solved, 0));
}

/// Files no record names, as a crash leaves them, can be evicted again.
#[test]
fn files_without_a_record_are_cleaned_up() {
    let w = world();
    let dir = TempDir::new("orphans");
    let svc = with_dir(&dir, &plenty());
    svc.generate_region_at("w1", &w, rugged_bounds(&w, 400.0, 0.0), Some(KM_4))
        .unwrap();
    svc.drain();
    drop(svc);
    std::fs::remove_file(records(&dir).pop().unwrap()).unwrap();
    drop(with_dir(&dir, &plenty()));
    assert_eq!(dir.patches(), 0, "the cache cap is 0");
}

/// Map tiles over a paused area do not use up the space it was paused for.
#[test]
fn tiles_leave_the_reserved_space_alone() {
    let w = world();
    let dir = TempDir::new("reserve");
    let free = plenty();
    let svc = with_dir(&dir, &free);
    let bounds = rugged_bounds(&w, 500.0, 0.0);
    svc.generate_region_at("w1", &w, bounds, Some(KM_4))
        .unwrap();
    svc.step_batch(1);
    free.store(DISK_RESERVE_BYTES / 2, Ordering::Relaxed);
    svc.drain();
    assert_eq!(only(&svc).state, RegionState::Paused);
    let solved = dir.patches();
    let middle = math::from_lat_lon(0.5 * (bounds[1] + bounds[3]), 0.5 * (bounds[0] + bounds[2]));
    let ids = patches_at(&w, &svc.shared.cascade.levels[KM_4], &[middle]);
    let wanted = ids.into_iter().map(|id| (id, middle)).collect();
    let before = svc.status().solved;
    svc.enqueue("w1", &w, KM_4, wanted);
    svc.drain();
    assert!(svc.status().solved > before, "the tile needed nothing");
    assert_eq!(dir.patches(), solved);
}

/// Space an unfinished area will still need is not offered to another one.
#[test]
fn unfinished_areas_keep_their_space() {
    let w = world();
    let dir = TempDir::new("promised");
    let free = plenty();
    let svc = with_dir(&dir, &free);
    let (here, there) = (
        rugged_bounds(&w, 900.0, 0.0),
        rugged_bounds(&w, 900.0, 1500.0),
    );
    let need = |bounds| svc.plan_region("w1", &w, bounds).options[KM_1].bytes;
    let (first, second) = (need(here), need(there));
    let room = first + second / 2;
    free.store(DISK_RESERVE_BYTES + room, Ordering::Relaxed);
    let area = svc.generate_region_at("w1", &w, here, Some(KM_1)).unwrap();
    let refused = svc.generate_region_at("w1", &w, there, Some(KM_1));
    assert!(refused.unwrap_err().contains("of disk"));
    let same_ground = svc.generate_region_at("w2", &w, here, Some(KM_1));
    assert!(same_ground.is_ok(), "it shares all files: {same_ground:?}");
    svc.remove_region(area.id);
    svc.remove_region(same_ground.unwrap().id);
    assert!(
        svc.generate_region_at("w1", &w, there, Some(KM_1)).is_ok(),
        "the space is free again"
    );
}

/// An area that cannot be recorded would be gone after a restart, so it is refused.
#[test]
fn areas_that_cannot_be_recorded_are_refused() {
    let w = world();
    let dir = TempDir::new("unrecorded");
    std::fs::create_dir_all(&dir.0).unwrap();
    std::fs::write(areas_dir(&dir), b"not a folder").unwrap();
    let svc = with_dir(&dir, &plenty());
    let refused = svc.generate_region_at("w1", &w, rugged_bounds(&w, 400.0, 0.0), Some(KM_4));
    assert!(refused.unwrap_err().contains("could not be saved"));
    assert!(svc.status().regions.is_empty());
}

/// Heights and report of an export fine enough for 62.5 m patches.
fn fine_heights(svc: &DetailService, w: &World, km: f64) -> (Vec<u32>, DetailReport) {
    const SIDE: u32 = 300;
    let bounds = rugged_bounds(w, km, 0.0);
    let crop = worldexport::raster::crop_from_bounds(Projection::Equirectangular, bounds).unwrap();
    let (out, _) = with_known_patches(svc.known_patches("w1"), || {
        let mut spec =
            RasterSpec::new(Projection::Equirectangular, SIDE, SIDE).with_crop(Some(crop));
        spec.enable_detail(w);
        let rows = height_rows(w, &spec, 0, i64::from(SIDE));
        let bits = rows.iter().map(|h| h.to_bits()).collect();
        (bits, spec.report_detail(w).unwrap())
    });
    out
}

/// Exports show the finest level of a stored area like that of one in memory, and never
/// quietly less: emptied files are solved again first, and damage found only while reading is
/// reported.
#[test]
fn exports_have_the_finest_stored_level() {
    let w = world();
    let bounds = rugged_bounds(&w, 30.0, 0.0);
    let memory = small_service();
    memory
        .generate_region_at("w1", &w, bounds, Some(REGION_LEVEL))
        .unwrap();
    memory.drain();
    let expected = fine_heights(&memory, &w, 20.0);
    assert_eq!(expected.1.levels[0].km, Some(0.0625));

    let dir = TempDir::new("finest");
    let svc = with_dir(&dir, &plenty());
    svc.generate_region_at("w1", &w, bounds, Some(REGION_LEVEL))
        .unwrap();
    svc.drain();
    assert!(only(&svc).stored);
    assert!(fine_heights(&svc, &w, 20.0) == expected);

    let emptied = damage(&dir, REGION_LEVEL, |_| Vec::new());
    assert!(emptied > 0);
    assert_eq!(svc.solve_lost_files("w1"), 1);
    assert_eq!(only(&svc).state, RegionState::Queued);
    svc.drain();
    assert!(fine_heights(&svc, &w, 20.0) == expected);

    damage(&dir, REGION_LEVEL, half);
    let known = svc.known_patches("w1").unwrap();
    let (_, loader) = known.stored.as_ref().unwrap();
    with_known_patches(Some(known.clone()), || {
        let crop = rugged_bounds(&w, 20.0, 0.0);
        let crop = worldexport::raster::crop_from_bounds(Projection::Equirectangular, crop);
        let mut spec = RasterSpec::new(Projection::Equirectangular, 300, 300).with_crop(crop);
        spec.enable_detail(&w);
        height_rows(&w, &spec, 0, 300);
    });
    assert!(loader.gaps() > 0, "nobody would know");
    assert_eq!(svc.solve_lost_files("w1"), 1);
    svc.drain();
    assert!(fine_heights(&svc, &w, 20.0) == expected);
}

/// Files emptied or zeroed between two sessions, as a power cut can leave them, are noticed
/// when the world opens.
#[test]
fn emptied_files_are_solved_again_after_a_restart() {
    let w = world();
    let dir = TempDir::new("emptied");
    let svc = with_dir(&dir, &plenty());
    svc.generate_region_at("w1", &w, rugged_bounds(&w, 400.0, 0.0), Some(KM_4))
        .unwrap();
    svc.drain();
    drop(svc);
    for change in [|_| Vec::new(), |bytes: Vec<u8>| vec![0; bytes.len()]] {
        let damaged = damage(&dir, KM_4, change);
        let svc = with_dir(&dir, &plenty());
        svc.attach_world("w1", &w, true);
        let listed = only(&svc);
        assert_eq!((listed.state, listed.done), (RegionState::Queued, 0));
        svc.drain();
        assert_eq!(only(&svc).state, RegionState::Ready);
        assert_eq!(svc.status().solved as usize, damaged);
    }
}

/// A ready area that loses a file is solved again instead of being exported without it.
#[test]
fn lost_files_are_solved_again() {
    let w = world();
    let dir = TempDir::new("lost");
    let svc = with_dir(&dir, &plenty());
    svc.generate_region_at("w1", &w, rugged_bounds(&w, 400.0, 0.0), Some(KM_4))
        .unwrap();
    svc.drain();
    let solved = dir.patches();
    std::fs::remove_file(files(&areas_dir(&dir), "tcdp").pop().unwrap()).unwrap();
    assert!(svc.known_patches("w1").is_none());
    assert_eq!(only(&svc).state, RegionState::Queued);
    svc.drain();
    assert_eq!(only(&svc).state, RegionState::Ready);
    assert_eq!(dir.patches(), solved);
    assert!(svc.known_patches("w1").is_some());
}

/// Coarse patches that turn out to be unreadable are solved again, and the finer ones are
/// still the same.
#[test]
fn unreadable_parents_are_solved_again() {
    let w = world();
    let bounds = rugged_bounds(&w, 400.0, 0.0);
    let crop = rugged_bounds(&w, 180.0, 0.0);
    let dir = TempDir::new("parents");
    let svc = with_dir(&dir, &plenty());
    svc.generate_region_at("w1", &w, bounds, Some(KM_1))
        .unwrap();
    let fine_ones = || {
        let all = files(&areas_dir(&dir), "tcdp");
        all.iter()
            .any(|path| path.to_str().unwrap().ends_with("-1.tcdp"))
    };
    while !fine_ones() {
        assert!(svc.step_batch(1));
    }
    drop(svc);
    assert!(damage(&dir, KM_4, half) > 0);
    let svc = with_dir(&dir, &plenty());
    svc.attach_world("w1", &w, true);
    let most = 4 * only(&svc).total;
    for _ in 0..most {
        svc.step_batch(1);
    }
    assert_eq!(only(&svc).state, RegionState::Ready);
    let memory = small_service();
    memory
        .generate_region_at("w1", &w, bounds, Some(KM_1))
        .unwrap();
    memory.drain();
    assert_eq!(heights(&svc, &w, crop), heights(&memory, &w, crop));
}

/// Areas of every size are there again after a restart.
#[test]
fn small_areas_outlive_the_session() {
    let w = world();
    let dir = TempDir::new("small");
    let bounds = rugged_bounds(&w, 20.0, 0.0);
    let svc = with_dir(&dir, &plenty());
    svc.generate_region_at("w1", &w, bounds, Some(M_250))
        .unwrap();
    svc.drain();
    drop(svc);
    let svc = with_dir(&dir, &plenty());
    svc.attach_world("w1", &w, true);
    let listed = only(&svc);
    assert_eq!((listed.state, listed.bounds), (RegionState::Ready, bounds));
}

/// While the map keeps asking for tiles, an area still gets every other batch, and the
/// prefetch waits for both.
#[test]
fn areas_take_turns_with_tiles() {
    let w = world();
    let svc = small_service();
    svc.set_store(Some(Arc::new(MemoryStore::new(64 << 20))));
    let far = rugged_bounds(&w, 900.0, 1500.0);
    let box_far = GeoBox::from_bounds(far);
    let prm = svc.shared.cascade.levels[KM_4];
    let points = box_far.cover_points(10.0, w.radius_km());
    let wd = svc.world_detail("w1", &w);
    svc.bake_once("w1", &w, &wd, points[0]);
    svc.step_batch(1);
    let wanted: BTreeMap<PatchId, Vec3> = points
        .iter()
        .flat_map(|&p| {
            patches_at(&w, &prm, &[p])
                .into_iter()
                .map(move |id| (id, p))
        })
        .collect();
    assert!(wanted.len() > 20);
    svc.enqueue("w1", &w, KM_4, wanted);
    svc.generate_region_at("w1", &w, rugged_bounds(&w, 400.0, 0.0), Some(KM_4))
        .unwrap();
    assert!(only(&svc).waiting.is_some());
    let solved = svc.status().solved;
    let mut prefetched = 0;
    for _ in 0..12 {
        svc.step_batch(1);
        let q = svc.shared.queue.lck();
        prefetched += usize::from(
            q.active
                .as_ref()
                .is_some_and(|a| a.job.ids.is_empty() && a.job.region.is_none()),
        );
    }
    let solving = only(&svc);
    assert_eq!(solving.state, RegionState::Solving);
    assert!(solving.done >= 5, "{solving:?}");
    assert!(solving.waiting.unwrap().contains("map"));
    assert!(
        svc.status().solved - solved > solving.done as u64,
        "tiles waited"
    );
    assert_eq!(prefetched, 0);
}

/// The prefetch that rests while an area is solved does not keep the area's patches in memory.
#[test]
fn a_resting_prefetch_holds_no_memory() {
    let w = world();
    let dir = TempDir::new("resting");
    let svc = with_dir(&dir, &plenty());
    let bounds = rugged_bounds(&w, 600.0, 0.0);
    let cap = 40 * patch_bytes(&svc.shared.cascade, KM_4);
    let wd = svc.world_detail("w1", &w);
    let coarse = wd.coarse_bytes();
    svc.set_caps(cap + coarse, CAP_BYTES);
    let middle = math::from_lat_lon(0.5 * (bounds[1] + bounds[3]), 0.5 * (bounds[0] + bounds[2]));
    svc.bake_once("w1", &w, &wd, middle);
    svc.step_batch(1);
    svc.generate_region_at("w1", &w, bounds, Some(KM_1))
        .unwrap();
    while only(&svc).state != RegionState::Ready {
        assert!(svc.step_batch(1));
        assert!(wd.patch_bytes() <= cap, "{} bytes", wd.patch_bytes());
    }
    assert!(svc.shared.queue.lck().has(super::super::JobKind::Prefetch));
}

/// A failed write pauses the area even when there seems to be enough space.
#[test]
fn a_failed_write_pauses_the_area() {
    let w = world();
    let dir = TempDir::new("failing");
    let (svc, store) = hooked(&dir);
    svc.generate_region_at("w1", &w, rugged_bounds(&w, 400.0, 0.0), Some(KM_4))
        .unwrap();
    svc.step_batch(1);
    store.fails.store(true, Ordering::Relaxed);
    svc.drain();
    let paused = only(&svc);
    assert_eq!(paused.state, RegionState::Paused);
    store.fails.store(false, Ordering::Relaxed);
    assert!(svc.resume_region(paused.id));
    svc.drain();
    assert_eq!(only(&svc).state, RegionState::Ready);
    assert_eq!(dir.patches(), only(&svc).total);
}

/// All areas together stay below the limit on disk. The file is sparse: it takes no space.
#[test]
fn areas_stay_below_the_disk_limit() {
    let dir = TempDir::new("limit");
    let key = |k: u64| format!("{k:016x}-2.tcdp");
    std::fs::create_dir_all(areas_dir(&dir)).unwrap();
    let store = DirStore::with_free_space(dir.0.clone(), 0, Box::new(|| u64::MAX));
    let big = std::fs::File::create(areas_dir(&dir).join(key(1))).unwrap();
    big.set_len(AREA_DISK_BYTES - 1000).unwrap();
    store.protect("a", vec![key(1), key(2)]);
    assert_eq!(store.room(), 1000);
    assert!(!store.keep(&key(2), &[0; 1001]));
    assert!(store.keep(&key(2), &[0; 1000]));
    assert_eq!(store.room(), 0);
}

#[test]
fn areas_in_memory_stay_below_their_limit() {
    let store = MemoryStore::new(1000);
    let key = |k: u64| format!("{k:016x}-2.tcdp");
    store.protect("a", vec![key(1), key(2)]);
    assert!(store.keep(&key(1), &[0; 800]));
    assert!(!store.keep(&key(2), &[0; 300]));
    assert!(store.keep(&key(1), &[0; 900]), "it replaces the 800");
    assert_eq!(store.room(), 100);
    assert!(!store.keep(&key(3), &[0; 10]), "no area needs it");
}

/// A saved area belongs to the world with its content, not to any with the same settings.
#[test]
fn saved_areas_wait_for_their_own_world() {
    let w = world();
    let dir = TempDir::new("content");
    let svc = with_dir(&dir, &plenty());
    svc.generate_region_at("w1", &w, rugged_bounds(&w, 400.0, 0.0), Some(KM_4))
        .unwrap();
    svc.release_world("w1");
    let mut other = World::clone(&w);
    other.elevation[0] += 1.0;
    svc.attach_world("w1", &Arc::new(other), true);
    assert_eq!(only(&svc).state, RegionState::Saved);
    svc.attach_world("w1", &w, true);
    assert_eq!(only(&svc).state, RegionState::Queued);
}

/// Saving a fraction and reading it again can change its last digit.
#[test]
fn saved_areas_know_their_world_after_rounding() {
    let w = world();
    let changed = (1..200)
        .map(|k| f64::from(k) * 0.05)
        .find(|x| serde_json::from_str::<f64>(&x.to_string()).unwrap() != *x)
        .expect("a fraction that changes");
    let area = |time_myr: f64| StoredArea {
        name: String::new(),
        world_key: 0,
        config: Arc::new(w.config.clone()),
        time_myr,
    };
    let read = serde_json::from_str(&changed.to_string()).unwrap();
    assert!(area(read).is_of(&w.config, changed));
    assert!(!area(changed + 0.001).is_of(&w.config, changed));
    let other = WorldConfig {
        seed: "another".into(),
        ..w.config.clone()
    };
    assert!(!area(changed).is_of(&other, changed));
}

/// The suggestion is the finest resolution within half an hour and 4 GB.
#[test]
fn the_suggestion_is_quick_and_small() {
    let option = |level: usize, seconds: f64, gigabytes: f64| AreaOption {
        level,
        res_m: 1.0,
        patches: Vec::new(),
        cached: 0,
        estimate_seconds: seconds,
        bytes: (gigabytes * f64::from(1 << 30)) as u64,
        stored: true,
        refused: None,
    };
    let suggested = DetailService::suggested;
    let quick = [option(0, 1.0, 0.1), option(1, 1800.0, 4.0)];
    assert_eq!(suggested(&quick), 1);
    assert_eq!(suggested(&[option(0, 1.0, 0.1), option(1, 1801.0, 0.1)]), 0);
    assert_eq!(suggested(&[option(0, 1.0, 0.1), option(1, 1.0, 4.1)]), 0);
    assert_eq!(suggested(&[option(0, 1e6, 9.0), option(1, 1e7, 30.0)]), 0);
}

/// An area whose finest level alone would fit is refused when its coarser ones do not.
#[test]
fn every_level_counts_towards_the_space() {
    let w = world();
    let dir = TempDir::new("levels");
    let free = plenty();
    let svc = with_dir(&dir, &free);
    let bounds = rugged_bounds(&w, 900.0, 0.0);
    let needs = svc.plan_region("w1", &w, bounds).options[KM_1].clone();
    assert!(needs.patches[KM_4] > 0);
    let finest = FILE_BYTES[KM_1] * needs.patches[KM_1] as u64;
    free.store(DISK_RESERVE_BYTES + finest, Ordering::Relaxed);
    let plan = svc.plan_region("w1", &w, bounds);
    let option = &plan.options[KM_1];
    assert!(option.refused.as_ref().unwrap().contains("of disk"));
    assert!(
        svc.generate_region_at("w1", &w, bounds, Some(KM_1))
            .is_err()
    );
    free.store(DISK_RESERVE_BYTES + needs.bytes, Ordering::Relaxed);
    assert!(svc.generate_region_at("w1", &w, bounds, Some(KM_1)).is_ok());
}
