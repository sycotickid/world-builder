//! Heightmaps: 16-bit PNG, RAW R16 / R32 and float32 GeoTIFF (SPEC §8).
//!
//! Heights come from `Sampler::elevation` (metres relative to sea level, including the
//! deterministic sub-cell detail), so heightmaps agree with tiles and colour exports.

use std::io::Write;

use serde::{Deserialize, Serialize};
use worldcore::project::Projection;
use worldcore::world::World;

use crate::pngio::{PngKind, png_stream};
use crate::raster::{self, RasterSpec, Registration};
use crate::tiff::{GeoRef, TiffStream};
use crate::{Progress, Result};

/// How metres map to 16-bit values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum HeightScale {
    /// The raster's own min..max maps to 0..65535 (needs a range pass, see
    /// [`height_range`]).
    #[default]
    Normalized,
    /// `value = (metres + offset) * scale`, rounded and clamped to 0..65535.
    /// E.g. `offset = 11000, scale = 2` covers −11 km … +21.7 km at 0.5 m resolution.
    #[serde(rename_all = "camelCase")]
    Metres { offset: f64, scale: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HeightOptions {
    pub scale: HeightScale,
    /// Clamp heights below sea level to 0 (no bathymetry).
    pub clamp_sea_floor: bool,
}

/// What a 16-bit value means, for sidecar metadata: `metres = value / 65535 * (max - min) + min`
/// in normalised mode, or `value / scale - offset` in metres mode.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeightEncoding {
    pub min_m: f64,
    pub max_m: f64,
    pub offset: f64,
    pub scale: f64,
}

impl HeightEncoding {
    pub fn encode(&self, h: f32) -> u16 {
        if !h.is_finite() {
            return 0;
        }
        (((f64::from(h) + self.offset) * self.scale).round()).clamp(0.0, 65535.0) as u16
    }
}

#[inline]
fn adjust(h: f32, opts: &HeightOptions) -> f32 {
    if opts.clamp_sea_floor && h < 0.0 {
        0.0
    } else {
        h
    }
}

/// Min/max height of a raster (one sampling pass).
pub fn height_range(world: &World, spec: &RasterSpec, opts: &HeightOptions) -> Result<(f32, f32)> {
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    raster::sample_heights(world, spec, |_, rows| {
        for &h in rows {
            if h.is_finite() {
                let h = adjust(h, opts);
                lo = lo.min(h);
                hi = hi.max(h);
            }
        }
        Ok(())
    })?;
    if lo > hi {
        (lo, hi) = (0.0, 0.0);
    }
    Ok((lo, hi))
}

/// Resolves the encoding, sampling a range pass for [`HeightScale::Normalized`].
pub fn encoding(world: &World, spec: &RasterSpec, opts: &HeightOptions) -> Result<HeightEncoding> {
    Ok(match opts.scale {
        HeightScale::Metres { offset, scale } => HeightEncoding {
            min_m: -offset,
            max_m: 65535.0 / scale - offset,
            offset,
            scale,
        },
        HeightScale::Normalized => {
            let (lo, hi) = height_range(world, spec, opts)?;
            let span = f64::from(hi - lo).max(1e-6);
            HeightEncoding {
                min_m: f64::from(lo),
                max_m: f64::from(hi),
                offset: -f64::from(lo),
                scale: 65535.0 / span,
            }
        }
    })
}

/// Writes a 16-bit grayscale PNG heightmap. Returns the encoding used.
pub fn write_png16<W: Write>(
    world: &World,
    spec: &RasterSpec,
    opts: &HeightOptions,
    out: W,
    progress: Progress,
) -> Result<HeightEncoding> {
    let enc = encoding(world, spec, opts)?;
    png_stream(out, spec.width, spec.height, PngKind::Gray16, |png| {
        raster::sample_heights(world, spec, |y0, rows| {
            let v: Vec<u16> = rows.iter().map(|&h| enc.encode(adjust(h, opts))).collect();
            png.write_rows_u16(&v)?;
            progress(f64::from(y0) / f64::from(spec.height));
            Ok(())
        })
    })?;
    progress(1.0);
    Ok(enc)
}

/// Writes RAW R16: little-endian `u16`, row-major, no header.
pub fn write_r16<W: Write>(
    world: &World,
    spec: &RasterSpec,
    opts: &HeightOptions,
    mut out: W,
    progress: Progress,
) -> Result<HeightEncoding> {
    let enc = encoding(world, spec, opts)?;
    raster::sample_heights(world, spec, |y0, rows| {
        let mut buf = Vec::with_capacity(rows.len() * 2);
        for &h in rows {
            buf.extend_from_slice(&enc.encode(adjust(h, opts)).to_le_bytes());
        }
        out.write_all(&buf)?;
        progress(f64::from(y0) / f64::from(spec.height));
        Ok(())
    })?;
    out.flush()?;
    progress(1.0);
    Ok(enc)
}

/// Writes RAW R32: little-endian `f32` metres, row-major, NaN outside the projection.
pub fn write_r32<W: Write>(
    world: &World,
    spec: &RasterSpec,
    opts: &HeightOptions,
    mut out: W,
    progress: Progress,
) -> Result<()> {
    raster::sample_heights(world, spec, |y0, rows| {
        let mut buf = Vec::with_capacity(rows.len() * 4);
        for &h in rows {
            buf.extend_from_slice(&adjust(h, opts).to_le_bytes());
        }
        out.write_all(&buf)?;
        progress(f64::from(y0) / f64::from(spec.height));
        Ok(())
    })?;
    out.flush()?;
    progress(1.0);
    Ok(())
}

/// Georeferencing for equirectangular rasters (`None` for other projections).
pub fn georef(world: &World, spec: &RasterSpec) -> Option<GeoRef> {
    if spec.projection != Projection::Equirectangular {
        return None;
    }
    let [x0, y0, x1, y1] = spec.rect();
    let (lon_l, lat_t) = (x0 * 360.0 - 180.0, 90.0 - y0 * 180.0);
    let (span_lon, span_lat) = ((x1 - x0) * 360.0, (y1 - y0) * 180.0);
    let point = spec.registration == Registration::Point;
    let (nx, ny) = if point {
        (
            f64::from(spec.width.max(2) - 1),
            f64::from(spec.height.max(2) - 1),
        )
    } else {
        (f64::from(spec.width), f64::from(spec.height))
    };
    Some(GeoRef {
        lon0: lon_l,
        lat0: lat_t,
        dlon: span_lon / nx,
        dlat: span_lat / ny,
        pixel_is_point: point,
        radius_m: world.radius_km() * 1000.0,
    })
}

/// Writes a float32 GeoTIFF (metres). Equirectangular rasters carry GeoKeys,
/// ModelTiepoint and ModelPixelScale; other projections are written as plain float TIFFs.
pub fn write_geotiff<W: Write>(
    world: &World,
    spec: &RasterSpec,
    opts: &HeightOptions,
    out: W,
    progress: Progress,
) -> Result<Option<GeoRef>> {
    spec.validate()?;
    let geo = georef(world, spec);
    let mut tiff = TiffStream::new(out, spec.width, spec.height, geo)?;
    raster::sample_heights(world, spec, |y0, rows| {
        let v: Vec<f32> = rows.iter().map(|&h| adjust(h, opts)).collect();
        tiff.write_rows(&v)?;
        progress(f64::from(y0) / f64::from(spec.height));
        Ok(())
    })?;
    tiff.finish()?;
    progress(1.0);
    Ok(geo)
}
