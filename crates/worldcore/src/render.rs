//! Raster rendering of world layers: XYZ map tiles and full-planet rasters (SPEC §7.4, §8).
//!
//! Every pixel is a pure function of `(world, layer, position)`, so tiles at different zoom
//! levels agree and exports are reproducible. Continuous fields are interpolated
//! barycentrically on the Delaunay mesh; categorical fields use the nearest cell.

use rayon::prelude::*;

use crate::math::{self, Vec3};
use crate::palette;
use crate::tile::{self, TileGrid};
use crate::world::World;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Month {
    Annual,
    M(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Test,
    /// Hypsometric tint with bathymetry.
    Elevation,
    /// Banded elevation steps (`step` metres per band).
    ElevationSteps(u32),
    /// Terrarium-encoded DEM, land only (sea floor clamped to 0) for 3D terrain.
    Dem,
    /// Terrarium-encoded DEM including bathymetry (hillshade).
    DemBathy,
    Plates,
    Crust,
    CrustAge,
    Temperature(Month),
    Precipitation(Month),
    Insolation(Month),
    Biome,
    Koppen,
    Satellite,
    Npp,
    Soil,
    Aridity,
    Ice,
    Population,
    Regions,
    /// Past population density as a heat map at a time (decades before present, i.e. kyr BP
    /// × 100), from the nearest recorded density snapshot (chronicle era snapshots).
    PopulationAt(u32),
    /// Paleogeography overlay at a time (decades BP): land exposed by the lower sea level of
    /// that time and the ice cover of that time; transparent elsewhere.
    Paleo(u32),
}

impl Layer {
    /// Layers whose pixels depend on the detailed land elevation (and so change with
    /// detail erosion).
    pub fn uses_elevation(self) -> bool {
        matches!(
            self,
            Self::Elevation
                | Self::ElevationSteps(_)
                | Self::Dem
                | Self::DemBathy
                | Self::Satellite
        )
    }

    /// Parses layer ids such as `elevation`, `temperature:annual`, `precipitation:6`, `steps:500`.
    pub fn parse(s: &str) -> Option<Self> {
        let (name, arg) = s.split_once(':').map_or((s, None), |(a, b)| (a, Some(b)));
        let month = || match arg {
            None | Some("annual") => Some(Month::Annual),
            Some(m) => m.parse::<u8>().ok().filter(|m| *m < 12).map(Month::M),
        };
        Some(match name {
            "test" => Self::Test,
            "elevation" => Self::Elevation,
            "steps" => {
                Self::ElevationSteps(arg.and_then(|a| a.parse().ok()).unwrap_or(500).max(10))
            }
            "dem" => Self::Dem,
            "dem-bathy" => Self::DemBathy,
            "plates" => Self::Plates,
            "crust" => Self::Crust,
            "crust-age" => Self::CrustAge,
            "temperature" => Self::Temperature(month()?),
            "precipitation" => Self::Precipitation(month()?),
            "insolation" => Self::Insolation(month()?),
            "biome" => Self::Biome,
            "koppen" => Self::Koppen,
            "satellite" => Self::Satellite,
            "npp" => Self::Npp,
            "soil" => Self::Soil,
            "aridity" => Self::Aridity,
            "ice" => Self::Ice,
            "population" => Self::Population,
            "regions" => Self::Regions,
            "population-at" => Self::PopulationAt(decades(arg?)?),
            "paleo" => Self::Paleo(decades(arg?)?),
            _ => return None,
        })
    }
}

/// Parses a time in kyr BP into decades (`"12.5"` → 1250).
fn decades(s: &str) -> Option<u32> {
    let k: f64 = s.parse().ok()?;
    (k.is_finite() && k >= 0.0).then(|| (k * 100.0).round().min(1e8) as u32)
}

/// Nearest density snapshot (quantised) to `kyr_bp`: the 500-year snapshots when kept
/// (High+), else the era-end snapshots of the chronicle; `None` at the present.
pub fn density_snapshot_at(p: &crate::population::People, kyr_bp: f32) -> Option<&[u8]> {
    fn pick(v: &[crate::population::DensitySnapshot], kyr_bp: f32) -> Option<&[u8]> {
        v.iter()
            .min_by(|a, b| {
                (a.kyr_bp - kyr_bp)
                    .abs()
                    .total_cmp(&(b.kyr_bp - kyr_bp).abs())
            })
            .map(|s| s.density.as_slice())
    }
    if kyr_bp <= 0.05 {
        return None; // the present: use `People::density`
    }
    pick(&p.snapshots, kyr_bp).or_else(|| p.eras.as_ref().and_then(|e| pick(&e.density, kyr_bp)))
}

/// Colour scale of a heat map: the rank of each density among the populated cells of the
/// snapshot (an equalised log scale), so the colours spread over the land whether it holds
/// a few thousand people or billions.
#[derive(Clone, Debug)]
pub struct HeatScale {
    /// Fraction of populated cells at or below each quantised density.
    cdf: Box<[f32; 256]>,
}

impl HeatScale {
    fn from_quantised(q: impl Iterator<Item = u8>) -> Self {
        let mut hist = [0u32; 256];
        for v in q {
            hist[usize::from(v)] += 1;
        }
        let total: u32 = hist[1..].iter().sum();
        let mut cdf = Box::new([0.0f32; 256]);
        let mut acc = 0u32;
        for i in 1..256 {
            acc += hist[i];
            cdf[i] = if total == 0 {
                // No people: a fixed log scale (0.001 … 100 000 /km²).
                (i as f32 - 1.0) / 254.0
            } else {
                // Mid-rank, so the sparsest populated cells are not invisible.
                (f64::from(acc) - f64::from(hist[i]) * 0.5) as f32 / total as f32
            };
        }
        HeatScale { cdf }
    }

    /// The scale of the `population-at:<dec>` snapshot (the present density when `dec` is 0).
    pub fn of(pe: &crate::population::People, dec: u32) -> Self {
        match density_snapshot_at(pe, dec as f32 / 100.0) {
            Some(q) => Self::from_quantised(q.iter().copied()),
            None => {
                Self::from_quantised(pe.density.iter().map(|&d| crate::population::quantize(d)))
            }
        }
    }

    /// The scale of the cells inside `[lat_min, lon_min, lat_max, lon_max]` (`lon_max` may
    /// exceed 180 across the antimeridian), so a regional map shows its own gradient rather
    /// than one colour where the whole region is among the world's densest lands. Falls back
    /// to the whole world when the box holds few populated cells.
    pub fn of_area(
        world: &World,
        pe: &crate::population::People,
        dec: u32,
        bbox: [f32; 4],
    ) -> Self {
        let present: Vec<u8>;
        let q: &[u8] = match density_snapshot_at(pe, dec as f32 / 100.0) {
            Some(q) => q,
            None => {
                present = pe
                    .density
                    .iter()
                    .map(|&d| crate::population::quantize(d))
                    .collect();
                &present
            }
        };
        let inside = |c: usize| {
            let (lat, lon) = math::to_lat_lon(world.mesh.points[c]);
            let (lat, mut lon) = (lat as f32, lon as f32);
            if lon < bbox[1] {
                lon += 360.0;
            }
            (bbox[0]..=bbox[2]).contains(&lat) && (bbox[1]..=bbox[3]).contains(&lon)
        };
        let cells: Vec<u8> = (0..q.len().min(world.mesh.len()))
            .filter(|&c| q[c] > 0 && inside(c))
            .map(|c| q[c])
            .collect();
        if cells.len() < 50 {
            Self::from_quantised(q.iter().copied())
        } else {
            Self::from_quantised(cells.into_iter())
        }
    }

    /// Colour of a density (people/km²), transparent when empty.
    pub fn color(&self, d: f32) -> [u8; 4] {
        let q = crate::population::quantize(d);
        if q == 0 {
            return TRANSPARENT;
        }
        let v = self.cdf[usize::from(q)].clamp(0.0, 1.0);
        let c = palette::HEAT.at(v);
        [c[0], c[1], c[2], (80.0 + 150.0 * v) as u8]
    }
}

/// Per-sampler cache of the snapshot and colour scale used by `population-at`.
struct HeatCache<'w> {
    dec: u32,
    snap: Option<&'w [u8]>,
    scale: HeatScale,
}

const TRANSPARENT: [u8; 4] = [0, 0, 0, 0];

/// Render/export-time source of detail-eroded heights (see `crate::detail_view`).
///
/// `eroded` returns the eroded height at `p`, or `None` when it is not available (yet);
/// the sampler then keeps its plain procedural detail. Implementations must be pure for a
/// given set of solved patches, so a pixel never depends on request order once its
/// patches exist.
pub trait ElevationDetail: Sync {
    fn eroded(&self, world: &World, p: Vec3) -> Option<f32>;
}

/// Coarse local relief (m) below which detail erosion is not used, and above which it is
/// used in full (smooth ramp in between). Flat land keeps the cheaper noise detail.
pub const DETAIL_RELIEF_M: (f64, f64) = (350.0, 650.0);

/// Coarse elevation (m) below which detail erosion is not used, and above which it is used
/// in full (smooth ramp in between): coasts and the sea keep their plain surface.
pub const DETAIL_BASE_M: (f64, f64) = (50.0, 250.0);

/// The detail-erosion gate: how much of the eroded surface a point gets (0–1), from its
/// plain detailed elevation `e`, its coarse elevation `base` and coarse relief (all m).
/// Rendering, region planning and export reports all use this one function.
pub fn detail_gate(e: f32, base: f32, relief: f64) -> f64 {
    if e <= 0.0 || f64::from(base) < DETAIL_BASE_M.0 {
        return 0.0;
    }
    math::smoothstep(DETAIL_RELIEF_M.0, DETAIL_RELIEF_M.1, relief)
        * math::smoothstep(DETAIL_BASE_M.0, DETAIL_BASE_M.1, f64::from(base))
}

/// Whether [`detail_gate`] can be above 0 anywhere a coarse surface reaches at most
/// `max_base` elevation and `max_relief` relief (m): the gate's bound for inputs that are
/// interpolated between mesh cells (an interpolated value never exceeds its largest corner).
pub fn detail_gate_possible(max_base: f32, max_relief: f32) -> bool {
    f64::from(max_relief) > DETAIL_RELIEF_M.0 && f64::from(max_base) > DETAIL_BASE_M.0
}

/// [`detail_gate`] at `p`, from a fresh sampler (planning and reports).
pub fn detail_gate_at(world: &World, p: Vec3) -> f64 {
    Sampler::new(world).detail_gate(p)
}

/// Per-pixel sampler with a coherent cell hint.
pub struct Sampler<'w> {
    pub world: &'w World,
    hint: Option<u32>,
    detail: Option<&'w dyn ElevationDetail>,
    heat: Option<HeatCache<'w>>,
}

impl<'w> Sampler<'w> {
    /// Presets the heat-map colour scale of `population-at:<dec>`, for renderers that split
    /// one picture over several samplers (see [`HeatScale::of`]).
    pub fn set_heat_scale(&mut self, dec: u32, scale: HeatScale) {
        let snap = self
            .world
            .people
            .as_ref()
            .and_then(|pe| density_snapshot_at(pe, dec as f32 / 100.0));
        self.heat = Some(HeatCache { dec, snap, scale });
    }

    pub fn new(world: &'w World) -> Self {
        Self {
            world,
            hint: None,
            detail: None,
            heat: None,
        }
    }

    /// A sampler whose land elevation (and everything derived from it: hillshade, DEM,
    /// satellite shading) uses detail-eroded heights where coarse relief is notable.
    pub fn with_detail(world: &'w World, detail: Option<&'w dyn ElevationDetail>) -> Self {
        Self {
            world,
            hint: None,
            detail,
            heat: None,
        }
    }

    fn locate(&mut self, p: Vec3) -> ([u32; 3], [f64; 3], u32) {
        let r = self.world.mesh.locate(p, self.hint);
        self.hint = Some(r.2);
        r
    }

    fn interp(&self, t: [u32; 3], w: [f64; 3], f: impl Fn(usize) -> f32) -> f32 {
        (f64::from(f(t[0] as usize)) * w[0]
            + f64::from(f(t[1] as usize)) * w[1]
            + f64::from(f(t[2] as usize)) * w[2]) as f32
    }

    /// Elevation with sub-cell procedural detail (deterministic, zoom-independent).
    pub fn elevation(&mut self, p: Vec3) -> f32 {
        let (t, w, c) = self.locate(self.world.coast_warp(p));
        let base = self.interp(t, w, |i| self.world.elevation[i]);
        let e = base + self.world.detail_at(p, c as usize, base);
        match self.detail {
            None => e,
            Some(d) => self.blend_detail(d, p, t, w, base, e),
        }
    }

    /// [`detail_gate`] at `p`: how much of the eroded surface this sampler's elevation
    /// would take there.
    pub fn detail_gate(&mut self, p: Vec3) -> f64 {
        let (t, w, c) = self.locate(self.world.coast_warp(p));
        let base = self.interp(t, w, |i| self.world.elevation[i]);
        let e = base + self.world.detail_at(p, c as usize, base);
        self.gate(t, w, base, e)
    }

    fn gate(&self, t: [u32; 3], w: [f64; 3], base: f32, e: f32) -> f64 {
        if e <= 0.0 || f64::from(base) < DETAIL_BASE_M.0 {
            return 0.0;
        }
        let relief = self.world.relief();
        detail_gate(e, base, f64::from(self.interp(t, w, |i| relief[i])))
    }

    /// Cross-fades the plain detailed elevation `e` towards the eroded surface where the
    /// coarse surface is land with notable relief. Land stays land and sea is untouched,
    /// so coastlines are exactly those of the plain sampler.
    #[cold]
    fn blend_detail(
        &self,
        d: &dyn ElevationDetail,
        p: Vec3,
        t: [u32; 3],
        w: [f64; 3],
        base: f32,
        e: f32,
    ) -> f32 {
        let k = self.gate(t, w, base, e);
        if k <= 0.0 {
            return e;
        }
        match d.eroded(self.world, p) {
            Some(h) => {
                let v = f64::from(e) + k * (f64::from(h) - f64::from(e));
                v.max(1.0) as f32
            }
            None => e,
        }
    }

    /// Elevation for colouring: where the detailed surface is sea, the smooth sea-floor
    /// depth of [`World::sea_depth`] (curved shelf contours instead of triangle edges);
    /// land is [`Sampler::elevation`]. Coastlines match `elevation` exactly.
    pub fn color_elevation(&mut self, p: Vec3) -> f32 {
        let e = self.elevation(p);
        if e >= 0.0 {
            return e;
        }
        let (d, c) = self.world.sea_depth(p, self.hint);
        self.hint = Some(c);
        d
    }

    /// Lambertian hillshade factor at `p` (1 = flat ground; light from the north-west at
    /// 45°), from the detailed surface sampled `step` radians apart. Land only; sea is 1.
    /// `exaggeration` scales slopes (≈ 10–30 suits planet-scale views).
    pub fn hillshade(&mut self, p: Vec3, step: f64, exaggeration: f64) -> f32 {
        let e0 = f64::from(self.elevation(p));
        if e0 < 0.0 {
            return 1.0;
        }
        let (east, north) = math::tangent_basis(p);
        let at = |s: &mut Self, d: Vec3| {
            f64::from(s.elevation(math::normalize(math::add(p, math::scale(d, step))))).max(0.0)
        };
        let (ee, en) = (at(self, east), at(self, north));
        let (ew, es) = (
            at(self, math::scale(east, -1.0)),
            at(self, math::scale(north, -1.0)),
        );
        let run = 2.0 * step * self.world.radius_km() * 1000.0;
        let dzdx = (ee - ew) / run * exaggeration;
        let dzdy = (en - es) / run * exaggeration;
        // Surface normal (-dzdx, -dzdy, 1) against a light from azimuth 315°, altitude 45°.
        let l = [-0.5, 0.5, math::sqrt(0.5)];
        let nl = math::sqrt(dzdx * dzdx + dzdy * dzdy + 1.0);
        let shade = (-dzdx * l[0] - dzdy * l[1] + l[2]) / nl / l[2];
        shade.clamp(0.35, 1.3) as f32
    }

    /// Returns the RGBA colour of `layer` at unit-sphere position `p`.
    pub fn pixel(&mut self, layer: Layer, p: Vec3) -> [u8; 4] {
        let world = self.world;
        let rgb = |c: palette::Rgb| [c[0], c[1], c[2], 255];
        match layer {
            Layer::Test => {
                let (lat, lon) = math::to_lat_lon(p);
                rgb(palette::SEQUENTIAL
                    .at((((lon + 180.0) / 360.0 + (lat + 90.0) / 180.0) * 0.5) as f32))
            }
            Layer::Elevation => rgb(palette::elevation(self.color_elevation(p))),
            Layer::ElevationSteps(step) => {
                let e = self.elevation(p);
                let s = step as f32;
                let banded = if e < 0.0 {
                    -((-e / s).ceil()) * s
                } else {
                    (e / s).floor() * s
                };
                rgb(palette::elevation(
                    banded + if e < 0.0 { s * 0.5 } else { 0.0 },
                ))
            }
            Layer::Dem => terrarium(self.elevation(p).max(0.0)),
            Layer::DemBathy => terrarium(self.elevation(p)),
            Layer::Plates | Layer::Crust | Layer::CrustAge => {
                let Some(g) = &world.geology else {
                    return TRANSPARENT;
                };
                let (_, _, c) = self.locate(p);
                let c = c as usize;
                match layer {
                    Layer::Plates => rgb(palette::categorical(u32::from(g.plate[c]))),
                    Layer::Crust => rgb(crust_color(g.crust[c])),
                    _ => rgb(palette::SEQUENTIAL.at(1.0 - (g.crust_age[c] / 200.0).min(1.0))),
                }
            }
            Layer::Temperature(m) | Layer::Precipitation(m) | Layer::Insolation(m) => {
                let Some(cl) = &world.climate else {
                    return TRANSPARENT;
                };
                if cl.temp.is_empty() {
                    return TRANSPARENT;
                }
                let (t, w, _) = self.locate(p);
                let pick = |arr: &[f32; 12]| match m {
                    Month::Annual => arr.iter().sum::<f32>() / 12.0,
                    Month::M(i) => arr[i as usize],
                };
                match layer {
                    Layer::Temperature(_) => {
                        rgb(palette::TEMPERATURE.at(self.interp(t, w, |i| pick(&cl.temp[i]))))
                    }
                    Layer::Precipitation(_) => {
                        // Monthly values are scaled to an annual-equivalent rate for one colour ramp.
                        let v = self.interp(t, w, |i| pick(&cl.precip[i])) * 12.0;
                        rgb(palette::PRECIP.at(v))
                    }
                    _ => {
                        let v = self.interp(t, w, |i| pick(&cl.insolation[i]));
                        rgb(palette::SEQUENTIAL.at(v / 550.0))
                    }
                }
            }
            Layer::Biome | Layer::Koppen | Layer::Satellite | Layer::Npp | Layer::Soil => {
                let Some(life) = &world.life else {
                    return TRANSPARENT;
                };
                let (t, w, c) = self.locate(p);
                let c = c as usize;
                match layer {
                    Layer::Biome => rgb(crate::biome::biome_color(prevailing(t, w, |i| {
                        life.biome[i]
                    }))),
                    Layer::Koppen => rgb(crate::biome::koppen_color(prevailing(t, w, |i| {
                        life.koppen[i]
                    }))),
                    Layer::Npp => {
                        rgb(palette::SEQUENTIAL.at(self.interp(t, w, |i| life.npp[i]) / 2000.0))
                    }
                    Layer::Soil => rgb(palette::SEQUENTIAL.at(self.interp(t, w, |i| life.soil[i]))),
                    _ => {
                        let e = self.color_elevation(p);
                        // Sub-cell relief shading: one more sample towards the light, in
                        // rugged terrain only (a fixed step keeps tiles zoom-consistent).
                        let along = if e >= 0.0 && crate::biome::wants_detail_shading(world, c) {
                            let step = crate::biome::DETAIL_SHADE_STEP * world.mesh.spacing;
                            let d = crate::biome::light_dir(p);
                            let q = math::normalize(math::add(p, math::scale(d, step)));
                            let e2 = self.elevation(q).max(0.0);
                            let run = step * world.radius_km() * 1000.0;
                            Some(((f64::from(e2) - f64::from(e)) / run) as f32)
                        } else {
                            None
                        };
                        rgb(crate::biome::satellite_color_with(world, p, c, e, along))
                    }
                }
            }
            Layer::Aridity | Layer::Ice => {
                let Some(ep) = &world.epoch else {
                    return TRANSPARENT;
                };
                let (t, w, _) = self.locate(p);
                match layer {
                    Layer::Aridity => {
                        rgb(palette::PRECIP
                            .at(self.interp(t, w, |i| ep.aridity[i]).min(3.0) * 1000.0))
                    }
                    _ => {
                        let v = self.interp(t, w, |i| ep.ice[i].max(ep.sea_ice[i]));
                        if v < 0.05 {
                            TRANSPARENT
                        } else {
                            [235, 245, 255, (v.min(1.0) * 230.0) as u8]
                        }
                    }
                }
            }
            Layer::PopulationAt(dec) => {
                let Some(pe) = &world.people else {
                    return TRANSPARENT;
                };
                if self.heat.as_ref().is_none_or(|h| h.dec != dec) {
                    let snap = density_snapshot_at(pe, dec as f32 / 100.0);
                    let scale = HeatScale::of(pe, dec);
                    self.heat = Some(HeatCache { dec, snap, scale });
                }
                let snap = self.heat.as_ref().and_then(|h| h.snap);
                let present = dec <= 5;
                let (t, w, _) = self.locate(p);
                let d = match snap {
                    Some(q) => self.interp(t, w, |i| crate::population::dequantize(q[i])),
                    None if present => self.interp(t, w, |i| pe.density[i]),
                    None => 0.0,
                };
                self.heat.as_ref().map_or(TRANSPARENT, |h| h.scale.color(d))
            }
            Layer::Paleo(dec) => {
                let kyr = dec as f32 / 100.0;
                let Some(ep) = &world.epoch else {
                    return TRANSPARENT;
                };
                let s = ep.sample_at(kyr);
                let (t, w, _) = self.locate(p);
                let ice = self.interp(t, w, |i| {
                    if ep.ice[i] >= 0.5 || s.glacial_index >= ep.ice_onset[i] {
                        1.0
                    } else {
                        0.0
                    }
                });
                if ice >= 0.5 {
                    return [240, 247, 255, 225];
                }
                let e = self.elevation(p);
                if e < 0.0 && e >= s.sea_level_m {
                    // Exposed shelf: dry land at that time.
                    [196, 184, 138, 215]
                } else {
                    TRANSPARENT
                }
            }
            Layer::Population | Layer::Regions => {
                let Some(pe) = &world.people else {
                    return TRANSPARENT;
                };
                let (t, w, c) = self.locate(p);
                match layer {
                    Layer::Population => {
                        let d = self.interp(t, w, |i| pe.density[i]);
                        if d < 0.01 {
                            return TRANSPARENT;
                        }
                        let v = (math::log10(f64::from(d) + 1.0) / 3.0) as f32; // 0..1000 /km²
                        let c = palette::DENSITY.at(v);
                        [c[0], c[1], c[2], (120.0 + 135.0 * v.min(1.0)) as u8]
                    }
                    _ => {
                        let r = pe.region[c as usize];
                        if r == u16::MAX {
                            TRANSPARENT
                        } else {
                            let c = palette::categorical(u32::from(r));
                            [c[0], c[1], c[2], 150]
                        }
                    }
                }
            }
        }
    }
}

/// The class that covers most of a point between three cells. Its outlines are the lines
/// halfway between cell centers, the ones the vector export draws, instead of the jagged
/// outlines of the cells.
fn prevailing(triangle: [u32; 3], weights: [f64; 3], class: impl Fn(usize) -> u8) -> u8 {
    let classes = triangle.map(|v| class(v as usize));
    let share = |k: usize| -> f64 {
        (0..3)
            .filter(|&j| classes[j] == classes[k])
            .map(|j| weights[j])
            .sum()
    };
    let shares = [share(0), share(1), share(2)];
    let mut best = 0;
    for k in 1..3 {
        if shares[k] > shares[best] {
            best = k;
        }
    }
    classes[best]
}

fn crust_color(t: u8) -> palette::Rgb {
    match t {
        0 => [40, 70, 130],
        1 => [150, 130, 90],
        2 => [170, 60, 50],
        3 => [230, 120, 30],
        4 => [120, 180, 90],
        _ => [110, 90, 70],
    }
}

/// Terrarium DEM encoding: `elev = R*256 + G + B/256 - 32768`.
fn terrarium(e: f32) -> [u8; 4] {
    let v = (f64::from(e) + 32768.0).clamp(0.0, 65535.996);
    let r = (v / 256.0).floor();
    let g = (v - r * 256.0).floor();
    let b = ((v - r * 256.0 - g) * 256.0).floor();
    [r as u8, g as u8, b as u8, 255]
}

/// Inverse of [`terrarium`].
fn terrarium_decode(px: [u8; 4]) -> f64 {
    f64::from(px[0]) * 256.0 + f64::from(px[1]) + f64::from(px[2]) / 256.0 - 32768.0
}

/// Tile rows poleward of this latitude blend toward the pole's mean pixel ([`pole_pixel`]).
const POLE_BLEND_START_DEG: f64 = 80.5;
/// … and are fully the pole pixel from here (the top row of a 64 px tile at z0 is centred at ≈ 84.8°).
const POLE_BLEND_END_DEG: f64 = 84.5;

/// The mean pixel of a polar cap (|lat| ≥ 85.05°, beyond Web Mercator), for colour layers
/// as averaged RGBA, for DEM layers as the terrarium-encoded mean elevation.
///
/// MapLibre's globe closes the caps beyond the last tile row by stretching that row's
/// pixels to the pole, which fans every column out radially. Blending the last rows into
/// one uniform pixel per pole turns the fan into a clean cap of the polar mean (SPEC §7.4).
/// A pure function of (world, layer, pole) on the plain sampler, so every zoom and the
/// detail tiles agree.
pub fn pole_pixel(world: &World, layer: Layer, north: bool) -> [u8; 4] {
    let mut sampler = Sampler::new(world);
    let dem = matches!(layer, Layer::Dem | Layer::DemBathy);
    let (mut acc, mut n) = ([0.0f64; 4], 0.0);
    for &lat in &[85.5, 87.0, 88.5, 89.7] {
        for k in 0..48 {
            let lon = -180.0 + (f64::from(k) + 0.5) * 7.5;
            let lat = if north { lat } else { -lat };
            let px = sampler.pixel(layer, math::from_lat_lon(lat, lon));
            if dem {
                acc[0] += terrarium_decode(px);
            } else {
                for (a, v) in acc.iter_mut().zip(px) {
                    *a += f64::from(v);
                }
            }
            n += 1.0;
        }
    }
    if dem {
        return terrarium((acc[0] / n) as f32);
    }
    acc.map(|a| (a / n).round().clamp(0.0, 255.0) as u8)
}

/// Blends a tile row at `lat` toward the pole pixel (no-op equatorward of the blend band).
fn blend_pole_row(row: &mut [u8], lat: f64, layer: Layer, pole: [u8; 4]) {
    let t = math::smoothstep(POLE_BLEND_START_DEG, POLE_BLEND_END_DEG, lat.abs());
    if t <= 0.0 {
        return;
    }
    if matches!(layer, Layer::Dem | Layer::DemBathy) {
        let pe = terrarium_decode(pole);
        for px in row.as_chunks_mut::<4>().0 {
            let e = terrarium_decode(*px);
            *px = terrarium((e + (pe - e) * t) as f32);
        }
    } else {
        for px in row.as_chunks_mut::<4>().0 {
            for (c, p) in px.iter_mut().zip(pole) {
                let v = f64::from(*c);
                *c = (v + (f64::from(p) - v) * t).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Renders an XYZ Web-Mercator tile as RGBA.
pub fn render_tile(world: &World, layer: Layer, z: u8, x: u32, y: u32, size: u32) -> Vec<u8> {
    render_tile_with(world, layer, z, x, y, size, None)
}

/// [`render_tile`] with an optional detail-erosion height source.
pub fn render_tile_with(
    world: &World,
    layer: Layer,
    z: u8,
    x: u32,
    y: u32,
    size: u32,
    detail: Option<&dyn ElevationDetail>,
) -> Vec<u8> {
    render_grid_tile(world, TileGrid::Globe, layer, z, x, y, size, detail)
}

/// [`render_tile_with`] for a tile of any grid.
#[allow(clippy::too_many_arguments)]
pub fn render_grid_tile(
    world: &World,
    grid: TileGrid,
    layer: Layer,
    z: u8,
    x: u32,
    y: u32,
    size: u32,
    detail: Option<&dyn ElevationDetail>,
) -> Vec<u8> {
    if grid == TileGrid::Equirectangular {
        return render_equirect_tile(world, layer, z, x, y, size, detail);
    }
    let s = f64::from(size);
    // Pole caps (see `pole_pixel`): only tiles reaching into the blend band pay for it.
    let (north_edge, south_edge) = (
        tile::tile_y_to_lat(f64::from(y), z),
        tile::tile_y_to_lat(f64::from(y) + 1.0, z),
    );
    let blend = grid == TileGrid::Globe;
    let north =
        (blend && north_edge > POLE_BLEND_START_DEG).then(|| pole_pixel(world, layer, true));
    let south =
        (blend && south_edge < -POLE_BLEND_START_DEG).then(|| pole_pixel(world, layer, false));
    let rows: Vec<Vec<u8>> = (0..size)
        .into_par_iter()
        .map(|py| {
            let mut sampler = Sampler::with_detail(world, detail);
            let lat = tile::tile_y_to_lat(f64::from(y) + (f64::from(py) + 0.5) / s, z);
            let mut row = Vec::with_capacity(size as usize * 4);
            for px in 0..size {
                let lon = tile::tile_x_to_lon(f64::from(x) + (f64::from(px) + 0.5) / s, z);
                row.extend_from_slice(&sampler.pixel(layer, math::from_lat_lon(lat, lon)));
            }
            if let Some(p) = if lat > 0.0 { north } else { south } {
                blend_pole_row(&mut row, lat, layer, p);
            }
            row
        })
        .collect();
    rows.concat()
}

/// Tile of [`TileGrid::Equirectangular`]: real pixels up to the poles, DEM heights scaled by
/// [`TileGrid::dem_scale`].
fn render_equirect_tile(
    world: &World,
    layer: Layer,
    z: u8,
    x: u32,
    y: u32,
    size: u32,
    detail: Option<&dyn ElevationDetail>,
) -> Vec<u8> {
    let grid = TileGrid::Equirectangular;
    let dem = matches!(layer, Layer::Dem | Layer::DemBathy);
    let s = f64::from(size);
    let rows: Vec<Vec<u8>> = (0..size)
        .into_par_iter()
        .map(|py| {
            let mut sampler = Sampler::with_detail(world, detail);
            let lat = grid.row_lat(f64::from(y) + (f64::from(py) + 0.5) / s, z);
            let scale = grid.dem_scale(lat);
            let mut row = Vec::with_capacity(size as usize * 4);
            for px in 0..size {
                let lon = tile::tile_x_to_lon(f64::from(x) + (f64::from(px) + 0.5) / s, z);
                let p = math::from_lat_lon(lat, lon);
                let mut pixel = sampler.pixel(layer, p);
                if dem {
                    pixel = terrarium((terrarium_decode(pixel) * scale) as f32);
                }
                row.extend_from_slice(&pixel);
            }
            row
        })
        .collect();
    rows.concat()
}

/// Renders rows `[y0, y1)` of an equirectangular raster of `w × h` as RGBA.
pub fn render_equirect_rows(
    world: &World,
    layer: Layer,
    w: u32,
    h: u32,
    y0: u32,
    y1: u32,
) -> Vec<u8> {
    let rows: Vec<Vec<u8>> = (y0..y1)
        .into_par_iter()
        .map(|py| {
            let mut sampler = Sampler::new(world);
            let lat = 90.0 - (f64::from(py) + 0.5) * 180.0 / f64::from(h);
            let mut row = Vec::with_capacity(w as usize * 4);
            for px in 0..w {
                let lon = (f64::from(px) + 0.5) * 360.0 / f64::from(w) - 180.0;
                row.extend_from_slice(&sampler.pixel(layer, math::from_lat_lon(lat, lon)));
            }
            row
        })
        .collect();
    rows.concat()
}

#[cfg(test)]
mod pole_tests {
    use super::*;
    use crate::config::{Quality, WorldConfig};

    #[test]
    fn the_class_with_the_larger_share_prevails() {
        let classes = [7u8, 9, 9];
        let at = |weights| prevailing([0, 1, 2], weights, |v| classes[v]);
        assert_eq!(at([0.6, 0.2, 0.2]), 7);
        assert_eq!(at([0.45, 0.3, 0.25]), 9);
    }

    /// Equirectangular tiles are the pixels of the equirectangular raster (no pole blending),
    /// and their DEM heights carry the row's scale.
    #[test]
    fn equirectangular_tiles_match_the_equirectangular_raster() {
        let cfg = WorldConfig {
            quality: Quality::Draft,
            ..Default::default()
        };
        let h = crate::history::History::new(&cfg);
        let w = h.finish_terrain(0, 0.0, &cfg);
        let grid = TileGrid::Equirectangular;
        // z2: 4 × 64 px across, rows 1 and 2 hold the world (128 px).
        let raster = render_equirect_rows(&w, Layer::Elevation, 256, 128, 0, 128);
        for y in [1u32, 2] {
            for x in 0..4u32 {
                let t = render_grid_tile(&w, grid, Layer::Elevation, 2, x, y, 64, None);
                for py in 0..64usize {
                    let at = (((y as usize - 1) * 64 + py) * 256 + x as usize * 64) * 4;
                    assert_eq!(t[py * 256..(py + 1) * 256], raster[at..at + 256]);
                }
            }
        }
        let dem = render_grid_tile(&w, grid, Layer::DemBathy, 2, 1, 1, 64, None);
        let lat = grid.row_lat(1.0 + 0.5 / 64.0, 2);
        let lon = tile::tile_x_to_lon(1.0 + 0.5 / 64.0, 2);
        let e = Sampler::new(&w).pixel(Layer::DemBathy, math::from_lat_lon(lat, lon));
        let want = terrarium_decode(e) / math::cosh(lat.to_radians());
        let got = terrarium_decode([dem[0], dem[1], dem[2], dem[3]]);
        assert!((got - want).abs() < 0.01, "{got} {want}");
    }

    /// The last tile row toward each pole is one uniform pixel at every zoom, so MapLibre's
    /// globe pole caps (that row stretched to the pole) render as a clean disc.
    #[test]
    fn edge_rows_are_uniform_pole_pixel() {
        let cfg = WorldConfig {
            quality: Quality::Draft,
            ..Default::default()
        };
        let h = crate::history::History::new(&cfg);
        let w = h.finish_terrain(0, 0.0, &cfg);
        for layer in [Layer::Elevation, Layer::DemBathy, Layer::Plates] {
            for z in 0..=3u8 {
                let n = 1u32 << z;
                for (y, north) in [(0, true), (n - 1, false)] {
                    let pole = pole_pixel(&w, layer, north);
                    for x in 0..n {
                        let t = render_tile(&w, layer, z, x, y, 64);
                        let row = if north { 0 } else { 63 };
                        let r = &t[row * 64 * 4..(row + 1) * 64 * 4];
                        for px in r.chunks(4) {
                            assert_eq!(px, pole, "{layer:?} z{z} x{x} y{y}");
                        }
                    }
                }
            }
        }
        // The 2D map's tiles have no caps: real pixels up to the edge, equal elsewhere.
        let flat = render_grid_tile(&w, TileGrid::Mercator, Layer::Elevation, 1, 0, 0, 64, None);
        let globe = render_tile(&w, Layer::Elevation, 1, 0, 0, 64);
        let mut s = Sampler::new(&w);
        for py in 0..64usize {
            let lat = tile::tile_y_to_lat((py as f64 + 0.5) / 64.0, 1);
            let row = py * 256..(py + 1) * 256;
            for px in 0..64usize {
                let p = math::from_lat_lon(lat, tile::tile_x_to_lon((px as f64 + 0.5) / 64.0, 1));
                assert_eq!(
                    flat[row.clone()][px * 4..px * 4 + 4],
                    s.pixel(Layer::Elevation, p)
                );
            }
            if lat < POLE_BLEND_START_DEG {
                assert_eq!(flat[row.clone()], globe[row]);
            }
        }
        assert_ne!(flat, globe);
        // Equatorial tiles are untouched by the blend.
        let a = render_tile(&w, Layer::Elevation, 2, 1, 1, 32);
        let mut s = Sampler::new(&w);
        let lat = tile::tile_y_to_lat(1.0 + 0.5 / 32.0, 2);
        let lon = tile::tile_x_to_lon(1.0 + 0.5 / 32.0, 2);
        assert_eq!(
            &a[..4],
            s.pixel(Layer::Elevation, math::from_lat_lon(lat, lon))
        );
    }
}
