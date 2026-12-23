//! Projected raster sampling in fixed row chunks.

use rayon::prelude::*;
use std::sync::Arc;
use worldcore::math::{self, Vec3};
use worldcore::project::{MERCATOR_MAX_LAT, Projection};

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

/// Shared streaming detail-erosion source for one export (compared by identity), with the
/// tally of what its rows got ([`RasterSpec::report_detail`]).
#[derive(Clone)]
pub struct DetailRef(pub Arc<StreamingDetail>, Arc<std::sync::Mutex<Tally>>);

/// Rows already tallied, and the sums of [`StreamingDetail::tally`] over them.
#[derive(Default)]
struct Tally {
    rows: Vec<bool>,
    sums: Vec<f64>,
}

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
    /// Rows tallied for detail reports on this thread (tests check when the counting runs).
    #[cfg(test)]
    static TALLIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static KNOWN: std::cell::RefCell<Option<Arc<KnownPatches>>> = const { std::cell::RefCell::new(None) };
    static REPORT: std::cell::RefCell<Option<DetailReport>> = const { std::cell::RefCell::new(None) };
}

/// One detail resolution in an export and the share of its pixels that got it; `km` is
/// `None` for pixels that get no detail erosion (low relief, low land or water).
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailShare {
    pub km: Option<f64>,
    pub share: f64,
}

/// What a detail-erosion export really contains, counted over every pixel: `km` is the
/// coarsest resolution any detail-eroded pixel has (`None` when no pixel is detail eroded),
/// `levels` every resolution present, finest first, then the share left plain.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailReport {
    pub km: Option<f64>,
    pub levels: Vec<DetailShare>,
}

impl DetailReport {
    fn from_coverage(c: &DetailCoverage) -> Self {
        let mut levels: Vec<DetailShare> = c
            .levels
            .iter()
            .map(|&(km, share)| DetailShare {
                km: Some(km),
                share,
            })
            .collect();
        if c.plain > 0.0 {
            levels.push(DetailShare {
                km: None,
                share: c.plain,
            });
        }
        Self {
            km: c.coarsest_km(),
            levels,
        }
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
        self.detail = Some(DetailRef(Arc::new(d), Arc::default()));
        Some(km)
    }

    /// Which detail resolutions this raster's relief gets, counted over every pixel (pixels
    /// the detail-erosion gate leaves plain counted apart; see [`DetailCoverage`]), recorded
    /// for the enclosing [`with_known_patches`] and returned. Rows are tallied as they are
    /// rendered ([`RasterSpec::detail_passes`]), so after an export this only reads the sums;
    /// rows no export rendered are tallied here. `None` without detail erosion.
    pub fn report_detail(&self, world: &World) -> Option<DetailReport> {
        let d = self.detail.as_ref()?;
        self.tally_rows(world, 0, i64::from(self.height));
        let sums = d.1.lock().expect("tally").sums.clone();
        let report = DetailReport::from_coverage(&d.0.coverage(&sums));
        REPORT.with(|r| *r.borrow_mut() = Some(report.clone()));
        Some(report)
    }

    /// Tallies rows `[y0, y1)` of the raster not tallied yet.
    fn tally_rows(&self, world: &World, y0: i64, y1: i64) {
        let Some(d) = &self.detail else {
            return;
        };
        let classes = d.0.tally_classes();
        let todo: Vec<u32> = {
            let mut t = d.1.lock().expect("tally");
            if t.rows.len() != self.height as usize {
                *t = Tally {
                    rows: vec![false; self.height as usize],
                    sums: vec![0.0; classes],
                };
            }
            let range = y0.max(0) as u32..y1.clamp(0, i64::from(self.height)) as u32;
            let todo: Vec<u32> = range.filter(|&y| !t.rows[y as usize]).collect();
            for &y in &todo {
                t.rows[y as usize] = true;
            }
            todo
        };
        if todo.is_empty() {
            return;
        }
        #[cfg(test)]
        TALLIED.with(|t| t.set(t.get() + todo.len()));
        let rows: Vec<Vec<f64>> = todo
            .into_par_iter()
            .map(|y| {
                let mut sums = vec![0.0; classes];
                let points = (0..self.width).filter_map(|x| self.point(f64::from(x), f64::from(y)));
                d.0.tally(world, points, &mut sums);
                sums
            })
            .collect();
        let mut t = d.1.lock().expect("tally");
        for row in rows {
            for (total, add) in t.sums.iter_mut().zip(row) {
                *total += add;
            }
        }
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
        let out = d.0.passes(world, &sparse, f);
        self.tally_rows(world, y0, y1);
        out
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

/// Whether the lat/lon box runs across the edges of an image cut along the 180° meridian, so
/// that no single crop of that image shows it. A box of 360° or more is the whole width.
pub fn crop_crosses_seam(projection: Projection, bounds: [f64; 4]) -> bool {
    let (w, e) = seam_lons(bounds);
    projection.has_seam() && e > 180.0 && e - w < 360.0
}

/// West in [-180, 180) and east beyond it, of a box in any turn (unchanged within ±180°).
fn seam_lons([w, _, e, _]: [f64; 4]) -> (f64, f64) {
    let e = if e < w { e + 360.0 } else { e };
    let turns = ((w + 180.0) / 360.0).floor() * 360.0;
    if turns == 0.0 {
        (w, e)
    } else {
        (w - turns, e - turns)
    }
}

/// Normalised crop rectangle covering the lat/lon box `[west, south, east, north]`
/// (degrees) in `projection`, found by projecting a dense sample of the box. An east edge of
/// 180° is the east edge of the image. `None` where nothing of the box can be shown, or the
/// image's seam cuts it ([`crop_crosses_seam`]).
pub fn crop_from_bounds(projection: Projection, bounds: [f64; 4]) -> Option<[f64; 4]> {
    let [_, mut s, _, mut n] = bounds;
    let (mut w, mut e) = seam_lons(bounds);
    let seam = projection.has_seam();
    if seam && e - w >= 360.0 {
        (w, e) = (-180.0, 180.0);
    }
    if crop_crosses_seam(projection, [w, s, e, n]) {
        return None;
    }
    if projection == Projection::Mercator {
        s = s.max(-MERCATOR_MAX_LAT);
        n = n.min(MERCATOR_MAX_LAT);
    }
    let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let k = 64;
    for i in 0..=k {
        for j in 0..=k {
            let lat = s + (n - s) * f64::from(i) / f64::from(k);
            let lon = w + (e - w) * f64::from(j) / f64::from(k);
            if let Some((x, y)) = projection.forward(lat, lon) {
                // `forward` puts 180° on the west edge; these images are symmetric.
                let east_edge = seam && (lon >= 180.0 || (e == 180.0 && j == k));
                let (x, y) = if east_edge {
                    let west_x = projection.forward(lat, -180.0)?.0;
                    (1.0 - west_x, y)
                } else {
                    (x, y)
                };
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use worldcore::config::{Quality, WorldConfig};

    fn world() -> World {
        worldcore::terrain::noise_world(&WorldConfig {
            quality: Quality::Draft,
            ..Default::default()
        })
    }

    /// A box `2·half`° wide around the highest cell.
    fn bounds(w: &World, half: f64) -> [f64; 4] {
        let (i, _) = w
            .elevation
            .iter()
            .enumerate()
            .fold((0, f32::MIN), |a, (i, &e)| if e > a.1 { (i, e) } else { a });
        let (lat, lon) = math::to_lat_lon(w.mesh.points[i]);
        [lon - half, lat - half, lon + half, lat + half]
    }

    /// A `size`² px heightmap request of [`bounds`] with detail erosion.
    fn request(w: &World, size: u32, half: f64) -> crate::ExportRequest {
        let raster = serde_json::json!({
            "projection": {"type": "equirectangular"},
            "width": size, "height": size,
            "crop": {"type": "bounds", "bounds": bounds(w, half)},
            "detailErosion": true,
        });
        serde_json::from_value(
            serde_json::json!({"type": "heightmap", "raster": raster, "format": "r32"}),
        )
        .expect("request")
    }

    /// Crops against the 180° meridian keep their size and side of the image.
    #[test]
    fn crops_reach_both_edges_of_the_image() {
        use Projection::{Equirectangular, Mercator, Mollweide, Robinson};
        let near = |a: Option<[f64; 4]>, b: [f64; 4]| {
            let a = a.expect("crop");
            assert!(
                a.iter().zip(b).all(|(p, q)| (p - q).abs() < 1e-9),
                "{a:?} {b:?}"
            );
        };
        let crop = crop_from_bounds;
        let x = |lon: f64| (lon + 180.0) / 360.0;
        near(
            crop(Equirectangular, [160.0, 0.0, 180.0, 45.0]),
            [x(160.0), 0.25, 1.0, 0.5],
        );
        near(
            crop(Equirectangular, [-180.0, 0.0, -170.0, 45.0]),
            [0.0, 0.25, x(-170.0), 0.5],
        );
        near(
            crop(Equirectangular, [180.0, 0.0, 190.0, 45.0]),
            [0.0, 0.25, x(-170.0), 0.5],
        );
        for (projection, lat) in [
            (Equirectangular, 90.0),
            (Mercator, 90.0),
            (Robinson, 90.0),
            (Mollweide, 90.0),
        ] {
            for (w, e) in [(-180.0, 180.0), (25.0, 385.0)] {
                near(crop(projection, [w, -lat, e, lat]), [0.0, 0.0, 1.0, 1.0]);
            }
            let half = crop(projection, [100.0, -10.0, 180.0, 10.0]).expect("east half");
            assert!(half[0] > 0.7 && half[2] > 0.999, "{projection:?} {half:?}");
        }
        assert_eq!(
            crop(Equirectangular, [-180.0, -90.0, 180.0, 90.0]),
            Some([0.0, 0.0, 1.0, 1.0]),
            "exactly the uncropped image, so that its edges still meet"
        );
        for crossing in [[170.0, 0.0, 190.0, 10.0], [170.0, 0.0, -170.0, 10.0]] {
            assert!(crop_crosses_seam(Equirectangular, crossing));
            assert_eq!(crop(Equirectangular, crossing), None);
        }
        let above = Projection::Orthographic {
            lat0: 0.0,
            lon0: 180.0,
        };
        assert!(crop(above, [170.0, 0.0, 190.0, 10.0]).is_some());
    }

    /// The two halves of an area across 180° are the pixels of the same area drawn whole.
    #[test]
    fn halves_of_a_crossing_crop_join() {
        let w = world();
        let render = |bounds: [f64; 4], width: u32| {
            let crop = crop_from_bounds(Projection::Equirectangular, bounds);
            assert!(crop.is_some());
            let mut rows = Vec::new();
            render_projected(
                &w,
                Layer::Elevation,
                Projection::Equirectangular,
                width,
                20,
                crop,
                |_, r| {
                    rows.extend_from_slice(r);
                    Ok(())
                },
            )
            .expect("render");
            rows
        };
        let (west, east) = (
            render([170.0, 0.0, 180.0, 20.0], 10),
            render([-180.0, 0.0, -170.0, 20.0], 10),
        );
        let mut sampler = Sampler::new(&w);
        for py in 0..20usize {
            for px in 0..20usize {
                let (lat, lon) = (19.5 - py as f64, 170.5 + px as f64);
                let want = sampler.pixel(Layer::Elevation, math::from_lat_lon(lat, lon));
                let half = if px < 10 { &west } else { &east };
                let at = (py * 10 + px % 10) * 4;
                for c in 0..4 {
                    assert!(half[at + c].abs_diff(want[c]) <= 1, "{lat} {lon}");
                }
            }
        }
    }

    fn tallied() -> usize {
        TALLIED.with(|t| t.get())
    }

    /// The detail report is counted while the rows render: when the export reports 100%
    /// every row is already counted, and the report agrees with a count made afterwards.
    #[test]
    fn detail_reports_are_counted_while_rows_render() {
        let w = world();
        let req = request(&w, 200, 1.0);
        let out = crate::Output::memory();
        let at_full = std::cell::Cell::new(None);
        let start = tallied();
        crate::run_export_to(&w, &req, &out, &|f| {
            if f >= 1.0 && at_full.get().is_none() {
                at_full.set(Some(tallied() - start));
            }
        })
        .expect("export");
        assert_eq!(
            at_full.get(),
            Some(200),
            "rows counted when progress reached 100%"
        );
        assert_eq!(
            tallied() - start,
            200,
            "rows counted again after the export"
        );
        let meta: serde_json::Value = out
            .take_files()
            .into_iter()
            .find(|(name, _)| name.ends_with(".json"))
            .map(|(_, bytes)| serde_json::from_slice(&bytes).expect("json"))
            .expect("metadata");
        let mut spec = RasterSpec::new(Projection::Equirectangular, 200, 200).with_crop(
            crop_from_bounds(Projection::Equirectangular, bounds(&w, 1.0)),
        );
        spec.enable_detail(&w);
        let fresh = spec.report_detail(&w).expect("report");
        assert_eq!(meta["detailErosionKm"], serde_json::json!(fresh.km));
    }

    /// Cancelling a detail-erosion export stops the counting with the rows: cancelled at
    /// its first progress report, it ends within a chunk, without counting the other 7.
    #[test]
    fn cancelling_stops_the_detail_count() {
        let w = world();
        let req = request(&w, 640, 3.0);
        let out = crate::Output::memory();
        let flag = std::sync::Arc::new(AtomicBool::new(false));
        let start = tallied();
        let result = crate::with_cancel(&flag, || {
            crate::run_export_to(&w, &req, &out, &|f| {
                if f > 0.0 {
                    flag.store(true, Ordering::Relaxed);
                }
            })
        });
        let error = result.expect_err("cancelled");
        assert!(
            error.to_string().contains(crate::output::CANCELLED),
            "{error}"
        );
        let counted = tallied() - start;
        assert!(
            counted <= 3 * CHUNK_ROWS as usize,
            "{counted} rows counted: the count went on after the cancel"
        );
    }
}
