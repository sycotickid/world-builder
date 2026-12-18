//! Terraforge desktop host: wires `worldcore` to the webview via IPC commands and the
//! `world` URI scheme (map tiles).

mod tiles;

use serde::Serialize;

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

pub fn run() {
    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("world", |_ctx, request, responder| {
            // Tile generation is CPU work: keep it off the IPC/main thread.
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(tiles::handle(&request));
            });
        })
        .invoke_handler(tauri::generate_handler![engine_info])
        .run(tauri::generate_context!())
        .expect("error while running Terraforge");
}
