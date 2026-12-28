//! Cheap annual-mean climate for the tectonic carbon cycle and paleoclimate: a zonal 1D
//! Budyko–Sellers EBM (shared radiative parameters and albedo with the full model) plus a
//! belt-profile precipitation with continentality, windward enhancement and rain shadows.

use super::atmosphere::{Radiative, column_foot, sat_vapour_hpa};
use super::circulation::{self, belt_x};
use super::ebm::{diffusivity_factor, overturning_factor, planetary_albedo, surface_albedo};
use super::solar::InsolationTable;
use crate::config::WorldConfig;
use crate::graph;
use crate::math::{self, smoothstep};
use crate::mesh::SphereMesh;

#[derive(Clone, Debug, Default)]
pub struct QuickClimate {
    /// Annual-mean surface temperature (°C).
    pub temp: Vec<f32>,
    /// Annual precipitation (mm/yr).
    pub precip_mm_yr: Vec<f32>,
    pub global_mean_c: f32,
}

const NB: usize = 90;
/// Albedo offset (K) for the annual model: absorbed sunlight is dominated by the snow-free
/// summer half-year, when the shallow summer mixed layer keeps the sea surface warm, so
/// albedo is evaluated warmer than the annual mean. Calibrated against the seasonal model
/// (Earth defaults).
const ANNUAL_ALBEDO_OFFSET: f64 = 6.5;

/// Zonal EBM in 2° bands: returns band temperatures (sea-level equivalent, °C).
pub fn zonal_ebm(
    rad: &Radiative,
    q: &[f64; NB],
    land: &[f64; NB],
    zland: &[f64; NB],
    hadley_deg: f64,
) -> [f64; NB] {
    let dphi = (180.0 / NB as f64).to_radians();
    let lat = |j: usize| (-90.0 + (j as f64 + 0.5) * 180.0 / NB as f64).to_radians();
    // A hemisphere overturns unless some band of it below 80° is ocean all the way round
    // (a circumpolar channel), as in the full model.
    let channel = |south: bool| {
        (0..NB).any(|j| {
            let la = lat(j).to_degrees();
            (la < 0.0) == south && la.abs() <= 80.0 && land[j] < 1e-6
        })
    };
    let overturning = [!channel(false), !channel(true)];
    let edge_cos = |j: usize| {
        let la = -90.0 + j as f64 * 180.0 / NB as f64;
        math::cos(la.to_radians())
            * (diffusivity_factor(la, hadley_deg) + overturning_factor(la, hadley_deg, overturning))
    };
    let mut t = [0.0; NB];
    let mut alb = [0.0; NB];
    for j in 0..NB {
        let s = math::sin(lat(j));
        t[j] = 28.0 - 45.0 * s * s;
        alb[j] = planetary_albedo(
            surface_albedo(
                t[j] + ANNUAL_ALBEDO_OFFSET,
                land[j],
                zland[j],
                0.0,
                rad.lapse_rate,
            ),
            s,
            rad.aerosol_albedo,
        );
    }
    let d = rad.diffusivity;
    for _ in 0..40 {
        // Tridiagonal system a_j T_{j-1} + b_j T_j + c_j T_{j+1} = r_j (Thomas algorithm).
        let mut a = [0.0; NB];
        let mut b = [0.0; NB];
        let mut c = [0.0; NB];
        let mut r = [0.0; NB];
        for j in 0..NB {
            let cj = math::cos(lat(j)) * dphi * dphi;
            let lo = if j > 0 { d * edge_cos(j) / cj } else { 0.0 };
            let hi = if j + 1 < NB {
                d * edge_cos(j + 1) / cj
            } else {
                0.0
            };
            a[j] = -lo;
            c[j] = -hi;
            b[j] = rad.b + lo + hi;
            r[j] = q[j] * (1.0 - alb[j]) - rad.a + rad.forcing;
        }
        for j in 1..NB {
            let w = a[j] / b[j - 1];
            b[j] -= w * c[j - 1];
            r[j] -= w * r[j - 1];
        }
        t[NB - 1] = r[NB - 1] / b[NB - 1];
        for j in (0..NB - 1).rev() {
            t[j] = (r[j] - c[j] * t[j + 1]) / b[j];
        }
        for j in 0..NB {
            let s = math::sin(lat(j));
            let na = planetary_albedo(
                surface_albedo(
                    t[j] + ANNUAL_ALBEDO_OFFSET,
                    land[j],
                    zland[j],
                    0.0,
                    rad.lapse_rate,
                ),
                s,
                rad.aerosol_albedo,
            );
            alb[j] = 0.5 * alb[j] + 0.5 * na;
        }
    }
    t
}

fn band_of(lat_deg: f64) -> usize {
    (((lat_deg + 90.0) / (180.0 / NB as f64)) as usize).min(NB - 1)
}

fn interp_band(t: &[f64; NB], lat_deg: f64) -> f64 {
    let x = ((lat_deg + 90.0) / (180.0 / NB as f64) - 0.5).clamp(0.0, (NB - 1) as f64);
    let k = (x as usize).min(NB - 2);
    let f = x - k as f64;
    t[k] * (1.0 - f) + t[k + 1] * f
}

/// Annual-mean temperature and precipitation for any mesh/elevation at a given CO₂.
pub fn quick_annual(
    cfg: &WorldConfig,
    mesh: &SphereMesh,
    elevation: &[f32],
    co2_ppm: f64,
) -> QuickClimate {
    let atmosphere = Radiative::with_co2(cfg, co2_ppm);
    let heights: Vec<f64> = elevation.iter().map(|&z| f64::from(z.max(0.0))).collect();
    let (gravity, lapse) = (cfg.planet.gravity(), atmosphere.lapse_rate);
    let rad = atmosphere.standing_at(column_foot(&heights, &mesh.area, gravity, lapse));
    let table = InsolationTable::new(&cfg.planet);
    let n = mesh.len();
    let lat: Vec<f64> = mesh
        .points
        .iter()
        .map(|p| math::asin(p[2].clamp(-1.0, 1.0)).to_degrees())
        .collect();
    let mut q = [0.0; NB];
    let mut land = [0.0; NB];
    let mut zland = [0.0; NB];
    let mut w = [0.0; NB];
    for c in 0..n {
        let b = band_of(lat[c]);
        let a = mesh.area[c];
        w[b] += a;
        if elevation[c] >= 0.0 {
            land[b] += a;
            zland[b] += a * f64::from(elevation[c]);
        }
    }
    for j in 0..NB {
        let la = -90.0 + (j as f64 + 0.5) * 180.0 / NB as f64;
        q[j] = table.months(la).iter().sum::<f64>() / 12.0;
        zland[j] = if land[j] > 0.0 {
            zland[j] / land[j]
        } else {
            0.0
        };
        land[j] = if w[j] > 0.0 { land[j] / w[j] } else { 0.0 };
    }
    let hadley0 = circulation::belts(cfg, circulation::CONTRAST_EARTH).hadley_deg;
    let tz = zonal_ebm(&rad, &q, &land, &zland, hadley0);
    let lapse = rad.lapse_rate;
    let temp: Vec<f64> = (0..n)
        .map(|c| interp_band(&tz, lat[c]) - lapse * f64::from(elevation[c].max(0.0)))
        .collect();
    let (mut s, mut sw) = (0.0, 0.0);
    for c in 0..n {
        s += temp[c] * mesh.area[c];
        sw += mesh.area[c];
    }
    let global = s / sw;

    // Precipitation.
    let contrast = interp_band(&tz, 0.0) - 0.5 * (interp_band(&tz, 75.0) + interp_band(&tz, -75.0));
    let belts = circulation::belts(cfg, contrast);
    let r_km = cfg.planet.radius_km();
    let max_d = 3000.0 / r_km;
    let ocean_dist = graph::distance_field(
        mesh,
        (0..n).filter(|&c| elevation[c] < 0.0),
        |_| true,
        max_d,
    );
    let es15 = sat_vapour_hpa(15.0);
    let mut hint = 0u32;
    let precip: Vec<f32> = (0..n)
        .map(|c| {
            let x = belt_x(lat[c], 0.0, &belts);
            let mut p0 = 300.0 + 2000.0 * math::exp(-(x / 0.28) * (x / 0.28));
            if belts.cells >= 2 {
                let d = (x - 1.75) / 0.45;
                p0 += 750.0 * math::exp(-d * d);
            }
            let cc = math::pow(sat_vapour_hpa(temp[c]) / es15, 0.6).clamp(0.12, 1.3);
            let mut p = p0 * cc;
            if elevation[c] >= 0.0 {
                let d_km = f64::from(ocean_dist[c]).min(max_d) * r_km;
                p *= 0.35 + 0.65 * math::exp(-d_km / 1200.0);
                // Prevailing zonal wind from the belt coordinate: trades, westerlies, …
                let ue = -math::sin(math::PI * x) * 7.0;
                if ue.abs() > 0.5 {
                    let z = f64::from(elevation[c].max(0.0));
                    let coslat = math::cos(lat[c].to_radians()).max(0.05);
                    let (la, lo) = math::to_lat_lon(mesh.points[c]);
                    let mut zmax: f64 = 0.0;
                    let mut z1 = z;
                    for k in 1..=6 {
                        let dlon = -ue.signum() * (k as f64 * 100.0 / r_km).to_degrees() / coslat;
                        let pp = math::from_lat_lon(la, lo + dlon);
                        hint = mesh.nearest(pp, Some(hint));
                        let zz = f64::from(elevation[hint as usize].max(0.0));
                        if k == 1 {
                            z1 = zz;
                        }
                        zmax = zmax.max(zz);
                    }
                    let w_up = (z - z1) / 100_000.0 * ue.abs();
                    p *= 1.0 + 2.0 * smoothstep(0.0, 0.25, w_up);
                    p *= math::exp(-(zmax - z).max(0.0) / 1200.0);
                }
            }
            p as f32
        })
        .collect();
    QuickClimate {
        temp: temp.into_iter().map(|t| t as f32).collect(),
        precip_mm_yr: precip,
        global_mean_c: global as f32,
    }
}
