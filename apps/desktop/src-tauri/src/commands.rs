//! IPC commands implementing `EngineAPI` (packages/engine-api/src/index.ts). The logic lives
//! in `worldhost::api` (shared with the web engine); this module adds Tauri plumbing:
//! blocking threads, progress channels, timing and the on-disk project library.

use std::path::{Path, PathBuf};
use std::time::Instant;

use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use worldcore::config::WorldConfig;
use worldcore::pipeline::Stage;
use worldhost::api::{
    self, EngineInfo, ExportResult, ProgressEvent, ProjectInfo, R, SavedProject, SunState,
    Timeline, WorldSummary,
};
use worldhost::export::UiExportRequest;
use worldhost::grants::PathGrants;
use worldhost::state::AppState;
use worldhost::store::{self, ProjectFile};
use worldhost::sync::MutexExt;
use worldhost::version::{self, VersionCheck};

// ---------------------------------------------------------------------------------------
// helpers

/// Runs host work on a blocking thread (never the main/event-loop thread, HOST-06); a
/// panic becomes an error instead of tearing down the command (HOST-05).
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(move || worldhost::sync::catch("engine", f)?)
        .await
        .map_err(|e| e.to_string())?
}

fn millis(t: Instant) -> u64 {
    t.elapsed().as_millis() as u64
}

/// Progress sink for a job: forwards to the UI channel, rate-limited per stage.
struct Reporter {
    job: String,
    ch: Channel<ProgressEvent>,
    last: std::sync::Mutex<(String, Instant)>,
}

impl Reporter {
    fn new(job: String, ch: Channel<ProgressEvent>) -> Self {
        Self {
            job,
            ch,
            last: std::sync::Mutex::new((String::new(), Instant::now())),
        }
    }
    fn send(&self, stage: &str, fraction: f64, time_myr: Option<f64>) {
        {
            let mut l = self.last.lck();
            let now = Instant::now();
            if l.0 == stage && fraction < 1.0 && now.duration_since(l.1).as_millis() < 50 {
                return;
            }
            *l = (stage.to_string(), now);
        }
        let _ = self.ch.send(ProgressEvent {
            job_id: self.job.clone(),
            stage: stage.to_string(),
            fraction,
            time_myr,
        });
    }
}

/// Runs `f` as a registered (cancellable) job with a progress reporter.
fn job<T>(
    s: &AppState,
    ch: Channel<ProgressEvent>,
    f: impl FnOnce(&Reporter, &std::sync::Arc<std::sync::atomic::AtomicBool>) -> R<T>,
) -> R<T> {
    let (id, flag) = s.new_job();
    let rep = Reporter::new(id.clone(), ch);
    // End the job even if the closure panics (reported by blocking()).
    let r = worldhost::sync::catch("job", || f(&rep, &flag));
    s.end_job(&id);
    r?
}

fn projects_dir(app: &AppHandle) -> R<PathBuf> {
    let d = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("projects");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

// ---------------------------------------------------------------------------------------
// engine / preview

#[tauri::command]
pub fn engine_info() -> EngineInfo {
    EngineInfo {
        engine_version: worldcore::ENGINE_VERSION,
        app_version: env!("CARGO_PKG_VERSION"),
        host: "native",
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
    }
}

#[tauri::command]
pub async fn preview_plates(app: AppHandle, config: WorldConfig) -> R<WorldSummary> {
    blocking(move || {
        let t = Instant::now();
        let sum = api::preview_plates(&app.state::<AppState>(), &config)?;
        Ok(WorldSummary {
            millis: millis(t),
            ..sum
        })
    })
    .await
}

// ---------------------------------------------------------------------------------------
// projects & history

#[tauri::command]
pub async fn create_project(app: AppHandle, config: WorldConfig, name: String) -> R<ProjectInfo> {
    blocking(move || api::try_create_project(&app.state::<AppState>(), config, name)).await
}

#[tauri::command]
pub async fn get_project(app: AppHandle, project_id: String) -> R<ProjectInfo> {
    blocking(move || api::get_project(&app.state::<AppState>(), &project_id)).await
}

/// Frees a project's history, worlds and caches (HOST-02).
#[tauri::command]
pub async fn close_project(app: AppHandle, project_id: String) -> R<()> {
    blocking(move || {
        api::close_project(&app.state::<AppState>(), &project_id);
        Ok(())
    })
    .await
}

/// Releases a world: frames/previews dropped, finished worlds unloaded (kept listed as
/// pending, rebuilt when reopened) (HOST-02).
#[tauri::command]
pub async fn release_world(app: AppHandle, world_id: String) -> R<()> {
    blocking(move || {
        api::release_world(&app.state::<AppState>(), &world_id);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn run_history(
    app: AppHandle,
    project_id: String,
    branch_id: u32,
    until_myr: f64,
    on_progress: Channel<ProgressEvent>,
) -> R<()> {
    blocking(move || {
        let s = app.state::<AppState>();
        let p = s.project(&project_id)?;
        let until = api::history_target(&p, until_myr);
        job(&s, on_progress, |rep, flag| {
            api::run_branch(
                &p,
                branch_id,
                until,
                &|st, f, t| rep.send(st, f, t),
                flag,
                &|| {},
            )
        })
    })
    .await
}

#[tauri::command]
pub async fn continue_branch(
    app: AppHandle,
    project_id: String,
    branch_id: u32,
    add_myr: f64,
    on_progress: Channel<ProgressEvent>,
) -> R<()> {
    blocking(move || {
        let s = app.state::<AppState>();
        let p = s.project(&project_id)?;
        let until = api::continue_target(&p, branch_id, add_myr)?;
        job(&s, on_progress, |rep, flag| {
            api::run_branch(
                &p,
                branch_id,
                until,
                &|st, f, t| rep.send(st, f, t),
                flag,
                &|| {},
            )
        })
    })
    .await
}

#[tauri::command]
pub async fn fork_branch(
    app: AppHandle,
    project_id: String,
    from_branch: u32,
    t_myr: f64,
    config: WorldConfig,
    name: String,
) -> R<ProjectInfo> {
    blocking(move || {
        api::fork_branch(
            &app.state::<AppState>(),
            &project_id,
            from_branch,
            t_myr,
            config,
            name,
        )
    })
    .await
}

/// Async: the first read of a reopened project's branch replays it (lazy replay).
#[tauri::command]
pub async fn get_timeline(app: AppHandle, project_id: String, branch_id: u32) -> R<Timeline> {
    blocking(move || api::get_timeline(&app.state::<AppState>(), &project_id, branch_id)).await
}

#[tauri::command]
pub async fn frame_world(
    app: AppHandle,
    project_id: String,
    branch_id: u32,
    t_myr: f64,
) -> R<WorldSummary> {
    blocking(move || api::frame_world(&app.state::<AppState>(), &project_id, branch_id, t_myr))
        .await
}

#[tauri::command]
pub async fn finish_world(
    app: AppHandle,
    project_id: String,
    branch_id: u32,
    t_myr: f64,
    config: Option<WorldConfig>,
    on_progress: Channel<ProgressEvent>,
) -> R<WorldSummary> {
    blocking(move || {
        let start = Instant::now();
        let s = app.state::<AppState>();
        let sum = job(&s, on_progress, |rep, flag| {
            api::finish_world(
                &s,
                &project_id,
                branch_id,
                t_myr,
                config,
                &|st, f, t| rep.send(st, f, t),
                flag,
            )
        })?;
        Ok(WorldSummary {
            millis: millis(start),
            ..sum
        })
    })
    .await
}

#[tauri::command]
pub async fn rerun_from(
    app: AppHandle,
    world_id: String,
    stage: Stage,
    config: WorldConfig,
    on_progress: Channel<ProgressEvent>,
) -> R<WorldSummary> {
    blocking(move || {
        let start = Instant::now();
        let s = app.state::<AppState>();
        let sum = job(&s, on_progress, |rep, flag| {
            api::rerun_from(
                &s,
                &world_id,
                stage,
                config,
                &|st, f, t| rep.send(st, f, t),
                flag,
            )
        })?;
        Ok(WorldSummary {
            millis: millis(start),
            ..sum
        })
    })
    .await
}

#[tauri::command]
pub async fn world_summary(app: AppHandle, world_id: String) -> R<WorldSummary> {
    blocking(move || api::world_summary(&app.state::<AppState>(), &world_id)).await
}

#[tauri::command]
pub fn cancel_job(state: State<'_, AppState>, job_id: String) {
    state.cancel(&job_id);
}

/// Background detail-erosion progress (map tiles poll this to refresh deep-zoom tiles).
/// Off the main thread, like every command that takes the detail service's locks.
#[tauri::command]
pub async fn detail_status(app: AppHandle) -> R<worldhost::detail::DetailStatus> {
    blocking(move || Ok(app.state::<AppState>().detail.status())).await
}

/// Drops queued detail-erosion work (the user turned detailed mountains off).
#[tauri::command]
pub fn detail_clear(state: State<'_, AppState>) {
    state.detail.clear_queue();
}

/// What generating a high-detail region would take (patches, time, memory, or a refusal).
#[tauri::command]
pub async fn detail_region_plan(
    app: AppHandle,
    world_id: String,
    bounds: [f64; 4],
) -> R<worldhost::detail::RegionPlan> {
    blocking(move || api::detail_region_plan(&app.state::<AppState>(), &world_id, bounds)).await
}

/// Starts solving a high-detail region (progress in `detail_status().regions`).
#[tauri::command]
pub async fn detail_region_generate(
    app: AppHandle,
    world_id: String,
    bounds: [f64; 4],
    level: Option<usize>,
) -> R<worldhost::detail::RegionStatus> {
    blocking(move || {
        api::detail_region_generate(&app.state::<AppState>(), &world_id, bounds, level)
    })
    .await
}

/// Pauses or resumes solving a high-detail region.
#[tauri::command]
pub async fn detail_region_pause(app: AppHandle, region_id: u64, paused: bool) -> R<bool> {
    blocking(move || {
        Ok(api::detail_region_pause(
            &app.state::<AppState>(),
            region_id,
            paused,
        ))
    })
    .await
}

/// Cancels and removes a high-detail region.
#[tauri::command]
pub async fn detail_region_remove(app: AppHandle, region_id: u64) -> R<bool> {
    blocking(move || {
        Ok(api::detail_region_remove(
            &app.state::<AppState>(),
            region_id,
        ))
    })
    .await
}

// ---------------------------------------------------------------------------------------
// explorer

#[tauri::command]
pub async fn inspect(
    app: AppHandle,
    world_id: String,
    lat: f64,
    lon: f64,
) -> R<worldcore::inspect::CellInfo> {
    blocking(move || api::inspect(&app.state::<AppState>(), &world_id, lat, lon)).await
}

/// GeoJSON as raw UTF-8 bytes: no JSON-in-JSON escaping and one parse in the page
/// (HOST-17).
#[tauri::command]
pub async fn vectors(app: AppHandle, world_id: String, kind: String) -> R<tauri::ipc::Response> {
    blocking(move || {
        api::vectors(&app.state::<AppState>(), &world_id, &kind)
            .map(|s| tauri::ipc::Response::new(s.into_bytes()))
    })
    .await
}

#[tauri::command]
pub async fn sun(
    app: AppHandle,
    world_id: String,
    day_of_year: f64,
    hour_utc: f64,
    center_lat: f64,
    center_lon: f64,
) -> R<SunState> {
    blocking(move || {
        api::sun(
            &app.state::<AppState>(),
            &world_id,
            day_of_year,
            hour_utc,
            center_lat,
            center_lon,
        )
    })
    .await
}

/// Async: the first call on a world builds its chronicle (seconds on Extreme worlds).
#[tauri::command]
pub async fn chronicle(app: AppHandle, world_id: String) -> R<String> {
    blocking(move || api::chronicle(&app.state::<AppState>(), &world_id)).await
}

#[tauri::command]
pub async fn chronicle_doc(app: AppHandle, world_id: String) -> R<String> {
    blocking(move || api::chronicle_doc(&app.state::<AppState>(), &world_id)).await
}

#[tauri::command]
pub async fn get_chronicle_edits(app: AppHandle, world_id: String) -> R<String> {
    blocking(move || api::get_chronicle_edits(&app.state::<AppState>(), &world_id)).await
}

#[tauri::command]
pub async fn save_chronicle_edits(app: AppHandle, world_id: String, json: String) -> R<()> {
    blocking(move || api::save_chronicle_edits(&app.state::<AppState>(), &world_id, &json)).await
}

#[tauri::command]
pub async fn get_annotations(app: AppHandle, world_id: String) -> R<String> {
    blocking(move || api::get_annotations(&app.state::<AppState>(), &world_id)).await
}

#[tauri::command]
pub async fn save_annotations(app: AppHandle, world_id: String, json: String) -> R<()> {
    blocking(move || api::save_annotations(&app.state::<AppState>(), &world_id, json)).await
}

// ---------------------------------------------------------------------------------------
// export

#[tauri::command]
pub async fn export_world(
    app: AppHandle,
    world_id: String,
    req: UiExportRequest,
    on_progress: Channel<ProgressEvent>,
) -> R<ExportResult> {
    blocking(move || {
        let start = Instant::now();
        app.state::<PathGrants>().check(&req.out_path)?;
        let s = app.state::<AppState>();
        let exported = job(&s, on_progress, |rep, flag| {
            worldhost::export::run_cancellable(
                &s,
                &world_id,
                &req,
                false,
                &|f, t| rep.send("export", f, t),
                flag,
            )
        })?;
        Ok(ExportResult {
            files: exported.files,
            millis: millis(start),
            detail: exported.detail,
        })
    })
    .await
}

// ---------------------------------------------------------------------------------------
// library

fn saved(path: &Path, file: &ProjectFile) -> SavedProject {
    let modified = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|t| {
            api::iso_time(
                t.duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()) as i64,
            )
        })
        .unwrap_or_default();
    SavedProject {
        id: path.display().to_string(),
        name: file.name.clone(),
        path: path.display().to_string(),
        modified,
        thumbnail: file.thumbnail.clone(),
    }
}

#[tauri::command]
pub async fn list_projects(app: AppHandle) -> R<Vec<SavedProject>> {
    blocking(move || {
        let dir = projects_dir(&app)?;
        let mut out = Vec::new();
        for e in std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            let path = e.path();
            if !store::is_project_file(&path) {
                continue;
            }
            let small = std::fs::metadata(&path)
                .is_ok_and(|m| m.len() <= worldhost::validate::MAX_FILE_BYTES as u64);
            if small
                && let Ok(bytes) = std::fs::read(&path)
                && let Ok(file) = serde_json::from_slice::<ProjectFile>(&bytes)
            {
                out.push(saved(&path, &file));
            }
        }
        out.sort_by(|a, b| b.modified.cmp(&a.modified));
        Ok(out)
    })
    .await
}

#[tauri::command]
pub async fn save_project(app: AppHandle, project_id: String) -> R<SavedProject> {
    blocking(move || {
        let s = app.state::<AppState>();
        let p = s.project(&project_id)?;
        let file = api::project_file(&s, &p);
        let path = {
            let mut slot = p.path.lock().expect("lock");
            match slot.clone() {
                Some(path) => path,
                None => {
                    let stamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs());
                    let path = projects_dir(&app)?.join(format!(
                        "{}-{stamp}.{}",
                        store::sanitize(&file.name),
                        store::EXTENSION
                    ));
                    *slot = Some(path.clone());
                    path
                }
            }
        };
        let json = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
        // Temp file + fsync + rename: a crash mid-save never truncates the project (HOST-10).
        worldexport_write_atomic(&path, &json).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(saved(&path, &file))
    })
    .await
}

/// Opens a project file: validated before anything is simulated (HOST-03); the main
/// branch replay is a cancellable job reporting `replay` progress (HOST-18).
#[tauri::command]
pub async fn open_project(
    app: AppHandle,
    path: String,
    on_progress: Channel<ProgressEvent>,
) -> R<ProjectInfo> {
    blocking(move || {
        let file = read_project(&app, &path)?;
        let s = app.state::<AppState>();
        let info = job(&s, on_progress, |rep, flag| {
            api::open_job(&s, file, &|st, f, t| rep.send(st, f, t), flag)
        })?;
        *s.project(&info.id)?.path.lck() = Some(PathBuf::from(path));
        Ok(info)
    })
    .await
}

/// Which engine version a project file was made with, compared with this one. Reads only.
#[tauri::command]
pub async fn project_version(app: AppHandle, path: String) -> R<VersionCheck> {
    blocking(move || Ok(version::check(&read_project(&app, &path)?))).await
}

/// [`project_version`] for a recipe string.
#[tauri::command]
pub async fn recipe_version(recipe: String) -> R<VersionCheck> {
    blocking(move || Ok(version::check(&store::decode_recipe(&recipe)?))).await
}

/// Reads and validates a project file the user chose in a dialog or the library.
fn read_project(app: &AppHandle, path: &str) -> R<ProjectFile> {
    if !app.state::<PathGrants>().is_granted(Path::new(path)) && !in_library(app, path) {
        return Err(format!(
            "{path} was not chosen in a file dialog or the project library"
        ));
    }
    let len = std::fs::metadata(path)
        .map_err(|e| format!("{path}: {e}"))?
        .len();
    if len > worldhost::validate::MAX_FILE_BYTES as u64 {
        return Err(format!("{path}: project file is too large"));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    worldhost::validate::parse_project(&bytes)
}

/// A project file directly inside the library folder (as listed by `list_projects`).
fn in_library(app: &AppHandle, path: &str) -> bool {
    let (Ok(dir), Ok(p)) = (
        projects_dir(app).and_then(|d| d.canonicalize().map_err(|e| e.to_string())),
        PathBuf::from(path).canonicalize(),
    ) else {
        return false;
    };
    p.parent() == Some(dir.as_path()) && store::is_project_file(&p)
}

// ---------------------------------------------------------------------------------------
// dialogs (HOST-35): opened by the host, which remembers what the user chose

#[derive(serde::Deserialize)]
pub struct DialogFilter {
    name: String,
    extensions: Vec<String>,
}

fn with_filters(
    mut dialog: tauri_plugin_dialog::FileDialogBuilder<tauri::Wry>,
    filters: &[DialogFilter],
) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    for f in filters {
        let extensions: Vec<&str> = f.extensions.iter().map(String::as_str).collect();
        dialog = dialog.add_filter(&f.name, &extensions);
    }
    dialog
}

fn granted(app: &AppHandle, picked: Option<tauri_plugin_dialog::FilePath>) -> Option<String> {
    let path = picked?.into_path().ok()?;
    Some(app.state::<PathGrants>().grant(path))
}

#[tauri::command]
pub async fn pick_save_path(
    app: AppHandle,
    default_name: String,
    filters: Vec<DialogFilter>,
) -> R<Option<String>> {
    blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        let dialog = with_filters(app.dialog().file().set_file_name(default_name), &filters);
        Ok(granted(&app, dialog.blocking_save_file()))
    })
    .await
}

#[tauri::command]
pub async fn pick_open_path(app: AppHandle, filters: Vec<DialogFilter>) -> R<Option<String>> {
    blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        let dialog = with_filters(app.dialog().file(), &filters);
        Ok(granted(&app, dialog.blocking_pick_file()))
    })
    .await
}

#[tauri::command]
pub async fn pick_directory(app: AppHandle) -> R<Option<String>> {
    blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        Ok(granted(&app, app.dialog().file().blocking_pick_folder()))
    })
    .await
}

/// The finished worlds a project file lists (none when it cannot be read).
fn finished_worlds_of(path: &Path) -> Vec<(WorldConfig, f64)> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<ProjectFile>(&bytes).ok())
        .map(|file| api::finished_worlds(&file))
        .unwrap_or_default()
}

#[tauri::command]
pub async fn delete_project(app: AppHandle, path: String) -> R<()> {
    blocking(move || {
        let dir = projects_dir(&app)?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        let p = PathBuf::from(&path)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        // Only ever delete project files inside the library folder.
        if p.parent() != Some(dir.as_path()) || !store::is_project_file(&p) {
            return Err("refusing to delete a file outside the project library".into());
        }
        let gone = finished_worlds_of(&p);
        std::fs::remove_file(&p).map_err(|e| e.to_string())?;
        // Its worlds' high-detail areas go too, unless a copy of the project is left.
        if !gone.is_empty() {
            let kept: Vec<_> = std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| store::is_project_file(path))
                .flat_map(|path| finished_worlds_of(&path))
                .collect();
            app.state::<AppState>().detail.forget_worlds(&gone, &kept);
        }
        Ok(())
    })
    .await
}

/// Async: may render a thumbnail and read the history (HOST-06).
#[tauri::command]
pub async fn recipe(app: AppHandle, project_id: String) -> R<String> {
    blocking(move || api::recipe(&app.state::<AppState>(), &project_id)).await
}

#[tauri::command]
pub async fn project_from_recipe(
    app: AppHandle,
    recipe: String,
    on_progress: Channel<ProgressEvent>,
) -> R<ProjectInfo> {
    blocking(move || {
        let s = app.state::<AppState>();
        job(&s, on_progress, |rep, flag| {
            api::project_from_recipe_job(&s, &recipe, &|st, f, t| rep.send(st, f, t), flag)
        })
    })
    .await
}

fn worldexport_write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    worldhost::export::write_atomic(path, bytes)
}
