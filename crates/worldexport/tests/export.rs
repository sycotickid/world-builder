use std::io::Cursor;
use std::sync::OnceLock;

use worldcore::config::{Quality, WorldConfig};
use worldcore::project::Projection;
use worldcore::render::Layer;
use worldcore::world::World;
use worldexport::features::{self, Label, LineStyle};
use worldexport::heightmap::{self, HeightOptions, HeightScale};
use worldexport::raster::{RasterSpec, Registration};
use worldexport::request::{ExportRequest, VectorLayers, vector_features};
use worldexport::svg::{PosterOptions, StepMapOptions};
use worldexport::tiles::{DemEncoding, TileOptions};
use worldexport::{geojson, maps, no_progress, svg, tiles};

fn world() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        worldcore::terrain::noise_world(&WorldConfig {
            quality: Quality::Draft,
            ..Default::default()
        })
    })
}

fn decode_png(bytes: &[u8]) -> (png::OutputInfo, Vec<u8>) {
    let dec = png::Decoder::new(Cursor::new(bytes));
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    (info, buf)
}

#[test]
fn color_map_png_robinson() {
    let spec = RasterSpec::new(Projection::Robinson, 256, 130);
    let mut out = Vec::new();
    maps::write_color_png(world(), Layer::Elevation, &spec, &mut out, &no_progress).unwrap();
    let (info, px) = decode_png(&out);
    assert_eq!((info.width, info.height), (256, 130));
    assert_eq!(info.color_type, png::ColorType::Rgba);
    // Corners are outside the Robinson outline: transparent. Centre is opaque.
    assert_eq!(px[3], 0);
    let c = ((65 * 256 + 128) * 4) as usize;
    assert_eq!(px[c + 3], 255);
    // Deterministic.
    let mut again = Vec::new();
    maps::write_color_png(world(), Layer::Elevation, &spec, &mut again, &no_progress).unwrap();
    assert_eq!(out, again);
}

#[test]
fn heightmap_png16_and_raw() {
    let spec = RasterSpec::new(Projection::Equirectangular, 129, 65)
        .with_registration(Registration::Point);
    let opts = HeightOptions::default();
    let mut out = Vec::new();
    let enc = heightmap::write_png16(world(), &spec, &opts, &mut out, &no_progress).unwrap();
    let (info, px) = decode_png(&out);
    assert_eq!((info.width, info.height), (129, 65));
    assert_eq!(info.bit_depth, png::BitDepth::Sixteen);
    let vals: Vec<u16> = px
        .chunks(2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .collect();
    assert_eq!(*vals.iter().min().unwrap(), 0);
    assert_eq!(*vals.iter().max().unwrap(), 65535);
    assert!(enc.min_m < 0.0 && enc.max_m > 0.0);
    // Point registration: first and last columns are both the ±180° meridian.
    for row in vals.chunks(129) {
        assert_eq!(row[0], row[128]);
    }

    let mut r16 = Vec::new();
    heightmap::write_r16(world(), &spec, &opts, &mut r16, &no_progress).unwrap();
    assert_eq!(r16.len(), 129 * 65 * 2);
    let raw: Vec<u16> = r16
        .chunks(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    assert_eq!(raw, vals);

    // The single-pass spool (HOST-20) gives the encoding and values of two passes.
    let two_pass = heightmap::encoding(world(), &spec, &opts).unwrap();
    assert_eq!(enc, two_pass);
    let mut expected = Vec::new();
    worldexport::raster::sample_heights(world(), &spec, |_, rows| {
        expected.extend(rows.iter().map(|&h| two_pass.encode(h)));
        Ok(())
    })
    .unwrap();
    assert_eq!(vals, expected);

    // Metres mode with clamped sea floor.
    let opts = HeightOptions {
        scale: HeightScale::Metres {
            offset: 0.0,
            scale: 4.0,
        },
        clamp_sea_floor: true,
    };
    let mut r32 = Vec::new();
    heightmap::write_r32(world(), &spec, &opts, &mut r32, &no_progress).unwrap();
    let f: Vec<f32> = r32
        .chunks(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    assert!(f.iter().all(|&h| h >= 0.0));
    assert!(f.iter().any(|&h| h > 100.0));
}

#[test]
fn geotiff_decodes_with_georeferencing() {
    use tiff::decoder::{Decoder, DecodingResult};
    use tiff::tags::Tag;
    let spec = RasterSpec::new(Projection::Equirectangular, 200, 100)
        .with_crop(Some([0.25, 0.25, 0.75, 0.75]));
    let opts = HeightOptions::default();
    let mut out = Vec::new();
    let geo = heightmap::write_geotiff(world(), &spec, &opts, &mut out, &no_progress)
        .unwrap()
        .unwrap();
    assert!((geo.lon0 + 90.0).abs() < 1e-9 && (geo.lat0 - 45.0).abs() < 1e-9);
    assert!((geo.dlon - 0.9).abs() < 1e-12 && (geo.dlat - 0.9).abs() < 1e-12);
    let mut dec = Decoder::new(Cursor::new(&out)).unwrap();
    assert_eq!(dec.dimensions().unwrap(), (200, 100));
    let tie = dec
        .get_tag_f64_vec(Tag::from_u16_exhaustive(33922))
        .unwrap();
    assert_eq!(tie, vec![0.0, 0.0, 0.0, -90.0, 45.0, 0.0]);
    let scale = dec
        .get_tag_f64_vec(Tag::from_u16_exhaustive(33550))
        .unwrap();
    assert!((scale[0] - 0.9).abs() < 1e-12);
    let keys = dec
        .get_tag_u16_vec(Tag::from_u16_exhaustive(34735))
        .unwrap();
    assert_eq!(&keys[..4], &[1, 1, 0, 9]);
    let DecodingResult::F32(data) = dec.read_image().unwrap() else {
        panic!("expected f32 samples");
    };
    let mut r32 = Vec::new();
    heightmap::write_r32(world(), &spec, &opts, &mut r32, &no_progress).unwrap();
    let raw: Vec<f32> = r32
        .chunks(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    assert_eq!(data, raw);
    assert!(geo.world_file().lines().count() == 6);
}

#[test]
fn plain_tiff_for_other_projections() {
    use tiff::decoder::Decoder;
    let spec = RasterSpec::new(Projection::Mollweide, 64, 32);
    let mut out = Vec::new();
    let geo = heightmap::write_geotiff(
        world(),
        &spec,
        &HeightOptions::default(),
        &mut out,
        &no_progress,
    )
    .unwrap();
    assert!(geo.is_none());
    let mut dec = Decoder::new(Cursor::new(&out)).unwrap();
    assert_eq!(dec.dimensions().unwrap(), (64, 32));
    dec.read_image().unwrap();
}

#[test]
fn normal_and_splat_maps() {
    let spec = RasterSpec::new(Projection::Equirectangular, 128, 64);
    let mut n = Vec::new();
    maps::write_normal_map(world(), &spec, 4.0, &mut n, &no_progress).unwrap();
    let (info, px) = decode_png(&n);
    assert_eq!(info.color_type, png::ColorType::Rgb);
    // Normals point mostly up (+Z ≥ 0.5).
    assert!(px.chunks(3).all(|c| c[2] >= 190));

    let (mut w, mut m) = (Vec::new(), Vec::new());
    maps::write_splat(world(), &spec, &mut w, &mut m, &no_progress).unwrap();
    let (_, wpx) = decode_png(&w);
    let (minfo, mpx) = decode_png(&m);
    assert_eq!(minfo.color_type, png::ColorType::Grayscale);
    assert!(
        wpx.chunks(4)
            .all(|c| c.iter().map(|&v| u32::from(v)).sum::<u32>() == 255)
    );
    let water = mpx.iter().filter(|&&v| v == 255).count() as f64 / mpx.len() as f64;
    assert!(water > 0.4 && water < 0.9, "water fraction {water}");
}

#[test]
fn cube_map_faces() {
    let mut faces = Vec::new();
    maps::write_cube_map(
        world(),
        Layer::Elevation,
        32,
        |f| {
            faces.push(f);
            Ok(Vec::new())
        },
        &no_progress,
    )
    .unwrap();
    assert_eq!(faces.len(), 6);
}

#[test]
fn dem_tiles_zip_round_trip() {
    let opts = TileOptions {
        encoding: DemEncoding::TerrainRgb,
        min_zoom: 0,
        max_zoom: 1,
        tile_size: 64,
        bathymetry: true,
    };
    let out = tiles::write_tiles_zip(world(), &opts, Cursor::new(Vec::new()), &no_progress)
        .unwrap()
        .into_inner();
    let mut zip = zip::ZipArchive::new(Cursor::new(&out)).unwrap();
    assert_eq!(zip.len(), 5);
    let mut f = zip.by_name("1/1/0.png").unwrap();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut f, &mut bytes).unwrap();
    let (info, px) = decode_png(&bytes);
    assert_eq!(info.width, 64);
    let h = DemEncoding::TerrainRgb.decode([px[0], px[1], px[2], px[3]]);
    assert!((-12000.0..12000.0).contains(&h));
    for e in [DemEncoding::Terrarium, DemEncoding::TerrainRgb] {
        for m in [-8000.0f32, -1.5, 0.0, 123.4, 8848.0] {
            assert!(
                (e.decode(e.encode(m)) - f64::from(m)).abs() < 0.11,
                "{e:?} {m}"
            );
        }
    }
    let again = tiles::write_tiles_zip(world(), &opts, Cursor::new(Vec::new()), &no_progress)
        .unwrap()
        .into_inner();
    assert_eq!(out, again);
}

#[test]
fn geojson_parses() {
    let layers = VectorLayers {
        contour_step: Some(1000.0),
        elevation_bands: vec![0.0, 2000.0],
        labels: vec![Label {
            lat: 10.0,
            lon: 20.0,
            text: "Test & <Label>".into(),
            kind: "continent".into(),
        }],
        ..Default::default()
    };
    let feats = vector_features(world(), &layers, &LineStyle::default());
    let mut out = Vec::new();
    geojson::write_feature_collection(&mut out, &feats).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["type"], "FeatureCollection");
    let fs = v["features"].as_array().unwrap();
    let kinds = |k: &str| fs.iter().filter(|f| f["properties"]["kind"] == k).count();
    assert!(kinds("coastline") > 0);
    assert!(kinds("contour") > 0);
    assert!(kinds("elevation-band") > 0);
    assert_eq!(kinds("continent"), 1);
    for f in fs {
        let g = &f["geometry"];
        let coords: Vec<&serde_json::Value> = match g["type"].as_str().unwrap() {
            "LineString" => g["coordinates"].as_array().unwrap().iter().collect(),
            "Polygon" => g["coordinates"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|r| r.as_array().unwrap().iter())
                .collect(),
            "Point" => vec![&g["coordinates"]],
            t => panic!("unexpected {t}"),
        };
        for c in coords {
            let (lon, lat) = (c[0].as_f64().unwrap(), c[1].as_f64().unwrap());
            assert!((-180.0..=180.0).contains(&lon) && (-90.0..=90.0).contains(&lat));
        }
        if g["type"] == "Polygon" {
            for r in g["coordinates"].as_array().unwrap() {
                let r = r.as_array().unwrap();
                assert!(r.len() >= 4);
                assert_eq!(r[0], r[r.len() - 1], "rings closed");
            }
        }
    }
    // Coastline extraction is deterministic.
    let a = features::coastlines(world(), &LineStyle::default());
    let b = features::coastlines(world(), &LineStyle::default());
    assert_eq!(a, b);
}

#[test]
fn land_bands_cover_land_fraction() {
    // Band polygons for elevation >= 0 cover about the land fraction of the sphere
    // (checked by area-weighted point sampling in lon/lat space).
    let bands = features::elevation_bands(world(), &[0.0]);
    let land = bands.iter().find(|b| b.0 == 0.0).expect("land band");
    let rings: Vec<worldcore::vector::Ring> = land.2.iter().flatten().cloned().collect();
    let w = world();
    let (mut agree, mut total) = (0usize, 0usize);
    for i in 0..90 {
        for j in 0..180 {
            let lat = -89.0 + 2.0 * f64::from(i);
            let lon = -179.0 + 2.0 * f64::from(j);
            let p = worldcore::math::from_lat_lon(lat, lon);
            let c = w.mesh.nearest(p, None) as usize;
            let (v, _) = w.mesh.sample(&w.elevation, p, Some(c as u32));
            if v.abs() < 300.0 {
                continue; // near the coast the mesh interpolation and the polygon may differ
            }
            let mut wn = 0;
            for r in &rings {
                if point_in(&r.points, lat, lon) {
                    wn += if r.signed_area() > 0.0 { 1 } else { -1 };
                }
            }
            total += 1;
            if (wn > 0) == (v >= 0.0) {
                agree += 1;
            }
        }
    }
    assert!(agree as f64 / total as f64 > 0.995, "{agree}/{total}");
}

fn point_in(r: &[[f64; 2]], lat: f64, lon: f64) -> bool {
    let mut inside = false;
    let n = r.len();
    for i in 0..n {
        let (a, b) = (r[i], r[(i + 1) % n]);
        if (a[0] > lat) != (b[0] > lat) {
            let x = a[1] + (lat - a[0]) / (b[0] - a[0]) * (b[1] - a[1]);
            if lon < x {
                inside = !inside;
            }
        }
    }
    inside
}

#[test]
fn step_map_and_poster_svg() {
    let spec = RasterSpec::new(Projection::Robinson, 800, 406);
    let mut out = Vec::new();
    let opts = StepMapOptions {
        step: 1000.0,
        grid_width: 400,
        ..Default::default()
    };
    svg::write_step_map_svg(world(), &spec, &opts, &mut out, &no_progress).unwrap();
    let s = String::from_utf8(out.clone()).unwrap();
    assert!(s.starts_with("<svg") && s.trim_end().ends_with("</svg>"));
    assert!(s.matches("<path data-min=").count() >= 5);
    assert!(s.contains("data-level=\"0\""));
    let mut again = Vec::new();
    svg::write_step_map_svg(world(), &spec, &opts, &mut again, &no_progress).unwrap();
    assert_eq!(out, again);

    let poster = PosterOptions {
        title: "Test <World>".into(),
        subtitle: "Draft".into(),
        width: 900,
        height: 600,
        contour_step: Some(2000.0),
        labels: vec![Label {
            lat: 0.0,
            lon: 0.0,
            text: "Null Island".into(),
            kind: "settlement".into(),
        }],
        ..Default::default()
    };
    let mut out = Vec::new();
    svg::write_poster_svg(
        world(),
        Layer::Elevation,
        Projection::Orthographic {
            lat0: 20.0,
            lon0: 30.0,
        },
        None,
        &poster,
        &mut out,
        &no_progress,
    )
    .unwrap();
    let s = String::from_utf8(out).unwrap();
    assert!(s.contains("data:image/png;base64,iVBOR"));
    // The streamed raster (HOST-13) is one well-formed attribute value.
    let start = s.find("base64,").unwrap() + "base64,".len();
    let len = s[start..].find("\"/>\n").unwrap();
    let b64 = &s[start..start + len];
    assert!(b64.len().is_multiple_of(4) && b64.len() > 1000);
    assert!(
        b64.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'=')
    );
    assert!(s.contains("Test &lt;World&gt;"));
    assert!(s.contains("id=\"coastlines\"") && s.contains("id=\"graticule\""));
    assert!(s.contains("id=\"legend\"") && s.contains(" km</text>"));
    assert!(s.contains("Null Island"));
}

#[test]
fn satellite_poster_has_no_elevation_legend() {
    let poster = PosterOptions {
        width: 600,
        height: 400,
        ..Default::default()
    };
    let mut out = Vec::new();
    svg::write_poster_svg(
        world(),
        Layer::Satellite,
        Projection::Equirectangular,
        None,
        &poster,
        &mut out,
        &no_progress,
    )
    .unwrap();
    let s = String::from_utf8(out).unwrap();
    assert!(!s.contains("Elevation (m)") && !s.contains("legend-ramp"));
}

#[test]
fn csv_export() {
    let w = world();
    let mut out = Vec::new();
    worldexport::csv::write_csv(
        &mut out,
        &w.mesh,
        &[("elevation", &w.elevation)],
        &no_progress,
    )
    .unwrap();
    let s = String::from_utf8(out).unwrap();
    let mut lines = s.lines();
    assert_eq!(lines.next(), Some("cell,lat,lon,elevation"));
    assert_eq!(lines.count(), w.mesh.len());
}

#[test]
fn run_export_from_json_request() {
    let dir = std::env::temp_dir().join(format!("terraforge-export-test-{}", std::process::id()));
    let reqs = [
        r#"{"type":"heightmap","name":"hm","raster":{"width":65,"height":33,"pointRegistration":true},"format":"geoTiff"}"#,
        r#"{"type":"colorMap","layer":"steps:500","raster":{"projection":{"type":"mollweide"},"width":64,"height":32}}"#,
        r#"{"type":"colorMap","name":"crop","layer":"elevation","raster":{"projection":{"type":"azimuthalEquidistant","lat0":10,"lon0":20,"maxAngleDeg":30},"width":32,"height":32,"crop":{"type":"bounds","bounds":[10,0,30,20]}}}"#,
        r#"{"type":"dataCsv","fields":["elevation","area_km2"]}"#,
        r#"{"type":"geoJson","layers":{"contourStep":2000}}"#,
        r#"{"type":"cubeMap","layer":"elevation","size":16}"#,
        r#"{"type":"demTiles","options":{"maxZoom":1,"tileSize":32}}"#,
    ];
    let mut all = Vec::new();
    for r in reqs {
        let req: ExportRequest = serde_json::from_str(r).unwrap_or_else(|e| panic!("{r}: {e}"));
        let files = worldexport::run_export(world(), &req, &dir, &no_progress).unwrap();
        assert!(!files.is_empty());
        for f in &files {
            assert!(std::fs::metadata(f).unwrap().len() > 0, "{f:?}");
        }
        all.extend(files);
    }
    assert!(all.iter().any(|p| p.ends_with("hm.tif")));
    assert!(all.iter().any(|p| p.ends_with("hm.tfw")));
    assert!(all.iter().any(|p| p.ends_with("cube-nz.png")));
    let meta: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("hm.json")).unwrap()).unwrap();
    assert_eq!(meta["registration"], "point");
    let bad: ExportRequest =
        serde_json::from_str(r#"{"type":"dataCsv","fields":["nope"]}"#).unwrap();
    assert!(worldexport::run_export(world(), &bad, &dir, &no_progress).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_requests_are_rejected() {
    let out = worldexport::Output::memory();
    let rejected = [
        r#"{"type":"heightmap","raster":{"width":16,"height":16},"format":"r16","options":{"scale":{"mode":"metres","offset":0,"scale":0}}}"#,
        r#"{"type":"colorMap","layer":"elevation","raster":{"width":70000,"height":16}}"#,
        r#"{"type":"demTiles","options":{"maxZoom":0,"tileSize":100000}}"#,
    ];
    for r in rejected {
        let req: ExportRequest = serde_json::from_str(r).unwrap_or_else(|e| panic!("{r}: {e}"));
        let result = worldexport::run_export_to(world(), &req, &out, &no_progress);
        assert!(
            matches!(result, Err(worldexport::Error::Invalid(_))),
            "{r}: {result:?}"
        );
    }
    let infinite_crop = RasterSpec::new(Projection::Equirectangular, 16, 16).with_crop(Some([
        0.0,
        0.0,
        f64::INFINITY,
        1.0,
    ]));
    assert!(infinite_crop.validate().is_err());
    assert!(worldexport::tiff::TiffStream::new(Vec::new(), 16, 0, None).is_err());
}

#[test]
fn crops_that_are_not_visible_are_rejected_for_posters_and_rasters() {
    let out = worldexport::Output::memory();
    let far_side = r#"{"type":"bounds","bounds":[170,-10,190,10]}"#;
    let orthographic = r#"{"type":"orthographic","lat0":0,"lon0":0}"#;
    let poster_options = r#"{"width":200,"height":200}"#;
    let rejected = [
        format!(
            r#"{{"type":"poster","layer":"elevation","projection":{orthographic},"crop":{far_side},"options":{poster_options}}}"#
        ),
        format!(
            r#"{{"type":"colorMap","layer":"elevation","raster":{{"projection":{orthographic},"width":32,"height":32,"crop":{far_side}}}}}"#
        ),
    ];
    for r in &rejected {
        let req: ExportRequest = serde_json::from_str(r).unwrap_or_else(|e| panic!("{r}: {e}"));
        let result = worldexport::run_export_to(world(), &req, &out, &no_progress);
        assert!(
            matches!(&result, Err(worldexport::Error::Invalid(message)) if message.contains("not visible")),
            "{r}: {result:?}"
        );
    }
    let near_side = format!(
        r#"{{"type":"poster","layer":"elevation","projection":{orthographic},"crop":{{"type":"bounds","bounds":[-10,-10,10,10]}},"options":{poster_options}}}"#
    );
    let req: ExportRequest = serde_json::from_str(&near_side).unwrap();
    let files = worldexport::run_export_to(world(), &req, &out, &no_progress).unwrap();
    assert_eq!(files.len(), 1);
}

#[test]
fn only_cylindrical_projections_support_crops() {
    use worldexport::request::ProjectionDef;
    let supported = [
        (ProjectionDef::Equirectangular, true),
        (ProjectionDef::Mercator, true),
        (ProjectionDef::Robinson, false),
        (ProjectionDef::Mollweide, false),
        (
            ProjectionDef::Orthographic {
                lat0: 0.0,
                lon0: 0.0,
            },
            false,
        ),
        (
            ProjectionDef::AzimuthalEquidistant {
                lat0: 0.0,
                lon0: 0.0,
                max_angle_deg: 30.0,
            },
            false,
        ),
    ];
    for (projection, expected) in supported {
        assert_eq!(projection.supports_crop(), expected, "{projection:?}");
    }
}

#[test]
fn run_export_fails_when_a_file_cannot_be_placed() {
    let dir = std::env::temp_dir().join(format!("terraforge-export-place-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cells.csv").join("inside")).unwrap();
    let req: ExportRequest =
        serde_json::from_str(r#"{"type":"dataCsv","fields":["elevation"]}"#).unwrap();
    let result = worldexport::run_export(world(), &req, &dir, &no_progress);
    assert!(
        matches!(result, Err(worldexport::Error::Io(_))),
        "{result:?}"
    );
    assert!(!dir.join("cells.csv.part").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
