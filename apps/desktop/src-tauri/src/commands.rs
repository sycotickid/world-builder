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
use worldhost::state::AppState;
use worldhost::store::{self, ProjectFile};

// ---------------------------------------------------------------------------------------
// helpers

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f)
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
            let mut l = self.last.lock().expect("lock");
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
    f: impl FnOnce(&Reporter, &std::sync::atomic::AtomicBool) -> R<T>,
) -> R<T> {
    let (id, flag) = s.new_job();
    let rep = Reporter::new(id.clone(), ch);
    let r = f(&rep, &flag);
    s.end_job(&id);
    r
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
    blocking(move || Ok(api::create_project(&app.state::<AppState>(), config, name))).await
}

#[tauri::command]
pub fn get_project(state: State<'_, AppState>, project_id: String) -> R<ProjectInfo> {
    api::get_project(&state, &project_id)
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
pub fn world_summary(state: State<'_, AppState>, world_id: String) -> R<WorldSummary> {
    api::world_summary(&state, &world_id)
}

#[tauri::command]
pub fn cancel_job(state: State<'_, AppState>, job_id: String) {
    state.cancel(&job_id);
}

/// Background detail-erosion progress (map tiles poll this to refresh deep-zoom tiles).
#[tauri::command]
pub fn detail_status(state: State<'_, AppState>) -> worldhost::detail::DetailStatus {
    state.detail.status()
}

/// Drops queued detail-erosion work (the user turned detailed mountains off).
#[tauri::command]
pub fn detail_clear(state: State<'_, AppState>) {
    state.detail.clear_queue();
}

// ---------------------------------------------------------------------------------------
// explorer

#[tauri::command]
pub fn inspect(
    state: State<'_, AppState>,
    world_id: String,
    lat: f64,
    lon: f64,
) -> R<worldcore::inspect::CellInfo> {
    api::inspect(&state, &world_id, lat, lon)
}

#[tauri::command]
pub async fn vectors(app: AppHandle, world_id: String, kind: String) -> R<String> {
    blocking(move || api::vectors(&app.state::<AppState>(), &world_id, &kind)).await
}

#[tauri::command]
pub fn sun(
    state: State<'_, AppState>,
    world_id: String,
    day_of_year: f64,
    hour_utc: f64,
    center_lat: f64,
    center_lon: f64,
) -> R<SunState> {
    api::sun(
        &state,
        &world_id,
        day_of_year,
        hour_utc,
        center_lat,
        center_lon,
    )
}

#[tauri::command]
pub fn chronicle(state: State<'_, AppState>, world_id: String) -> R<String> {
    api::chronicle(&state, &world_id)
}

#[tauri::command]
pub fn chronicle_doc(state: State<'_, AppState>, world_id: String) -> R<String> {
    api::chronicle_doc(&state, &world_id)
}

#[tauri::command]
pub fn get_chronicle_edits(state: State<'_, AppState>, world_id: String) -> R<String> {
    api::get_chronicle_edits(&state, &world_id)
}

#[tauri::command]
pub fn save_chronicle_edits(state: State<'_, AppState>, world_id: String, json: String) -> R<()> {
    api::save_chronicle_edits(&state, &world_id, &json)
}

#[tauri::command]
pub fn get_annotations(state: State<'_, AppState>, world_id: String) -> R<String> {
    api::get_annotations(&state, &world_id)
}

#[tauri::command]
pub fn save_annotations(state: State<'_, AppState>, world_id: String, json: String) -> R<()> {
    api::save_annotations(&state, &world_id, json)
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
        let s = app.state::<AppState>();
        let (files, _) = job(&s, on_progress, |rep, _flag| {
            worldhost::export::run(&s, &world_id, &req, false, &|f, t| rep.send("export", f, t))
        })?;
        Ok(ExportResult {
            files,
            millis: millis(start),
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
            if let Ok(bytes) = std::fs::read(&path)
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
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(saved(&path, &file))
    })
    .await
}

#[tauri::command]
pub async fn open_project(app: AppHandle, path: String) -> R<ProjectInfo> {
    blocking(move || {
        let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
        let file: ProjectFile =
            serde_json::from_slice(&bytes).map_err(|e| format!("not a Terracana project: {e}"))?;
        let s = app.state::<AppState>();
        let info = api::open(&s, file)?;
        *s.project(&info.id)?.path.lock().expect("lock") = Some(PathBuf::from(path));
        Ok(info)
    })
    .await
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
        std::fs::remove_file(p).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub fn recipe(state: State<'_, AppState>, project_id: String) -> R<String> {
    api::recipe(&state, &project_id)
}

#[tauri::command]
pub async fn project_from_recipe(app: AppHandle, recipe: String) -> R<ProjectInfo> {
    blocking(move || api::project_from_recipe(&app.state::<AppState>(), &recipe)).await
}
