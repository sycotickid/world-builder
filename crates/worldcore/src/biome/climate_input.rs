//! Climate inputs shared by the life stages (biomes, recent epoch).
//!
//! Uses `world.climate` when present. Otherwise a cheap, latitude-based fallback climate is
//! synthesised so biomes and the recent epoch still work on partial worlds (previews,
//! tests, or pipelines where the climate stage has not run).

use std::borrow::Cow;

use rayon::prelude::*;

use crate::climate::Climate;
use crate::graph;
use crate::math::{self, Vec3};
use crate::noise;
use crate::rng::Key;
use crate::world::World;

/// Days per month (non-leap year).
pub const MONTH_DAYS: [f32; 12] = [
    31.0, 28.0, 31.0, 30.0, 31.0, 30.0, 31.0, 31.0, 30.0, 31.0, 30.0, 31.0,
];

/// Environmental lapse rate used for elevation corrections (°C per metre).
pub const LAPSE: f32 = 0.0065;

/// The world's climate if it is complete, else the latitude-based fallback.
pub fn climate_for(world: &World) -> Cow<'_, Climate> {
    match &world.climate {
        Some(c) if c.temp.len() == world.mesh.len() && c.precip.len() == world.mesh.len() => {
            Cow::Borrowed(c)
        }
        _ => Cow::Owned(fallback_climate(world)),
    }
}

/// Latitude in degrees of a unit vector (z = north).
#[inline]
pub fn lat_deg(p: Vec3) -> f64 {
    math::asin(p[2].clamp(-1.0, 1.0)).to_degrees()
}

/// Distance (km) from each land cell to the nearest ocean cell (0 for ocean, capped at
/// `cap_km` when unreachable or far inland).
pub fn coast_distance_km(world: &World, cap_km: f64) -> Vec<f32> {
    let n = world.mesh.len();
    let r = world.radius_km();
    let ocean: Vec<usize> = (0..n).filter(|&c| !world.is_land(c)).collect();
    if ocean.is_empty() {
        return vec![cap_km as f32; n];
    }
    graph::distance_field(&world.mesh, ocean, |c| world.is_land(c), cap_km / r)
        .into_iter()
        .map(|d| ((f64::from(d) * r).min(cap_km)) as f32)
        .collect()
}

/// Zonal-mean annual precipitation profile (mm/yr) at an (effective) latitude: wet ITCZ,
/// dry subtropical highs, mid-latitude storm tracks, dry poles.
fn precip_profile(lat: f64) -> f64 {
    let a = lat.abs();
    2400.0 * math::exp(-(lat / 10.0) * (lat / 10.0))
        + 1000.0 * math::exp(-((a - 52.0) / 12.0) * ((a - 52.0) / 12.0))
        + 110.0
}

/// Cheap latitude-based climate: zonal temperature with lapse rate and continentality,
/// seasonally migrating precipitation belts (monsoons, Mediterranean summers), zonal
/// winds, plus low-frequency noise. Deterministic in the world seed.
pub fn fallback_climate(world: &World) -> Climate {
    let mesh = &world.mesh;
    let n = mesh.len();
    let coast = coast_distance_km(world, 4000.0);
    let key = Key::from_seed(&world.config.seed).derive("fallback-climate");
    let (st, sp) = (key.derive("temp").0, key.derive("precip").0);
    let tilt = crate::config::obliquity_from_tilt(world.config.planet.axial_tilt_deg).min(60.0);
    let season_k = tilt / 23.44;
    let shift = (8.0 * season_k).min(20.0);

    type Row = ([f32; 12], [f32; 12], [[f32; 2]; 12]);
    let rows: Vec<Row> = (0..n)
        .into_par_iter()
        .map(|c| {
            let p = mesh.points[c];
            let lat = lat_deg(p);
            let alat = lat.abs();
            let elev = f64::from(world.elevation[c]);
            let land = elev >= 0.0;
            let d = f64::from(coast[c]);
            let cont = if land {
                1.0 - math::exp(-d / 800.0)
            } else {
                0.0
            };
            let a = alat / 90.0;
            let t_ann = 27.0
                - 38.0 * a * a
                - 15.0 * a * a * a * a
                - if land { f64::from(LAPSE) * elev } else { 0.0 }
                + 1.5 * noise::fbm(st, math::scale(p, 3.0), 3, 2.0, 0.5);
            let amp = (1.5 + 17.0 * math::sin(alat.to_radians())) * (0.3 + 0.7 * cont) * season_k;
            let hemi = if lat >= 0.0 { 1.0 } else { -1.0 };
            let pmult = math::exp(0.45 * noise::fbm(sp, math::scale(p, 2.5), 4, 2.0, 0.5));
            let pcont = if land {
                0.45 + 0.55 * math::exp(-d / 1200.0)
            } else {
                1.0
            };
            let orog = if land {
                1.0 + 0.3 * math::smoothstep(300.0, 2500.0, elev)
            } else {
                1.0
            };
            // Zonal wind: trades, westerlies, polar easterlies.
            let u = -7.0 * math::cos(4.0 * lat.to_radians());
            let mut temp = [0f32; 12];
            let mut precip = [0f32; 12];
            let mut wind = [[0f32; 2]; 12];
            for m in 0..12 {
                // +1 in July, -1 in January.
                let s = math::cos(math::TAU * (m as f64 - 6.0) / 12.0);
                temp[m] = (t_ann + amp * hemi * s) as f32;
                let lat_eff = lat - shift * s;
                precip[m] = (precip_profile(lat_eff) / 12.0 * pcont * pmult * orog) as f32;
                wind[m] = [u as f32, 0.0];
            }
            (temp, precip, wind)
        })
        .collect();

    let mut temp = Vec::with_capacity(n);
    let mut precip = Vec::with_capacity(n);
    let mut wind = Vec::with_capacity(n);
    let (mut sum, mut area) = (0.0f64, 0.0f64);
    for (c, (t, p, w)) in rows.into_iter().enumerate() {
        let ta: f32 = t.iter().sum::<f32>() / 12.0;
        sum += f64::from(ta) * mesh.area[c];
        area += mesh.area[c];
        temp.push(t);
        precip.push(p);
        wind.push(w);
    }
    Climate {
        temp,
        precip,
        wind,
        current: vec![[0.0; 2]; n],
        insolation: vec![[0.0; 12]; n],
        jets: Vec::new(),
        global_mean_c: if area > 0.0 { (sum / area) as f32 } else { 0.0 },
        ..Default::default()
    }
}

/// Monthly Thornthwaite potential evapotranspiration (mm/month), with day-length and
/// month-length correction. Above 26.5 °C the Willmott et al. (1985) extension is used,
/// held at its maximum (37.5 °C, ≈ 188 mm/month before corrections) for hotter months: the
/// quadratic turns down and reaches 0 near 58 °C, which would make hot worlds look humid.
/// `tilt_deg` is the planet's axial tilt (any value; folded to its obliquity) and day length
/// uses the exact solar declination `asin(sin ε · sin λ)`. Biomes and the hydrology water
/// balance share this one implementation.
pub fn pet_thornthwaite(t: &[f32; 12], lat_deg: f64, tilt_deg: f64) -> [f32; 12] {
    let t64: [f64; 12] = std::array::from_fn(|m| f64::from(t[m]));
    let pet = pet_thornthwaite_f64(&t64, lat_deg, tilt_deg);
    std::array::from_fn(|m| pet[m] as f32)
}

/// [`pet_thornthwaite`] on f64 monthly temperatures (°C), returning f64 mm/month.
pub fn pet_thornthwaite_f64(t: &[f64; 12], lat_deg: f64, tilt_deg: f64) -> [f64; 12] {
    let mut heat = 0.0f64;
    for &tm in t {
        if tm > 0.0 {
            heat += math::pow(tm / 5.0, 1.514);
        }
    }
    let mut out = [0f64; 12];
    if heat <= 0.0 {
        return out;
    }
    let a = 6.75e-7 * heat * heat * heat - 7.71e-5 * heat * heat + 1.792e-2 * heat + 0.49239;
    let phi = lat_deg.clamp(-89.5, 89.5).to_radians();
    let tan_phi = math::tan(phi);
    let sin_obl = math::sin(crate::config::obliquity_from_tilt(tilt_deg).to_radians());
    for m in 0..12 {
        let tm = t[m];
        if tm <= 0.0 {
            continue;
        }
        let base = if tm >= 26.5 {
            let th = tm.min(37.5);
            -415.85 + 32.24 * th - 0.43 * th * th
        } else {
            16.0 * math::pow(10.0 * tm / heat, a)
        };
        let doy = 15.0 + 30.42 * m as f64;
        let decl = math::asin(sin_obl * math::sin(math::TAU * (doy - 80.0) / 365.0));
        let cos_w = (-tan_phi * math::tan(decl)).clamp(-1.0, 1.0);
        let day_h = 24.0 * math::acos(cos_w) / math::PI;
        out[m] = base.max(0.0) * (day_h / 12.0) * (f64::from(MONTH_DAYS[m]) / 30.0);
    }
    out
}

/// Summary statistics of a monthly climate used by the classifiers.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClimateStats {
    pub t_ann: f32,
    pub p_ann: f32,
    pub t_min: f32,
    pub t_max: f32,
    /// Months with mean T ≥ 10 °C.
    pub warm_months: u8,
    /// Months with P < 60 mm.
    pub dry_months: u8,
    pub pet_ann: f32,
    /// Aridity index P/PET (capped at 10).
    pub ai: f32,
    /// Köppen "s" criterion (dry summer).
    pub summer_dry: bool,
}

/// Whether month `m` (0 = January) is in the local summer half-year (Apr–Sep in the north).
#[inline]
pub fn is_summer(m: usize, northern: bool) -> bool {
    (3..=8).contains(&m) == northern
}

pub fn stats(t: &[f32; 12], p: &[f32; 12], lat_deg: f64, tilt_deg: f64) -> ClimateStats {
    let pet = pet_thornthwaite(t, lat_deg, tilt_deg);
    let pet_ann: f32 = pet.iter().sum();
    let p_ann: f32 = p.iter().sum();
    let northern = lat_deg >= 0.0;
    let (mut ps_min, mut pw_min, mut pw_max) = (f32::INFINITY, f32::INFINITY, 0f32);
    for (m, &pm) in p.iter().enumerate() {
        if is_summer(m, northern) {
            ps_min = ps_min.min(pm);
        } else {
            pw_min = pw_min.min(pm);
            pw_max = pw_max.max(pm);
        }
    }
    ClimateStats {
        t_ann: t.iter().sum::<f32>() / 12.0,
        p_ann,
        t_min: t.iter().copied().fold(f32::INFINITY, f32::min),
        t_max: t.iter().copied().fold(f32::NEG_INFINITY, f32::max),
        warm_months: t.iter().filter(|&&x| x >= 10.0).count() as u8,
        dry_months: p.iter().filter(|&&x| x < 60.0).count() as u8,
        pet_ann,
        ai: aridity_index(p_ann, pet_ann),
        // Kottek et al. (2006): the summer must also be drier than the winter, so a
        // monsoon whose rains run late into autumn is not mistaken for a dry summer.
        summer_dry: ps_min < 40.0 && ps_min < pw_min && pw_max > 3.0 * ps_min,
    }
}

/// P/PET, capped at 10 (cold climates with near-zero PET).
#[inline]
pub fn aridity_index(p_ann: f32, pet_ann: f32) -> f32 {
    if pet_ann <= p_ann / 10.0 {
        10.0
    } else {
        p_ann / pet_ann
    }
}
