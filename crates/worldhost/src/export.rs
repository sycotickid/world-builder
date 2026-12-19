//! Maps the UI's `ExportRequest` (packages/engine-api) onto `worldexport` requests.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use worldexport::Output;
use worldexport::features::LineStyle;
use worldexport::heightmap::{HeightOptions, HeightScale};
use worldexport::request::{
    CropDef, ExportKind, ExportRequest, HeightFormat, ProjectionDef, RasterDef, VectorLayers,
};
use worldexport::svg::{PosterOptions, StepMapOptions};
use worldexport::tiles::TileOptions;

use crate::state::AppState;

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
    pub hillshade: Option<bool>,
    /// Detail-erosion relief for heightmap, colour, hillshade and normal exports at
    /// ≤ ~2 km/px (opt-in).
    pub detail_erosion: Option<bool>,
    pub branch_id: Option<u32>,
    pub from_myr: Option<f64>,
    pub to_myr: Option<f64>,
    pub out_path: String,
}

/// Kinds handled by the host itself (they need the project, not just a world).
pub fn is_history_kind(kind: &str) -> bool {
    matches!(
        kind,
        "historyFrame"
            | "historyAnimation"
            | "chronicle"
            | "chronicleJson"
            | "chronicleBook"
            | "worldFile"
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
        detail_erosion: r.detail_erosion.unwrap_or(false),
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
    let has_vector = |k: &str| r.vectors.as_ref().is_some_and(|v| v.iter().any(|x| x == k));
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
                auto_labels: has_vector("labels"),
                settlements: has_vector("settlements"),
                graticule_deg: if r.vectors.is_none() || has_vector("graticule") {
                    30.0
                } else {
                    0.0
                },
                hillshade: r.hillshade.unwrap_or(false),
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
                hillshade: r.hillshade.unwrap_or(false),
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
        // A set of files: written into a folder (named after the chosen file, if a file
        // name with an extension was given).
        "splatMaps" => {
            let kind = ExportKind::SplatMaps { raster: raster(r) };
            // `world.png` → folder `world/` holding `world-weights.png`, `world-water.png`.
            let stem = out.file_stem().map(|s| s.to_string_lossy().into_owned());
            let dir = if out.extension().is_some() {
                out.with_extension("")
            } else {
                out
            };
            return Ok((ExportRequest { name: stem, kind }, dir));
        }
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

/// Runs a UI export into a disk directory (desktop: `out_path` is a real path) or into
/// memory (web: `out_path` is just a suggested file/folder name). Returns the written file
/// names (full paths on disk, relative names in memory) and the output holding them.
pub fn run(
    state: &AppState,
    world_id: &str,
    req: &UiExportRequest,
    memory: bool,
    rep: &(dyn Fn(f64, Option<f64>) + Sync),
) -> Result<(Vec<String>, Output), String> {
    let s = |e: worldexport::Error| e.to_string();
    if is_history_kind(&req.kind) {
        return run_history(state, world_id, req, memory, rep);
    }
    let w = state.get(world_id).ok_or("unknown world")?;
    let (mut er, dir) = translate(req)?;
    if let ExportKind::Poster { options, .. } = &mut er.kind {
        options.names = crate::chronicle::overrides(state, world_id);
    }
    let out = if memory {
        Output::memory()
    } else {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Output::disk(dir)
    };
    let progress = |f: f64| rep(f, None);
    let files = worldexport::run_export_to(&w, &er, &out, &progress).map_err(s)?;
    let names = files.iter().map(|f| display(&out, f)).collect();
    Ok((names, out))
}

fn display(out: &Output, rel: &str) -> String {
    match out {
        Output::Disk(_) => out.path(rel).display().to_string(),
        Output::Memory(_) => rel.to_string(),
    }
}

/// Kinds that need the project (history frames, chronicle, project file).
fn run_history(
    state: &AppState,
    world_id: &str,
    req: &UiExportRequest,
    memory: bool,
    rep: &(dyn Fn(f64, Option<f64>) + Sync),
) -> Result<(Vec<String>, Output), String> {
    let meta = state.meta(world_id).ok_or("unknown world")?;
    let out_path = PathBuf::from(&req.out_path);
    let layer = req.layer.clone().unwrap_or_else(|| "plates".into());
    let (wd, ht) = (req.width.clamp(64, 16_384), req.height.clamp(32, 8192));
    // Single-file kinds write `out_path`; the animation writes frames into `out_path/`.
    let file_name = out_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "export".into());
    let out = if memory {
        Output::memory()
    } else if req.kind == "historyAnimation" {
        Output::disk(out_path.clone())
    } else {
        Output::disk(out_path.parent().map(Path::to_path_buf).unwrap_or_default())
    };
    let err = |e: worldexport::Error| e.to_string();
    let single = |bytes: &[u8]| -> Result<(Vec<String>, Output), String> {
        out.write(&file_name, bytes).map_err(err)?;
        Ok((vec![display(&out, &file_name)], out.clone()))
    };
    match req.kind.as_str() {
        "chronicle" => single(crate::chronicle::markdown(state, world_id)?.as_bytes()),
        "chronicleJson" => single(crate::chronicle::json_export(state, world_id)?.as_bytes()),
        "chronicleBook" => {
            let progress = |f: f64| rep(f, None);
            single(&crate::chronicle::book(state, world_id, &progress)?)
        }
        "worldFile" => {
            let pid = meta.project.ok_or("world has no project")?;
            let p = state.project(&pid)?;
            let file = crate::api::project_file(state, &p);
            single(&serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?)
        }
        "historyFrame" | "historyAnimation" => {
            let pid = meta.project.ok_or("world has no project")?;
            let p = state.project(&pid)?;
            let branch = req.branch_id.unwrap_or(meta.branch);
            crate::api::ensure_branch(&p, branch)?;
            let h = p.history.read().expect("lock");
            if req.kind == "historyFrame" {
                let t = req.from_myr.unwrap_or(meta.time_myr);
                let w = h.frame_world(branch, t).ok_or("no frame")?;
                return single(&crate::api::render_png(&w, &layer, wd, ht)?);
            }
            let frames: Vec<f64> = h
                .frames(branch)
                .iter()
                .map(|f| f.time_myr)
                .filter(|&t| {
                    t >= req.from_myr.unwrap_or(0.0) - 1e-9
                        && t <= req.to_myr.unwrap_or(f64::MAX) + 1e-9
                })
                .collect();
            let mut files = Vec::new();
            for (i, &t) in frames.iter().enumerate() {
                let w = h.frame_world(branch, t).ok_or("no frame")?;
                let rel = format!("frame_{i:04}_{:05.0}myr.png", t);
                out.write(&rel, &crate::api::render_png(&w, &layer, wd, ht)?)
                    .map_err(err)?;
                files.push(display(&out, &rel));
                rep((i + 1) as f64 / frames.len().max(1) as f64, Some(t));
            }
            Ok((files, out))
        }
        other => Err(format!("unsupported export kind `{other}`")),
    }
}

/// Packs files into a ZIP archive (stored, fixed timestamps: deterministic bytes).
pub fn zip_files(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    use std::io::Write as _;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let fo = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);
    for (name, bytes) in files {
        zip.start_file(name.as_str(), fo)
            .map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(kind: &str, out: &str, extra: serde_json::Value) -> UiExportRequest {
        let mut v = serde_json::json!({
            "kind": kind, "projection": "equirectangular", "width": 64, "height": 32, "outPath": out
        });
        if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
            o.extend(e.clone());
        }
        serde_json::from_value(v).unwrap()
    }

    /// Splat sets go into a folder named after the chosen file (or the chosen folder).
    #[test]
    fn splat_maps_write_into_a_folder() {
        let (r, dir) =
            translate(&req("splatMaps", "out/world.png", serde_json::json!({}))).unwrap();
        assert_eq!(dir, PathBuf::from("out/world"));
        assert_eq!(r.name.as_deref(), Some("world"));
        let (r, dir) = translate(&req("splatMaps", "out/splats", serde_json::json!({}))).unwrap();
        assert_eq!(dir, PathBuf::from("out/splats"));
        assert_eq!(r.name.as_deref(), Some("splats"));
    }

    /// Posters honour the labels / settlements / graticule overlays and the hillshade option.
    #[test]
    fn poster_honours_overlays_and_hillshade() {
        let extra = serde_json::json!({"vectors": ["coastline", "labels", "settlements"], "hillshade": true});
        let (r, _) = translate(&req("poster", "out/p.svg", extra)).unwrap();
        let ExportKind::Poster { options, .. } = r.kind else {
            panic!("not a poster");
        };
        assert!(options.auto_labels && options.settlements && options.hillshade);
        assert!(options.coastlines && !options.rivers);
        assert_eq!(options.graticule_deg, 0.0);
        let (r, _) = translate(&req(
            "poster",
            "out/p.svg",
            serde_json::json!({"vectors": []}),
        ))
        .unwrap();
        let ExportKind::Poster { options, .. } = r.kind else {
            panic!("not a poster");
        };
        assert!(!options.auto_labels && !options.settlements && !options.hillshade);
    }
}
