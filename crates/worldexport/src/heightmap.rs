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

/// Normalised 16-bit rasters up to this many pixels are sampled once and held in memory
/// (4 bytes a pixel) between the range pass and the encoding pass (HOST-20); larger ones
/// are sampled twice.
pub const SPOOL_MAX_PIXELS: u64 = 16 << 20;

/// Running min/max of adjusted finite heights.
struct Range(f32, f32);

impl Range {
    fn new() -> Self {
        Self(f32::INFINITY, f32::NEG_INFINITY)
    }

    fn add(&mut self, rows: &[f32], opts: &HeightOptions) {
        for &h in rows {
            if h.is_finite() {
                let h = adjust(h, opts);
                self.0 = self.0.min(h);
                self.1 = self.1.max(h);
            }
        }
    }

    fn finish(self) -> (f32, f32) {
        if self.0 > self.1 {
            (0.0, 0.0)
        } else {
            (self.0, self.1)
        }
    }
}

/// Min/max height of a raster (one sampling pass).
pub fn height_range(world: &World, spec: &RasterSpec, opts: &HeightOptions) -> Result<(f32, f32)> {
    let mut range = Range::new();
    raster::sample_heights(world, spec, |_, rows| {
        range.add(rows, opts);
        Ok(())
    })?;
    Ok(range.finish())
}

fn normalized_encoding((lo, hi): (f32, f32)) -> HeightEncoding {
    let span = f64::from(hi - lo).max(1e-6);
    HeightEncoding {
        min_m: f64::from(lo),
        max_m: f64::from(hi),
        offset: -f64::from(lo),
        scale: 65535.0 / span,
    }
}

/// Resolves the encoding and streams the raster's rows (`sink(encoding, y0, rows)`).
/// Normalised encodings of rasters up to [`SPOOL_MAX_PIXELS`] sample the world once; the
/// rows and the encoding are the same as with two passes.
fn encoded_rows(
    world: &World,
    spec: &RasterSpec,
    opts: &HeightOptions,
    mut sink: impl FnMut(&HeightEncoding, u32, &[f32]) -> Result<()>,
) -> Result<HeightEncoding> {
    let pixels = u64::from(spec.width) * u64::from(spec.height);
    if opts.scale != HeightScale::Normalized || pixels > SPOOL_MAX_PIXELS {
        let enc = encoding(world, spec, opts)?;
        raster::sample_heights(world, spec, |y0, rows| sink(&enc, y0, rows))?;
        return Ok(enc);
    }
    let mut range = Range::new();
    let mut spool: Vec<f32> = Vec::with_capacity(pixels as usize);
    let mut chunks: Vec<(u32, usize, usize)> = Vec::new();
    raster::sample_heights(world, spec, |y0, rows| {
        range.add(rows, opts);
        chunks.push((y0, spool.len(), rows.len()));
        spool.extend_from_slice(rows);
        Ok(())
    })?;
    let enc = normalized_encoding(range.finish());
    for (y0, start, len) in chunks {
        sink(&enc, y0, &spool[start..start + len])?;
    }
    Ok(enc)
}

/// Resolves the encoding, sampling a range pass for [`HeightScale::Normalized`].
pub fn encoding(world: &World, spec: &RasterSpec, opts: &HeightOptions) -> Result<HeightEncoding> {
    Ok(match opts.scale {
        HeightScale::Metres { offset, scale }
            if !(offset.is_finite() && scale.is_finite() && scale > 0.0) =>
        {
            return Err(crate::Error::Invalid(
                "metres height scale needs a finite offset and a finite scale above 0".into(),
            ));
        }
        HeightScale::Metres { offset, scale } => HeightEncoding {
            min_m: -offset,
            max_m: 65535.0 / scale - offset,
            offset,
            scale,
        },
        HeightScale::Normalized => normalized_encoding(height_range(world, spec, opts)?),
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
    spec.validate()?;
    let enc = png_stream(out, spec.width, spec.height, PngKind::Gray16, |png| {
        encoded_rows(world, spec, opts, |enc, y0, rows| {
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
    let enc = encoded_rows(world, spec, opts, |enc, y0, rows| {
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
