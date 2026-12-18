//! `world` URI-scheme handler. Route: `/{worldId}/{layer}/{z}/{x}/{y}.png`.
//! `worldId = none` serves the M0 test pattern (no world required).
//!
//! On Windows (WebView2) the webview reaches this as `http://world.localhost/...`.

use tauri::http::{Request, Response, StatusCode, header};
use worldcore::render::{self, Layer};

use crate::state::AppState;

const TILE_SIZE: u32 = 256;
const MAX_ZOOM: u8 = 22;

pub fn handle(state: &AppState, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    match route(state, request.uri().path()) {
        Ok(body) => response(StatusCode::OK, "image/png", body),
        Err((status, msg)) => response(status, "text/plain", msg.into_bytes()),
    }
}

type RouteError = (StatusCode, String);

fn route(state: &AppState, path: &str) -> Result<Vec<u8>, RouteError> {
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let [world_id, layer, z, x, y] = parts.as_slice() else {
        return Err((StatusCode::NOT_FOUND, format!("bad tile path: {path}")));
    };
    let bad = |what: &str| (StatusCode::BAD_REQUEST, format!("bad {what} in {path}"));
    let z: u8 = z.parse().map_err(|_| bad("z"))?;
    let x: u32 = x.parse().map_err(|_| bad("x"))?;
    let y: u32 = y
        .strip_suffix(".png")
        .unwrap_or(y)
        .parse()
        .map_err(|_| bad("y"))?;
    if z > MAX_ZOOM || x >= 1 << z || y >= 1 << z {
        return Err(bad("tile coordinates"));
    }
    let layer_str = percent_decode(layer);

    let rgba = if *world_id == "none" {
        worldcore::tile::test_pattern_rgba(z, x, y, TILE_SIZE)
    } else {
        let world = state
            .get(world_id)
            .ok_or_else(|| (StatusCode::NOT_FOUND, format!("unknown world {world_id}")))?;
        let layer = Layer::parse(&layer_str)
            .ok_or_else(|| (StatusCode::NOT_FOUND, format!("unknown layer {layer_str}")))?;
        render::render_tile(&world, layer, z, x, y, TILE_SIZE)
    };
    encode_png(&rgba, TILE_SIZE, TILE_SIZE)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn encode_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, png::EncodingError> {
    let mut buf = Vec::with_capacity(rgba.len() / 2);
    {
        let mut enc = png::Encoder::new(&mut buf, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        enc.write_header()?.write_image_data(rgba)?;
    }
    Ok(buf)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_test_tile() {
        let st = AppState::default();
        let png = route(&st, "/none/test/2/1/1.png").expect("tile");
        assert_eq!(&png[1..4], b"PNG");
    }

    #[test]
    fn rejects_bad_requests() {
        let st = AppState::default();
        assert!(route(&st, "/none/test/1/2/0.png").is_err());
        assert!(route(&st, "/w9/elevation/0/0/0.png").is_err());
        assert!(route(&st, "/none/test/0/0").is_err());
    }

    #[test]
    fn decodes_layer_ids() {
        assert_eq!(percent_decode("temperature%3A6"), "temperature:6");
        assert_eq!(percent_decode("plain"), "plain");
    }
}
