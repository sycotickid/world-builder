//! Projected raster sampling in fixed row chunks.

use rayon::prelude::*;
use worldcore::math::{self, Vec3};
use worldcore::project::Projection;
use worldcore::render::{Layer, Sampler};
use worldcore::world::World;

use crate::Result;

/// Rows per chunk. Fixed (never derived from the thread count) so the work split, and any
/// per-chunk state, is identical on every machine.
pub const CHUNK_ROWS: u32 = 64;

/// How pixel indices map onto the projected image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Registration {
    /// Pixels are areas; samples sit at pixel centres (`(i + 0.5) / w`).
    #[default]
    Area,
    /// Pixels are points; the first and last samples lie exactly on the image edges
    /// (`i / (w - 1)`). Use for `2ⁿ + 1` heightmaps that must tile seamlessly.
    Point,
}

/// A raster's geometry: projection, size, optional crop and registration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RasterSpec {
    pub projection: Projection,
    pub width: u32,
    pub height: u32,
    /// Sub-rectangle `[x0, y0, x1, y1]` of the normalised projected image (see
    /// `worldcore::project`); `None` = the full image. See [`crop_from_bounds`].
    pub crop: Option<[f64; 4]>,
    pub registration: Registration,
}

impl RasterSpec {
    pub fn new(projection: Projection, width: u32, height: u32) -> Self {
        Self {
            projection,
            width,
            height,
            crop: None,
            registration: Registration::Area,
        }
    }

    pub fn with_crop(mut self, crop: Option<[f64; 4]>) -> Self {
        self.crop = crop;
        self
    }

    pub fn with_registration(mut self, r: Registration) -> Self {
        self.registration = r;
        self
    }

    /// The crop rectangle (full image when `None`).
    pub fn rect(&self) -> [f64; 4] {
        self.crop.unwrap_or([0.0, 0.0, 1.0, 1.0])
    }

    /// Normalised projected coordinates of (fractional) pixel `(px, py)`, where integer
    /// values address samples.
    pub fn norm(&self, px: f64, py: f64) -> (f64, f64) {
        let [x0, y0, x1, y1] = self.rect();
        let (fx, fy) = match self.registration {
            Registration::Area => (
                (px + 0.5) / f64::from(self.width),
                (py + 0.5) / f64::from(self.height),
            ),
            Registration::Point => (
                px / f64::from(self.width.max(2) - 1),
                py / f64::from(self.height.max(2) - 1),
            ),
        };
        (x0 + (x1 - x0) * fx, y0 + (y1 - y0) * fy)
    }

    /// Unit vector sampled by pixel `(px, py)`, or `None` outside the projection domain.
    pub fn point(&self, px: f64, py: f64) -> Option<Vec3> {
        let (x, y) = self.norm(px, py);
        self.projection.inverse_vec(x, y)
    }

    /// Pixel coordinates (fractional, sample-addressed) of a lat/lon, if visible.
    pub fn to_pixel(&self, lat: f64, lon: f64) -> Option<(f64, f64)> {
        let (x, y) = self.projection.forward(lat, lon)?;
        Some(self.norm_to_pixel(x, y))
    }

    /// Inverse of [`RasterSpec::norm`].
    pub fn norm_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        let [x0, y0, x1, y1] = self.rect();
        let (fx, fy) = ((x - x0) / (x1 - x0), (y - y0) / (y1 - y0));
        match self.registration {
            Registration::Area => (
                fx * f64::from(self.width) - 0.5,
                fy * f64::from(self.height) - 0.5,
            ),
            Registration::Point => (
                fx * f64::from(self.width.max(2) - 1),
                fy * f64::from(self.height.max(2) - 1),
            ),
        }
    }

    /// True when the raster is a full-width global equirectangular image whose left and
    /// right edges meet (neighbour lookups may wrap).
    pub fn wraps_x(&self) -> bool {
        self.projection == Projection::Equirectangular
            && self.registration == Registration::Area
            && matches!(self.crop, None | Some([0.0, _, 1.0, _]))
    }

    pub fn validate(&self) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            return Err(crate::Error::Invalid("raster size must be non-zero".into()));
        }
        if let Some([x0, y0, x1, y1]) = self.crop
            && !(x1 > x0 && y1 > y0 && x0.is_finite() && y0.is_finite())
        {
            return Err(crate::Error::Invalid(
                "crop must be [x0, y0, x1, y1] with x1 > x0, y1 > y0".into(),
            ));
        }
        Ok(())
    }

    fn chunks(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        (0..self.height)
            .step_by(CHUNK_ROWS as usize)
            .map(|y0| (y0, (y0 + CHUNK_ROWS).min(self.height)))
    }
}

/// Normalised crop rectangle covering the lat/lon box `[west, south, east, north]`
/// (degrees) in `projection`, found by projecting a dense sample of the box.
pub fn crop_from_bounds(projection: Projection, bounds: [f64; 4]) -> Option<[f64; 4]> {
    let [w, s, e, n] = bounds;
    let e = if e < w { e + 360.0 } else { e };
    let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let k = 64;
    for i in 0..=k {
        for j in 0..=k {
            let lat = s + (n - s) * f64::from(i) / f64::from(k);
            let lon = w + (e - w) * f64::from(j) / f64::from(k);
            if let Some((x, y)) = projection.forward(lat, lon) {
                r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
            }
        }
    }
    (r[2] > r[0] && r[3] > r[1]).then_some(r)
}

/// Renders `layer` in `projection` as RGBA rows, calling `sink(y0, rows)` for each chunk
/// of up to [`CHUNK_ROWS`] rows in order. Pixels outside the projection domain are
/// transparent.
pub fn render_projected(
    world: &World,
    layer: Layer,
    projection: Projection,
    width: u32,
    height: u32,
    crop: Option<[f64; 4]>,
    sink: impl FnMut(u32, &[u8]) -> Result<()>,
) -> Result<()> {
    let spec = RasterSpec::new(projection, width, height).with_crop(crop);
    render_spec(world, layer, &spec, sink)
}

/// [`render_projected`] for a full [`RasterSpec`].
pub fn render_spec(
    world: &World,
    layer: Layer,
    spec: &RasterSpec,
    mut sink: impl FnMut(u32, &[u8]) -> Result<()>,
) -> Result<()> {
    spec.validate()?;
    for (y0, y1) in spec.chunks() {
        let rows: Vec<Vec<u8>> = (y0..y1)
            .into_par_iter()
            .map(|py| {
                let mut sampler = Sampler::new(world);
                let mut row = Vec::with_capacity(spec.width as usize * 4);
                for px in 0..spec.width {
                    match spec.point(f64::from(px), f64::from(py)) {
                        Some(p) => row.extend_from_slice(&sampler.pixel(layer, p)),
                        None => row.extend_from_slice(&[0, 0, 0, 0]),
                    }
                }
                row
            })
            .collect();
        sink(y0, &rows.concat())?;
    }
    Ok(())
}

/// Renders a whole projected image into memory (convenience for small rasters).
pub fn render_image(world: &World, layer: Layer, spec: &RasterSpec) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(spec.width as usize * spec.height as usize * 4);
    render_spec(world, layer, spec, |_, rows| {
        out.extend_from_slice(rows);
        Ok(())
    })?;
    Ok(out)
}

/// Samples elevation rows `[y0, y1)` (metres, `Sampler::elevation`; NaN outside the domain).
/// Rows outside `[0, height)` are clamped.
pub fn height_rows(world: &World, spec: &RasterSpec, y0: i64, y1: i64) -> Vec<f32> {
    let h = i64::from(spec.height);
    let rows: Vec<Vec<f32>> = (y0..y1)
        .into_par_iter()
        .map(|py| {
            let py = py.clamp(0, h - 1) as f64;
            let mut sampler = Sampler::new(world);
            (0..spec.width)
                .map(|px| match spec.point(f64::from(px), py) {
                    Some(p) => sampler.elevation(p),
                    None => f32::NAN,
                })
                .collect()
        })
        .collect();
    rows.concat()
}

/// Streams elevation in row chunks: `sink(y0, heights)` with `width * rows` values.
pub fn sample_heights(
    world: &World,
    spec: &RasterSpec,
    mut sink: impl FnMut(u32, &[f32]) -> Result<()>,
) -> Result<()> {
    spec.validate()?;
    for (y0, y1) in spec.chunks() {
        let rows = height_rows(world, spec, i64::from(y0), i64::from(y1));
        sink(y0, &rows)?;
    }
    Ok(())
}

/// Ground distance in metres between two unit vectors on the world.
pub fn ground_m(world: &World, a: Vec3, b: Vec3) -> f64 {
    math::angle(a, b) * world.radius_km() * 1000.0
}

/// Chunks of `[y0, y1)` rows for external streaming loops.
pub fn row_chunks(height: u32) -> impl Iterator<Item = (u32, u32)> {
    (0..height)
        .step_by(CHUNK_ROWS as usize)
        .map(move |y0| (y0, (y0 + CHUNK_ROWS).min(height)))
}
