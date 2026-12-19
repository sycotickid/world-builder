//! Seafloor-age and plate-speed diagnostics over the plate history (research R10).
//!
//! Each sampled history frame yields a [`KinematicsFrame`]; [`push_metrics`] scores the means
//! over frames at or after [`SETTLE_MYR`] against Earth:
//! - seafloor age: area-weighted mean and 99th percentile, and an OLS fit of the age–area
//!   distribution to Parsons' (1982) triangle dA/dt = C₀ (1 − t/t_m);
//! - ocean-floor production C₀, the area per Myr of the youngest 10 Myr bin, in km²/yr scaled
//!   to Earth's radius;
//! - plate speeds: the RMS surface speed of each plate ≥ 10⁶ km² × (r/R⊕)², their area-weighted
//!   median, and the fastest plate that is more than half continental (Zahirovic et al. 2015).

use super::{Metric, SETTLE_MYR, radius_scale, weighted_quantile};
use crate::history::Frame;
use crate::math;
use crate::mesh::SphereMesh;
use crate::tectonics::{CrustType, is_cont, rad_per_myr_to_cm_per_yr};

/// Width of a seafloor-age histogram bin (Myr).
pub const AGE_BIN_MYR: u16 = 10;
const NO_PLATE_SPEED_BELOW_KM2: f64 = 1e6;
/// Earth's ocean-floor production (km²/yr), Becker et al. 2009 from the Müller et al. 2008 grid.
pub const EARTH_PRODUCTION_KM2_YR: f64 = 3.0;

/// Seafloor-age and plate-speed statistics of one history frame.
#[derive(Clone, Debug)]
pub struct KinematicsFrame {
    pub time_myr: f64,
    /// Oceanic area (km²) per [`AGE_BIN_MYR`] bin, youngest first.
    pub age_hist_km2: Vec<f64>,
    pub age_mean_myr: f64,
    pub age_p99_myr: f64,
    /// Triangle fit of the histogram: C₀ (km²/yr at age 0), t_m (Myr) and R².
    pub triangle_c0_km2_yr: f64,
    pub triangle_tm_myr: f64,
    pub triangle_r2: f64,
    /// Youngest-bin production, scaled by (R⊕/r)² (km²/yr).
    pub production_km2_yr: f64,
    /// Per counted plate: RMS speed (cm/yr), area (km²) and continental fraction.
    pub plates: Vec<(f64, f64, f64)>,
    pub speed_median_cm_yr: f64,
    /// Fastest plate whose continental fraction exceeds 0.5 (0 when there is none).
    pub speed_cont_max_cm_yr: f64,
}

impl KinematicsFrame {
    pub fn of(mesh: &SphereMesh, f: &Frame, r_km: f64) -> Self {
        let km2 = r_km * r_km;
        let n = mesh.len();
        let mut hist: Vec<f64> = Vec::new();
        let mut ages = Vec::new();
        let mut area_sum = 0.0;
        let mut age_sum = 0.0;
        for c in 0..n {
            if f.crust[c] != CrustType::Oceanic as u8 {
                continue;
            }
            let a = mesh.area[c] * km2;
            let bin = usize::from(f.age[c] / AGE_BIN_MYR);
            if hist.len() <= bin {
                hist.resize(bin + 1, 0.0);
            }
            hist[bin] += a;
            let age = f64::from(f.age[c]);
            ages.push((age, a));
            area_sum += a;
            age_sum += age * a;
        }
        let age_mean = if area_sum > 0.0 {
            age_sum / area_sum
        } else {
            f64::NAN
        };
        let p99 = weighted_quantile(&ages, 0.99);
        let (c0, tm, r2) = triangle_fit(&hist, p99);
        let scale = radius_scale(r_km);
        let production = hist.first().map_or(f64::NAN, |&a| {
            a / (f64::from(AGE_BIN_MYR) * 1e6) / (scale * scale)
        });

        let np = f.plate_w.len();
        let mut area = vec![0.0; np];
        let mut cont = vec![0.0; np];
        let mut v2 = vec![0.0; np];
        for c in 0..n {
            let p = f.plate[c] as usize;
            if p >= np {
                continue;
            }
            let a = mesh.area[c];
            area[p] += a;
            if is_cont(f.crust[c]) {
                cont[p] += a;
            }
            let v = math::cross(f.plate_w[p], mesh.points[c]);
            v2[p] += math::dot(v, v) * a;
        }
        let floor = NO_PLATE_SPEED_BELOW_KM2 * scale * scale / km2;
        let plates: Vec<(f64, f64, f64)> = (0..np)
            .filter(|&p| area[p] >= floor)
            .map(|p| {
                let rms = math::sqrt(v2[p] / area[p]);
                (
                    rad_per_myr_to_cm_per_yr(rms, r_km),
                    area[p] * km2,
                    cont[p] / area[p],
                )
            })
            .collect();
        let pairs: Vec<(f64, f64)> = plates.iter().map(|p| (p.0, p.1)).collect();
        let cont_max = plates
            .iter()
            .filter(|p| p.2 > 0.5)
            .map(|p| p.0)
            .fold(0.0, f64::max);
        Self {
            time_myr: f.time_myr,
            age_hist_km2: hist,
            age_mean_myr: age_mean,
            age_p99_myr: p99,
            triangle_c0_km2_yr: c0,
            triangle_tm_myr: tm,
            triangle_r2: r2,
            production_km2_yr: production,
            plates,
            speed_median_cm_yr: weighted_quantile(&pairs, 0.5),
            speed_cont_max_cm_yr: cont_max,
        }
    }
}

/// OLS fit of bin area per Myr against bin-center age over the bins up to `max_age`:
/// returns (C₀ in km²/yr, t_m = −C₀/slope in Myr, R²). `NaN`s when fewer than 3 bins.
pub fn triangle_fit(hist_km2: &[f64], max_age: f64) -> (f64, f64, f64) {
    let w = f64::from(AGE_BIN_MYR);
    let pts: Vec<(f64, f64)> = hist_km2
        .iter()
        .enumerate()
        .map(|(i, &a)| ((i as f64 + 0.5) * w, a / (w * 1e6)))
        .filter(|p| p.0 <= max_age + w)
        .collect();
    if pts.len() < 3 {
        return (f64::NAN, f64::NAN, f64::NAN);
    }
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for p in &pts {
        sxy += (p.0 - mx) * (p.1 - my);
        sxx += (p.0 - mx) * (p.0 - mx);
        syy += (p.1 - my) * (p.1 - my);
    }
    let slope = sxy / sxx.max(1e-300);
    let c0 = my - slope * mx;
    let tm = if slope < 0.0 {
        -c0 / slope
    } else {
        f64::INFINITY
    };
    let r2 = if syy > 0.0 && slope < 0.0 {
        sxy * sxy / (sxx * syy)
    } else {
        0.0
    };
    (c0, tm, r2)
}

fn settled_mean(frames: &[KinematicsFrame], get: impl Fn(&KinematicsFrame) -> f64) -> f64 {
    let v: Vec<f64> = frames
        .iter()
        .filter(|f| f.time_myr >= SETTLE_MYR)
        .map(get)
        .filter(|x| x.is_finite())
        .collect();
    if v.is_empty() {
        f64::NAN
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    }
}

/// Appends the plate-kinematics group. All values are `NaN` (n/a) without frames.
pub fn push_metrics(m: &mut Vec<Metric>, frames: &[KinematicsFrame]) {
    const G: &str = "Plate kinematics";
    let cont_max = frames
        .iter()
        .filter(|f| f.time_myr >= SETTLE_MYR)
        .map(|f| f.speed_cont_max_cm_yr)
        .fold(f64::NAN, f64::max);
    m.push(Metric::new(
        "seafloor_age_mean_myr",
        G,
        "Mean seafloor age (history mean ≥ 100 Myr)",
        " Myr",
        settled_mean(frames, |f| f.age_mean_myr),
        64.2,
        "Seton et al. 2020",
        (50.0, 75.0),
        (30.0, 110.0),
        1.0,
        false,
    ));
    m.push(Metric::new(
        "seafloor_age_p99_myr",
        G,
        "99th pct seafloor age (history mean ≥ 100 Myr)",
        " Myr",
        settled_mean(frames, |f| f.age_p99_myr),
        180.0,
        "Müller et al. 2008",
        (150.0, 220.0),
        (90.0, 350.0),
        1.0,
        false,
    ));
    m.push(Metric::new(
        "seafloor_triangle_r2",
        G,
        "Triangular age–area fit R² (history mean ≥ 100 Myr)",
        "",
        settled_mean(frames, |f| f.triangle_r2),
        f64::NAN,
        "Parsons 1982: > 0.8",
        (0.7, super::POS),
        (0.3, super::POS),
        1.0,
        false,
    ));
    m.push(Metric::new(
        "ocean_production_km2_yr",
        G,
        "Ocean-floor production × (R⊕/r)² (history mean ≥ 100 Myr)",
        " km²/yr",
        settled_mean(frames, |f| f.production_km2_yr),
        EARTH_PRODUCTION_KM2_YR,
        "Becker et al. 2009",
        (2.0, 6.0),
        (0.8, 12.0),
        1.0,
        false,
    ));
    m.push(Metric::new(
        "plate_speed_median_cm_yr",
        G,
        "Area-weighted median plate RMS speed (history mean ≥ 100 Myr)",
        " cm/yr",
        settled_mean(frames, |f| f.speed_median_cm_yr),
        4.0,
        "Zahirovic et al. 2015",
        (3.0, 6.0),
        (1.5, 12.0),
        1.0,
        false,
    ));
    m.push(Metric::new(
        "plate_speed_cont_max_cm_yr",
        G,
        "Fastest > 50 % continental plate, RMS (history max ≥ 100 Myr)",
        " cm/yr",
        cont_max,
        10.0,
        "Zahirovic et al. 2015: ≤ 10",
        (super::NEG, 10.0),
        (super::NEG, 16.0),
        1.0,
        false,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangle_fit_recovers_parsons_triangle() {
        let c0 = 3.0;
        let tm = 180.0;
        let hist: Vec<f64> = (0..18)
            .map(|i| {
                let t = (f64::from(i) + 0.5) * 10.0;
                c0 * (1.0 - t / tm) * 10.0 * 1e6
            })
            .collect();
        let (c, t, r2) = triangle_fit(&hist, 175.0);
        assert!((c - c0).abs() < 1e-9 && (t - tm).abs() < 1e-6 && r2 > 0.999);
    }

    #[test]
    fn rectangular_ages_fit_poorly() {
        let hist = vec![1e7; 16];
        let (_, _, r2) = triangle_fit(&hist, 155.0);
        assert!(r2 < 0.1);
    }
}
