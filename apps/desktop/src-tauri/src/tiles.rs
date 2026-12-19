//! `world` URI-scheme handler. Route: `/{worldId}/{layer}/{z}/{x}/{y}.png`, or `.pbf` for vector
//! tiles (rendering in `worldhost::tiles`). `worldId = none` serves the M0 test pattern.
//!
//! On Windows (WebView2) the webview reaches this as `http://world.localhost/...`.

use tauri::http::{Request, Response, StatusCode, header};
use worldhost::state::AppState;
use worldhost::tiles::{TileError, content_type, route};

pub fn handle(state: &AppState, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let uri = request.uri();
    let path = uri.path_and_query().map_or(uri.path(), |pq| pq.as_str());
    match route(state, path) {
        Ok(body) => response(StatusCode::OK, content_type(path), body),
        Err((kind, msg)) => {
            let status = match kind {
                TileError::NotFound => StatusCode::NOT_FOUND,
                TileError::BadRequest => StatusCode::BAD_REQUEST,
                TileError::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            };
            response(status, "text/plain", msg.into_bytes())
        }
    }
}

/// 500 response (a render panicked).
pub fn error(msg: &str) -> Response<Vec<u8>> {
    response(
        StatusCode::INTERNAL_SERVER_ERROR,
        "text/plain",
        msg.as_bytes().to_vec(),
    )
}

fn response(status: StatusCode, content_type: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        // The UI origin (tauri.localhost / Vite dev server) differs from world.localhost.
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
        .body(body)
        .expect("static response parts are valid")
}
