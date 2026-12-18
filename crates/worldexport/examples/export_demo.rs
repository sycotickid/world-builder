//! Writes a sample export set for a Draft noise world:
//!
//! ```text
//! cargo run --release -p terraforge-worldexport --example export_demo -- <out-dir> [--perf]
//! ```
//!
//! Outputs a Robinson hypsometric PNG, a 16-bit heightmap (+ JSON sidecar), an SVG step
//! map, a poster SVG and coastline/contour GeoJSON. `--perf` also times an 8192 × 4096
//! equirectangular colour map and heightmap.

use std::path::PathBuf;
use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldexport::features::Label;
use worldexport::request::{ExportKind, ExportRequest, ProjectionDef, RasterDef, VectorLayers};
use worldexport::svg::{PosterOptions, StepMapOptions};
use worldexport::{no_progress, run_export};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = PathBuf::from(args.first().map_or("export-demo", String::as_str));
    let perf = args.iter().any(|a| a == "--perf");

    let t = Instant::now();
    let world = worldcore::terrain::noise_world(&WorldConfig {
        quality: Quality::Draft,
        ..Default::default()
    });
    println!("world: {} cells in {:.2?}", world.mesh.len(), t.elapsed());

    let robinson = RasterDef {
        projection: ProjectionDef::Robinson,
        width: 2048,
        height: 1039,
        ..Default::default()
    };
    let reqs = vec![
        ExportRequest {
            name: Some("robinson-elevation".into()),
            kind: ExportKind::ColorMap {
                layer: "elevation".into(),
                raster: robinson,
                hillshade: false,
            },
        },
        ExportRequest {
            name: Some("heightmap-1025".into()),
            kind: ExportKind::Heightmap {
                raster: RasterDef {
                    width: 2049,
                    height: 1025,
                    point_registration: true,
                    ..Default::default()
                },
                format: Default::default(),
                options: Default::default(),
            },
        },
        ExportRequest {
            name: Some("steps".into()),
            kind: ExportKind::StepMap {
                raster: robinson,
                options: StepMapOptions {
                    step: 1000.0,
                    ..Default::default()
                },
                png: true,
            },
        },
        ExportRequest {
            name: Some("coastlines".into()),
            kind: ExportKind::GeoJson {
                layers: VectorLayers {
                    contour_step: Some(2000.0),
                    ..Default::default()
                },
                style: Default::default(),
            },
        },
        ExportRequest {
            name: Some("poster".into()),
            kind: ExportKind::Poster {
                layer: "elevation".into(),
                projection: ProjectionDef::Mollweide,
                crop: None,
                options: PosterOptions {
                    title: "Terraforge".into(),
                    subtitle: "Draft noise world".into(),
                    contour_step: Some(2000.0),
                    labels: vec![Label {
                        lat: 0.0,
                        lon: 0.0,
                        text: "Prime Meridian".into(),
                        kind: "sea".into(),
                    }],
                    ..Default::default()
                },
            },
        },
    ];
    for req in &reqs {
        let t = Instant::now();
        let files = run_export(&world, req, &dir, &no_progress).expect("export failed");
        for f in files {
            let len = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
            println!("{:>10} B  {}", len, f.display());
        }
        println!("  ({:.2?})", t.elapsed());
    }

    if perf {
        let big = RasterDef {
            width: 8192,
            height: 4096,
            ..Default::default()
        };
        for kind in [
            ExportKind::ColorMap {
                layer: "elevation".into(),
                raster: big,
                hillshade: false,
            },
            ExportKind::Heightmap {
                raster: big,
                format: Default::default(),
                options: worldexport::heightmap::HeightOptions {
                    scale: worldexport::heightmap::HeightScale::Metres {
                        offset: 11000.0,
                        scale: 2.0,
                    },
                    clamp_sea_floor: false,
                },
            },
        ] {
            let req = ExportRequest {
                name: Some("perf-8192".into()),
                kind,
            };
            let t = Instant::now();
            run_export(&world, &req, &dir, &no_progress).expect("export failed");
            println!(
                "8192x4096 {:?}: {:.2?}",
                std::mem::discriminant(&req.kind),
                t.elapsed()
            );
        }
    }
}
