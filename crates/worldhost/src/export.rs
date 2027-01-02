//! Maps the UI's `ExportRequest` (packages/engine-api) onto `worldexport` requests.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Deserialize;
use worldexport::Output;
use worldexport::features::LineStyle;
use worldexport::heightmap::{HeightOptions, HeightScale};
use worldexport::request::{
    CropDef, ExportKind, ExportRequest, HeightFormat, ProjectionDef, RasterDef, VectorLayers,
};
use worldexport::svg::{PosterOptions, StepMapOptions};
use worldexport::tiles::TileOptions;

pub use worldexport::output::write_atomic;

use crate::state::AppState;
use crate::sync::RwLockExt;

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

/// Most pixels of one in-memory (web) raster export: the wasm heap is at most 4 GB and the
/// result is copied again into the download (HOST-13). Disk exports stream and are not
/// limited.
pub const MAX_MEMORY_PIXELS: u64 = 64 << 20;
/// Total frame pixels of an in-memory history animation.
pub const MAX_MEMORY_ANIMATION_PIXELS: u64 = 16 * MAX_MEMORY_PIXELS;

/// Overlay layers the host adds on top of `worldexport`'s own (SPEC §8): GeoJSON gets
/// every one, SVG posters the line layers (plates, routes, regions).
pub const HOST_LAYERS: [&str; 6] = [
    "plates",
    "settlements",
    "routes",
    "regions",
    "labels",
    "graticule",
];

fn projection(r: &UiExportRequest) -> ProjectionDef {
    projection_checked(r).unwrap_or(ProjectionDef::Equirectangular)
}

/// The requested projection; unknown names are an error (HOST-32). `cubeFaces` is the
/// cube map's own layout and only valid for that kind.
fn projection_checked(r: &UiExportRequest) -> Result<ProjectionDef, String> {
    let lat0 = r.center_lat.unwrap_or(0.0);
    let lon0 = r.center_lon.unwrap_or(0.0);
    Ok(match r.projection.as_str() {
        "mercator" => ProjectionDef::Mercator,
        "robinson" => ProjectionDef::Robinson,
        "mollweide" => ProjectionDef::Mollweide,
        "orthographic" => ProjectionDef::Orthographic { lat0, lon0 },
        "azimuthalEquidistant" => ProjectionDef::AzimuthalEquidistant {
            lat0,
            lon0,
            max_angle_deg: r.radius_deg.unwrap_or(90.0).clamp(1.0, 180.0),
        },
        "equirectangular" | "" => ProjectionDef::Equirectangular,
        "cubeFaces" if r.kind == "cubeMap" => ProjectionDef::Equirectangular,
        "cubeFaces" => {
            return Err("the cube-faces projection is only available for cube-map exports".into());
        }
        other => return Err(format!("unknown projection `{other}`")),
    })
}

/// The request's crop, dropped for projections that don't support cropping.
fn crop(r: &UiExportRequest, projection: ProjectionDef) -> Option<CropDef> {
    r.crop
        .filter(|_| projection.supports_crop())
        .map(|bounds| CropDef::Bounds { bounds })
}

fn raster(r: &UiExportRequest) -> RasterDef {
    let projection = projection(r);
    RasterDef {
        projection,
        width: r.width.clamp(16, 65_536),
        height: r.height.clamp(16, 65_536),
        crop: crop(r, projection),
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
    // Kinds that project a map (others ignore the projection field).
    let projected = r.kind.starts_with("heightmap")
        || r.kind.starts_with("stepMap")
        || matches!(
            r.kind.as_str(),
            "colorMap" | "normalMap" | "splatMaps" | "poster" | "vectorSvg"
        );
    if projected {
        projection_checked(r)?;
    }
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
        let projection = projection(r);
        ExportKind::Poster {
            layer,
            projection,
            crop: crop(r, projection),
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
                // "Step map SVG" writes only the SVG (HOST-33).
                png: r.kind == "stepMapPng",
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
    run_cancellable(
        state,
        world_id,
        req,
        memory,
        rep,
        &Arc::new(AtomicBool::new(false)),
    )
    .map(|e| (e.files, e.out))
}

/// A finished UI export.
pub struct Exported {
    /// Written file names (full paths on disk, relative names in memory).
    pub files: Vec<String>,
    pub out: Output,
    /// What the export's detail-erosion raster really contains (`None` without detail).
    pub detail: Option<worldexport::raster::DetailReport>,
}

/// [`run`] for a job: once `cancel` is set the export stops at its next write and returns
/// `"cancelled"`; partial disk files are removed (HOST-09).
pub fn run_cancellable(
    state: &AppState,
    world_id: &str,
    req: &UiExportRequest,
    memory: bool,
    rep: &(dyn Fn(f64, Option<f64>) + Sync),
    cancel: &Arc<AtomicBool>,
) -> Result<Exported, String> {
    let mut detail = None;
    let r = worldexport::with_cancel(cancel, || {
        run_inner(state, world_id, req, memory, rep, cancel, &mut detail)
    });
    match r {
        Err(e) if cancel.load(Ordering::Relaxed) || e.contains(worldexport::output::CANCELLED) => {
            Err("cancelled".into())
        }
        r => r.map(|(files, out)| Exported { files, out, detail }),
    }
}

fn run_inner(
    state: &AppState,
    world_id: &str,
    req: &UiExportRequest,
    memory: bool,
    rep: &(dyn Fn(f64, Option<f64>) + Sync),
    cancel: &AtomicBool,
    detail: &mut Option<worldexport::raster::DetailReport>,
) -> Result<(Vec<String>, Output), String> {
    let s = |e: worldexport::Error| e.to_string();
    if is_history_kind(&req.kind) {
        return run_history(state, world_id, req, memory, rep, cancel);
    }
    let w = state.get(world_id).ok_or("unknown world")?;
    let (mut er, dir) = translate(req)?;
    if memory {
        check_memory_budget(&er.kind)?;
    }
    let requested = |k: &str| {
        req.vectors
            .as_ref()
            .is_some_and(|v| v.iter().any(|x| x == k))
    };
    if let ExportKind::Poster { options, .. } = &mut er.kind {
        options.names = crate::chronicle::overrides(state, world_id);
        for (kind, stroke, width, opacity, dash) in [
            ("plates", "#b5179e", 1.0, 0.8, vec![]),
            ("routes", "#7a4a1f", 0.7, 0.75, vec![3.0, 2.0]),
            ("regions", "#5a3d7a", 0.8, 0.6, vec![6.0, 3.0]),
        ] {
            if requested(kind) {
                let v = host_layer(state, world_id, &w, kind)?;
                options.overlays.push(worldexport::svg::Overlay {
                    id: kind.into(),
                    stroke: stroke.into(),
                    width,
                    opacity,
                    dash,
                    lines: geojson_lines(&v),
                });
            }
        }
    }
    let out = if memory {
        Output::memory()
    } else {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Output::disk(dir)
    };
    let progress = |f: f64| rep(f, None);
    let extra: Vec<&str> = HOST_LAYERS.into_iter().filter(|k| requested(k)).collect();
    let files = match &er.kind {
        ExportKind::GeoJson { layers, style } if !extra.is_empty() => {
            let name = er.name.clone().unwrap_or_else(|| "features".into());
            let rel = format!("{name}.geojson");
            let base = worldexport::request::vector_features(&w, layers, style);
            progress(0.5);
            let mut more = Vec::new();
            for kind in extra {
                let v = host_layer(state, world_id, &w, kind)?;
                if let Some(fs) = v.get("features").and_then(|f| f.as_array()) {
                    for f in fs {
                        let mut f = f.clone();
                        if let Some(p) = f.get_mut("properties").and_then(|p| p.as_object_mut()) {
                            p.insert("layer".into(), serde_json::Value::from(kind));
                        }
                        more.push(f);
                    }
                }
            }
            progress(0.9);
            let _stale = worldexport::output::take_commit_error();
            write_collection(&out, &rel, &base, &more).map_err(s)?;
            if let Some(e) = worldexport::output::take_commit_error() {
                return Err(s(e.into()));
            }
            progress(1.0);
            vec![rel]
        }
        _ => {
            // High-detail regions the user generated (and the patches under them) feed
            // detail-erosion rasters; exports without detail never read them.
            let detailed = req.detail_erosion.unwrap_or(false);
            if detailed && state.detail.solve_lost_files(world_id) > 0 {
                return Err(
                    "A high-detail area had missing or damaged files, which are being solved \
                     again. Export again when the area is ready."
                        .into(),
                );
            }
            let known = detailed
                .then(|| state.detail.known_patches(world_id))
                .flatten();
            let (files, report) = worldexport::raster::with_known_patches(known.clone(), || {
                worldexport::run_export_to(&w, &er, &out, &progress)
            });
            let gaps = known
                .and_then(|k| k.stored.as_ref().map(|(_, loader)| loader.gaps()))
                .unwrap_or(0);
            if gaps > 0 && files.is_ok() {
                state.detail.solve_lost_files(world_id);
                return Err(format!(
                    "{gaps} files of a high-detail area could not be read, so the exported image \
                     shows less detail there. They are being solved again: export again when the \
                     area is ready."
                ));
            }
            *detail = report;
            files.map_err(s)?
        }
    };
    let names = files.iter().map(|f| display(&out, f)).collect();
    Ok((names, out))
}

/// GeoJSON of a host vector layer (with chronicle renames).
fn host_layer(
    state: &AppState,
    world_id: &str,
    w: &worldcore::world::World,
    kind: &str,
) -> Result<serde_json::Value, String> {
    let json =
        crate::vectors::vectors_named(w, kind, &crate::chronicle::overrides(state, world_id))?;
    serde_json::from_str(&json).map_err(|e| e.to_string())
}

/// Lines (and polygon rings) of a GeoJSON FeatureCollection as `[lat, lon]` polylines.
fn geojson_lines(v: &serde_json::Value) -> Vec<worldcore::vector::Polyline> {
    fn line(c: &serde_json::Value, closed: bool) -> Option<worldcore::vector::Polyline> {
        let points: Vec<[f64; 2]> = c
            .as_array()?
            .iter()
            .filter_map(|p| Some([p.get(1)?.as_f64()?, p.get(0)?.as_f64()?]))
            .collect();
        (points.len() >= 2).then_some(worldcore::vector::Polyline { points, closed })
    }
    let mut out = Vec::new();
    let empty = Vec::new();
    for f in v
        .get("features")
        .and_then(|f| f.as_array())
        .unwrap_or(&empty)
    {
        let Some(g) = f.get("geometry") else { continue };
        let c = &g["coordinates"];
        let arr = |x: &serde_json::Value| x.as_array().cloned().unwrap_or_default();
        match g.get("type").and_then(|t| t.as_str()) {
            Some("LineString") => out.extend(line(c, false)),
            Some("MultiLineString") => out.extend(arr(c).iter().filter_map(|l| line(l, false))),
            Some("Polygon") => out.extend(arr(c).iter().filter_map(|r| line(r, true))),
            Some("MultiPolygon") => out.extend(
                arr(c)
                    .iter()
                    .flat_map(arr)
                    .filter_map(|r| line(&r, true))
                    .collect::<Vec<_>>(),
            ),
            _ => {}
        }
    }
    out
}

/// Streams a FeatureCollection of `worldexport` features plus extra GeoJSON features.
fn write_collection(
    out: &Output,
    rel: &str,
    base: &[worldexport::geojson::Feature],
    more: &[serde_json::Value],
) -> worldexport::Result<()> {
    use std::io::Write as _;
    let mut w = out.create(rel)?;
    w.write_all(b"{\"type\":\"FeatureCollection\",\"features\":[\n")?;
    let all = base.iter().map(|f| f.to_json()).chain(more.iter().cloned());
    for (i, f) in all.enumerate() {
        if i > 0 {
            w.write_all(b",\n")?;
        }
        serde_json::to_writer(&mut w, &f)?;
    }
    w.write_all(b"\n]}\n")?;
    w.flush()?;
    Ok(())
}

/// Rejects in-memory exports above [`MAX_MEMORY_PIXELS`] (HOST-13).
fn check_memory_budget(kind: &ExportKind) -> Result<(), String> {
    let px = |w: u32, h: u32| u64::from(w) * u64::from(h);
    let pixels = match kind {
        ExportKind::ColorMap { raster, .. }
        | ExportKind::Heightmap { raster, .. }
        | ExportKind::NormalMap { raster, .. }
        | ExportKind::SplatMaps { raster }
        | ExportKind::StepMap { raster, .. } => px(raster.width, raster.height),
        ExportKind::CubeMap { size, .. } => px(*size, *size) * 6,
        ExportKind::Poster { options, .. } => px(options.width, options.height),
        _ => 0,
    };
    if pixels > MAX_MEMORY_PIXELS {
        return Err(too_large_for_memory(pixels));
    }
    Ok(())
}

fn too_large_for_memory(pixels: u64) -> String {
    format!(
        "{:.0} megapixels is too large for a browser export (limit {} MP per image, {} MP per animation); use the desktop app or a smaller size",
        pixels as f64 / 1e6,
        MAX_MEMORY_PIXELS >> 20,
        MAX_MEMORY_ANIMATION_PIXELS >> 20
    )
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
    cancel: &AtomicBool,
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
            let frame_pixels = u64::from(wd) * u64::from(ht);
            if memory && frame_pixels > MAX_MEMORY_PIXELS {
                return Err(too_large_for_memory(frame_pixels));
            }
            if req.kind == "historyFrame" {
                let t = req.from_myr.unwrap_or(meta.time_myr);
                let w = p.history.rd().frame_world(branch, t).ok_or("no frame")?;
                return single(&crate::api::render_png(&w, &layer, wd, ht)?);
            }
            // Frame times are snapshotted, then each frame is built under a short read
            // lock: a long animation export no longer blocks runs and forks (HOST-09).
            let frames: Vec<f64> = p
                .history
                .rd()
                .frames(branch)
                .iter()
                .map(|f| f.time_myr)
                .filter(|&t| {
                    t >= req.from_myr.unwrap_or(0.0) - 1e-9
                        && t <= req.to_myr.unwrap_or(f64::MAX) + 1e-9
                })
                .collect();
            let total = frame_pixels.saturating_mul(frames.len() as u64);
            if memory && total > MAX_MEMORY_ANIMATION_PIXELS {
                return Err(too_large_for_memory(total));
            }
            let mut files = Vec::new();
            for (i, &t) in frames.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    return Err("cancelled".into());
                }
                let w = p.history.rd().frame_world(branch, t).ok_or("no frame")?;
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

    fn poster_crop(projection: &str) -> Option<CropDef> {
        let request = req(
            "poster",
            "out/poster.svg",
            serde_json::json!({ "projection": projection, "crop": [170.0, -10.0, 190.0, 10.0] }),
        );
        match translate(&request).unwrap().0.kind {
            ExportKind::Poster { crop, .. } => crop,
            other => panic!("expected a poster, got {other:?}"),
        }
    }

    #[test]
    fn posters_keep_crops_only_for_projections_that_support_them() {
        let bounds = Some(CropDef::Bounds {
            bounds: [170.0, -10.0, 190.0, 10.0],
        });
        assert_eq!(poster_crop("equirectangular"), bounds);
        assert_eq!(poster_crop("mercator"), bounds);
        for projection in [
            "robinson",
            "mollweide",
            "orthographic",
            "azimuthalEquidistant",
        ] {
            assert_eq!(poster_crop(projection), None, "{projection}");
        }
    }

    /// The UI decides whether to offer a crop from the list in `@terraforge/engine-api`;
    /// it must name the same projections that the host keeps crops for.
    #[test]
    fn engine_api_lists_the_projections_that_support_crops() {
        let source = include_str!("../../../packages/engine-api/src/index.ts");
        let list = source
            .split("const CROPPABLE_PROJECTIONS")
            .nth(1)
            .and_then(|rest| rest.split_once("= [").map(|(_, after)| after))
            .and_then(|rest| rest.split_once(']').map(|(inside, _)| inside))
            .expect("engine-api defines CROPPABLE_PROJECTIONS");
        let listed: Vec<&str> = list
            .split(',')
            .map(|id| id.trim().trim_matches('"'))
            .filter(|id| !id.is_empty())
            .collect();
        let projections = [
            "equirectangular",
            "mercator",
            "robinson",
            "mollweide",
            "orthographic",
            "azimuthalEquidistant",
        ];
        for id in projections {
            let request = req(
                "colorMap",
                "out/map.png",
                serde_json::json!({ "projection": id }),
            );
            assert_eq!(
                projection(&request).supports_crop(),
                listed.contains(&id),
                "{id}"
            );
        }
        assert!(
            listed.iter().all(|id| projections.contains(id)),
            "{listed:?}"
        );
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

    /// In-memory history frames and animations respect the pixel budget instead of
    /// exhausting the wasm heap; disk exports are not limited.
    #[test]
    fn memory_history_exports_are_bounded() {
        let state = AppState::default();
        let cfg = worldcore::config::WorldConfig {
            quality: worldcore::config::Quality::Draft,
            ..Default::default()
        };
        let info = crate::api::create_project(&state, cfg, "T".into());
        let p = state.project(&info.id).unwrap();
        let never = AtomicBool::new(false);
        let rep3 = |_: &str, _: f64, _: Option<f64>| {};
        crate::api::run_branch(&p, 0, 20.0, &rep3, &never, &|| {}).unwrap();
        let w = crate::api::finish_world(&state, &info.id, 0, 20.0, None, &rep3, &never).unwrap();
        let rep = |_: f64, _: Option<f64>| {};
        for kind in ["historyFrame", "historyAnimation"] {
            let big = req(
                kind,
                "f.png",
                serde_json::json!({ "width": 16384, "height": 8192 }),
            );
            let e = run(&state, &w.id, &big, true, &rep).expect_err("refused");
            assert!(e.contains("megapixels"), "{kind}: {e}");
        }
        let small = req("historyFrame", "f.png", serde_json::json!({}));
        assert!(run(&state, &w.id, &small, true, &rep).is_ok());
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

    /// Host layers reach GeoJSON exports; bad projections and oversized web exports are
    /// refused; the SVG step map writes only the SVG (HOST-08/13/32/33).
    #[test]
    fn host_layers_projections_and_budgets() {
        let state = AppState::default();
        let cfg = worldcore::config::WorldConfig {
            quality: worldcore::config::Quality::Draft,
            ..Default::default()
        };
        let id = state.insert_world(
            worldcore::terrain::noise_world(&cfg),
            crate::state::WorldMeta {
                project: None,
                branch: 0,
                time_myr: 0.0,
                finished: true,
            },
        );
        let r = req(
            "vectorGeoJson",
            "out/v.geojson",
            serde_json::json!({"vectors": ["coastline", "graticule"]}),
        );
        let (names, out) = run(&state, &id, &r, true, &|_, _| {}).unwrap();
        assert_eq!(names, vec!["v.geojson".to_string()]);
        let files = out.take_files();
        let v: serde_json::Value = serde_json::from_slice(&files[0].1).unwrap();
        let feats = v["features"].as_array().unwrap();
        assert!(
            feats
                .iter()
                .any(|f| f["properties"]["layer"] == "graticule")
        );
        let mut bad = req("colorMap", "out/c.png", serde_json::json!({}));
        bad.projection = "cubeFaces".into();
        assert!(translate(&bad).is_err());
        bad.projection = "nonsense".into();
        assert!(translate(&bad).is_err());
        let big = req(
            "colorMap",
            "out/c.png",
            serde_json::json!({"width": 16384, "height": 8192}),
        );
        assert!(run(&state, &id, &big, true, &|_, _| {}).is_err());
        let (svg, _) = translate(&req("stepMapSvg", "out/s.svg", serde_json::json!({}))).unwrap();
        assert!(matches!(svg.kind, ExportKind::StepMap { png: false, .. }));
    }

    /// The whole path on the host: generate a region, export its area as a heightmap with
    /// detail erosion, and get a file at 62.5 m whose metadata and result say so; the same
    /// export without the region is the plain 250 m file.
    #[test]
    fn region_export_writes_a_62_5_m_heightmap() {
        use crate::detail::test_support::{rugged_bounds, small_service, world};
        let export = |with_region: bool| {
            let mut state = AppState::default();
            state.detail = small_service();
            let w = world();
            let id = state.insert_world(
                worldcore::world::World::clone(&w),
                crate::state::WorldMeta {
                    project: None,
                    branch: 0,
                    time_myr: 0.0,
                    finished: true,
                },
            );
            let w = state.get(&id).expect("world");
            let bounds = rugged_bounds(&w, 3.0, 0.0);
            if with_region {
                state
                    .detail
                    .generate_region(&id, &w, bounds)
                    .expect("region");
                state.detail.drain();
            }
            let r = req(
                "heightmapPng16",
                "out/h.png",
                serde_json::json!({ "width": 96, "height": 96, "crop": bounds, "detailErosion": true }),
            );
            let flag = Arc::new(AtomicBool::new(false));
            let e = run_cancellable(&state, &id, &r, true, &|_, _| {}, &flag).expect("export");
            let files = e.out.take_files();
            let png = files
                .iter()
                .find(|f| f.0.ends_with(".png"))
                .expect("png")
                .1
                .clone();
            let json = files.iter().find(|f| f.0.ends_with(".json")).expect("json");
            let meta: serde_json::Value = serde_json::from_slice(&json.1).expect("meta");
            (png, meta, e.detail.expect("detail report"))
        };
        let (fine, meta, report) = export(true);
        assert_eq!(meta["detailErosionKm"], serde_json::json!(0.0625), "{meta}");
        assert!(meta.get("detailLevels").is_none(), "{meta}");
        assert_eq!(report.km, Some(0.0625));
        let (plain, meta, report) = export(false);
        assert_eq!(meta["detailErosionKm"], serde_json::json!(0.25), "{meta}");
        assert_eq!(report.km, Some(0.25));
        assert_ne!(fine, plain, "the region made no difference to the file");
    }

    /// Colour maps report their relief only when the file has relief in it: an elevation
    /// layer, or any layer with hillshade.
    #[test]
    fn colour_maps_report_detail_only_with_relief() {
        use crate::detail::test_support::{rugged_bounds, small_service, world};
        let mut state = AppState::default();
        state.detail = small_service();
        let id = state.insert_world(
            worldcore::world::World::clone(&world()),
            crate::state::WorldMeta {
                project: None,
                branch: 0,
                time_myr: 0.0,
                finished: true,
            },
        );
        let w = state.get(&id).expect("world");
        let bounds = rugged_bounds(&w, 3.0, 0.0);
        let report = |layer: &str, hillshade: bool| {
            let r = req(
                "colorMap",
                "out/c.png",
                serde_json::json!({
                    "layer": layer,
                    "hillshade": hillshade,
                    "width": 48,
                    "height": 48,
                    "crop": bounds,
                    "detailErosion": true
                }),
            );
            let flag = Arc::new(AtomicBool::new(false));
            run_cancellable(&state, &id, &r, true, &|_, _| {}, &flag)
                .expect("export")
                .detail
        };
        assert!(
            report("biome", false).is_none(),
            "a biome map has no relief"
        );
        assert!(report("temperature:annual", false).is_none());
        assert!(report("biome", true).is_some(), "hillshade adds relief");
        assert!(report("satellite", false).is_some());
        assert!(report("elevation", false).is_some());
    }
}
