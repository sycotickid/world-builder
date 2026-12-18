//! Terraforge desktop host: wires `worldcore` to the webview via IPC commands and the
//! `world` URI scheme (map tiles).

mod state;
mod tiles;

use serde::Serialize;
use tauri::Manager;
use worldcore::config::WorldConfig;

use state::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineInfo {
    engine_version: &'static str,
    app_version: &'static str,
    host: &'static str,
    threads: usize,
}

#[tauri::command]
fn engine_info() -> EngineInfo {
    EngineInfo {
        engine_version: worldcore::ENGINE_VERSION,
        app_version: env!("CARGO_PKG_VERSION"),
        host: "native",
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WorldSummary {
    id: String,
    cells: usize,
    radius_km: f64,
    ocean_fraction: f64,
    min_elevation: f32,
    max_elevation: f32,
    millis: u128,
}

/// M1: noise-only preview planet.
#[tauri::command]
async fn create_noise_world(
    state: tauri::State<'_, AppState>,
    config: WorldConfig,
) -> Result<WorldSummary, String> {
    let t = std::time::Instant::now();
    let world =
        tauri::async_runtime::spawn_blocking(move || worldcore::terrain::noise_world(&config))
            .await
            .map_err(|e| e.to_string())?;
    let summary = WorldSummary {
        id: String::new(),
        cells: world.mesh.len(),
        radius_km: world.radius_km(),
        ocean_fraction: worldcore::sealevel::ocean_fraction(&world.elevation, &world.mesh.area),
        min_elevation: world
            .elevation
            .iter()
            .copied()
            .fold(f32::INFINITY, f32::min),
        max_elevation: world
            .elevation
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max),
        millis: t.elapsed().as_millis(),
    };
    let id = state.insert(world);
    Ok(WorldSummary { id, ..summary })
}

pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .register_asynchronous_uri_scheme_protocol("world", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            // Tile generation is CPU work: keep it off the IPC/main thread.
            tauri::async_runtime::spawn_blocking(move || {
                let state = app.state::<AppState>();
                responder.respond(tiles::handle(&state, &request));
            });
        })
        .invoke_handler(tauri::generate_handler![engine_info, create_noise_world])
        .run(tauri::generate_context!())
        .expect("error while running Terraforge");
}
