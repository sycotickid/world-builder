//! Terracana World Builder desktop host: wires `worldcore` to the webview via IPC commands and the
//! `world` URI scheme (map tiles).

mod commands;
mod tiles;

use tauri::Manager;

use worldhost::state::AppState;

/// Disk cap of the detail-patch cache (~700 level-1 patches).
const PATCH_CACHE_BYTES: u64 = 1 << 30;

/// Tile renders running at once (HOST-16): MapLibre fires dozens of requests while
/// panning; each render already uses the rayon pool, so more would only oversubscribe.
fn max_tile_renders() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 8))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(AppState::default())
        .manage(worldhost::grants::PathGrants::default())
        .manage(worldhost::sync::LifoGate::new(max_tile_renders()))
        .setup(|app| {
            // Per-launch id base: world ids (part of tile URLs served with immutable
            // caching) never repeat across launches (HOST-07).
            let launch = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            app.state::<AppState>().set_id_base(launch * 1_000);
            // Solved detail-erosion patches persist across sessions in the app cache dir
            // (pure functions of world + engine: safe to delete, never part of projects).
            if let Ok(dir) = app.path().app_cache_dir() {
                let store = worldhost::patchcache::DirStore::new(
                    dir.join("detail-patches"),
                    PATCH_CACHE_BYTES,
                );
                app.state::<AppState>()
                    .detail
                    .set_store(Some(std::sync::Arc::new(store)));
            }
            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol("world", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            // Tile generation is CPU work: keep it off the IPC/main thread.
            tauri::async_runtime::spawn_blocking(move || {
                let state = app.state::<AppState>();
                let gate = app.state::<worldhost::sync::LifoGate>();
                // Always answer, even if rendering panics (HOST-05): a dropped responder
                // leaves the request hanging in the webview.
                let response =
                    worldhost::sync::catch("tile", || gate.run(|| tiles::handle(&state, &request)))
                        .unwrap_or_else(|e| tiles::error(&e));
                responder.respond(response);
            });
        })
        .invoke_handler(tauri::generate_handler![
            commands::engine_info,
            commands::preview_plates,
            commands::create_project,
            commands::get_project,
            commands::close_project,
            commands::release_world,
            commands::run_history,
            commands::continue_branch,
            commands::fork_branch,
            commands::get_timeline,
            commands::frame_world,
            commands::finish_world,
            commands::rerun_from,
            commands::world_summary,
            commands::cancel_job,
            commands::detail_status,
            commands::detail_clear,
            commands::detail_region_plan,
            commands::detail_region_generate,
            commands::detail_region_pause,
            commands::detail_region_remove,
            commands::inspect,
            commands::vectors,
            commands::sun,
            commands::chronicle,
            commands::chronicle_doc,
            commands::get_chronicle_edits,
            commands::save_chronicle_edits,
            commands::get_annotations,
            commands::save_annotations,
            commands::export_world,
            commands::list_projects,
            commands::save_project,
            commands::open_project,
            commands::project_version,
            commands::recipe_version,
            commands::delete_project,
            commands::pick_save_path,
            commands::pick_open_path,
            commands::pick_directory,
            commands::recipe,
            commands::project_from_recipe,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Terracana World Builder");
}
