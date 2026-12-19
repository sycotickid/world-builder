//! Host-independent implementations of the `EngineAPI` operations
//! (packages/engine-api/src/index.ts). The desktop (Tauri) and web (WASM) hosts are thin
//! wrappers around these: they own threading, progress transport, timing and file I/O.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use worldcore::config::{PopulationDetail, WorldConfig};
use worldcore::history::{History, Marker, Metrics};
use worldcore::pipeline::{self, Stage};
use worldcore::progress::Ctx;
use worldcore::world::World;

use crate::state::{AppState, EMPTY_ANNOTATIONS, Project, WorldMeta};
use crate::store::{self, FinishedRef, ProjectFile};

pub type R<T> = Result<T, String>;

/// Progress sink: `(stage, fraction, time_myr)`.
pub type Report<'a> = &'a (dyn Fn(&str, f64, Option<f64>) + Sync);

// ---------------------------------------------------------------------------------------
// DTOs (camelCase JSON, mirrored in packages/engine-api/src/index.ts)

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub engine_version: &'static str,
    pub app_version: &'static str,
    pub host: &'static str,
    pub threads: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub job_id: String,
    pub stage: String,
    pub fraction: f64,
    pub time_myr: Option<f64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WorldSummary {
    pub id: String,
    pub cells: usize,
    pub radius_km: f64,
    pub ocean_fraction: f64,
    pub min_elevation: f32,
    pub max_elevation: f32,
    pub millis: u64,
    pub time_myr: f64,
    pub stages: Vec<&'static str>,
    /// Population detail tier the world was simulated at (absent before the population
    /// stage); gates tier-dependent layers such as regions (High+) and migrations (Extreme).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub population_detail: Option<PopulationDetail>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldRef {
    pub world_id: String,
    pub time_myr: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchInfo {
    pub id: u32,
    pub name: String,
    pub parent: Option<u32>,
    pub fork_myr: f64,
    pub end_myr: f64,
    pub worlds: Vec<WorldRef>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub id: String,
    pub name: String,
    pub config: WorldConfig,
    pub branches: Vec<BranchInfo>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    pub branch_id: u32,
    pub metrics: Vec<Metrics>,
    pub markers: Vec<Marker>,
    pub start_myr: f64,
    pub end_myr: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub files: Vec<String>,
    pub millis: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedProject {
    pub id: String,
    pub name: String,
    pub path: String,
    pub modified: String,
    pub thumbnail: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SunState {
    pub lat: f64,
    pub lon: f64,
    pub azimuth_deg: f64,
    pub elevation_deg: f64,
}

// ---------------------------------------------------------------------------------------
// helpers

pub fn summary(id: String, w: &World, millis: u64) -> WorldSummary {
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
        population_detail: w.people.as_ref().map(|p| p.detail),
    }
}

pub fn project_info(state: &AppState, p: &Project) -> ProjectInfo {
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

fn cancelled<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

// ---------------------------------------------------------------------------------------
// preview / projects / history

/// Instant Draft plate preview (no project). `millis` is left at 0 for the host to fill.
pub fn preview_plates(state: &AppState, config: &WorldConfig) -> R<WorldSummary> {
    let h = History::new(config);
    let w = h.frame_world(0, 0.0).ok_or("no frame")?;
    let meta = WorldMeta {
        project: None,
        branch: 0,
        time_myr: 0.0,
        finished: false,
    };
    let sum = summary(String::new(), &w, 0);
    let id = state.insert_world(w, meta);
    state.prune_frames(&id);
    Ok(WorldSummary { id, ..sum })
}

pub fn create_project(state: &AppState, config: WorldConfig, name: String) -> ProjectInfo {
    let h = History::new(&config);
    let p = state.add_project(name, config, h);
    project_info(state, &p)
}

pub fn get_project(state: &AppState, project_id: &str) -> R<ProjectInfo> {
    let p = state.project(project_id)?;
    Ok(project_info(state, &p))
}

/// Runs a branch forward in chunks so frames stay readable (scrubbing) during the run.
/// `between_chunks` is called after every chunk (hosts may poll for cancellation there).
pub fn run_branch(
    p: &Arc<Project>,
    branch: u32,
    until: f64,
    rep: Report,
    flag: &AtomicBool,
    between_chunks: &dyn Fn(),
) -> R<()> {
    let start = p
        .history
        .read()
        .expect("lock")
        .branch(branch)
        .ok_or_else(|| format!("unknown branch {branch}"))?
        .end_myr();
    let mut t = start;
    let span = (until - start).max(1e-9);
    rep("history", 0.0, Some(t));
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
        rep("history", ((t - start) / span).min(1.0), Some(t));
        between_chunks();
    }
    rep("history", 1.0, Some(t));
    Ok(())
}

/// Target time for `run_history` (`until_myr <= 0` means the configured duration).
pub fn history_target(p: &Project, until_myr: f64) -> f64 {
    if until_myr > 0.0 {
        until_myr
    } else {
        p.config.timeline.duration_myr
    }
}

/// Target time for `continue_branch`.
pub fn continue_target(p: &Project, branch_id: u32, add_myr: f64) -> R<f64> {
    let end = p
        .history
        .read()
        .expect("lock")
        .branch(branch_id)
        .ok_or("unknown branch")?
        .end_myr();
    Ok(end + add_myr.clamp(1.0, 10_000.0))
}

pub fn fork_branch(
    state: &AppState,
    project_id: &str,
    from_branch: u32,
    t_myr: f64,
    config: WorldConfig,
    name: String,
) -> R<ProjectInfo> {
    let p = state.project(project_id)?;
    {
        let mut h = p.history.write().expect("lock");
        let end = h.branch(from_branch).ok_or("unknown branch")?.end_myr();
        h.fork(from_branch, t_myr.clamp(0.0, end), config, name);
    }
    Ok(project_info(state, &p))
}

pub fn get_timeline(state: &AppState, project_id: &str, branch_id: u32) -> R<Timeline> {
    let p = state.project(project_id)?;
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

pub fn frame_world(
    state: &AppState,
    project_id: &str,
    branch_id: u32,
    t_myr: f64,
) -> R<WorldSummary> {
    let p = state.project(project_id)?;
    let w = p
        .history
        .read()
        .expect("lock")
        .frame_world(branch_id, t_myr)
        .ok_or("no frame at that time")?;
    let meta = WorldMeta {
        project: Some(project_id.to_string()),
        branch: branch_id,
        time_myr: w.time_myr,
        finished: false,
    };
    let sum = summary(String::new(), &w, 0);
    let id = state.insert_world(w, meta);
    state.prune_frames(&id);
    Ok(WorldSummary { id, ..sum })
}

/// Phase F for a project branch at `t`.
pub fn finish(
    p: &Project,
    branch: u32,
    t: f64,
    config: &WorldConfig,
    rep: Report,
    flag: &AtomicBool,
) -> R<World> {
    rep("terrain", 0.0, Some(t));
    let mut w = p
        .history
        .read()
        .expect("lock")
        .finish_terrain(branch, t, config);
    rep("terrain", 1.0, Some(t));
    let report = |stage: &str, f: f64| rep(stage, f, Some(t));
    let ctx = Ctx::new(&report, flag);
    pipeline::finish(&mut w, &ctx).map_err(cancelled)?;
    Ok(w)
}

/// `finish_world`: builds and registers a finished world. `millis` is left for the host.
pub fn finish_world(
    state: &AppState,
    project_id: &str,
    branch_id: u32,
    t_myr: f64,
    config: Option<WorldConfig>,
    rep: Report,
    flag: &AtomicBool,
) -> R<WorldSummary> {
    let p = state.project(project_id)?;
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
    let w = finish(&p, branch_id, t_myr, &cfg, rep, flag)?;
    let meta = WorldMeta {
        project: Some(project_id.to_string()),
        branch: branch_id,
        time_myr: w.time_myr,
        finished: true,
    };
    let sum = summary(String::new(), &w, 0);
    let id = state.insert_world(w, meta);
    Ok(WorldSummary { id, ..sum })
}

/// `rerun_from`: re-runs Phase F from `stage` with a patched config into a new world.
pub fn rerun_from(
    state: &AppState,
    world_id: &str,
    stage: Stage,
    config: WorldConfig,
    rep: Report,
    flag: &AtomicBool,
) -> R<WorldSummary> {
    let meta = state.meta(world_id).ok_or("unknown world")?;
    let old = state.get(world_id).ok_or("unknown world")?;
    let w = if stage == Stage::Terrain {
        let pid = meta.project.as_deref().ok_or("world has no project")?;
        let p = state.project(pid)?;
        finish(&p, meta.branch, meta.time_myr, &config, rep, flag)?
    } else {
        let mut w = (*old).clone();
        w.config = config;
        let report = |st: &str, f: f64| rep(st, f, None);
        let ctx = Ctx::new(&report, flag);
        pipeline::run_from(&mut w, stage, &ctx).map_err(cancelled)?;
        w
    };
    let sum = summary(String::new(), &w, 0);
    let id = state.insert_world(
        w,
        WorldMeta {
            finished: true,
            ..meta
        },
    );
    Ok(WorldSummary { id, ..sum })
}

pub fn world_summary(state: &AppState, world_id: &str) -> R<WorldSummary> {
    let w = state.get(world_id).ok_or("unknown world")?;
    Ok(summary(world_id.to_string(), &w, 0))
}

// ---------------------------------------------------------------------------------------
// explorer

pub fn inspect(
    state: &AppState,
    world_id: &str,
    lat: f64,
    lon: f64,
) -> R<worldcore::inspect::CellInfo> {
    let w = state.get(world_id).ok_or("unknown world")?;
    Ok(worldcore::inspect::inspect(&w, lat, lon))
}

pub fn vectors(state: &AppState, world_id: &str, kind: &str) -> R<String> {
    let w = state.get(world_id).ok_or("unknown world")?;
    crate::vectors::vectors(&w, kind)
}

pub fn sun(
    state: &AppState,
    world_id: &str,
    day_of_year: f64,
    hour_utc: f64,
    center_lat: f64,
    center_lon: f64,
) -> R<SunState> {
    let w = state.get(world_id).ok_or("unknown world")?;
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

pub fn chronicle(state: &AppState, world_id: &str) -> R<String> {
    let w = state.get(world_id).ok_or("unknown world")?;
    Ok(crate::stagevec::chronicle(&w).unwrap_or_default())
}

pub fn get_annotations(state: &AppState, world_id: &str) -> R<String> {
    let meta = state.meta(world_id).ok_or("unknown world")?;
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

pub fn save_annotations(state: &AppState, world_id: &str, json: String) -> R<()> {
    serde_json::from_str::<serde_json::Value>(&json)
        .map_err(|e| format!("invalid GeoJSON: {e}"))?;
    let meta = state.meta(world_id).ok_or("unknown world")?;
    let pid = meta.project.ok_or("annotations need a project world")?;
    *state.project(&pid)?.annotations.lock().expect("lock") = json;
    Ok(())
}

// ---------------------------------------------------------------------------------------
// library

/// Equirectangular PNG of a world layer.
pub fn render_png(w: &World, layer: &str, width: u32, height: u32) -> R<Vec<u8>> {
    let layer =
        worldcore::render::Layer::parse(layer).ok_or_else(|| format!("unknown layer `{layer}`"))?;
    let rgba = worldcore::render::render_equirect_rows(w, layer, width, height, 0, height);
    crate::tiles::encode_png(&rgba, width, height).map_err(|e| e.to_string())
}

/// The saved form of a project: recipe, finished-world times, annotations, thumbnail.
pub fn project_file(s: &AppState, p: &Project) -> ProjectFile {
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
            let png = render_png(&w, layer, 256, 128).ok()?;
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

/// Registers a project from its saved form, replaying its history.
pub fn load(state: &AppState, file: ProjectFile) -> R<Arc<Project>> {
    let h = store::replay(&file.config, &file.branches, &Ctx::silent()).map_err(cancelled)?;
    let p = state.add_project(file.name, file.config, h);
    if let Some(a) = file.annotations {
        *p.annotations.lock().expect("lock") = a.to_string();
    }
    Ok(p)
}

pub fn recipe(state: &AppState, project_id: &str) -> R<String> {
    let p = state.project(project_id)?;
    Ok(store::encode_recipe(&project_file(state, &p)))
}

pub fn project_from_recipe(state: &AppState, recipe: &str) -> R<ProjectInfo> {
    let file = store::decode_recipe(recipe)?;
    let p = load(state, file)?;
    Ok(project_info(state, &p))
}

/// ISO-8601 UTC timestamp for seconds since the Unix epoch.
pub fn iso_time(secs: i64) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_time_formats_epoch_dates() {
        assert_eq!(iso_time(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_time(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn project_round_trip_through_file() {
        let state = AppState::default();
        let cfg = WorldConfig {
            quality: worldcore::config::Quality::Draft,
            ..Default::default()
        };
        let info = create_project(&state, cfg, "T".into());
        let p = state.project(&info.id).unwrap();
        let rep = |_: &str, _: f64, _: Option<f64>| {};
        let never = AtomicBool::new(false);
        run_branch(&p, 0, 30.0, &rep, &never, &|| {}).unwrap();
        let file = project_file(&state, &p);
        assert!(file.thumbnail.is_some());
        let p2 = load(&state, file).unwrap();
        assert_eq!(
            p2.history.read().unwrap().branch(0).unwrap().head,
            p.history.read().unwrap().branch(0).unwrap().head
        );
    }
}
