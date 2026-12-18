//! Solar geometry (SPEC §6.5): Kepler orbit, declination, distance factor, daily-mean
//! top-of-atmosphere insolation and instantaneous sun position.
//!
//! Calendar convention: a year is [`YEAR_DAYS`] calendar days, day 0 is 1 January and the
//! northern vernal equinox (solar longitude λ = 0) falls on [`VERNAL_EQUINOX_DAY`]. Clock
//! hours are 24 per planetary day regardless of the rotation period. The configured
//! `perihelion_longitude_deg` is the solar longitude at perihelion (283° for Earth: early
//! January).

use crate::config::PlanetConfig;
use crate::math::{self, PI, TAU};

pub const YEAR_DAYS: f64 = 365.25;
pub const VERNAL_EQUINOX_DAY: f64 = 79.5;
/// Seconds per month (one twelfth of a year).
pub const MONTH_SECONDS: f64 = YEAR_DAYS * 86_400.0 / 12.0;

/// Orbital elements in radians.
#[derive(Clone, Copy, Debug)]
pub struct Orbit {
    pub ecc: f64,
    /// Solar longitude of perihelion.
    pub peri: f64,
    pub tilt: f64,
    /// Mean anomaly at the vernal equinox.
    m_eq: f64,
}

/// Sun state at one instant.
#[derive(Clone, Copy, Debug)]
pub struct SunState {
    /// Solar longitude λ (radians, 0 = northern vernal equinox).
    pub longitude: f64,
    /// Declination δ (radians).
    pub declination: f64,
    /// `(a/r)²`.
    pub distance_factor: f64,
    /// Equation of time (radians of hour angle, mean minus apparent right ascension).
    pub equation_of_time: f64,
}

fn wrap_pi(a: f64) -> f64 {
    let mut a = a % TAU;
    if a > PI {
        a -= TAU;
    } else if a <= -PI {
        a += TAU;
    }
    a
}

impl Orbit {
    pub fn new(cfg: &PlanetConfig) -> Self {
        let ecc = cfg.orbital_eccentricity.clamp(0.0, 0.9);
        let peri = cfg.perihelion_longitude_deg.to_radians();
        let tilt = cfg.axial_tilt_deg.clamp(0.0, 180.0).to_radians();
        // True anomaly at the equinox is ν = λ − ϖ = −ϖ.
        let nu = -peri;
        let e_anom = 2.0
            * math::atan2(
                math::sqrt(1.0 - ecc) * math::sin(nu / 2.0),
                math::sqrt(1.0 + ecc) * math::cos(nu / 2.0),
            );
        let m_eq = e_anom - ecc * math::sin(e_anom);
        Self {
            ecc,
            peri,
            tilt,
            m_eq,
        }
    }

    /// Sun state at a (fractional) day of year.
    pub fn state(&self, day_of_year: f64) -> SunState {
        let e = self.ecc;
        let m = wrap_pi(self.m_eq + TAU * (day_of_year - VERNAL_EQUINOX_DAY) / YEAR_DAYS);
        // Kepler's equation E − e·sin E = M by Newton iteration (fixed count: deterministic).
        let mut ea = if e > 0.8 { PI.copysign(m) } else { m };
        for _ in 0..12 {
            let f = ea - e * math::sin(ea) - m;
            ea -= f / (1.0 - e * math::cos(ea));
        }
        let nu = 2.0
            * math::atan2(
                math::sqrt(1.0 + e) * math::sin(ea / 2.0),
                math::sqrt(1.0 - e) * math::cos(ea / 2.0),
            );
        let r = 1.0 - e * math::cos(ea);
        let lambda = wrap_pi(nu + self.peri);
        let decl = math::asin(math::sin(self.tilt) * math::sin(lambda));
        let ra = math::atan2(math::cos(self.tilt) * math::sin(lambda), math::cos(lambda));
        let mean_lon = m + self.peri;
        SunState {
            longitude: lambda,
            declination: decl,
            distance_factor: 1.0 / (r * r),
            equation_of_time: wrap_pi(mean_lon - ra),
        }
    }
}

/// Daily-mean TOA insolation (W/m²) at latitude `lat` (radians):
/// `Q = (S₀/π)(a/r)²[h₀ sinφ sinδ + cosφ cosδ sin h₀]`, `cos h₀ = −tanφ tanδ` (clamped).
pub fn daily_insolation(s0: f64, sun: &SunState, lat: f64) -> f64 {
    let (sp, cp) = (math::sin(lat), math::cos(lat));
    let (sd, cd) = (math::sin(sun.declination), math::cos(sun.declination));
    let x = if cp * cd > 1e-12 {
        -(sp * sd) / (cp * cd)
    } else if sp * sd > 0.0 {
        -2.0
    } else {
        2.0
    };
    let h0 = if x >= 1.0 {
        0.0
    } else if x <= -1.0 {
        PI
    } else {
        math::acos(x)
    };
    (s0 / PI * sun.distance_factor * (h0 * sp * sd + cp * cd * math::sin(h0))).max(0.0)
}

/// Mid-month day of year for month `m` (0 = January).
pub fn month_mid_day(m: usize) -> f64 {
    (m as f64 + 0.5) * YEAR_DAYS / 12.0
}

/// Latitude table of monthly-mean daily insolation, linearly interpolated.
pub struct InsolationTable {
    step_deg: f64,
    /// `rows[m][k]`: latitude −90 + k·step.
    rows: Vec<Vec<f64>>,
}

const SAMPLES_PER_MONTH: usize = 6;

impl InsolationTable {
    pub fn new(cfg: &PlanetConfig) -> Self {
        let orbit = Orbit::new(cfg);
        let step_deg = 0.25;
        let nlat = (180.0 / step_deg) as usize + 1;
        let rows = (0..12)
            .map(|m| {
                let suns: Vec<SunState> = (0..SAMPLES_PER_MONTH)
                    .map(|s| {
                        let day = (m as f64 + (s as f64 + 0.5) / SAMPLES_PER_MONTH as f64)
                            * YEAR_DAYS
                            / 12.0;
                        orbit.state(day)
                    })
                    .collect();
                (0..nlat)
                    .map(|k| {
                        let lat = (-90.0 + k as f64 * step_deg).to_radians();
                        let mut q = 0.0;
                        for sun in &suns {
                            q += daily_insolation(cfg.solar_constant, sun, lat);
                        }
                        q / SAMPLES_PER_MONTH as f64
                    })
                    .collect()
            })
            .collect();
        Self { step_deg, rows }
    }

    /// Monthly-mean insolation (W/m²) at latitude in degrees.
    pub fn at(&self, month: usize, lat_deg: f64) -> f64 {
        let row = &self.rows[month];
        let x = ((lat_deg + 90.0) / self.step_deg).clamp(0.0, (row.len() - 1) as f64);
        let k = (x as usize).min(row.len() - 2);
        let t = x - k as f64;
        row[k] * (1.0 - t) + row[k + 1] * t
    }

    /// All 12 months at a latitude (degrees).
    pub fn months(&self, lat_deg: f64) -> [f64; 12] {
        std::array::from_fn(|m| self.at(m, lat_deg))
    }
}

/// Subsolar point `(lat, lon)` in degrees at a day of year and UTC clock hour.
pub fn subsolar_point(cfg: &PlanetConfig, day_of_year: f64, hour_utc: f64) -> (f64, f64) {
    let sun = Orbit::new(cfg).state(day_of_year);
    let lon = -(hour_utc - 12.0) * 15.0 - sun.equation_of_time.to_degrees();
    let lon = (lon + 180.0).rem_euclid(360.0) - 180.0;
    (sun.declination.to_degrees(), lon)
}

/// Solar elevation and azimuth (degrees; azimuth clockwise from north, 0–360) seen from
/// `(lat, lon)` in degrees.
pub fn solar_position(
    cfg: &PlanetConfig,
    day_of_year: f64,
    hour_utc: f64,
    lat: f64,
    lon: f64,
) -> (f64, f64) {
    let (slat, slon) = subsolar_point(cfg, day_of_year, hour_utc);
    let s = math::from_lat_lon(slat, slon);
    let p = math::from_lat_lon(lat, lon);
    let (east, north) = math::tangent_basis(p);
    let elev = math::asin(math::dot(s, p).clamp(-1.0, 1.0)).to_degrees();
    let az = math::atan2(math::dot(s, east), math::dot(s, north))
        .to_degrees()
        .rem_euclid(360.0);
    (elev, az)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earth_solstices_and_perihelion() {
        let cfg = PlanetConfig::default();
        let o = Orbit::new(&cfg);
        // June solstice ≈ day 171, December ≈ day 354.
        let june = o.state(171.5);
        assert!(
            (june.declination.to_degrees() - 23.4).abs() < 0.3,
            "{june:?}"
        );
        let dec = o.state(354.5);
        assert!((dec.declination.to_degrees() + 23.4).abs() < 0.3, "{dec:?}");
        // Perihelion in early January: Sun closest, factor ≈ (1/(1-e))².
        let jan = o.state(2.5);
        assert!(jan.distance_factor > 1.03 && jan.distance_factor < 1.035);
        assert!(june.distance_factor < 0.97);
        // Equation of time stays within ±17 minutes (±4.3°).
        for d in 0..365 {
            let e = o.state(d as f64).equation_of_time.to_degrees();
            assert!(e.abs() < 4.5, "day {d}: {e}");
        }
    }

    #[test]
    fn insolation_sanity() {
        let cfg = PlanetConfig::default();
        let t = InsolationTable::new(&cfg);
        let annual = |lat: f64| t.months(lat).iter().sum::<f64>() / 12.0;
        assert!((annual(0.0) - 417.0).abs() < 8.0, "{}", annual(0.0));
        assert!((annual(90.0) - 173.0).abs() < 8.0, "{}", annual(90.0));
        // Polar night and midsummer pole.
        assert!(t.at(11, 85.0) < 1.0);
        assert!(t.at(5, 90.0) > 500.0);
        // Global mean ≈ S0/4.
        let mut s = 0.0;
        let mut w = 0.0;
        for k in 0..180 {
            let lat = -89.5 + k as f64;
            let c = math::cos(lat.to_radians());
            s += annual(lat) * c;
            w += c;
        }
        assert!((s / w - 340.5).abs() < 2.0, "{}", s / w);
    }

    #[test]
    fn sun_position() {
        let cfg = PlanetConfig::default();
        // June solstice, noon UTC: the subsolar point sits near (23.4°N, 0°E) and the Sun
        // is overhead there.
        let (slat, slon) = subsolar_point(&cfg, 171.5, 12.0);
        assert!((slat - 23.4).abs() < 0.3);
        assert!(slon.abs() < 3.0);
        let (el, _) = solar_position(&cfg, 171.5, 12.0, slat, slon);
        assert!(el > 89.9);
        let (el, az) = solar_position(&cfg, 171.5, 12.0, 51.5, 0.0);
        assert!((el - (90.0 - 51.5 + 23.4)).abs() < 1.0, "{el}");
        assert!((az - 180.0).abs() < 5.0, "{az}");
        // Sunrise in the east, midnight below the horizon.
        let (el, az) = solar_position(&cfg, 79.5, 6.0, 0.0, 0.0);
        assert!(el.abs() < 3.0 && (az - 90.0).abs() < 5.0, "{el} {az}");
        let (el, _) = solar_position(&cfg, 79.5, 0.0, 40.0, 0.0);
        assert!(el < -40.0);
    }
}
