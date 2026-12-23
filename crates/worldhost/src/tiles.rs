//! Map tiles: route `/{worldId}/{layer}/{z}/{x}/{y}.png` → PNG bytes.
//! `worldId = none` serves the M0 test pattern (no world required).

use worldcore::render::{self, Layer};
use worldcore::tile::TileGrid;

use crate::state::AppState;

pub const TILE_SIZE: u32 = 256;
const MAX_ZOOM: u8 = 22;

/// Why a tile request failed (hosts map these to HTTP statuses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileError {
    NotFound,
    BadRequest,
    Internal,
}

pub type RouteError = (TileError, String);

/// What a tile URL's query string selects.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TileOptions {
    /// Detail erosion (`detail=1`).
    pub detail: bool,
    /// Tile rows: the globe's, `grid=mercator` or `grid=equirectangular`.
    pub grid: TileGrid,
}

impl TileOptions {
    fn parse(query: &str) -> Self {
        let has = |want: &str| query.split('&').any(|kv| kv == want);
        Self {
            detail: has("detail=1"),
            grid: if has("grid=equirectangular") {
                TileGrid::Equirectangular
            } else if has("grid=mercator") {
                TileGrid::Mercator
            } else {
                TileGrid::Globe
            },
        }
    }
}

/// Parses a tile path (leading/trailing slashes ignored) and renders it. An optional query
/// string selects [`TileOptions`] (any `v=` parameter is a cache-busting version from
/// [`crate::detail::DetailStatus`] and is ignored here).
pub fn route(state: &AppState, path: &str) -> Result<Vec<u8>, RouteError> {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let options = TileOptions::parse(query);
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let [world_id, layer, z, x, y] = parts.as_slice() else {
        return Err((TileError::NotFound, format!("bad tile path: {path}")));
    };
    let bad = |what: &str| (TileError::BadRequest, format!("bad {what} in {path}"));
    let z: u8 = z.parse().map_err(|_| bad("z"))?;
    let x: u32 = x.parse().map_err(|_| bad("x"))?;
    let pbf = y.ends_with(".pbf");
    let y: u32 = y
        .strip_suffix(".png")
        .or_else(|| y.strip_suffix(".pbf"))
        .unwrap_or(y)
        .parse()
        .map_err(|_| bad("y"))?;
    if z > MAX_ZOOM || x >= 1 << z || y >= 1 << z {
        return Err(bad("tile coordinates"));
    }
    if pbf {
        return vector_tile(state, world_id, &percent_decode(layer), z, x, y, options);
    }
    tile_with(state, world_id, &percent_decode(layer), z, x, y, options)
}

/// MIME type of a tile path's response (`.pbf` vector tiles, otherwise PNG).
pub fn content_type(path: &str) -> &'static str {
    let path = path.split_once('?').map_or(path, |p| p.0);
    if path.ends_with(".pbf") {
        "application/x-protobuf"
    } else {
        "image/png"
    }
}

/// Vector tile `/{worldId}/{kind}/{z}/{x}/{y}.pbf` (MVT). Kinds: `rivers` (with `options.detail`,
/// lines follow detail-eroded valleys where solved; see [`crate::detail`]).
pub fn vector_tile(
    state: &AppState,
    world_id: &str,
    kind: &str,
    z: u8,
    x: u32,
    y: u32,
    options: TileOptions,
) -> Result<Vec<u8>, RouteError> {
    let world = state
        .get(world_id)
        .ok_or_else(|| (TileError::NotFound, format!("unknown world {world_id}")))?;
    match kind {
        "rivers" => Ok(state.detail.render_grid_rivers(
            world_id,
            &world,
            options.grid,
            z,
            x,
            y,
            options.detail,
        )),
        other => Err((
            TileError::NotFound,
            format!("unknown vector tile kind {other}"),
        )),
    }
}

/// Renders one tile as PNG (plain sampler).
pub fn tile(
    state: &AppState,
    world_id: &str,
    layer: &str,
    z: u8,
    x: u32,
    y: u32,
) -> Result<Vec<u8>, RouteError> {
    tile_with(state, world_id, layer, z, x, y, TileOptions::default())
}

/// Renders one tile as PNG; with `options.detail`, deep-zoom elevation layers use detail-eroded
/// heights as far as they are solved (see [`crate::detail`]).
pub fn tile_with(
    state: &AppState,
    world_id: &str,
    layer: &str,
    z: u8,
    x: u32,
    y: u32,
    options: TileOptions,
) -> Result<Vec<u8>, RouteError> {
    let rgba = if world_id == "none" {
        worldcore::tile::test_pattern_rgba(z, x, y, TILE_SIZE)
    } else {
        let world = state
            .get(world_id)
            .ok_or_else(|| (TileError::NotFound, format!("unknown world {world_id}")))?;
        let layer = Layer::parse(layer)
            .ok_or_else(|| (TileError::NotFound, format!("unknown layer {layer}")))?;
        let eroded = if options.detail {
            state
                .detail
                .render_grid_tile(world_id, &world, options.grid, layer, z, x, y, TILE_SIZE)
        } else {
            None
        };
        eroded.unwrap_or_else(|| {
            render::render_grid_tile(&world, options.grid, layer, z, x, y, TILE_SIZE, None)
        })
    };
    encode_png(&rgba, TILE_SIZE, TILE_SIZE).map_err(|e| (TileError::Internal, e.to_string()))
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        // Bytes, not str slices: a non-ASCII byte after '%' used to panic (HOST-29).
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push((h * 16 + l) as u8);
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
    fn parses_options() {
        assert_eq!(TileOptions::parse(""), TileOptions::default());
        let both = TileOptions::parse("detail=1&v=7&grid=equirectangular");
        assert!(both.detail && both.grid == TileGrid::Equirectangular);
        let plain = TileOptions::parse("v=7&grid=other");
        assert!(!plain.detail && plain.grid == TileGrid::Globe);
        assert_eq!(
            TileOptions::parse("grid=mercator&detail=1").grid,
            TileGrid::Mercator
        );
    }

    #[test]
    fn decodes_layer_ids() {
        assert_eq!(percent_decode("temperature%3A6"), "temperature:6");
        assert_eq!(percent_decode("plain"), "plain");
    }
}
