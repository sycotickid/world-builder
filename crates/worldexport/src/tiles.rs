//! XYZ DEM tile pyramids (Terrarium or Mapbox Terrain-RGB) for web map 3D terrain.

use std::io::{Seek, Write};
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use worldcore::math;
use worldcore::render::Sampler;
use worldcore::tile;
use worldcore::world::World;

use crate::pngio::{self, PngKind};
use crate::{Progress, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DemEncoding {
    /// `metres = R*256 + G + B/256 - 32768`.
    #[default]
    Terrarium,
    /// Mapbox Terrain-RGB: `metres = -10000 + (R*65536 + G*256 + B) * 0.1`.
    TerrainRgb,
}

impl DemEncoding {
    pub fn encode(self, m: f32) -> [u8; 4] {
        match self {
            DemEncoding::Terrarium => {
                let v = (f64::from(m) + 32768.0).clamp(0.0, 65535.996);
                let r = (v / 256.0).floor();
                let g = (v - r * 256.0).floor();
                let b = ((v - r * 256.0 - g) * 256.0).floor();
                [r as u8, g as u8, b as u8, 255]
            }
            DemEncoding::TerrainRgb => {
                let v = ((f64::from(m) + 10000.0) * 10.0)
                    .round()
                    .clamp(0.0, 16_777_215.0) as u32;
                [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]
            }
        }
    }

    pub fn decode(self, c: [u8; 4]) -> f64 {
        let [r, g, b, _] = c.map(f64::from);
        match self {
            DemEncoding::Terrarium => r * 256.0 + g + b / 256.0 - 32768.0,
            DemEncoding::TerrainRgb => -10000.0 + (r * 65536.0 + g * 256.0 + b) * 0.1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TileOptions {
    pub encoding: DemEncoding,
    pub min_zoom: u8,
    pub max_zoom: u8,
    pub tile_size: u32,
    /// Include bathymetry; otherwise the sea floor is clamped to 0 m.
    pub bathymetry: bool,
}

impl Default for TileOptions {
    fn default() -> Self {
        Self {
            encoding: DemEncoding::Terrarium,
            min_zoom: 0,
            max_zoom: 4,
            tile_size: 256,
            bathymetry: false,
        }
    }
}

/// Encodes one Web-Mercator DEM tile as PNG bytes.
pub fn dem_tile_png(world: &World, opts: &TileOptions, z: u8, x: u32, y: u32) -> Result<Vec<u8>> {
    let size = opts.tile_size;
    let s = f64::from(size);
    let rows: Vec<Vec<u8>> = (0..size)
        .into_par_iter()
        .map(|py| {
            let mut sampler = Sampler::new(world);
            let lat = tile::tile_y_to_lat(f64::from(y) + (f64::from(py) + 0.5) / s, z);
            let mut row = Vec::with_capacity(size as usize * 4);
            for px in 0..size {
                let lon = tile::tile_x_to_lon(f64::from(x) + (f64::from(px) + 0.5) / s, z);
                let mut h = sampler.elevation(math::from_lat_lon(lat, lon));
                if !opts.bathymetry {
                    h = h.max(0.0);
                }
                row.extend_from_slice(&opts.encoding.encode(h));
            }
            row
        })
        .collect();
    pngio::encode(size, size, PngKind::Rgba8, &rows.concat())
}

fn tile_list(opts: &TileOptions) -> Vec<(u8, u32, u32)> {
    let mut v = Vec::new();
    for z in opts.min_zoom..=opts.max_zoom {
        let n = 1u32 << z;
        for x in 0..n {
            for y in 0..n {
                v.push((z, x, y));
            }
        }
    }
    v
}

fn check(opts: &TileOptions) -> Result<()> {
    if opts.max_zoom > 12 || opts.min_zoom > opts.max_zoom || opts.tile_size == 0 {
        return Err(crate::Error::Invalid(
            "tile pyramid needs min_zoom <= max_zoom <= 12 and a non-zero tile size".into(),
        ));
    }
    Ok(())
}

/// Writes `{dir}/{z}/{x}/{y}.png`. Returns the written paths.
pub fn write_tiles_dir(
    world: &World,
    opts: &TileOptions,
    dir: &Path,
    progress: Progress,
) -> Result<Vec<PathBuf>> {
    check(opts)?;
    let list = tile_list(opts);
    let mut paths = Vec::with_capacity(list.len());
    for (i, &(z, x, y)) in list.iter().enumerate() {
        let d = dir.join(z.to_string()).join(x.to_string());
        std::fs::create_dir_all(&d)?;
        let p = d.join(format!("{y}.png"));
        std::fs::write(&p, dem_tile_png(world, opts, z, x, y)?)?;
        paths.push(p);
        progress((i + 1) as f64 / list.len() as f64);
    }
    Ok(paths)
}

/// Writes `{prefix}/{z}/{x}/{y}.png` into an [`Output`]. Returns the relative names.
pub fn write_tiles_to(
    world: &World,
    opts: &TileOptions,
    out: &crate::output::Output,
    prefix: &str,
    progress: Progress,
) -> Result<Vec<String>> {
    check(opts)?;
    let list = tile_list(opts);
    let mut names = Vec::with_capacity(list.len());
    for (i, &(z, x, y)) in list.iter().enumerate() {
        let rel = format!("{prefix}/{z}/{x}/{y}.png");
        out.write(&rel, &dem_tile_png(world, opts, z, x, y)?)?;
        names.push(rel);
        progress((i + 1) as f64 / list.len() as f64);
    }
    Ok(names)
}

/// Writes the pyramid into a ZIP archive (`{z}/{x}/{y}.png`, stored, fixed timestamps).
pub fn write_tiles_zip<W: Write + Seek>(
    world: &World,
    opts: &TileOptions,
    out: W,
    progress: Progress,
) -> Result<W> {
    check(opts)?;
    let list = tile_list(opts);
    let mut zip = zip::ZipWriter::new(out);
    let fo = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);
    for (i, &(z, x, y)) in list.iter().enumerate() {
        zip.start_file(format!("{z}/{x}/{y}.png"), fo)?;
        zip.write_all(&dem_tile_png(world, opts, z, x, y)?)?;
        progress((i + 1) as f64 / list.len() as f64);
    }
    let mut w = zip.finish()?;
    w.flush()?;
    Ok(w)
}
