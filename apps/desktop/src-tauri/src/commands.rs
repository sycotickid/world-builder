//! IPC commands implementing `EngineAPI` (packages/engine-api/src/index.ts).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use base64::Engine as _;
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use worldcore::config::WorldConfig;
use worldcore::history::{History, Marker, Metrics};
use worldcore::pipeline::{self, Stage};
use worldcore::progress::Ctx;
use worldcore::world::World;

use crate::export::{UiExportRequest, is_history_kind, translate};
use crate::state::{AppState, EMPTY_ANNOTATIONS, Project, WorldMeta};
use crate::store::{self, FinishedRef, ProjectFile};

type R<T> = Result<T, String>;

// ---------------------------------------------------------------------------------------
// DTOs

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    engine_version: &'static str,
    app_version: &'static str,
    host: &'static str,
    threads: usize,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    job_id: String,
    stage: String,
    fraction: f64,
    time_myr: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldSummary {
    id: String,
    cells: usize,
    radius_km: f64,
    ocean_fraction: f64,
    min_elevation: f32,
    max_elevation: f32,
    millis: u128,
    time_myr: f64,
    stages: Vec<&'static str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldRef {
    world_id: String,
    time_myr: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchInfo {
    id: u32,
    name: String,
    parent: Option<u32>,
    fork_myr: f64,
    end_myr: f64,
    worlds: Vec<WorldRef>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    id: String,
    name: String,
    config: WorldConfig,
    branches: Vec<BranchInfo>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    branch_id: u32,
    metrics: Vec<Metrics>,
    markers: Vec<Marker>,
    start_myr: f64,
    end_myr: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    files: Vec<String>,
    millis: u128,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedProject {
    id: String,
    name: String,
    path: String,
    modified: String,
    thumbnail: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SunState {
    lat: f64,
    lon: f64,
    azimuth_deg: f64,
    elevation_deg: f64,
}

// ---------------------------------------------------------------------------------------
// helpers

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

fn summary(id: String, w: &World, millis: u128) -> WorldSummary {
    let (lo, hi) = w
        .elevation
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), &e| {
            (a.min(e), b.max(e))
        });
    WorldSummary {
        id,
        cells: w.mesh.len(),
        radius_km: w.radius_km(),
        ocean_fraction: worldcore::sealevel::ocean_fraction(&w.elevation, &w.mesh.area),
        min_elevation: lo,
        max_elevation: hi,
        millis,
        time_myr: w.time_myr,
        stages: pipeline::present(w),
    }
}

fn project_info(state: &AppState, p: &Project) -> ProjectInfo {
    let h = p.history.read().expect("lock");
    let finished = state.finished_worlds(&p.id);
    let mut branches: Vec<BranchInfo> = h
        .branches
        .iter()
        .map(|b| BranchInfo {
            id: b.id,
            name: b.name.clone(),
            parent: b.parent,
            fork_myr: b.fork_myr,
            end_myr: b.end_myr(),
            worlds: finished
                .iter()
                .filter(|(_, br, _)| *br == b.id)
                .map(|(id, _, t)| WorldRef {
                    world_id: id.clone(),
                    time_myr: *t,
                })
                .collect(),
        })
        .collect();
    branches.sort_by_key(|b| b.id);
    ProjectInfo {
        id: p.id.clone(),
        name: p.name.read().expect("lock").clone(),
        config: p.config.clone(),
        branches,
    }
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

fn cancelled<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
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
        let h = History::new(&config);
        let w = h.frame_world(0, 0.0).ok_or("no frame")?;
        let s = app.state::<AppState>();
        let meta = WorldMeta {
            project: None,
            branch: 0,
            time_myr: 0.0,
            finished: false,
        };
        let sum = summary(String::new(), &w, 0);
        let id = s.insert_world(w, meta);
        s.prune_frames(&id);
        Ok(WorldSummary {
            id,
            millis: t.elapsed().as_millis(),
            ..sum
        })
    })
    .await
}

// ---------------------------------------------------------------------------------------
// projects & history

#[tauri::command]
pub async fn create_project(app: AppHandle, config: WorldConfig, name: String) -> R<ProjectInfo> {
    blocking(move || {
        let h = History::new(&config);
        let s = app.state::<AppState>();
        let p = s.add_project(name, config, h);
        Ok(project_info(&s, &p))
    })
    .await
}

#[tauri::command]
pub fn get_project(state: State<'_, AppState>, project_id: String) -> R<ProjectInfo> {
    let p = state.project(&project_id)?;
    Ok(project_info(&state, &p))
}

/// Runs a branch forward in chunks so frames stay readable (scrubbing) during the run.
fn run_branch(
    app: &AppHandle,
    p: &Arc<Project>,
    branch: u32,
    until: f64,
    rep: &Reporter,
    flag: &AtomicBool,
) -> R<()> {
    let start = p
        .history
        .read()
        .expect("lock")
        .branch(branch)
        .ok_or_else(|| format!("unknown branch {branch}"))?
        .end_myr();
    let _ = app;
    let mut t = start;
    let span = (until - start).max(1e-9);
    rep.send("history", 0.0, Some(t));
    while t + 1e-6 < until {
        let next = (t + 25.0).min(until);
        let noop = |_: &str, _: f64| {};
        let ctx = Ctx::new(&noop, flag);
        let mut h = p.history.write().expect("lock");
        h.run(branch, next, &ctx).map_err(cancelled)?;
        let now = h.branch(branch).map_or(next, |b| b.end_myr());
        drop(h);
        if now <= t + 1e-9 {
            break;
        }
        t = now;
        rep.send("history", ((t - start) / span).min(1.0), Some(t));
    }
    rep.send("history", 1.0, Some(t));
    Ok(())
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
        let (job, flag) = s.new_job();
        let rep = Reporter::new(job.clone(), on_progress);
        let until = if until_myr > 0.0 {
            until_myr
        } else {
            p.config.timeline.duration_myr
        };
        let r = run_branch(&app, &p, branch_id, until, &rep, &flag);
        s.end_job(&job);
        r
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
        let end = p
            .history
            .read()
            .expect("lock")
            .branch(branch_id)
            .ok_or("unknown branch")?
            .end_myr();
        let (job, flag) = s.new_job();
        let rep = Reporter::new(job.clone(), on_progress);
        let r = run_branch(
            &app,
            &p,
            branch_id,
            end + add_myr.clamp(1.0, 10_000.0),
            &rep,
            &flag,
        );
        s.end_job(&job);
        r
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
        let s = app.state::<AppState>();
        let p = s.project(&project_id)?;
        {
            let mut h = p.history.write().expect("lock");
            let end = h.branch(from_branch).ok_or("unknown branch")?.end_myr();
            h.fork(from_branch, t_myr.clamp(0.0, end), config, name);
        }
        Ok(project_info(&s, &p))
    })
    .await
}

#[tauri::command]
pub fn get_timeline(state: State<'_, AppState>, project_id: String, branch_id: u32) -> R<Timeline> {
    let p = state.project(&project_id)?;
    let h = p.history.read().expect("lock");
    let b = h.branch(branch_id).ok_or("unknown branch")?;
    Ok(Timeline {
        branch_id,
        metrics: h
            .frames(branch_id)
            .iter()
            .map(|f| f.metrics.clone())
            .collect(),
        markers: h.markers(branch_id),
        start_myr: 0.0,
        end_myr: b.end_myr(),
    })
}

#[tauri::command]
pub async fn frame_world(
    app: AppHandle,
    project_id: String,
    branch_id: u32,
    t_myr: f64,
) -> R<WorldSummary> {
    blocking(move || {
        let s = app.state::<AppState>();
        let p = s.project(&project_id)?;
        let w = p
            .history
            .read()
            .expect("lock")
            .frame_world(branch_id, t_myr)
            .ok_or("no frame at that time")?;
        let meta = WorldMeta {
            project: Some(project_id),
            branch: branch_id,
            time_myr: w.time_myr,
            finished: false,
        };
        let sum = summary(String::new(), &w, 0);
        let id = s.insert_world(w, meta);
        s.prune_frames(&id);
        Ok(WorldSummary { id, ..sum })
    })
    .await
}

fn finish(
    p: &Project,
    branch: u32,
    t: f64,
    config: &WorldConfig,
    rep: &Reporter,
    flag: &AtomicBool,
) -> R<World> {
    rep.send("terrain", 0.0, Some(t));
    let mut w = p
        .history
        .read()
        .expect("lock")
        .finish_terrain(branch, t, config);
    rep.send("terrain", 1.0, Some(t));
    let report = |stage: &str, f: f64| rep.send(stage, f, Some(t));
    let ctx = Ctx::new(&report, flag);
    pipeline::finish(&mut w, &ctx).map_err(cancelled)?;
    Ok(w)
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
        let p = s.project(&project_id)?;
        let cfg = match config {
            Some(c) => c,
            None => p
                .history
                .read()
                .expect("lock")
                .branch(branch_id)
                .ok_or("unknown branch")?
                .config
                .clone(),
        };
        let (job, flag) = s.new_job();
        let rep = Reporter::new(job.clone(), on_progress);
        let r = finish(&p, branch_id, t_myr, &cfg, &rep, &flag);
        s.end_job(&job);
        let w = r?;
        let meta = WorldMeta {
            project: Some(project_id),
            branch: branch_id,
            time_myr: w.time_myr,
            finished: true,
        };
        let sum = summary(String::new(), &w, 0);
        let id = s.insert_world(w, meta);
        Ok(WorldSummary {
            id,
            millis: start.elapsed().as_millis(),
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
        let meta = s.meta(&world_id).ok_or("unknown world")?;
        let old = s.get(&world_id).ok_or("unknown world")?;
        let (job, flag) = s.new_job();
        let rep = Reporter::new(job.clone(), on_progress);
        let r = (|| {
            if stage == Stage::Terrain {
                let pid = meta.project.as_deref().ok_or("world has no project")?;
                let p = s.project(pid)?;
                finish(&p, meta.branch, meta.time_myr, &config, &rep, &flag)
            } else {
                let mut w = (*old).clone();
                w.config = config;
                let report = |st: &str, f: f64| rep.send(st, f, None);
                let ctx = Ctx::new(&report, &flag);
                pipeline::run_from(&mut w, stage, &ctx).map_err(cancelled)?;
                Ok(w)
            }
        })();
        s.end_job(&job);
        let w = r?;
        let sum = summary(String::new(), &w, 0);
        let id = s.insert_world(
            w,
            WorldMeta {
                finished: true,
                ..meta
            },
        );
        Ok(WorldSummary {
            id,
            millis: start.elapsed().as_millis(),
            ..sum
        })
    })
    .await
}

#[tauri::command]
pub fn world_summary(state: State<'_, AppState>, world_id: String) -> R<WorldSummary> {
    let w = state.get(&world_id).ok_or("unknown world")?;
    Ok(summary(world_id, &w, 0))
}

#[tauri::command]
pub fn cancel_job(state: State<'_, AppState>, job_id: String) {
    state.cancel(&job_id);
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
    let w = state.get(&world_id).ok_or("unknown world")?;
    Ok(worldcore::inspect::inspect(&w, lat, lon))
}

#[tauri::command]
pub async fn vectors(app: AppHandle, world_id: String, kind: String) -> R<String> {
    blocking(move || {
        let w = app
            .state::<AppState>()
            .get(&world_id)
            .ok_or("unknown world")?;
        crate::vectors::vectors(&w, &kind)
    })
    .await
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
    let w = state.get(&world_id).ok_or("unknown world")?;
    let (lat, lon) = crate::stagevec::subsolar(&w, day_of_year, hour_utc);
    // Local azimuth/elevation of the sun at the map centre.
    let (az, el) = crate::stagevec::sun_az_el(&w, day_of_year, hour_utc, center_lat, center_lon);
    Ok(SunState {
        lat,
        lon,
        azimuth_deg: az,
        elevation_deg: el,
    })
}

#[tauri::command]
pub fn chronicle(state: State<'_, AppState>, world_id: String) -> R<String> {
    let w = state.get(&world_id).ok_or("unknown world")?;
    Ok(crate::stagevec::chronicle(&w).unwrap_or_default())
}

#[tauri::command]
pub fn get_annotations(state: State<'_, AppState>, world_id: String) -> R<String> {
    let meta = state.meta(&world_id).ok_or("unknown world")?;
    Ok(match meta.project {
        Some(pid) => state
            .project(&pid)?
            .annotations
            .lock()
            .expect("lock")
            .clone(),
        None => EMPTY_ANNOTATIONS.into(),
    })
}

#[tauri::command]
pub fn save_annotations(state: State<'_, AppState>, world_id: String, json: String) -> R<()> {
    serde_json::from_str::<serde_json::Value>(&json)
        .map_err(|e| format!("invalid GeoJSON: {e}"))?;
    let meta = state.meta(&world_id).ok_or("unknown world")?;
    let pid = meta.project.ok_or("annotations need a project world")?;
    *state.project(&pid)?.annotations.lock().expect("lock") = json;
    Ok(())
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
        let (job, _flag) = s.new_job();
        let rep = Reporter::new(job.clone(), on_progress);
        let r = if is_history_kind(&req.kind) {
            export_history(&app, &world_id, &req, &rep)
        } else {
            let w = s.get(&world_id).ok_or("unknown world")?;
            let (er, dir) = translate(&req)?;
            let progress = |f: f64| rep.send("export", f, None);
            worldexport::run_export(&w, &er, &dir, &progress)
                .map(|files| files.into_iter().map(|p| p.display().to_string()).collect())
                .map_err(|e| e.to_string())
        };
        s.end_job(&job);
        Ok(ExportResult {
            files: r?,
            millis: start.elapsed().as_millis(),
        })
    })
    .await
}

fn write_png(path: &Path, w: &World, layer: &str, width: u32, height: u32) -> R<()> {
    let layer =
        worldcore::render::Layer::parse(layer).ok_or_else(|| format!("unknown layer `{layer}`"))?;
    let rgba = worldcore::render::render_equirect_rows(w, layer, width, height, 0, height);
    let png = crate::tiles::encode_png(&rgba, width, height).map_err(|e| e.to_string())?;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, png).map_err(|e| e.to_string())
}

fn export_history(
    app: &AppHandle,
    world_id: &str,
    req: &UiExportRequest,
    rep: &Reporter,
) -> R<Vec<String>> {
    let s = app.state::<AppState>();
    let meta = s.meta(world_id).ok_or("unknown world")?;
    let out = PathBuf::from(&req.out_path);
    let layer = req.layer.clone().unwrap_or_else(|| "plates".into());
    let (wd, ht) = (req.width.clamp(64, 16_384), req.height.clamp(32, 8192));
    match req.kind.as_str() {
        "chronicle" => {
            let w = s.get(world_id).ok_or("unknown world")?;
            let md =
                crate::stagevec::chronicle(&w).ok_or("this world has no population history")?;
            std::fs::write(&out, md).map_err(|e| e.to_string())?;
            Ok(vec![out.display().to_string()])
        }
        "worldFile" => {
            let pid = meta.project.ok_or("world has no project")?;
            let p = s.project(&pid)?;
            let file = project_file(&s, &p);
            std::fs::write(
                &out,
                serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            Ok(vec![out.display().to_string()])
        }
        "historyFrame" | "historyAnimation" => {
            let pid = meta.project.ok_or("world has no project")?;
            let p = s.project(&pid)?;
            let h = p.history.read().expect("lock");
            let branch = req.branch_id.unwrap_or(meta.branch);
            if req.kind == "historyFrame" {
                let t = req.from_myr.unwrap_or(meta.time_myr);
                let w = h.frame_world(branch, t).ok_or("no frame")?;
                write_png(&out, &w, &layer, wd, ht)?;
                return Ok(vec![out.display().to_string()]);
            }
            let frames: Vec<f64> = h
                .frames(branch)
                .iter()
                .map(|f| f.time_myr)
                .filter(|&t| {
                    t >= req.from_myr.unwrap_or(0.0) - 1e-9
                        && t <= req.to_myr.unwrap_or(f64::MAX) + 1e-9
                })
                .collect();
            let mut files = Vec::new();
            for (i, &t) in frames.iter().enumerate() {
                let w = h.frame_world(branch, t).ok_or("no frame")?;
                let path = out.join(format!("frame_{i:04}_{:05.0}myr.png", t));
                write_png(&path, &w, &layer, wd, ht)?;
                files.push(path.display().to_string());
                rep.send(
                    "export",
                    (i + 1) as f64 / frames.len().max(1) as f64,
                    Some(t),
                );
            }
            Ok(files)
        }
        other => Err(format!("unsupported export kind `{other}`")),
    }
}

// ---------------------------------------------------------------------------------------
// library

fn project_file(s: &AppState, p: &Project) -> ProjectFile {
    let h = p.history.read().expect("lock");
    let finished: Vec<FinishedRef> = s
        .finished_worlds(&p.id)
        .into_iter()
        .map(|(_, branch, time_myr)| FinishedRef { branch, time_myr })
        .collect();
    let thumbnail = s
        .finished_worlds(&p.id)
        .last()
        .and_then(|(id, _, _)| s.get(id))
        .or_else(|| {
            h.frame_world(0, h.branch(0).map_or(0.0, |b| b.end_myr()))
                .map(Arc::new)
        })
        .and_then(|w| {
            let layer = if w.life.is_some() {
                "satellite"
            } else {
                "elevation"
            };
            let l = worldcore::render::Layer::parse(layer)?;
            let rgba = worldcore::render::render_equirect_rows(&w, l, 256, 128, 0, 128);
            let png = crate::tiles::encode_png(&rgba, 256, 128).ok()?;
            Some(format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(png)
            ))
        });
    ProjectFile {
        format: 1,
        engine_version: worldcore::ENGINE_VERSION.into(),
        name: p.name.read().expect("lock").clone(),
        config: p.config.clone(),
        branches: store::branch_ops(&h),
        finished,
        annotations: serde_json::from_str(&p.annotations.lock().expect("lock")).ok(),
        thumbnail,
    }
}

fn iso_time(t: std::time::SystemTime) -> String {
    let secs = t
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days (H. Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn saved(path: &Path, file: &ProjectFile) -> SavedProject {
    let modified = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(iso_time)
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
            if path.extension().and_then(|x| x.to_str()) != Some(store::EXTENSION) {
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
        let file = project_file(&s, &p);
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

fn load(app: &AppHandle, file: ProjectFile, path: Option<PathBuf>) -> R<ProjectInfo> {
    let h = store::replay(&file.config, &file.branches, &Ctx::silent()).map_err(cancelled)?;
    let s = app.state::<AppState>();
    let p = s.add_project(file.name, file.config, h);
    if let Some(a) = file.annotations {
        *p.annotations.lock().expect("lock") = a.to_string();
    }
    *p.path.lock().expect("lock") = path;
    Ok(project_info(&s, &p))
}

#[tauri::command]
pub async fn open_project(app: AppHandle, path: String) -> R<ProjectInfo> {
    blocking(move || {
        let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
        let file: ProjectFile =
            serde_json::from_slice(&bytes).map_err(|e| format!("not a Terraforge project: {e}"))?;
        load(&app, file, Some(PathBuf::from(path)))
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
        if p.parent() != Some(dir.as_path())
            || p.extension().and_then(|x| x.to_str()) != Some(store::EXTENSION)
        {
            return Err("refusing to delete a file outside the project library".into());
        }
        std::fs::remove_file(p).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub fn recipe(state: State<'_, AppState>, project_id: String) -> R<String> {
    let p = state.project(&project_id)?;
    Ok(store::encode_recipe(&project_file(&state, &p)))
}

#[tauri::command]
pub async fn project_from_recipe(app: AppHandle, recipe: String) -> R<ProjectInfo> {
    blocking(move || {
        let file = store::decode_recipe(&recipe)?;
        load(&app, file, None)
    })
    .await
}
