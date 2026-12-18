//! `world` URI-scheme handler. Route: `/{layer}/{z}/{x}/{y}.png`.
//!
//! On Windows (WebView2) the webview reaches this as `http://world.localhost/...`.

use tauri::http::{Request, Response, StatusCode, header};

const TILE_SIZE: u32 = 256;
const MAX_ZOOM: u8 = 22;

pub fn handle(request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    match route(request.uri().path()) {
        Ok(body) => response(StatusCode::OK, "image/png", body),
        Err((status, msg)) => response(status, "text/plain", msg.into_bytes()),
    }
}

fn route(path: &str) -> Result<Vec<u8>, (StatusCode, String)> {
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let [layer, z, x, y] = parts.as_slice() else {
        return Err((StatusCode::NOT_FOUND, format!("bad tile path: {path}")));
    };
    let bad = |what: &str| (StatusCode::BAD_REQUEST, format!("bad {what} in {path}"));
    let z: u8 = z.parse().map_err(|_| bad("z"))?;
    let x: u32 = x.parse().map_err(|_| bad("x"))?;
    let y: u32 = y.strip_suffix(".png").unwrap_or(y).parse().map_err(|_| bad("y"))?;
    if z > MAX_ZOOM || x >= 1 << z || y >= 1 << z {
        return Err(bad("tile coordinates"));
    }

    let rgba = match *layer {
        "test" => worldcore::tile::test_pattern_rgba(z, x, y, TILE_SIZE),
        other => return Err((StatusCode::NOT_FOUND, format!("unknown layer: {other}"))),
    };
    encode_png(&rgba, TILE_SIZE).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

fn encode_png(rgba: &[u8], size: u32) -> Result<Vec<u8>, png::EncodingError> {
    let mut buf = Vec::with_capacity(rgba.len() / 2);
    {
        let mut enc = png::Encoder::new(&mut buf, size, size);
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
        .header(header::CACHE_CONTROL, "no-store")
        .body(body)
        .expect("static response parts are valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_test_tile() {
        let png = route("/test/2/1/1.png").expect("tile");
        assert_eq!(&png[1..4], b"PNG");
    }

    #[test]
    fn rejects_out_of_range() {
        assert!(route("/test/1/2/0.png").is_err());
        assert!(route("/nope/0/0/0.png").is_err());
        assert!(route("/test/0/0").is_err());
    }
}
