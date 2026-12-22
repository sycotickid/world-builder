//! Projected raster sampling in fixed row chunks.

use rayon::prelude::*;
use std::sync::Arc;
use worldcore::math::{self, Vec3};
use worldcore::project::Projection;

use worldcore::detail_view::{self, DetailCoverage, KnownPatches, StreamingDetail};
use worldcore::render::{ElevationDetail, Layer, Sampler};
use worldcore::world::World;

use crate::Result;

/// Rows per chunk. Fixed (never derived from the thread count) so the work split, and any
/// per-chunk state, is identical on every machine.
pub const CHUNK_ROWS: u32 = 64;

/// Largest raster side accepted by [`RasterSpec::validate`], the same limit the app's
/// export dialog enforces. It bounds the row-chunk buffers of direct library callers.
pub const MAX_SIDE: u32 = 65_536;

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
#[derive(Clone, Debug, PartialEq)]
pub struct RasterSpec {
    pub projection: Projection,
    pub width: u32,
    pub height: u32,
    /// Sub-rectangle `[x0, y0, x1, y1]` of the normalised projected image (see
    /// `worldcore::project`); `None` = the full image. See [`crop_from_bounds`].
    pub crop: Option<[f64; 4]>,
    pub registration: Registration,
    /// Detail-erosion heights (opt-in, see [`DetailRef`]); `None` = the plain sampler.
    pub detail: Option<DetailRef>,
}

/// Shared streaming detail-erosion source for one export (compared by identity).
#[derive(Clone)]
pub struct DetailRef(pub Arc<StreamingDetail>);

impl PartialEq for DetailRef {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

impl std::fmt::Debug for DetailRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DetailRef({} km)", self.0.res_km())
    }
}

/// Memory cap for one export's detail patches.
pub const DETAIL_CAP_BYTES: usize = if cfg!(target_arch = "wasm32") {
    160 << 20
} else {
    768 << 20
};
/// Finest cascade level exports solve themselves (the web build stops at 1 km). Finer
/// levels come only from high-detail regions the host already solved ([`with_known_patches`]).
pub const DETAIL_MAX_LEVEL: usize = if cfg!(target_arch = "wasm32") { 1 } else { 2 };

thread_local! {
    static KNOWN: std::cell::RefCell<Option<Arc<KnownPatches>>> = const { std::cell::RefCell::new(None) };
    static REPORT: std::cell::RefCell<Option<DetailReport>> = const { std::cell::RefCell::new(None) };
}

/// One detail resolution in an export and the share of its pixels that got it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailShare {
    pub km: f64,
    pub share: f64,
}

/// What a detail-erosion export really contains (from a sample of its pixels): `km` is the
/// coarsest resolution any pixel has, `levels` every resolution present, finest first.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailReport {
    pub km: f64,
    pub levels: Vec<DetailShare>,
}

impl DetailReport {
    fn from_coverage(c: &DetailCoverage) -> Option<Self> {
        Some(Self {
            km: c.coarsest_km()?,
            levels: c
                .levels
                .iter()
                .map(|&(km, share)| DetailShare { km, share })
                .collect(),
        })
    }
}

/// Runs `f` (an export) with the host's solved detail patches of the world being exported:
/// detail-erosion rasters seed their patch cache with them and, where the pixel size calls
/// for a level finer than [`DETAIL_MAX_LEVEL`], use high-detail regions' patches where they
/// exist (SPEC §8). Output equals a fresh solve wherever no region applies. Also returns
/// what the export's detail raster really contains (`None` without detail erosion).
pub fn with_known_patches<T>(
    known: Option<Arc<KnownPatches>>,
    f: impl FnOnce() -> T,
) -> (T, Option<DetailReport>) {
    let prev = KNOWN.with(|k| std::mem::replace(&mut *k.borrow_mut(), known));
    let prev_report = REPORT.with(|r| r.borrow_mut().take());
    struct Restore(Option<Arc<KnownPatches>>, Option<DetailReport>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let prev = self.0.take();
            KNOWN.with(|k| *k.borrow_mut() = prev);
            let report = self.1.take();
            REPORT.with(|r| *r.borrow_mut() = report);
        }
    }
    let _restore = Restore(prev, prev_report);
    let out = f();
    let report = REPORT.with(|r| r.borrow_mut().take());
    (out, report)
}

/// Side (pixels) of the cells an export's detail coverage is measured in.
const COVERAGE_CELL: u32 = 16;

/// Cell corner positions along an axis of `n` pixels: every [`COVERAGE_CELL`]th pixel and
/// the last one.
fn coverage_nodes(n: u32) -> Vec<u32> {
    let mut nodes: Vec<u32> = (0..n).step_by(COVERAGE_CELL as usize).collect();
    if nodes.last() != Some(&(n - 1)) {
        nodes.push(n - 1);
    }
    nodes
}

/// Pixel span `[start, end)` of cell `index` between `nodes` (the last cell ends at `n`).
fn coverage_span(nodes: &[u32], index: usize, n: u32) -> (u32, u32) {
    let end = if index + 2 >= nodes.len() {
        n
    } else {
        nodes[index + 1]
    };
    (nodes[index], end)
}

impl RasterSpec {
    pub fn new(projection: Projection, width: u32, height: u32) -> Self {
        Self {
            projection,
            width,
            height,
            crop: None,
            registration: Registration::Area,
            detail: None,
        }
    }

    /// Ground size (km) of one pixel at the raster centre (horizontal neighbour), or
    /// `None` when the centre is outside the projection domain.
    pub fn pixel_km(&self, world: &World) -> Option<f64> {
        let (cx, cy) = (
            f64::from(self.width / 2)
                .min(f64::from(self.width) - 2.0)
                .max(0.0),
            f64::from(self.height / 2),
        );
        let a = self.point(cx, cy)?;
        let b = self.point(cx + 1.0, cy)?;
        Some(ground_m(world, a, b) / 1000.0)
    }

    /// Turns on detail erosion when the pixel size allows it (≤ ~2 km). Returns the
    /// resolution used (km), or `None` when the raster is too coarse.
    pub fn enable_detail(&mut self, world: &World) -> Option<f64> {
        let px = self.pixel_km(world)?;
        let level = detail_view::level_for_pixel_km(px, DETAIL_MAX_LEVEL)?;
        let mut d = StreamingDetail::new(level, DETAIL_CAP_BYTES);
        if let Some(known) = KNOWN.with(|k| k.borrow().clone()) {
            let finer = detail_view::level_for_pixel_km(px, detail_view::REGION_LEVEL)
                .map(|want| known.finer_levels(level, want))
                .unwrap_or_default();
            d = d.with_known(known, &finer);
        }
        let km = d.res_km();
        self.detail = Some(DetailRef(Arc::new(d)));
        Some(km)
    }

    /// Which detail resolutions this raster's pixels get, counted over every pixel, recorded
    /// for the enclosing [`with_known_patches`] and returned. `None` without detail erosion.
    ///
    /// Counted per [`COVERAGE_CELL`]-pixel cell: a cell whose four corners get the same
    /// level is counted whole, any other cell pixel by pixel. Covered areas are unions of
    /// patches (20 km and more across), far wider than a cell at the pixel sizes that use
    /// region levels, so this equals a per-pixel count at a fraction of its cost.
    pub fn report_detail(&self, world: &World) -> Option<DetailReport> {
        let d = self.detail.as_ref()?;
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let xs = coverage_nodes(self.width);
        let ys = coverage_nodes(self.height);
        let coverage = d.0.coverage(world, |classify, levels| {
            let level_at = |x: u32, y: u32| self.point(f64::from(x), f64::from(y)).map(classify);
            let corners: Vec<Vec<Option<usize>>> = ys
                .par_iter()
                .map(|&y| xs.iter().map(|&x| level_at(x, y)).collect())
                .collect();
            let cells = |nodes: &[u32]| nodes.len().saturating_sub(1).max(1);
            let rows: Vec<Vec<u64>> = (0..cells(&ys))
                .into_par_iter()
                .map(|j| {
                    let mut counts = vec![0u64; levels];
                    let (y0, y1) = coverage_span(&ys, j, self.height);
                    let below = (j + 1).min(ys.len() - 1);
                    for i in 0..cells(&xs) {
                        let (x0, x1) = coverage_span(&xs, i, self.width);
                        let right = (i + 1).min(xs.len() - 1);
                        let corner = corners[j][i];
                        let uniform = corner.is_some()
                            && [corners[j][right], corners[below][i], corners[below][right]]
                                .iter()
                                .all(|&c| c == corner);
                        if let (true, Some(level)) = (uniform, corner) {
                            counts[level] += u64::from(x1 - x0) * u64::from(y1 - y0);
                            continue;
                        }
                        for y in y0..y1 {
                            for x in x0..x1 {
                                if let Some(level) = level_at(x, y) {
                                    counts[level] += 1;
                                }
                            }
                        }
                    }
                    counts
                })
                .collect();
            rows.iter().fold(vec![0u64; levels], |mut total, row| {
                for (sum, count) in total.iter_mut().zip(row) {
                    *sum += count;
                }
                total
            })
        });
        let report = DetailReport::from_coverage(&coverage)?;
        REPORT.with(|r| *r.borrow_mut() = Some(report.clone()));
        Some(report)
    }

    /// Sampler for this raster (with its detail source, if any).
    pub fn sampler<'a>(&'a self, world: &'a World) -> Sampler<'a> {
        Sampler::with_detail(
            world,
            self.detail
                .as_ref()
                .map(|d| d.0.as_ref() as &dyn ElevationDetail),
        )
    }

    /// Runs `f` for rows `[y0, y1)` under the detail source's solve-and-repeat passes
    /// (just once without detail). See [`StreamingDetail::passes`].
    pub fn detail_passes<T>(&self, world: &World, y0: i64, y1: i64, f: impl FnMut() -> T) -> T {
        let Some(d) = &self.detail else {
            let mut f = f;
            return f();
        };
        // Sparse sample of the chunk (every 8th pixel, plus the last row/column); passes
        // pick up whatever this misses.
        let h = i64::from(self.height);
        let mut sparse = Vec::new();
        let mut ys: Vec<i64> = (y0.max(0)..y1.min(h)).step_by(8).collect();
        ys.push((y1 - 1).clamp(0, h - 1));
        let mut xs: Vec<u32> = (0..self.width).step_by(8).collect();
        xs.push(self.width - 1);
        for &y in &ys {
            for &x in &xs {
                if let Some(p) = self.point(f64::from(x), y as f64) {
                    sparse.push(p);
                }
            }
        }
        d.0.passes(world, &sparse, f)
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
        if self.width > MAX_SIDE || self.height > MAX_SIDE {
            return Err(crate::Error::Invalid(format!(
                "raster sides are limited to {MAX_SIDE} pixels"
            )));
        }
        if let Some([x0, y0, x1, y1]) = self.crop
            && !(x1 > x0 && y1 > y0 && [x0, y0, x1, y1].iter().all(|v| v.is_finite()))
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
        let rows: Vec<Vec<u8>> = spec.detail_passes(world, i64::from(y0), i64::from(y1), || {
            (y0..y1)
                .into_par_iter()
                .map(|py| {
                    let mut sampler = spec.sampler(world);
                    let mut row = Vec::with_capacity(spec.width as usize * 4);
                    for px in 0..spec.width {
                        match spec.point(f64::from(px), f64::from(py)) {
                            Some(p) => row.extend_from_slice(&sampler.pixel(layer, p)),
                            None => row.extend_from_slice(&[0, 0, 0, 0]),
                        }
                    }
                    row
                })
                .collect()
        });
        sink(y0, &rows.concat())?;
    }
    Ok(())
}

/// Renders a whole projected image into memory (convenience for small rasters).
pub fn render_image(world: &World, layer: Layer, spec: &RasterSpec) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(rgba_len(spec.width, spec.height)?);
    render_spec(world, layer, spec, |_, rows| {
        out.extend_from_slice(rows);
        Ok(())
    })?;
    Ok(out)
}

/// Byte length of a whole `width × height` RGBA image, or an error when it does not fit
/// in memory addresses (32-bit wasm).
pub fn rgba_len(width: u32, height: u32) -> Result<usize> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| crate::Error::Invalid(format!("a {width} × {height} image is too large")))
}

/// Samples elevation rows `[y0, y1)` (metres, `Sampler::elevation`; NaN outside the domain).
/// Rows outside `[0, height)` are clamped.
pub fn height_rows(world: &World, spec: &RasterSpec, y0: i64, y1: i64) -> Vec<f32> {
    let h = i64::from(spec.height);
    let rows: Vec<Vec<f32>> = spec.detail_passes(world, y0, y1, || {
        (y0..y1)
            .into_par_iter()
            .map(|py| {
                let py = py.clamp(0, h - 1) as f64;
                let mut sampler = spec.sampler(world);
                (0..spec.width)
                    .map(|px| match spec.point(f64::from(px), py) {
                        Some(p) => sampler.elevation(p),
                        None => f32::NAN,
                    })
                    .collect()
            })
            .collect()
    });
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
