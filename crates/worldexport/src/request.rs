//! Serializable export requests (camelCase JSON, as sent by the desktop UI) and the
//! [`run_export`] dispatcher that writes files into an output directory.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use worldcore::project::{CubeFace, Projection};
use worldcore::render::Layer;
use worldcore::world::World;

use crate::features::{self, Label, LineStyle};
use crate::geojson::{self, Feature};
use crate::heightmap::{self, HeightOptions};
use crate::maps;
use crate::output::Output;
use crate::raster::{RasterSpec, Registration, crop_crosses_seam, crop_from_bounds};
use crate::svg::{self, PosterOptions, StepMapOptions};
use crate::tiles::{self, TileOptions};
use crate::{Error, Progress, Result};

/// Serde mirror of [`worldcore::project::Projection`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ProjectionDef {
    #[default]
    Equirectangular,
    Mercator,
    Robinson,
    Mollweide,
    #[serde(rename_all = "camelCase")]
    Orthographic {
        lat0: f64,
        lon0: f64,
    },
    #[serde(rename_all = "camelCase")]
    AzimuthalEquidistant {
        lat0: f64,
        lon0: f64,
        max_angle_deg: f64,
    },
    #[serde(rename_all = "camelCase")]
    CubeFace {
        face: CubeFaceDef,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CubeFaceDef {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

impl ProjectionDef {
    /// Whether the app offers a lat/lon crop for this projection. Only the cylindrical
    /// projections map a lat/lon box to a rectangle that covers the same region, so the
    /// host drops crops for the others and the UI disables its crop control for them.
    pub fn supports_crop(&self) -> bool {
        matches!(self, Self::Equirectangular | Self::Mercator)
    }
}

impl From<ProjectionDef> for Projection {
    fn from(p: ProjectionDef) -> Self {
        match p {
            ProjectionDef::Equirectangular => Projection::Equirectangular,
            ProjectionDef::Mercator => Projection::Mercator,
            ProjectionDef::Robinson => Projection::Robinson,
            ProjectionDef::Mollweide => Projection::Mollweide,
            ProjectionDef::Orthographic { lat0, lon0 } => Projection::Orthographic { lat0, lon0 },
            ProjectionDef::AzimuthalEquidistant {
                lat0,
                lon0,
                max_angle_deg,
            } => Projection::AzimuthalEquidistant {
                lat0,
                lon0,
                max_angle_deg,
            },
            ProjectionDef::CubeFace { face } => Projection::CubeFace(match face {
                CubeFaceDef::PosX => CubeFace::PosX,
                CubeFaceDef::NegX => CubeFace::NegX,
                CubeFaceDef::PosY => CubeFace::PosY,
                CubeFaceDef::NegY => CubeFace::NegY,
                CubeFaceDef::PosZ => CubeFace::PosZ,
                CubeFaceDef::NegZ => CubeFace::NegZ,
            }),
        }
    }
}

/// Crop of a projected raster.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CropDef {
    /// Normalised projected-image rectangle `[x0, y0, x1, y1]`.
    Normalized { rect: [f64; 4] },
    /// Lat/lon box `[west, south, east, north]` in degrees.
    Bounds { bounds: [f64; 4] },
}

/// Raster geometry shared by raster exports.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RasterDef {
    pub projection: ProjectionDef,
    pub width: u32,
    pub height: u32,
    pub crop: Option<CropDef>,
    /// Corner-aligned samples (for `2ⁿ + 1` heightmaps).
    pub point_registration: bool,
    /// Detail-erosion relief (ridges, spurs, valleys) for heightmap, colour, hillshade and
    /// normal exports at ≤ ~2 km per pixel (ignored for coarser rasters). Off by default.
    pub detail_erosion: bool,
}

impl Default for RasterDef {
    fn default() -> Self {
        Self {
            projection: ProjectionDef::Equirectangular,
            width: 4096,
            height: 2048,
            crop: None,
            point_registration: false,
            detail_erosion: false,
        }
    }
}

/// Resolves a crop to a normalized rectangle of the projected image. Lat/lon bounds that
/// are not visible in `projection` are an error for every export kind.
fn projected_crop(projection: Projection, crop: Option<CropDef>) -> Result<Option<[f64; 4]>> {
    match crop {
        None => Ok(None),
        Some(CropDef::Normalized { rect }) => Ok(Some(rect)),
        Some(CropDef::Bounds { bounds }) if crop_crosses_seam(projection, bounds) => {
            Err(Error::Invalid(
                "the crop crosses the 180° meridian: export the parts on each side separately"
                    .into(),
            ))
        }
        Some(CropDef::Bounds { bounds }) => crop_from_bounds(projection, bounds)
            .map(Some)
            .ok_or_else(|| Error::Invalid("crop bounds are not visible in this projection".into())),
    }
}

impl RasterDef {
    pub fn spec(&self) -> Result<RasterSpec> {
        let projection: Projection = self.projection.into();
        let crop = projected_crop(projection, self.crop)?;
        let spec = RasterSpec::new(projection, self.width, self.height)
            .with_crop(crop)
            .with_registration(if self.point_registration {
                Registration::Point
            } else {
                Registration::Area
            });
        spec.validate()?;
        Ok(spec)
    }

    /// [`RasterDef::spec`] with detail erosion turned on when requested and the pixel size
    /// allows it. Also returns the detail resolution used (km).
    pub fn spec_for(&self, world: &World) -> Result<(RasterSpec, Option<f64>)> {
        let mut spec = self.spec()?;
        let km = if self.detail_erosion {
            spec.enable_detail(world)
        } else {
            None
        };
        Ok((spec, km))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HeightFormat {
    #[default]
    Png16,
    R16,
    R32,
    GeoTiff,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VectorLayers {
    pub coastlines: bool,
    pub rivers: bool,
    pub river_min_order: u8,
    pub lakes: bool,
    pub contour_step: Option<f32>,
    pub biomes: bool,
    /// Filled elevation band polygons at these breaks (metres).
    pub elevation_bands: Vec<f32>,
    pub labels: Vec<Label>,
}

impl Default for VectorLayers {
    fn default() -> Self {
        Self {
            coastlines: true,
            rivers: true,
            river_min_order: 2,
            lakes: true,
            contour_step: None,
            biomes: false,
            elevation_bands: Vec::new(),
            labels: Vec::new(),
        }
    }
}

/// What to export. Serialized with a `type` tag, e.g.
/// `{"type": "heightmap", "raster": {...}, "format": "png16"}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
// One value per export request: the poster variant's size does not matter.
#[allow(clippy::large_enum_variant)]
pub enum ExportKind {
    /// RGBA PNG of any layer id (`elevation`, `satellite`, `biome`, `steps:500`, …).
    #[serde(rename_all = "camelCase")]
    ColorMap {
        layer: String,
        raster: RasterDef,
        /// Multiply land colours by a NW-lit hillshade.
        #[serde(default)]
        hillshade: bool,
    },
    #[serde(rename_all = "camelCase")]
    Heightmap {
        raster: RasterDef,
        #[serde(default)]
        format: HeightFormat,
        #[serde(default)]
        options: HeightOptions,
    },
    #[serde(rename_all = "camelCase")]
    NormalMap {
        raster: RasterDef,
        #[serde(default = "one")]
        strength: f32,
    },
    #[serde(rename_all = "camelCase")]
    SplatMaps { raster: RasterDef },
    #[serde(rename_all = "camelCase")]
    CubeMap { layer: String, size: u32 },
    #[serde(rename_all = "camelCase")]
    DemTiles {
        #[serde(default)]
        options: TileOptions,
        #[serde(default)]
        zip: bool,
    },
    #[serde(rename_all = "camelCase")]
    GeoJson {
        #[serde(default)]
        layers: VectorLayers,
        #[serde(default)]
        style: LineStyle,
    },
    /// SVG step map plus a matching PNG of the `steps:<step>` layer.
    #[serde(rename_all = "camelCase")]
    StepMap {
        raster: RasterDef,
        #[serde(default)]
        options: StepMapOptions,
        #[serde(default = "yes")]
        png: bool,
    },
    #[serde(rename_all = "camelCase")]
    Poster {
        layer: String,
        #[serde(default)]
        projection: ProjectionDef,
        #[serde(default)]
        crop: Option<CropDef>,
        #[serde(default)]
        options: PosterOptions,
    },
    /// Per-cell CSV of named fields (see [`cell_field`]).
    #[serde(rename_all = "camelCase")]
    DataCsv { fields: Vec<String> },
}

fn one() -> f32 {
    1.0
}
fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    /// Base file name (without extension). Defaults to the export kind.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(flatten)]
    pub kind: ExportKind,
}

/// Named per-cell fields available to the CSV export.
pub fn cell_field(world: &World, name: &str) -> Option<Vec<f32>> {
    let n = world.mesh.len();
    let ok = |v: &Vec<f32>| v.len() == n;
    let from_u8 = |v: &Vec<u8>| (v.len() == n).then(|| v.iter().map(|&x| f32::from(x)).collect());
    match name {
        "elevation" => Some(world.elevation.clone()),
        "area_km2" => Some((0..n).map(|c| world.cell_area_km2(c) as f32).collect()),
        "discharge" => world.hydro.as_ref().map(|h| h.discharge.clone()).filter(ok),
        "river_order" => world.hydro.as_ref().and_then(|h| from_u8(&h.order)),
        "lake" => world
            .hydro
            .as_ref()
            .filter(|h| h.lake.len() == n)
            .map(|h| h.lake.iter().map(|&l| l as f32).collect()),
        "biome" => world.life.as_ref().and_then(|l| from_u8(&l.biome)),
        "ice" => world.epoch.as_ref().map(|e| e.ice.clone()).filter(ok),
        "sea_ice" => world.epoch.as_ref().map(|e| e.sea_ice.clone()).filter(ok),
        "population_density" => world.people.as_ref().map(|p| p.density.clone()).filter(ok),
        _ => None,
    }
}

fn parse_layer(s: &str) -> Result<Layer> {
    Layer::parse(s).ok_or_else(|| Error::Invalid(format!("unknown layer `{s}`")))
}

fn write_json(out: &Output, rel: &str, v: &serde_json::Value) -> Result<()> {
    let mut s = serde_json::to_string_pretty(v)?;
    s.push('\n');
    out.write(rel, s.as_bytes())
}

impl ExportKind {
    fn default_name(&self) -> &'static str {
        match self {
            ExportKind::ColorMap { .. } => "colormap",
            ExportKind::Heightmap { .. } => "heightmap",
            ExportKind::NormalMap { .. } => "normal",
            ExportKind::SplatMaps { .. } => "splat",
            ExportKind::CubeMap { .. } => "cube",
            ExportKind::DemTiles { .. } => "dem-tiles",
            ExportKind::GeoJson { .. } => "features",
            ExportKind::StepMap { .. } => "steps",
            ExportKind::Poster { .. } => "poster",
            ExportKind::DataCsv { .. } => "cells",
        }
    }
}

/// Runs an export into `out_dir`, returning every file written. `progress` receives
/// fractions in `[0, 1]`.
pub fn run_export(
    world: &World,
    req: &ExportRequest,
    out_dir: &Path,
    progress: Progress,
) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(out_dir)?;
    let out = Output::disk(out_dir);
    let files = run_export_to(world, req, &out, progress)?;
    Ok(files.iter().map(|f| out.path(f)).collect())
}

/// A single path component that is safe to create (HOST-34): no separators, not `.`/`..`,
/// not a Windows device name. `My..map` is fine.
fn valid_name(name: &str) -> bool {
    const DEVICES: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', '\0', ':'])
        && !DEVICES.contains(&stem.as_str())
}

/// Runs an export into any [`Output`] (disk or memory), returning the relative names of
/// every file written, in order. A disk file that cannot be moved into place fails the
/// export (see [`crate::output::take_commit_error`]).
pub fn run_export_to(
    world: &World,
    req: &ExportRequest,
    out: &Output,
    progress: Progress,
) -> Result<Vec<String>> {
    let _stale = crate::output::take_commit_error();
    let written = dispatch(world, req, out, progress)?;
    match crate::output::take_commit_error() {
        Some(e) => Err(e.into()),
        None => Ok(written),
    }
}

fn dispatch(
    world: &World,
    req: &ExportRequest,
    out: &Output,
    progress: Progress,
) -> Result<Vec<String>> {
    let name = req
        .name
        .clone()
        .unwrap_or_else(|| req.kind.default_name().to_string());
    if !valid_name(&name) {
        return Err(Error::Invalid(format!("bad export name `{name}`")));
    }
    let file = |ext: &str| format!("{name}.{ext}");
    let mut written = Vec::new();
    match &req.kind {
        ExportKind::ColorMap {
            layer,
            raster,
            hillshade,
        } => {
            let (layer, (spec, _)) = (parse_layer(layer)?, raster.spec_for(world)?);
            let p = file("png");
            if *hillshade {
                let z = maps::hillshade(world, &spec);
                maps::write_shaded_color_png(world, layer, &spec, z, out.create(&p)?, progress)?;
            } else {
                maps::write_color_png(world, layer, &spec, out.create(&p)?, progress)?;
            }
            written.push(p);
            if *hillshade || layer.uses_elevation() {
                spec.report_detail(world);
            }
        }
        ExportKind::Heightmap {
            raster,
            format,
            options,
        } => {
            let (spec, detail_km) = raster.spec_for(world)?;
            let (enc, ext) = match format {
                HeightFormat::Png16 => {
                    let p = file("png");
                    let e =
                        heightmap::write_png16(world, &spec, options, out.create(&p)?, progress)?;
                    written.push(p);
                    (Some(e), "png")
                }
                HeightFormat::R16 => {
                    let p = file("r16");
                    let e = heightmap::write_r16(world, &spec, options, out.create(&p)?, progress)?;
                    written.push(p);
                    (Some(e), "r16")
                }
                HeightFormat::R32 => {
                    let p = file("r32");
                    heightmap::write_r32(world, &spec, options, out.create(&p)?, progress)?;
                    written.push(p);
                    (None, "r32")
                }
                HeightFormat::GeoTiff => {
                    let p = file("tif");
                    let geo =
                        heightmap::write_geotiff(world, &spec, options, out.create(&p)?, progress)?;
                    written.push(p);
                    if let Some(g) = geo {
                        let p = file("tfw");
                        out.write(&p, g.world_file().as_bytes())?;
                        written.push(p);
                    }
                    (None, "tif")
                }
            };
            let p = file("json");
            let mut meta = serde_json::json!({
                "file": format!("{name}.{ext}"),
                "width": spec.width,
                "height": spec.height,
                "projection": format!("{:?}", spec.projection),
                "crop": spec.crop,
                "registration": if spec.registration == Registration::Point { "point" } else { "area" },
                "units": "metres",
                "encoding": enc,
                "byteOrder": "little-endian",
                "seed": world.config.seed,
                "engineVersion": worldcore::ENGINE_VERSION,
            });
            if detail_km.is_some()
                && let Some(report) = spec.report_detail(world)
            {
                meta["detailErosionKm"] = serde_json::json!(report.km);
                if report.levels.len() > 1 {
                    meta["detailLevels"] = serde_json::json!(report.levels);
                }
            }
            write_json(out, &p, &meta)?;
            written.push(p);
        }
        ExportKind::NormalMap { raster, strength } => {
            let spec = raster.spec_for(world)?.0;
            let p = file("png");
            maps::write_normal_map(world, &spec, *strength, out.create(&p)?, progress)?;
            written.push(p);
            spec.report_detail(world);
        }
        ExportKind::SplatMaps { raster } => {
            let spec = raster.spec()?;
            let (pw, pm) = (format!("{name}-weights.png"), format!("{name}-water.png"));
            maps::write_splat(world, &spec, out.create(&pw)?, out.create(&pm)?, progress)?;
            written.push(pw);
            written.push(pm);
        }
        ExportKind::CubeMap { layer, size } => {
            let layer = parse_layer(layer)?;
            let mut paths = Vec::new();
            maps::write_cube_map(
                world,
                layer,
                *size,
                |face| {
                    let p = format!("{name}-{}.png", face.id());
                    let w = out.create(&p)?;
                    paths.push(p);
                    Ok(w)
                },
                progress,
            )?;
            written.extend(paths);
        }
        ExportKind::DemTiles { options, zip } => {
            if *zip {
                let p = file("zip");
                tiles::write_tiles_zip(world, options, out.create(&p)?, progress)?;
                written.push(p);
            } else {
                written.extend(tiles::write_tiles_to(world, options, out, &name, progress)?);
            }
        }
        ExportKind::GeoJson { layers, style } => {
            let p = file("geojson");
            let feats = vector_features(world, layers, style);
            progress(0.9);
            geojson::write_feature_collection(out.create(&p)?, &feats)?;
            written.push(p);
            progress(1.0);
        }
        ExportKind::StepMap {
            raster,
            options,
            png,
        } => {
            let spec = raster.spec()?;
            let p = file("svg");
            let split = if *png { 0.5 } else { 1.0 };
            svg::write_step_map_svg(world, &spec, options, out.create(&p)?, &|f| {
                progress(f * split)
            })?;
            written.push(p);
            if *png {
                let p = file("png");
                let layer = Layer::ElevationSteps(options.step.max(10.0) as u32);
                maps::write_color_png(world, layer, &spec, out.create(&p)?, &|f| {
                    progress(0.5 + f * 0.5)
                })?;
                written.push(p);
            }
        }
        ExportKind::Poster {
            layer,
            projection,
            crop,
            options,
        } => {
            let projection: Projection = (*projection).into();
            let crop = projected_crop(projection, *crop)?;
            let p = file("svg");
            svg::write_poster_svg(
                world,
                parse_layer(layer)?,
                projection,
                crop,
                options,
                out.create(&p)?,
                progress,
            )?;
            written.push(p);
        }
        ExportKind::DataCsv { fields } => {
            let mut cols: Vec<(String, Vec<f32>)> = Vec::new();
            for f in fields {
                let v = cell_field(world, f).ok_or_else(|| {
                    Error::Invalid(format!("field `{f}` is not available in this world"))
                })?;
                cols.push((f.clone(), v));
            }
            let refs: Vec<(&str, &[f32])> = cols
                .iter()
                .map(|(n, v)| (n.as_str(), v.as_slice()))
                .collect();
            let p = file("csv");
            crate::csv::write_csv(out.create(&p)?, &world.mesh, &refs, progress)?;
            written.push(p);
        }
    }
    Ok(written)
}

/// Builds GeoJSON features for the requested vector layers.
pub fn vector_features(world: &World, layers: &VectorLayers, style: &LineStyle) -> Vec<Feature> {
    use serde_json::json;
    let mut out = Vec::new();
    for (lo, hi, polys) in features::elevation_bands(world, &layers.elevation_bands) {
        let lo = if lo.is_finite() {
            json!(lo)
        } else {
            json!(null)
        };
        let hi = if hi.is_finite() {
            json!(hi)
        } else {
            json!(null)
        };
        for p in polys {
            out.push(Feature::from_polygon(
                &p,
                json!({"kind": "elevation-band", "min": lo, "max": hi}),
            ));
        }
    }
    if layers.coastlines {
        for l in features::coastlines(world, style) {
            out.push(Feature::from_polyline(&l, json!({"kind": "coastline"})));
        }
    }
    if let Some(step) = layers.contour_step {
        for (level, lines) in features::contours(world, step, false, style) {
            for l in lines {
                out.push(Feature::from_polyline(
                    &l,
                    json!({"kind": "contour", "elevation": level}),
                ));
            }
        }
    }
    if layers.lakes {
        for l in features::lakes(world, style) {
            out.push(Feature::from_polyline(&l, json!({"kind": "lake"})));
        }
    }
    if layers.rivers {
        for (order, l) in features::rivers(world, layers.river_min_order, style) {
            out.push(Feature::from_polyline(
                &l,
                json!({"kind": "river", "order": order}),
            ));
        }
    }
    if layers.biomes {
        for (b, lines) in features::biome_boundaries(world, style) {
            for l in lines {
                out.push(Feature::from_polyline(
                    &l,
                    json!({"kind": "biome-boundary", "biome": b}),
                ));
            }
        }
    }
    for l in &layers.labels {
        out.push(Feature::from_label(l));
    }
    out
}
