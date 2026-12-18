//! Maps the UI's `ExportRequest` (packages/engine-api) onto `worldexport` requests.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use worldexport::features::LineStyle;
use worldexport::heightmap::{HeightOptions, HeightScale};
use worldexport::request::{
    CropDef, ExportKind, ExportRequest, HeightFormat, ProjectionDef, RasterDef, VectorLayers,
};
use worldexport::svg::{PosterOptions, StepMapOptions};
use worldexport::tiles::TileOptions;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiExportRequest {
    pub kind: String,
    pub layer: Option<String>,
    pub projection: String,
    pub center_lat: Option<f64>,
    pub center_lon: Option<f64>,
    pub radius_deg: Option<f64>,
    pub width: u32,
    pub height: u32,
    pub crop: Option<[f64; 4]>,
    pub normalize: Option<bool>,
    pub include_bathymetry: Option<bool>,
    pub step_m: Option<f32>,
    pub vectors: Option<Vec<String>>,
    pub title: Option<String>,
    pub branch_id: Option<u32>,
    pub from_myr: Option<f64>,
    pub to_myr: Option<f64>,
    pub out_path: String,
}

/// Kinds handled by the host itself (they need the project, not just a world).
pub fn is_history_kind(kind: &str) -> bool {
    matches!(
        kind,
        "historyFrame" | "historyAnimation" | "chronicle" | "worldFile"
    )
}

fn projection(r: &UiExportRequest) -> ProjectionDef {
    let lat0 = r.center_lat.unwrap_or(0.0);
    let lon0 = r.center_lon.unwrap_or(0.0);
    match r.projection.as_str() {
        "mercator" => ProjectionDef::Mercator,
        "robinson" => ProjectionDef::Robinson,
        "mollweide" => ProjectionDef::Mollweide,
        "orthographic" => ProjectionDef::Orthographic { lat0, lon0 },
        "azimuthalEquidistant" => ProjectionDef::AzimuthalEquidistant {
            lat0,
            lon0,
            max_angle_deg: r.radius_deg.unwrap_or(90.0).clamp(1.0, 180.0),
        },
        _ => ProjectionDef::Equirectangular,
    }
}

fn raster(r: &UiExportRequest) -> RasterDef {
    let projection = projection(r);
    let cropable = matches!(
        projection,
        ProjectionDef::Equirectangular | ProjectionDef::Mercator
    );
    RasterDef {
        projection,
        width: r.width.clamp(16, 65_536),
        height: r.height.clamp(16, 65_536),
        crop: r
            .crop
            .filter(|_| cropable)
            .map(|bounds| CropDef::Bounds { bounds }),
        // 2ⁿ+1 sizes (game-engine heightmaps) are corner-registered.
        point_registration: r.width % 2 == 1 && r.height % 2 == 1,
    }
}

fn vector_layers(r: &UiExportRequest) -> VectorLayers {
    let v = r
        .vectors
        .clone()
        .unwrap_or_else(|| vec!["coastline".into(), "rivers".into(), "lakes".into()]);
    let has = |k: &str| v.iter().any(|x| x == k);
    VectorLayers {
        coastlines: has("coastline"),
        rivers: has("rivers"),
        river_min_order: 2,
        lakes: has("lakes"),
        contour_step: v
            .iter()
            .find_map(|x| x.strip_prefix("contours:").and_then(|s| s.parse().ok()))
            .or(if has("contours") { r.step_m } else { None }),
        biomes: has("biomes"),
        elevation_bands: Vec::new(),
        labels: Vec::new(),
    }
}

/// Splits `out_path` into (directory, base name without extension).
fn split(out: &Path) -> (PathBuf, Option<String>) {
    let dir = out.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = out.file_stem().map(|s| s.to_string_lossy().into_owned());
    (dir, stem)
}

/// Builds the `worldexport` request and output directory.
pub fn translate(r: &UiExportRequest) -> Result<(ExportRequest, PathBuf), String> {
    let out = PathBuf::from(&r.out_path);
    let layer = r.layer.clone().unwrap_or_else(|| "satellite".into());
    let heightmap = |format| ExportKind::Heightmap {
        raster: raster(r),
        format,
        options: HeightOptions {
            scale: if r.normalize.unwrap_or(true) {
                HeightScale::Normalized
            } else {
                HeightScale::Metres {
                    offset: 11_000.0,
                    scale: 2.0,
                }
            },
            clamp_sea_floor: !r.include_bathymetry.unwrap_or(true),
        },
    };
    let poster = |layer: String| {
        let vl = vector_layers(r);
        ExportKind::Poster {
            layer,
            projection: projection(r),
            crop: r.crop.map(|bounds| CropDef::Bounds { bounds }),
            options: PosterOptions {
                title: r.title.clone().unwrap_or_default(),
                width: r.width.clamp(200, 20_000),
                height: r.height.clamp(200, 20_000),
                coastlines: vl.coastlines,
                rivers: vl.rivers,
                lakes: vl.lakes,
                contour_step: vl.contour_step,
                ..PosterOptions::default()
            },
        }
    };
    // Directory-producing kinds use out_path as the directory.
    let (kind, dir_out) = match r.kind.as_str() {
        "heightmapPng16" => (heightmap(HeightFormat::Png16), false),
        "heightmapR16" => (heightmap(HeightFormat::R16), false),
        "heightmapR32" => (heightmap(HeightFormat::R32), false),
        "heightmapGeoTiff" => (heightmap(HeightFormat::GeoTiff), false),
        "colorMap" => (
            ExportKind::ColorMap {
                layer,
                raster: raster(r),
            },
            false,
        ),
        "stepMapPng" | "stepMapSvg" => (
            ExportKind::StepMap {
                raster: raster(r),
                options: StepMapOptions {
                    step: r.step_m.unwrap_or(500.0).max(1.0),
                    ..StepMapOptions::default()
                },
                png: true,
            },
            false,
        ),
        "normalMap" => (
            ExportKind::NormalMap {
                raster: raster(r),
                strength: 1.0,
            },
            false,
        ),
        "splatMaps" => (ExportKind::SplatMaps { raster: raster(r) }, false),
        "cubeMap" => (
            ExportKind::CubeMap {
                layer,
                size: r.width.clamp(16, 16_384),
            },
            true,
        ),
        "vectorGeoJson" => (
            ExportKind::GeoJson {
                layers: vector_layers(r),
                style: LineStyle::default(),
            },
            false,
        ),
        "vectorSvg" => (
            poster(r.layer.clone().unwrap_or_else(|| "elevation".into())),
            false,
        ),
        "poster" => (poster(layer), false),
        "dataCsv" => (
            ExportKind::DataCsv {
                fields: [
                    "elevation",
                    "area_km2",
                    "discharge",
                    "river_order",
                    "lake",
                    "biome",
                    "ice",
                    "sea_ice",
                    "population_density",
                ]
                .map(String::from)
                .to_vec(),
            },
            false,
        ),
        "terrainTiles" => {
            let zip = r.out_path.to_ascii_lowercase().ends_with(".zip");
            (
                ExportKind::DemTiles {
                    options: TileOptions {
                        bathymetry: r.include_bathymetry.unwrap_or(true),
                        ..TileOptions::default()
                    },
                    zip,
                },
                !zip,
            )
        }
        other => return Err(format!("unsupported export kind `{other}`")),
    };
    let (dir, name) = if dir_out { (out, None) } else { split(&out) };
    Ok((ExportRequest { name, kind }, dir))
}
