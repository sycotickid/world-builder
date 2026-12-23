//! Detail-erosion exports: opt-in only, byte-identical when off, and independent of how
//! patches were solved (chunking, cache eviction, which region was asked for).

use std::sync::OnceLock;

use worldcore::config::{Quality, WorldConfig};
use worldcore::hashing::Fingerprint;
use worldcore::math;
use worldcore::world::World;
use worldexport::{ExportRequest, Output, run_export_to};

fn world() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        worldcore::terrain::noise_world(&WorldConfig {
            quality: Quality::Draft,
            ..Default::default()
        })
    })
}

/// Lat/lon of the highest mesh cell.
fn peak(w: &World) -> (f64, f64) {
    let (i, _) = w
        .elevation
        .iter()
        .enumerate()
        .fold((0, f32::MIN), |a, (i, &e)| if e > a.1 { (i, e) } else { a });
    math::to_lat_lon(w.mesh.points[i])
}

/// `[west, south, east, north]` box of `2·half` degrees of latitude around the peak, with
/// the longitude span widened so pixels are square on the ground.
fn peak_box(w: &World, half: f64) -> [f64; 4] {
    let (lat, lon) = peak(w);
    let hx = half / math::cos(lat.to_radians()).max(0.3);
    [lon - hx, lat - half, lon + hx, lat + half]
}

fn raster(b: [f64; 4], width: u32, height: u32, detail: Option<bool>) -> serde_json::Value {
    let mut r = serde_json::json!({
        "projection": {"type": "equirectangular"},
        "width": width, "height": height,
        "crop": {"type": "bounds", "bounds": b},
    });
    if let Some(d) = detail {
        r["detailErosion"] = serde_json::json!(d);
    }
    r
}

/// The box of the recorded baseline (fixed size, 1° each way).
fn baseline_box(w: &World) -> [f64; 4] {
    let (lat, lon) = peak(w);
    [lon - 1.0, lat - 1.0, lon + 1.0, lat + 1.0]
}

/// Requests of every detail-capable kind over a box around the peak (≈ 1.4 km/px).
fn requests(w: &World, detail: Option<bool>) -> Vec<ExportRequest> {
    let r = raster(baseline_box(w), 160, 160, detail);
    [
        serde_json::json!({"type": "heightmap", "raster": r, "format": "r32"}),
        serde_json::json!({"type": "colorMap", "layer": "elevation", "raster": r, "hillshade": true}),
        serde_json::json!({"type": "normalMap", "raster": r}),
    ]
    .into_iter()
    .map(|j| serde_json::from_value(j).expect("request"))
    .collect()
}

fn run(w: &World, r: &ExportRequest) -> Vec<(String, Vec<u8>)> {
    let out = Output::memory();
    run_export_to(w, r, &out, &|_| {}).expect("export");
    out.take_files()
}

fn hash_all(w: &World, reqs: &[ExportRequest]) -> Vec<u64> {
    reqs.iter()
        .map(|r| {
            let mut f = Fingerprint::default();
            // Raster bytes only (the sidecar JSON carries the engine version).
            for (name, bytes) in run(w, r) {
                if name.ends_with(".json") {
                    continue;
                }
                f.bytes(name.as_bytes()).bytes(&bytes);
            }
            f.finish()
        })
        .collect()
}

/// Hashes of these exports recorded before detail erosion existed (engine 0.8.1). They
/// must not change while the option is off. The hillshaded color map was recorded again
/// when crops started to shade by their real pixel size (1.4 km here, so exaggeration 3.5
/// instead of the 30 the image width gave); the heightmap and normal map are as in 0.8.1.
const BASELINE: [u64; 3] = [0x981ecb4533745f43, 0xef478a206f461f62, 0x216fd1b10c53560f];

#[test]
fn default_and_disabled_exports_are_byte_identical() {
    let w = world();
    assert_eq!(hash_all(w, &requests(w, None)), BASELINE);
    assert_eq!(hash_all(w, &requests(w, Some(false))), BASELINE);
}

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

fn r32(
    w: &World,
    b: [f64; 4],
    width: u32,
    height: u32,
    detail: bool,
) -> (Vec<f32>, serde_json::Value) {
    let req: ExportRequest = serde_json::from_value(serde_json::json!({
        "type": "heightmap", "raster": raster(b, width, height, Some(detail)), "format": "r32",
    }))
    .unwrap();
    let files = run(w, &req);
    let bytes = &files.iter().find(|f| f.0.ends_with(".r32")).unwrap().1;
    let meta = &files.iter().find(|f| f.0.ends_with(".json")).unwrap().1;
    (floats(bytes), serde_json::from_slice(meta).unwrap())
}

#[test]
fn detail_export_is_request_independent() {
    let w = world();
    let b = peak_box(w, 1.0);
    let (full, meta) = r32(w, b, 160, 160, true);
    assert_eq!(meta["detailErosionKm"], serde_json::json!(4.0));
    // The west half of the box at the same pixel centres: other rows/patches are solved,
    // from an empty cache, so equality means no dependence on request history.
    let west = [b[0], b[1], 0.5 * (b[0] + b[2]), b[3]];
    let (half, _) = r32(w, west, 80, 160, true);
    for y in 0..160 {
        for x in 0..80 {
            let (a, h) = (full[y * 160 + x], half[y * 80 + x]);
            assert!(
                a == h || (a - h).abs() <= 1e-3 * a.abs().max(1.0),
                "pixel ({x}, {y}): {a} vs {h}"
            );
        }
    }
    // Detail erosion visibly reshapes the mountains.
    let (plain, meta) = r32(w, b, 160, 160, false);
    assert!(meta.get("detailErosionKm").is_none());
    let changed = plain
        .iter()
        .zip(&full)
        .filter(|(a, b)| (*a - *b).abs() > 50.0)
        .count();
    println!("{changed} of {} pixels changed by > 50 m", full.len());
    assert!(changed > full.len() / 20, "only {changed} pixels changed");
}

/// XYZ tile containing a lat/lon.
fn tile_at(lat: f64, lon: f64, z: u8) -> (u32, u32) {
    let n = f64::from(1u32 << z);
    let x = ((lon + 180.0) / 360.0 * n).floor() as u32;
    let lr = lat.to_radians();
    let y =
        ((1.0 - math::ln(math::tan(lr) + 1.0 / math::cos(lr)) / math::PI) * 0.5 * n).floor() as u32;
    (x, y)
}

/// Plain tiles must be unchanged by the detail plumbing in the sampler.
#[test]
fn default_tiles_unchanged() {
    use worldcore::render::{Layer, render_tile};
    let w = world();
    let (lat, lon) = peak(w);
    let (x, y) = tile_at(lat, lon, 8);
    let hashes: Vec<u64> = [Layer::Elevation, Layer::DemBathy, Layer::Satellite]
        .into_iter()
        .map(|l| {
            let mut f = Fingerprint::default();
            f.bytes(&render_tile(w, l, 8, x, y, 256));
            f.finish()
        })
        .collect();
    assert_eq!(
        hashes,
        [0x86b6e0ebeaacd050, 0xc72978956eca2f11, 0x9c735bed0a722325]
    );
}
