//! Raster rendering of world layers: XYZ map tiles and full-planet rasters (SPEC §7.4, §8).
//!
//! Every pixel is a pure function of `(world, layer, position)`, so tiles at different zoom
//! levels agree and exports are reproducible. Continuous fields are interpolated
//! barycentrically on the Delaunay mesh; categorical fields use the nearest cell.

use rayon::prelude::*;

use crate::math::{self, Vec3};
use crate::palette;
use crate::tile;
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
}

impl Layer {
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
            _ => return None,
        })
    }
}

const TRANSPARENT: [u8; 4] = [0, 0, 0, 0];

/// Per-pixel sampler with a coherent cell hint.
pub struct Sampler<'w> {
    pub world: &'w World,
    hint: Option<u32>,
}

impl<'w> Sampler<'w> {
    pub fn new(world: &'w World) -> Self {
        Self { world, hint: None }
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
        base + self.world.detail_at(p, c as usize, base)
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
                    Layer::Biome => rgb(crate::biome::biome_color(life.biome[c])),
                    Layer::Koppen => rgb(crate::biome::koppen_color(life.koppen[c])),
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

/// Renders an XYZ Web-Mercator tile as RGBA.
pub fn render_tile(world: &World, layer: Layer, z: u8, x: u32, y: u32, size: u32) -> Vec<u8> {
    let s = f64::from(size);
    let rows: Vec<Vec<u8>> = (0..size)
        .into_par_iter()
        .map(|py| {
            let mut sampler = Sampler::new(world);
            let lat = tile::tile_y_to_lat(f64::from(y) + (f64::from(py) + 0.5) / s, z);
            let mut row = Vec::with_capacity(size as usize * 4);
            for px in 0..size {
                let lon = tile::tile_x_to_lon(f64::from(x) + (f64::from(px) + 0.5) / s, z);
                row.extend_from_slice(&sampler.pixel(layer, math::from_lat_lon(lat, lon)));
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
