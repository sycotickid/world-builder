//! Terracana World Builder web engine (SPEC §2, M11): `worldcore` + `worldhost` compiled to
//! `wasm32-unknown-unknown` and exposed with wasm-bindgen to a dedicated Web Worker
//! (`packages/engine-api/src/wasm-worker.ts`).
//!
//! The surface mirrors the desktop Tauri commands (apps/desktop/src-tauri/src/commands.rs).
//! Structured values cross the boundary as JSON strings (the same camelCase DTOs the
//! desktop sends), bulk data as `Uint8Array`. Errors are thrown as JS `Error`s.
//!
//! Threads: this build is single-threaded. `rayon` (used inside worldcore/worldexport)
//! falls back to running on the calling thread when the platform cannot spawn threads,
//! and worldcore only uses order-preserving parallel map/collect, so results are
//! bit-identical to the native multi-threaded build.
//!
//! Cancellation: a worker is busy for the whole duration of a job, so it cannot receive
//! messages. The host page shares an `Int32Array` over a `SharedArrayBuffer` (requires
//! cross-origin isolation, i.e. COOP/COEP); slot 0 is polled from progress callbacks and
//! between history chunks.

#![deny(clippy::disallowed_methods)]

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use js_sys::{Array, Function, Int32Array, Object, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;
use worldcore::config::WorldConfig;
use worldcore::pipeline::Stage;
use worldhost::api::{self, EngineInfo, ProgressEvent, R};
use worldhost::export::UiExportRequest;
use worldhost::state::AppState;

thread_local! {
    static STATE: AppState = new_state();
    static CANCEL: RefCell<Option<Int32Array>> = const { RefCell::new(None) };
    static PROGRESS: RefCell<Option<Function>> = const { RefCell::new(None) };
}

fn new_state() -> AppState {
    let state = AppState::default();
    state.detail.set_clock(|| js_sys::Date::now() / 1000.0);
    let store = worldhost::areafiles::MemoryStore::new(worldhost::areafiles::AREA_MEMORY_BYTES);
    state.detail.set_store(Some(std::sync::Arc::new(store)));
    state
}

fn with_state<T>(f: impl FnOnce(&AppState) -> T) -> T {
    STATE.with(f)
}

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

fn ok_json<T: serde::Serialize>(r: R<T>) -> Result<String, JsError> {
    let v = r.map_err(err)?;
    serde_json::to_string(&v).map_err(err)
}

fn parse<T: serde::de::DeserializeOwned>(json: &str, what: &str) -> Result<T, JsError> {
    serde_json::from_str(json).map_err(|e| err(format!("bad {what}: {e}")))
}

fn now_ms() -> f64 {
    js_sys::Date::now()
}

/// Has the page asked to cancel the running job?
fn cancel_requested() -> bool {
    CANCEL.with(|c| {
        c.borrow()
            .as_ref()
            .is_some_and(|a| js_sys::Atomics::load(a, 0).unwrap_or(0) != 0)
    })
}

fn emit(ev: &ProgressEvent) {
    PROGRESS.with(|p| {
        if let Some(f) = p.borrow().as_ref()
            && let Ok(json) = serde_json::to_string(ev)
        {
            let _ = f.call1(&JsValue::NULL, &JsValue::from_str(&json));
        }
    });
}

/// One running job: progress forwarding (rate-limited like the desktop `Reporter`) and
/// cancellation polling.
struct Job {
    id: String,
    flag: Arc<AtomicBool>,
    last: Mutex<(String, f64)>,
}

impl Job {
    fn start(progress: Option<Function>) -> Self {
        let (id, flag) = with_state(|s| s.new_job());
        PROGRESS.with(|p| *p.borrow_mut() = progress);
        Self {
            id,
            flag,
            last: Mutex::new((String::new(), 0.0)),
        }
    }

    fn poll(&self) {
        if cancel_requested() {
            self.flag.store(true, Ordering::Relaxed);
        }
    }

    fn send(&self, stage: &str, fraction: f64, time_myr: Option<f64>) {
        self.poll();
        {
            let mut l = worldhost::sync::MutexExt::lck(&self.last);
            let now = now_ms();
            // Wall-clock time can step backwards; a negative gap counts as time passed.
            if l.0 == stage && fraction < 1.0 && (0.0..50.0).contains(&(now - l.1)) {
                return;
            }
            *l = (stage.to_string(), now);
        }
        emit(&ProgressEvent {
            job_id: self.id.clone(),
            stage: stage.to_string(),
            fraction,
            time_myr,
        });
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        with_state(|s| s.end_job(&self.id));
        PROGRESS.with(|p| *p.borrow_mut() = None);
    }
}

fn elapsed(t0: f64) -> u64 {
    (now_ms() - t0).max(0.0) as u64
}

// ---------------------------------------------------------------------------------------
// setup

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

/// Messages the page has posted that the worker has not received yet (slot 1 of the
/// shared buffer; older pages share a one-slot buffer without it).
fn calls_waiting() -> bool {
    CANCEL.with(|c| {
        c.borrow()
            .as_ref()
            .is_some_and(|a| a.length() > 1 && js_sys::Atomics::load(a, 1).unwrap_or(0) > 0)
    })
}

/// Shares the cancellation flag (`Int32Array` over a `SharedArrayBuffer`; slot 0 != 0 =
/// cancel the running job, reset by the page before each job; slot 1 = messages posted to
/// the worker and not yet received, which interrupt a detail solve).
#[wasm_bindgen]
pub fn set_cancel_buffer(buf: Int32Array) {
    CANCEL.with(|c| *c.borrow_mut() = Some(buf));
}

#[wasm_bindgen]
pub fn engine_info() -> String {
    serde_json::to_string(&EngineInfo {
        engine_version: worldcore::ENGINE_VERSION,
        app_version: env!("CARGO_PKG_VERSION"),
        host: "wasm",
        threads: 1,
    })
    .expect("serializable")
}

// ---------------------------------------------------------------------------------------
// projects & history

#[wasm_bindgen]
pub fn preview_plates(config: &str) -> Result<String, JsError> {
    let t0 = now_ms();
    let cfg: WorldConfig = parse(config, "config")?;
    ok_json(with_state(|s| api::preview_plates(s, &cfg)).map(|mut w| {
        w.millis = elapsed(t0);
        w
    }))
}

#[wasm_bindgen]
pub fn create_project(config: &str, name: String) -> Result<String, JsError> {
    let cfg: WorldConfig = parse(config, "config")?;
    ok_json(with_state(|s| api::try_create_project(s, cfg, name)))
}

/// Frees a project's history, worlds and caches (HOST-02).
#[wasm_bindgen]
pub fn close_project(project_id: &str) {
    with_state(|s| api::close_project(s, project_id));
}

/// Releases a world: frames/previews dropped, finished worlds unloaded (kept listed as
/// pending, rebuilt when reopened) (HOST-02).
#[wasm_bindgen]
pub fn release_world(world_id: &str) {
    with_state(|s| api::release_world(s, world_id));
}

#[wasm_bindgen]
pub fn get_project(project_id: &str) -> Result<String, JsError> {
    ok_json(with_state(|s| api::get_project(s, project_id)))
}

fn run_to(
    project_id: &str,
    branch_id: u32,
    target: impl FnOnce(&worldhost::state::Project) -> R<f64>,
    progress: Option<Function>,
) -> Result<(), JsError> {
    let p = with_state(|s| s.project(project_id)).map_err(err)?;
    let until = target(&p).map_err(err)?;
    let job = Job::start(progress);
    let rep = |st: &str, f: f64, t: Option<f64>| job.send(st, f, t);
    let poll = || job.poll();
    api::run_branch(&p, branch_id, until, &rep, &job.flag, &poll).map_err(err)
}

#[wasm_bindgen]
pub fn run_history(
    project_id: &str,
    branch_id: u32,
    until_myr: f64,
    progress: Option<Function>,
) -> Result<(), JsError> {
    run_to(
        project_id,
        branch_id,
        |p| Ok(api::history_target(p, until_myr)),
        progress,
    )
}

#[wasm_bindgen]
pub fn continue_branch(
    project_id: &str,
    branch_id: u32,
    add_myr: f64,
    progress: Option<Function>,
) -> Result<(), JsError> {
    run_to(
        project_id,
        branch_id,
        |p| api::continue_target(p, branch_id, add_myr),
        progress,
    )
}

#[wasm_bindgen]
pub fn fork_branch(
    project_id: &str,
    from_branch: u32,
    t_myr: f64,
    config: &str,
    name: String,
) -> Result<String, JsError> {
    let cfg: WorldConfig = parse(config, "config")?;
    ok_json(with_state(|s| {
        api::fork_branch(s, project_id, from_branch, t_myr, cfg, name)
    }))
}

#[wasm_bindgen]
pub fn get_timeline(project_id: &str, branch_id: u32) -> Result<String, JsError> {
    ok_json(with_state(|s| api::get_timeline(s, project_id, branch_id)))
}

#[wasm_bindgen]
pub fn frame_world(project_id: &str, branch_id: u32, t_myr: f64) -> Result<String, JsError> {
    ok_json(with_state(|s| {
        api::frame_world(s, project_id, branch_id, t_myr)
    }))
}

/// `config`: JSON `WorldConfig`, or `None`/empty for the branch config.
#[wasm_bindgen]
pub fn finish_world(
    project_id: &str,
    branch_id: u32,
    t_myr: f64,
    config: Option<String>,
    progress: Option<Function>,
) -> Result<String, JsError> {
    let t0 = now_ms();
    let cfg: Option<WorldConfig> = match config.as_deref() {
        Some(c) if !c.is_empty() && c != "null" => Some(parse(c, "config")?),
        _ => None,
    };
    let job = Job::start(progress);
    let rep = |st: &str, f: f64, t: Option<f64>| job.send(st, f, t);
    let r =
        with_state(|s| api::finish_world(s, project_id, branch_id, t_myr, cfg, &rep, &job.flag));
    ok_json(r.map(|mut w| {
        w.millis = elapsed(t0);
        w
    }))
}

#[wasm_bindgen]
pub fn rerun_from(
    world_id: &str,
    stage: &str,
    config: &str,
    progress: Option<Function>,
) -> Result<String, JsError> {
    let t0 = now_ms();
    let stage: Stage = serde_json::from_value(serde_json::Value::from(stage))
        .map_err(|e| err(format!("bad stage: {e}")))?;
    let cfg: WorldConfig = parse(config, "config")?;
    let job = Job::start(progress);
    let rep = |st: &str, f: f64, t: Option<f64>| job.send(st, f, t);
    let r = with_state(|s| api::rerun_from(s, world_id, stage, cfg, &rep, &job.flag));
    ok_json(r.map(|mut w| {
        w.millis = elapsed(t0);
        w
    }))
}

#[wasm_bindgen]
pub fn world_summary(world_id: &str) -> Result<String, JsError> {
    ok_json(with_state(|s| api::world_summary(s, world_id)))
}

/// Requests cancellation of a job by id (only effective between jobs' polling points when
/// called from inside the worker; the page normally sets the shared flag instead).
#[wasm_bindgen]
pub fn cancel_job(job_id: &str) {
    with_state(|s| s.cancel(job_id));
}

// ---------------------------------------------------------------------------------------
// explorer

#[wasm_bindgen]
pub fn inspect(world_id: &str, lat: f64, lon: f64) -> Result<String, JsError> {
    ok_json(with_state(|s| api::inspect(s, world_id, lat, lon)))
}

/// GeoJSON FeatureCollection string.
#[wasm_bindgen]
pub fn vectors(world_id: &str, kind: &str) -> Result<String, JsError> {
    with_state(|s| api::vectors(s, world_id, kind)).map_err(err)
}

#[wasm_bindgen]
pub fn sun(
    world_id: &str,
    day_of_year: f64,
    hour_utc: f64,
    center_lat: f64,
    center_lon: f64,
) -> Result<String, JsError> {
    ok_json(with_state(|s| {
        api::sun(s, world_id, day_of_year, hour_utc, center_lat, center_lon)
    }))
}

#[wasm_bindgen]
pub fn chronicle(world_id: &str) -> Result<String, JsError> {
    with_state(|s| api::chronicle(s, world_id)).map_err(err)
}

#[wasm_bindgen]
pub fn chronicle_doc(world_id: &str) -> Result<String, JsError> {
    with_state(|s| api::chronicle_doc(s, world_id)).map_err(err)
}

#[wasm_bindgen]
pub fn get_chronicle_edits(world_id: &str) -> Result<String, JsError> {
    with_state(|s| api::get_chronicle_edits(s, world_id)).map_err(err)
}

#[wasm_bindgen]
pub fn save_chronicle_edits(world_id: &str, json: &str) -> Result<(), JsError> {
    with_state(|s| api::save_chronicle_edits(s, world_id, json)).map_err(err)
}

#[wasm_bindgen]
pub fn get_annotations(world_id: &str) -> Result<String, JsError> {
    with_state(|s| api::get_annotations(s, world_id)).map_err(err)
}

#[wasm_bindgen]
pub fn save_annotations(world_id: &str, json: String) -> Result<(), JsError> {
    with_state(|s| api::save_annotations(s, world_id, json)).map_err(err)
}

/// PNG bytes of one 256 px map tile. `world_id = "none"` renders the test pattern.
#[wasm_bindgen]
pub fn tile(world_id: &str, layer: &str, z: u8, x: u32, y: u32) -> Result<Vec<u8>, JsError> {
    with_state(|s| worldhost::tiles::tile(s, world_id, layer, z, x, y)).map_err(|(_, m)| err(m))
}

/// Background detail-erosion progress (JSON `DetailStatus`).
#[wasm_bindgen]
pub fn detail_status() -> String {
    serde_json::to_string(&with_state(|s| s.detail.status())).expect("serializable")
}

/// Starts the next queued detail-erosion job or solves one patch (the worker calls this
/// when idle). A solve stops as soon as the page posts a message (UI2-11), so a tile or
/// inspect request waits for at most one solver iteration. Returns whether more work is
/// queued.
#[wasm_bindgen]
pub fn detail_step() -> bool {
    with_state(|s| s.detail.step_interruptible(&calls_waiting))
}

/// Drops queued detail-erosion work (detailed mountains turned off).
#[wasm_bindgen]
pub fn detail_clear() {
    with_state(|s| s.detail.clear_queue());
}

/// What generating a high-detail region over `bounds` (`[west, south, east, north]`)
/// would take (JSON `RegionPlan`).
#[wasm_bindgen]
pub fn detail_region_plan(world_id: &str, bounds: &str) -> Result<String, JsError> {
    let bounds: [f64; 4] = parse(bounds, "region bounds")?;
    ok_json(with_state(|s| api::detail_region_plan(s, world_id, bounds)))
}

/// Queues a high-detail region (JSON `RegionStatus`); the worker solves it between calls.
#[wasm_bindgen]
pub fn detail_region_generate(
    world_id: &str,
    bounds: &str,
    level: Option<u32>,
) -> Result<String, JsError> {
    let bounds: [f64; 4] = parse(bounds, "region bounds")?;
    ok_json(with_state(|s| {
        api::detail_region_generate(s, world_id, bounds, level.map(|l| l as usize))
    }))
}

/// Pauses or resumes solving a high-detail region.
#[wasm_bindgen]
pub fn detail_region_pause(region_id: f64, paused: bool) -> bool {
    with_state(|s| api::detail_region_pause(s, region_id as u64, paused))
}

/// Cancels and removes a high-detail region.
#[wasm_bindgen]
pub fn detail_region_remove(region_id: f64) -> bool {
    with_state(|s| api::detail_region_remove(s, region_id as u64))
}

/// Tile by route path `/{worldId}/{layer}/{z}/{x}/{y}.png[?detail=1&v=N]` (layer may be
/// percent-encoded).
#[wasm_bindgen]
pub fn tile_path(path: &str) -> Result<Vec<u8>, JsError> {
    with_state(|s| worldhost::tiles::route(s, path)).map_err(|(_, m)| err(m))
}

// ---------------------------------------------------------------------------------------
// export

/// Runs an export in memory. Returns `{ files: string[], millis: number, download:
/// { name: string, bytes: Uint8Array } }`; several files are packed into one ZIP.
#[wasm_bindgen]
pub fn export_world(
    world_id: &str,
    req: &str,
    progress: Option<Function>,
) -> Result<JsValue, JsError> {
    let t0 = now_ms();
    let req: UiExportRequest = parse(req, "export request")?;
    let job = Job::start(progress);
    let rep = |f: f64, t: Option<f64>| job.send("export", f, t);
    let exported = with_state(|s| {
        worldhost::export::run_cancellable(s, world_id, &req, true, &rep, &job.flag)
    })
    .map_err(err)?;
    let (names, out) = (exported.files, exported.out);
    let mut files = out.take_files();
    // Keep the order the exporter reported.
    files.sort_by_key(|(n, _)| names.iter().position(|x| x == n).unwrap_or(usize::MAX));
    let (name, bytes) = match files.len() {
        0 => return Err(err("export produced no files")),
        1 => files.pop().expect("one file"),
        _ => {
            let base = std::path::Path::new(&req.out_path)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "terraforge-export".into());
            (
                format!("{base}.zip"),
                worldhost::export::zip_files(&files).map_err(err)?,
            )
        }
    };
    let download = Object::new();
    set(&download, "name", &JsValue::from_str(&name))?;
    set(&download, "bytes", &Uint8Array::from(bytes.as_slice()))?;
    let result = Object::new();
    let list: Array = names.iter().map(|n| JsValue::from_str(n)).collect();
    set(&result, "files", &list)?;
    set(&result, "millis", &JsValue::from_f64(elapsed(t0) as f64))?;
    set(&result, "download", &download)?;
    if let Some(d) = &exported.detail {
        let json = serde_json::to_string(d).map_err(err)?;
        set(
            &result,
            "detail",
            &js_sys::JSON::parse(&json).map_err(|_| err("detail JSON"))?,
        )?;
    }
    Ok(result.into())
}

fn set(o: &Object, k: &str, v: &JsValue) -> Result<(), JsError> {
    Reflect::set(o, &JsValue::from_str(k), v)
        .map(|_| ())
        .map_err(|_| err("Reflect.set failed"))
}

// ---------------------------------------------------------------------------------------
// library (the page stores project files in IndexedDB)

/// The project's saved form (`ProjectFile` JSON, with thumbnail and annotations).
#[wasm_bindgen]
pub fn project_file(project_id: &str) -> Result<String, JsError> {
    ok_json(with_state(|s| {
        let p = s.project(project_id)?;
        Ok(api::project_file(s, &p))
    }))
}

/// Which engine version a saved project (`ProjectFile` JSON) was made with (`VersionCheck`).
#[wasm_bindgen]
pub fn project_version(file: &str) -> Result<String, JsError> {
    ok_json(
        worldhost::validate::parse_project(file.as_bytes()).map(|f| worldhost::version::check(&f)),
    )
}

/// [`project_version`] for a recipe string.
#[wasm_bindgen]
pub fn recipe_version(recipe: &str) -> Result<String, JsError> {
    ok_json(worldhost::store::decode_recipe(recipe).map(|f| worldhost::version::check(&f)))
}

/// Opens a saved project (`ProjectFile` JSON): validated first (HOST-03), then its main
/// branch is replayed as a cancellable job with `replay` progress (HOST-18).
#[wasm_bindgen]
pub fn load_project(file: &str, progress: Option<Function>) -> Result<String, JsError> {
    let file = worldhost::validate::parse_project(file.as_bytes()).map_err(err)?;
    let job = Job::start(progress);
    let rep = |st: &str, f: f64, t: Option<f64>| job.send(st, f, t);
    ok_json(with_state(|s| api::open_job(s, file, &rep, &job.flag)))
}

#[wasm_bindgen]
pub fn recipe(project_id: &str) -> Result<String, JsError> {
    with_state(|s| api::recipe(s, project_id)).map_err(err)
}

#[wasm_bindgen]
pub fn project_from_recipe(recipe: &str, progress: Option<Function>) -> Result<String, JsError> {
    let job = Job::start(progress);
    let rep = |st: &str, f: f64, t: Option<f64>| job.send(st, f, t);
    ok_json(with_state(|s| {
        api::project_from_recipe_job(s, recipe, &rep, &job.flag)
    }))
}

// ---------------------------------------------------------------------------------------
// determinism

/// Golden stage fingerprints for a Draft world of `seed` (same stages and order as
/// `crates/worldcore/tests/golden.rs`). Returns JSON `[[stage, hash], ...]`.
#[wasm_bindgen]
pub fn golden_stages(seed: &str, cheap_only: bool) -> String {
    serde_json::to_string(&golden(seed, cheap_only)).expect("serializable")
}

pub fn golden(seed: &str, cheap_only: bool) -> Vec<(&'static str, String)> {
    use worldcore::hashing::Fingerprint;
    let cfg = WorldConfig {
        seed: seed.into(),
        quality: worldcore::config::Quality::Draft,
        ..Default::default()
    };
    let mut v = Vec::new();
    let world = worldcore::terrain::noise_world(&cfg);
    let mut f = Fingerprint::default();
    f.vec3s(&world.mesh.points)
        .u32s(&world.mesh.triangles.concat())
        .f64s(&world.mesh.area);
    v.push(("mesh", f.hex()));
    let mut f = Fingerprint::default();
    f.f32s(&world.elevation);
    v.push(("noise-elevation", f.hex()));
    if cheap_only {
        return v;
    }
    v.extend(worldcore::golden::stages(&cfg));
    v
}
