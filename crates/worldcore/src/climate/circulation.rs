//! General circulation (SPEC §6.6.2): Hadley extent and cell count from the thermal Rossby
//! number, a thermal-equator ITCZ, pressure belts plus continental thermal highs/lows, and a
//! frictional geostrophic surface wind with topographic steering.

use rayon::prelude::*;

use super::geom::Geo;
use crate::config::{EARTH_RADIUS_KM, WorldConfig};
use crate::math::{self, Vec3, smoothstep};

pub const OMEGA_EARTH: f64 = 2.0 * math::PI / 86_400.0;
/// Equator-to-pole annual contrast of the Earth-default EBM (K), used to normalise Ro_T.
pub const CONTRAST_EARTH: f64 = 45.0;
pub const ITCZ_BINS: usize = 72;
/// Smoothing passes of the ITCZ along longitude (1-2-1 filter on 5° bins): enough to merge
/// neighbouring bins, little enough that a monsoon continent keeps its own excursion.
const ITCZ_LON_SMOOTH: usize = 2;
/// Belt pressure amplitude (hPa).
const BELT_HPA: f64 = 10.0;
/// Rise of the pressure from the equatorial trough to the subtropical high, as a share of
/// that from the high down to the subpolar low: with the same rise the trades would blow a
/// third too hard.
const TROUGH_DEPTH: f64 = 0.75;
/// Thermal low/high response (hPa per K of anomaly from the zonal mean).
const THERMAL_HPA_PER_K: f64 = 1.2;
/// Share of the annual-mean thermal anomaly kept in the pressure field.
const THERMAL_ANNUAL_KEEP: f64 = 0.3;
/// Pressure response (hPa per K) to the ocean model's annual SST anomaly.
const SST_HPA_PER_K: f64 = 1.5;
/// Share of the land surface friction felt by the moisture-carrying steering flow, and its
/// speed-up over the surface wind.
const TRANSPORT_LAND_FRICTION: f64 = 0.3;
const TRANSPORT_GAIN: f64 = 1.25;
/// Rayleigh surface friction (s⁻¹) over ocean and land.
const R_OCEAN: f64 = 5.0e-5;
const R_LAND: f64 = 1.3e-4;

/// Meridional cell structure per hemisphere.
#[derive(Clone, Debug)]
pub struct Belts {
    pub cells: usize,
    pub hadley_deg: f64,
    /// Poleward boundary latitude of each cell (degrees, last = 90).
    pub bounds: Vec<f64>,
}

/// Held–Hou scaling: φ_H ∝ √Ro_T with `Ro_T = g·H·Δθ/θ₀/(Ω·a)²` (`g·H = R·T`, so gravity
/// cancels), calibrated to 30° for Earth; cell count ≈ 90°/φ_H.
pub fn belts(cfg: &WorldConfig, contrast_k: f64) -> Belts {
    let om = cfg.planet.omega() / OMEGA_EARTH;
    let a = cfg.planet.radius_km() / EARTH_RADIUS_KM;
    let ro_rel = (contrast_k.max(1.0) / CONTRAST_EARTH) / (om * om * a * a);
    let phi = (30.0 * math::sqrt(ro_rel)).clamp(8.0, 90.0);
    let cells = ((90.0 / phi).round() as usize).clamp(1, 7);
    let hadley = if cells == 1 { 90.0 } else { phi };
    let mut bounds = vec![hadley];
    for k in 1..cells {
        bounds.push(hadley + k as f64 * (90.0 - hadley) / (cells - 1) as f64);
    }
    Belts {
        cells,
        hadley_deg: hadley,
        bounds,
    }
}

/// ITCZ latitude per month per longitude bin (5°, starting at −180°).
#[derive(Clone, Debug)]
pub struct Itcz {
    pub lat: Vec<[f64; ITCZ_BINS]>,
}

impl Itcz {
    pub fn at(&self, m: usize, lon_deg: f64) -> f64 {
        let x = (lon_deg + 180.0) / (360.0 / ITCZ_BINS as f64) - 0.5;
        let x = x.rem_euclid(ITCZ_BINS as f64);
        let k = (x as usize).min(ITCZ_BINS - 1);
        let t = x - k as f64;
        let row = &self.lat[m];
        row[k] * (1.0 - t) + row[(k + 1) % ITCZ_BINS] * t
    }

    pub fn zonal(&self, m: usize) -> f64 {
        self.lat[m].iter().sum::<f64>() / ITCZ_BINS as f64
    }
}

fn lon_bin(lon_deg: f64) -> usize {
    (((lon_deg + 180.0) / (360.0 / ITCZ_BINS as f64)) as usize).min(ITCZ_BINS - 1)
}

/// Thermal equator: per longitude bin, the warmth-weighted latitude centroid within the
/// tropics, smoothed in longitude.
pub fn itcz(geo: &Geo, t: &[[f64; 12]], belts: &Belts) -> Itcz {
    let lim = 25f64.min(0.7 * belts.hadley_deg).max(3.0);
    let lat = (0..12)
        .map(|m| {
            let mut tmax = [f64::NEG_INFINITY; ITCZ_BINS];
            for c in 0..geo.len() {
                let la = geo.lat[c].to_degrees();
                if la.abs() < 30.0 {
                    let b = lon_bin(geo.lon_deg[c]);
                    tmax[b] = tmax[b].max(t[c][m]);
                }
            }
            let mut s = [0.0; ITCZ_BINS];
            let mut w = [0.0; ITCZ_BINS];
            for c in 0..geo.len() {
                let la = geo.lat[c].to_degrees();
                if la.abs() < 30.0 {
                    let b = lon_bin(geo.lon_deg[c]);
                    let wt = math::exp((t[c][m] - tmax[b]) / 2.5) * geo.mesh.area[c];
                    s[b] += wt * la;
                    w[b] += wt;
                }
            }
            let mut row = [0.0; ITCZ_BINS];
            for b in 0..ITCZ_BINS {
                row[b] = if w[b] > 0.0 { s[b] / w[b] } else { 0.0 };
            }
            for _ in 0..ITCZ_LON_SMOOTH {
                let prev = row;
                for b in 0..ITCZ_BINS {
                    row[b] = 0.25 * prev[(b + ITCZ_BINS - 1) % ITCZ_BINS]
                        + 0.5 * prev[b]
                        + 0.25 * prev[(b + 1) % ITCZ_BINS];
                }
            }
            for v in &mut row {
                *v = v.clamp(-lim, lim);
            }
            row
        })
        .collect();
    Itcz { lat }
}

/// Belt coordinate: 0 at the ITCZ, k at the poleward edge of cell k (pole = cell count).
pub fn belt_x(lat: f64, itcz: f64, belts: &Belts) -> f64 {
    let (y, c) = if lat >= itcz {
        (lat, itcz)
    } else {
        (-lat, -itcz)
    };
    let mut prev = c;
    for (k, &beta) in belts.bounds.iter().enumerate() {
        let b = if k + 1 == belts.bounds.len() {
            90.0
        } else {
            (beta + c * 0.5 * (1.0 - beta / 90.0))
                .max(prev + 5.0)
                .min(89.0)
        };
        if y <= b {
            return k as f64 + ((y - prev) / (b - prev).max(1e-6)).clamp(0.0, 1.0);
        }
        prev = b;
    }
    belts.cells as f64
}

/// Zonal mean of a per-cell value in 2° latitude bands, then evaluated at each cell by
/// linear interpolation between band centres.
pub fn zonal_profile(geo: &Geo, f: impl Fn(usize) -> f64) -> Vec<f64> {
    const NB: usize = 90;
    let mut s = [0.0; NB];
    let mut w = [0.0; NB];
    for c in 0..geo.len() {
        let b = (((geo.lat[c].to_degrees() + 90.0) / 2.0) as usize).min(NB - 1);
        s[b] += f(c) * geo.mesh.area[c];
        w[b] += geo.mesh.area[c];
    }
    let mut prof = [0.0; NB];
    let mut last = 0.0;
    for b in 0..NB {
        if w[b] > 0.0 {
            last = s[b] / w[b];
        }
        prof[b] = last;
    }
    (0..geo.len())
        .map(|c| {
            let x = ((geo.lat[c].to_degrees() + 90.0) / 2.0 - 0.5).clamp(0.0, (NB - 1) as f64);
            let k = (x as usize).min(NB - 2);
            let t = x - k as f64;
            prof[k] * (1.0 - t) + prof[k + 1] * t
        })
        .collect()
}

/// Meridional gradient (per radian of latitude, northward) of the zonal mean of a per-cell
/// value in 2° latitude bands, interpolated to each cell.
pub fn zonal_gradient(geo: &Geo, f: impl Fn(usize) -> f64) -> Vec<f64> {
    const NB: usize = 90;
    let mut s = [0.0; NB];
    let mut w = [0.0; NB];
    for c in 0..geo.len() {
        let b = (((geo.lat[c].to_degrees() + 90.0) / 2.0) as usize).min(NB - 1);
        s[b] += f(c) * geo.mesh.area[c];
        w[b] += geo.mesh.area[c];
    }
    let mut prof = [0.0; NB];
    let mut last = 0.0;
    for b in 0..NB {
        if w[b] > 0.0 {
            last = s[b] / w[b];
        }
        prof[b] = last;
    }
    // Centred differences over ±2 bands (8° of latitude) to smooth band noise.
    let step = 2.0f64.to_radians();
    let grad: [f64; NB] = std::array::from_fn(|b| {
        let (lo, hi) = (b.saturating_sub(2), (b + 2).min(NB - 1));
        (prof[hi] - prof[lo]) / ((hi - lo) as f64 * step)
    });
    (0..geo.len())
        .map(|c| {
            let x = ((geo.lat[c].to_degrees() + 90.0) / 2.0 - 0.5).clamp(0.0, (NB - 1) as f64);
            let k = (x as usize).min(NB - 2);
            let t = x - k as f64;
            grad[k] * (1.0 - t) + grad[k + 1] * t
        })
        .collect()
}

/// Pressure at belt coordinate `x`, 1 in the subtropical high and −1 in the subpolar low.
fn belt_pressure(x: f64) -> f64 {
    let wave = -math::cos(math::PI * x);
    if x < 1.0 {
        1.0 - TROUGH_DEPTH * (1.0 - wave)
    } else {
        wave
    }
}

/// Sea-level pressure anomaly (hPa) per coarse cell and month.
pub fn pressure(
    geo: &Geo,
    t: &[[f64; 12]],
    sst_anomaly: Option<&[f64]>,
    belts: &Belts,
    itcz: &Itcz,
    decl_deg: &[f64; 12],
    tilt_deg: f64,
) -> Vec<[f64; 12]> {
    let n = geo.len();
    let mut out = vec![[0.0; 12]; n];
    // Thermal anomaly from the zonal mean, per month. Most of its annual-mean part is
    // removed: persistent anomalies (cold highlands, ice) are shallow and barely move the
    // surface circulation, while the seasonal land–sea contrast drives monsoons.
    let anom: Vec<Vec<f64>> = (0..12)
        .map(|m| {
            let zonal = zonal_profile(geo, |c| t[c][m]);
            (0..n).map(|c| t[c][m] - zonal[c]).collect()
        })
        .collect();
    let anom_ann: Vec<f64> = (0..n)
        .map(|c| anom.iter().map(|a| a[c]).sum::<f64>() / 12.0)
        .collect();
    for m in 0..12 {
        let mut thermal: Vec<f64> = (0..n)
            .map(|c| {
                // Persistent SST anomalies are not shallow: cold upwelling water stabilises
                // the air above it and anchors the subtropical highs over the eastern oceans,
                // warm boundary currents lower the pressure over the western ones.
                let sst = sst_anomaly.map_or(0.0, |s| s[c]);
                -THERMAL_HPA_PER_K * (anom[m][c] - (1.0 - THERMAL_ANNUAL_KEEP) * anom_ann[c])
                    - SST_HPA_PER_K * sst
            })
            .collect();
        geo.smooth(&mut thermal, 12, None);
        let season = if tilt_deg > 0.5 {
            (decl_deg[m] / tilt_deg).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        for c in 0..n {
            let la = geo.lat[c].to_degrees();
            let ic = itcz.at(m, geo.lon_deg[c]);
            let x = belt_x(la, ic, belts);
            // Winter-side belts are stronger; the factor fades to 1 at the ITCZ so the
            // pressure stays continuous across it.
            let side = if la >= ic { 1.0 } else { -1.0 };
            let winter = -season * side * smoothstep(0.0, 1.0, x);
            let amp = BELT_HPA * (1.0 + 0.25 * winter);
            out[c][m] = belt_pressure(x) * amp + thermal[c];
        }
    }
    out
}

/// Pressure gradient (Pa per metre) as 3D tangent vectors, per cell and month.
pub fn pressure_gradient(geo: &Geo, p_hpa: &[[f64; 12]], radius_m: f64) -> Vec<[[f64; 3]; 12]> {
    let n = geo.len();
    let cols: Vec<Vec<f64>> = (0..12)
        .map(|m| (0..n).map(|c| p_hpa[c][m] * 100.0).collect())
        .collect();
    (0..n)
        .into_par_iter()
        .map(|c| {
            std::array::from_fn(|m| {
                let g = geo.grad(&cols[m], c);
                geo.to3(c, [g[0] / radius_m, g[1] / radius_m])
            })
        })
        .collect()
}

/// Steady frictional geostrophic balance `f k×u = −∇p/ρ − r·u`, solved in closed form:
/// `u = (−r·G + f·k×G)/(r² + f²)`. Friction gives the cross-isobar angle atan(r/|f|);
/// near the equator the flow turns straight down the gradient.
pub fn surface_wind(
    grad: [f64; 2],
    lat_rad: f64,
    land: f64,
    rho: f64,
    omega: f64,
    max_speed: f64,
) -> [f64; 2] {
    let g = [grad[0] / rho, grad[1] / rho];
    let f = 2.0 * omega * math::sin(lat_rad);
    let r = R_OCEAN + (R_LAND - R_OCEAN) * land.clamp(0.0, 1.0);
    let den = r * r + f * f;
    let u = [(-r * g[0] - f * g[1]) / den, (-r * g[1] + f * g[0]) / den];
    let s = math::sqrt(u[0] * u[0] + u[1] * u[1]);
    let k = 1.0 / math::sqrt(1.0 + (s / max_speed) * (s / max_speed));
    [u[0] * k, u[1] * k]
}

/// Lower-tropospheric (≈ 850 hPa) steering wind that carries moisture: the same balance
/// with boundary-layer friction mostly removed over land, and somewhat faster.
pub fn transport_wind(grad: [f64; 2], lat_rad: f64, land: f64, rho: f64, omega: f64) -> [f64; 2] {
    let u = surface_wind(
        grad,
        lat_rad,
        TRANSPORT_LAND_FRICTION * land,
        rho,
        omega,
        30.0,
    );
    [TRANSPORT_GAIN * u[0], TRANSPORT_GAIN * u[1]]
}

/// Speed (m/s) towards which strong winds level off.
const WIND_LIMIT: f64 = 30.0;
/// Share of the vapor column that moves with the air that friction lets flow into the lows.
/// That air is shallow and returns above, while the air that turns around the pressure
/// systems is deep.
const VAPOR_WITH_INFLOW: f64 = 0.163;

/// Mean wind (m/s, tangent vector at `place`) of the vapor in the air column, from the
/// pressure gradient (Pa/m): the balance of [`surface_wind`] with less of the
/// inflow.
pub fn vapor_wind(gradient: Vec3, place: Vec3, land: f64, rho: f64, omega: f64) -> Vec3 {
    let g = math::scale(gradient, 1.0 / rho);
    let coriolis = 2.0 * omega * place[2];
    let friction = R_OCEAN + (R_LAND - R_OCEAN) * TRANSPORT_LAND_FRICTION * land.clamp(0.0, 1.0);
    let den = friction * friction + coriolis * coriolis;
    let turning = math::scale(math::cross(place, g), coriolis / den);
    let inflow = math::scale(g, VAPOR_WITH_INFLOW * friction / den);
    let wind = math::sub(turning, inflow);
    let excess = math::len(wind) / WIND_LIMIT;
    math::scale(wind, 1.0 / math::sqrt(1.0 + excess * excess))
}

/// Topographic steering: the upslope component is partly deflected along the range and
/// descending (lee) flow is weakened. `gz` is the elevation gradient (m/m).
pub fn deflect(u: [f64; 2], gz: [f64; 2]) -> [f64; 2] {
    let s = math::sqrt(gz[0] * gz[0] + gz[1] * gz[1]);
    if s < 1e-6 {
        return u;
    }
    let block = smoothstep(0.004, 0.04, s);
    let nh = [gz[0] / s, gz[1] / s];
    let un = u[0] * nh[0] + u[1] * nh[1];
    if un > 0.0 {
        // Remove part of the upslope component; add it back along the ridge so the flow
        // is steered rather than stopped.
        let along = [-nh[1], nh[0]];
        let ua = u[0] * along[0] + u[1] * along[1];
        let push = 0.55 * block * un;
        let sign = if ua >= 0.0 { 1.0 } else { -1.0 };
        [
            u[0] - push * nh[0] + 0.5 * push * sign * along[0],
            u[1] - push * nh[1] + 0.5 * push * sign * along[1],
        ]
    } else {
        let k = 1.0 - 0.3 * block;
        [u[0] * k, u[1] * k]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earth_has_three_cells_and_slow_rotators_one() {
        let cfg = WorldConfig::default();
        let b = belts(&cfg, CONTRAST_EARTH);
        assert_eq!(b.cells, 3);
        assert!((b.hadley_deg - 30.0).abs() < 1e-9);
        let mut slow = cfg.clone();
        slow.planet.rotation_period_hours = 24.0 * 20.0;
        assert_eq!(belts(&slow, CONTRAST_EARTH).cells, 1);
        let mut fast = cfg;
        fast.planet.rotation_period_hours = 8.0;
        assert!(belts(&fast, CONTRAST_EARTH).cells >= 5);
    }

    #[test]
    fn wind_directions() {
        // NH midlatitudes: pressure falls poleward → westerlies, turned towards low.
        let u = surface_wind(
            [0.0, -1e-3],
            45f64.to_radians(),
            0.0,
            1.2,
            OMEGA_EARTH,
            30.0,
        );
        assert!(u[0] > 0.0 && u[1] > 0.0, "{u:?}");
        // NH trades: pressure rises poleward → easterlies with equatorward component.
        let u = surface_wind([0.0, 1e-3], 15f64.to_radians(), 0.0, 1.2, OMEGA_EARTH, 30.0);
        assert!(u[0] < 0.0 && u[1] < 0.0, "{u:?}");
        // SH midlatitudes: pressure falls poleward (southward) → westerlies.
        let u = surface_wind(
            [0.0, 1e-3],
            -45f64.to_radians(),
            0.0,
            1.2,
            OMEGA_EARTH,
            30.0,
        );
        assert!(u[0] > 0.0, "{u:?}");
    }
}
