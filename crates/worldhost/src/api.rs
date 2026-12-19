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

use crate::state::{AppState, EMPTY_ANNOTATIONS, Project, StoredFinished, WorldMeta};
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
    /// Whether the world simulated historical eras (its own config, not the setup's): gates
    /// the Chronicle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub population_eras: Option<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldRef {
    pub world_id: String,
    pub time_myr: f64,
    /// Listed in the reopened project file but not rebuilt yet: `finish_world` with this
    /// branch and time (and no config) re-finishes it under this id.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pending: bool,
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
        population_eras: w.people.as_ref().map(|p| p.eras.is_some()),
    }
}

pub fn project_info(state: &AppState, p: &Project) -> ProjectInfo {
    // Finished worlds: rebuilt ones, then those still pending from the project file.
    let mut finished: Vec<(String, u32, f64, bool)> = state
        .finished_worlds(&p.id)
        .into_iter()
        .map(|(id, b, t)| (id, b, t, false))
        .collect();
    finished.extend(
        p.stored_finished
            .lock()
            .expect("lock")
            .iter()
            .map(|s| (s.world_id.clone(), s.branch, s.time_myr, true)),
    );
    // Branches: saved operations (pending ones report their saved end) — no replay needed.
    let mut branches: Vec<BranchInfo> = p
        .branch_ops()
        .into_iter()
        .map(|b| BranchInfo {
            id: b.id,
            name: b.name,
            parent: b.parent,
            fork_myr: b.fork_myr,
            end_myr: b.end_myr,
            worlds: finished
                .iter()
                .filter(|(_, br, _, _)| *br == b.id)
                .map(|(id, _, t, pending)| WorldRef {
                    world_id: id.clone(),
                    time_myr: *t,
                    pending: *pending,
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

/// Lazily replays a reopened project's branch before it is read (SPEC §6.3).
pub fn ensure_branch(p: &Project, branch: u32) -> R<()> {
    p.ensure(branch, &Ctx::silent()).map_err(cancelled)?;
    known_branch(p, branch)
}

/// Errors for a branch id the history does not have (a stale id from the UI or a project
/// file): the core's branch accessors panic on unknown ids (audit L7).
fn known_branch(p: &Project, branch: u32) -> R<()> {
    if p.history.read().expect("lock").branch(branch).is_some() {
        Ok(())
    } else {
        Err("unknown branch".into())
    }
}

// ---------------------------------------------------------------------------------------
// preview / projects / history

/// Instant Draft plate preview (no project). `millis` is left at 0 for the host to fill.
pub fn preview_plates(state: &AppState, config: &WorldConfig) -> R<WorldSummary> {
    let config = &config.sanitized();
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
    let config = config.sanitized();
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
    {
        let noop = |_: &str, _: f64| {};
        p.ensure(branch, &Ctx::new(&noop, flag))
            .map_err(cancelled)?;
    }
    known_branch(p, branch)?;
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
    ensure_branch(p, branch_id)?;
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
    let config = config.sanitized();
    let p = state.project(project_id)?;
    // New branch ids follow the saved ones, and the fork needs the parent's state.
    p.ensure_created(&Ctx::silent()).map_err(cancelled)?;
    ensure_branch(&p, from_branch)?;
    {
        let mut h = p.history.write().expect("lock");
        let end = h.branch(from_branch).ok_or("unknown branch")?.end_myr();
        h.fork(from_branch, t_myr.clamp(0.0, end), config, name);
    }
    Ok(project_info(state, &p))
}

pub fn get_timeline(state: &AppState, project_id: &str, branch_id: u32) -> R<Timeline> {
    let p = state.project(project_id)?;
    ensure_branch(&p, branch_id)?;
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
    ensure_branch(&p, branch_id)?;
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
    let config = &config.sanitized();
    {
        let noop = |_: &str, _: f64| {};
        p.ensure(branch, &Ctx::new(&noop, flag))
            .map_err(cancelled)?;
    }
    known_branch(p, branch)?;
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
    // A finished world listed in the reopened project file is rebuilt under its listed id,
    // with the config it was finished with.
    let stored = if config.is_none() {
        let list = p.stored_finished.lock().expect("lock");
        list.iter()
            .find(|s| s.branch == branch_id && (s.time_myr - t_myr).abs() < 1e-6)
            .cloned()
    } else {
        None
    };
    ensure_branch(&p, branch_id)?;
    let cfg = match config.or_else(|| stored.as_ref().and_then(|s| s.config.clone())) {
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
    let id = match stored {
        Some(s) => {
            p.stored_finished
                .lock()
                .expect("lock")
                .retain(|x| x.world_id != s.world_id);
            state.insert_world_as(s.world_id.clone(), w, meta);
            s.world_id
        }
        None => state.insert_world(w, meta),
    };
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
    let config = config.sanitized();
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
    let mut info = worldcore::inspect::inspect(&w, lat, lon);
    crate::chronicle::rename_cell_info(
        &w,
        &crate::chronicle::overrides(state, world_id),
        &mut info,
    );
    Ok(info)
}

pub fn vectors(state: &AppState, world_id: &str, kind: &str) -> R<String> {
    let w = state.get(world_id).ok_or("unknown world")?;
    crate::vectors::vectors_named(&w, kind, &crate::chronicle::overrides(state, world_id))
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

/// Markdown chronicle with the user's renames and notes (empty without population eras).
pub fn chronicle(state: &AppState, world_id: &str) -> R<String> {
    state.get(world_id).ok_or("unknown world")?;
    Ok(crate::chronicle::markdown(state, world_id).unwrap_or_default())
}

/// The chronicle document (JSON `Chronicle`, packages/engine-api `ChronicleDoc`).
pub fn chronicle_doc(state: &AppState, world_id: &str) -> R<String> {
    crate::chronicle::doc_json(state, world_id)
}

pub fn get_chronicle_edits(state: &AppState, world_id: &str) -> R<String> {
    crate::chronicle::get_edits(state, world_id)
}

pub fn save_chronicle_edits(state: &AppState, world_id: &str, json: &str) -> R<()> {
    crate::chronicle::save_edits(state, world_id, json)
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
    let branches = p.branch_ops();
    // Only a config that differs from its branch's is stored (re-runs patch it).
    let stored_config = |branch: u32, cfg: Option<WorldConfig>| {
        cfg.filter(|c| {
            branches
                .iter()
                .find(|b| b.id == branch)
                .is_none_or(|b| b.config != *c)
        })
    };
    // Rebuilt finished worlds plus those still pending from the file, in id order.
    let mut refs: Vec<(u64, FinishedRef)> = s
        .finished_worlds(&p.id)
        .into_iter()
        .map(|(id, branch, time_myr)| {
            let cfg = s.get(&id).map(|w| w.config.clone());
            (
                world_seq(&id),
                FinishedRef {
                    branch,
                    time_myr,
                    config: stored_config(branch, cfg),
                },
            )
        })
        .collect();
    refs.extend(p.stored_finished.lock().expect("lock").iter().map(|x| {
        (
            world_seq(&x.world_id),
            FinishedRef {
                branch: x.branch,
                time_myr: x.time_myr,
                config: stored_config(x.branch, x.config.clone()),
            },
        )
    }));
    refs.sort_by_key(|(n, _)| *n);
    let finished: Vec<FinishedRef> = refs.into_iter().map(|(_, r)| r).collect();
    let last_finished = s
        .finished_worlds(&p.id)
        .into_iter()
        .max_by_key(|(id, _, _)| world_seq(id))
        .and_then(|(id, _, _)| s.get(&id));
    let thumbnail = if last_finished.is_none() && !p.replay.is_done(0) {
        // Main branch not replayed yet (reopened, untouched): keep the saved thumbnail.
        p.replay.thumbnail.clone()
    } else {
        let h = p.history.read().expect("lock");
        last_finished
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
            })
    };
    ProjectFile {
        format: 1,
        engine_version: worldcore::ENGINE_VERSION.into(),
        name: p.name.read().expect("lock").clone(),
        config: p.config.clone(),
        branches,
        finished,
        annotations: serde_json::from_str(&p.annotations.lock().expect("lock")).ok(),
        thumbnail,
        chronicle: p.chronicle_edits.lock().expect("lock").clone(),
    }
}

/// Numeric part of a world id (`w12` → 12), for creation order.
fn world_seq(id: &str) -> u64 {
    id.get(1..).and_then(|n| n.parse().ok()).unwrap_or(u64::MAX)
}

/// Registers a project from its saved form. Nothing is simulated here: branches replay
/// lazily on first access (`Project::ensure`) and finished worlds are listed as pending,
/// re-finished on first open (`finish_world`) under the id reserved here (SPEC §6.3).
pub fn load(state: &AppState, file: ProjectFile) -> R<Arc<Project>> {
    let mut file = file;
    file.config = file.config.sanitized();
    let h = History::new(&file.config);
    let replay = crate::state::Replay::new(file.branches, file.thumbnail);
    let p = state.add_project_with(file.name, file.config, h, replay);
    if let Some(a) = file.annotations {
        *p.annotations.lock().expect("lock") = a.to_string();
    }
    *p.chronicle_edits.lock().expect("lock") = file.chronicle;
    let stored = file
        .finished
        .into_iter()
        .map(|f| StoredFinished {
            world_id: state.reserve_world_id(),
            branch: f.branch,
            time_myr: f.time_myr,
            config: f.config.map(|c| c.sanitized()),
        })
        .collect();
    *p.stored_finished.lock().expect("lock") = stored;
    Ok(p)
}

/// Opens a saved project for the UI: registers it (`load`) and replays only its main
/// branch, which the UI shows first. Other branches replay when first opened.
pub fn open(state: &AppState, file: ProjectFile) -> R<ProjectInfo> {
    let p = load(state, file)?;
    let main = p
        .replay
        .ops
        .iter()
        .find(|o| o.parent.is_none())
        .map_or(0, |o| o.id);
    ensure_branch(&p, main)?;
    Ok(project_info(state, &p))
}

pub fn recipe(state: &AppState, project_id: &str) -> R<String> {
    let p = state.project(project_id)?;
    Ok(store::encode_recipe(&project_file(state, &p)))
}

pub fn project_from_recipe(state: &AppState, recipe: &str) -> R<ProjectInfo> {
    let file = store::decode_recipe(recipe)?;
    open(state, file)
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
        // Lazy: replayed on first access.
        ensure_branch(&p2, 0).unwrap();
        assert_eq!(
            p2.history.read().unwrap().branch(0).unwrap().head,
            p.history.read().unwrap().branch(0).unwrap().head
        );
    }
}

#[cfg(test)]
mod reopen_tests {
    use super::*;
    use worldcore::hashing::Fingerprint;

    fn world_hash(w: &World) -> String {
        let mut f = Fingerprint::default();
        f.f64s(&[w.time_myr]).f32s(&w.elevation);
        if let Some(c) = &w.climate {
            let t: Vec<f32> = c.temp.iter().flatten().copied().collect();
            f.f32s(&t).f32s(&[c.global_mean_c]);
        }
        f.bytes(serde_json::to_string(&w.config).unwrap().as_bytes());
        f.hex()
    }

    /// Save → reopen restores the finished-world list (same ids, pending) and re-finishing
    /// reproduces identical worlds; reopening replays nothing until a branch is read.
    #[test]
    fn reopen_restores_finished_worlds() {
        let state = AppState::default();
        let cfg = WorldConfig {
            quality: worldcore::config::Quality::Draft,
            ..Default::default()
        };
        let info = create_project(&state, cfg.clone(), "T".into());
        let pid = info.id.clone();
        let p = state.project(&pid).unwrap();
        let rep = |_: &str, _: f64, _: Option<f64>| {};
        let never = AtomicBool::new(false);
        run_branch(&p, 0, 30.0, &rep, &never, &|| {}).unwrap();
        let mut hot = cfg.clone();
        hot.tectonics.mantle_heat = 1.6;
        fork_branch(&state, &pid, 0, 14.0, hot, "hot".into()).unwrap();
        run_branch(&p, 1, 40.0, &rep, &never, &|| {}).unwrap();
        let a = finish_world(&state, &pid, 0, 20.0, None, &rep, &never).unwrap();
        // A re-run with a patched config is stored with that config.
        let mut patched = cfg.clone();
        patched.atmosphere.co2_ppm *= 2.0;
        let b = finish_world(&state, &pid, 1, 36.0, Some(patched), &rep, &never).unwrap();
        let hashes: Vec<String> = [&a.id, &b.id]
            .iter()
            .map(|id| world_hash(&state.get(id).unwrap()))
            .collect();

        let file = project_file(&state, &p);
        assert_eq!(file.finished.len(), 2);
        assert!(
            file.finished[0].config.is_none(),
            "branch config is not duplicated"
        );
        assert!(file.finished[1].config.is_some());
        let json = serde_json::to_vec(&file).unwrap();

        let state2 = AppState::default();
        let file2: ProjectFile = serde_json::from_slice(&json).unwrap();
        let p2 = load(&state2, file2).unwrap();
        // Nothing replayed yet: only the root branch exists, at t = 0.
        {
            let h = p2.history.read().unwrap();
            assert_eq!(h.branches.len(), 1);
            assert_eq!(h.branch(0).unwrap().end_myr(), 0.0);
        }
        let info2 = project_info(&state2, &p2);
        assert_eq!(info2.branches.len(), 2);
        let end1 = p.history.read().unwrap().branch(1).unwrap().end_myr();
        assert_eq!(
            info2.branches[1].end_myr, end1,
            "pending branches report their saved end"
        );
        let listed: Vec<&WorldRef> = info2.branches.iter().flat_map(|b| &b.worlds).collect();
        assert_eq!(listed.len(), 2, "finished worlds listed after reopen");
        assert!(listed.iter().all(|w| w.pending));
        // Saving an untouched reopened project round-trips the recipe.
        let again = project_file(&state2, &p2);
        assert_eq!(again.finished.len(), 2);
        assert_eq!(
            serde_json::to_value(&again.branches).unwrap(),
            serde_json::to_value(&file.branches).unwrap()
        );
        assert_eq!(again.thumbnail, file.thumbnail);

        // Re-finish both (fork first: replays branch 1 lazily, creating branch 0 to 14 Myr).
        let ids: Vec<(String, u32, f64)> = listed
            .iter()
            .zip(
                info2
                    .branches
                    .iter()
                    .flat_map(|b| b.worlds.iter().map(move |_| b.id)),
            )
            .map(|(w, b)| (w.world_id.clone(), b, w.time_myr))
            .collect();
        let mut by_branch = ids.clone();
        by_branch.sort_by_key(|x| std::cmp::Reverse(x.1));
        let pid2 = p2.id.clone();
        for (id, br, t) in &by_branch {
            let s = finish_world(&state2, &pid2, *br, *t, None, &rep, &never).unwrap();
            assert_eq!(&s.id, id, "re-finished under the listed id");
        }
        let hashes2: Vec<String> = ids
            .iter()
            .map(|(id, _, _)| world_hash(&state2.get(id).unwrap()))
            .collect();
        assert_eq!(hashes, hashes2, "identical worlds after reopen");
        let info3 = project_info(&state2, &p2);
        assert!(
            info3
                .branches
                .iter()
                .flat_map(|b| &b.worlds)
                .all(|w| !w.pending)
        );
        // Histories match the original once replayed.
        ensure_branch(&p2, 0).unwrap();
        let (h1, h2) = (p.history.read().unwrap(), p2.history.read().unwrap());
        for id in [0, 1] {
            assert_eq!(h1.branch(id).unwrap().head, h2.branch(id).unwrap().head);
        }
    }
}
