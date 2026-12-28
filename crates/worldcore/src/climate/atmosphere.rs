//! Atmosphere → radiative parameters (SPEC §6.6): greenhouse forcing, aerosol albedo,
//! heat-transport diffusivity and lapse rate.

use crate::config::WorldConfig;
use crate::math;

/// Pre-industrial reference concentrations.
pub const CO2_REF_PPM: f64 = 280.0;
pub const CH4_REF_PPB: f64 = 700.0;

/// OLR = `a − forcing + b·T` (T in °C), Budyko–Sellers style. `a` is calibrated so the
/// Earth validation run (tests/earth_climate.rs) has a global mean near 14–15 °C.
pub const OLR_A: f64 = 228.5;
pub const OLR_B: f64 = 1.85;
/// Meridional diffusivity (W m⁻² K⁻¹ with ∇² on the unit sphere) for Earth.
pub const D_EARTH: f64 = 0.5;
/// Height above the sea at which Earth's air column stands (m), see [`column_foot`]: Earth's
/// value on the validation relief (tests/earth_climate.rs), for which `OLR_A` holds.
pub const EARTH_COLUMN_FOOT_M: f64 = 213.74;
/// Gravity (m/s²) of the default planet.
const EARTH_GRAVITY: f64 = 9.814;
/// How much warmer (K) air at Earth's sea is than at the foot of Earth's air column.
const EARTH_SEA_WARMING_K: f64 = EARTH_COLUMN_FOOT_M * lapse_rate(EARTH_GRAVITY);
/// Temperature (K) at the mean height of the ground of the standard atmosphere that
/// [`column_foot`] weighs.
const STANDARD_K: f64 = 288.0;
/// Gas constant and heat capacity of dry air (J kg⁻¹ K⁻¹).
const GAS_CONSTANT: f64 = 287.0;
const HEAT_CAPACITY: f64 = 1004.0;
/// Share of the dry-adiabatic lapse rate that moist air keeps.
const MOIST_LAPSE_SHARE: f64 = 0.665;
/// Forcing per e-fold of surface pressure (pressure broadening).
const PRESSURE_FORCING: f64 = 7.0;

#[derive(Clone, Copy, Debug)]
pub struct Radiative {
    pub s0: f64,
    /// OLR intercept at 0 °C.
    pub a: f64,
    /// OLR slope (W m⁻² K⁻¹).
    pub b: f64,
    /// Total greenhouse forcing relative to Earth's pre-industrial atmosphere (W/m²).
    pub forcing: f64,
    /// Heat-transport diffusivity on the unit sphere (W m⁻² K⁻¹).
    pub diffusivity: f64,
    /// Environmental lapse rate (K per metre).
    pub lapse_rate: f64,
    /// How much warmer (K) than on Earth the air at sea level is under the same radiation,
    /// because the air column stands higher above the sea.
    pub sea_warming: f64,
    /// Height above the sea (m) at which the air column stands.
    foot: f64,
    /// Additive planetary albedo from aerosols.
    pub aerosol_albedo: f64,
    /// Surface air density (kg/m³).
    pub air_density: f64,
}

/// CO₂ forcing (Myhre et al. 1998).
pub fn co2_forcing(ppm: f64) -> f64 {
    5.35 * math::ln(ppm.max(0.1) / CO2_REF_PPM)
}

/// CH₄ forcing, square-root approximation (overlap with N₂O neglected).
pub fn ch4_forcing(ppb: f64) -> f64 {
    0.036 * (math::sqrt(ppb.max(0.0)) - math::sqrt(CH4_REF_PPB))
}

/// Pressure broadening of absorption lines: ∝ ln p.
pub fn pressure_forcing(bar: f64) -> f64 {
    PRESSURE_FORCING * math::ln(bar.clamp(1e-3, 200.0))
}

impl Radiative {
    pub fn new(cfg: &WorldConfig) -> Self {
        Self::with_co2(cfg, cfg.atmosphere.co2_ppm)
    }

    pub fn with_co2(cfg: &WorldConfig, co2_ppm: f64) -> Self {
        let atm = &cfg.atmosphere;
        let p = atm.surface_pressure_bar.clamp(1e-3, 200.0);
        // Soft floor: the greenhouse effect cannot drop below "no atmosphere" (~−150 W/m²).
        let raw = co2_forcing(co2_ppm) + ch4_forcing(atm.ch4_ppb) + pressure_forcing(p);
        let forcing = if raw < 0.0 {
            -140.0 * (1.0 - math::exp(raw / 140.0))
        } else {
            raw
        };
        let planet = &cfg.planet;
        // Transport ∝ pressure (column mass); faster rotation suppresses eddy transport and
        // a larger planet lengthens the equator-to-pole path (unit-sphere diffusivity ∝ 1/R²·R).
        let rot = (planet.rotation_period_hours.max(1.0) / 24.0).clamp(0.05, 50.0);
        let rad = planet.radius_km() / crate::config::EARTH_RADIUS_KM;
        let diffusivity =
            D_EARTH * math::pow(p, 0.8).clamp(0.02, 20.0) * math::pow(rot, 0.35) / rad;
        let lapse_rate = lapse_rate(planet.gravity());
        let tau = atm.aerosol_optical_depth.clamp(0.0, 10.0);
        let aerosol_albedo = 0.3 * (1.0 - math::exp(-tau)) - 0.3 * (1.0 - math::exp(-0.1));
        Self {
            s0: planet.solar_constant,
            a: OLR_A,
            b: OLR_B,
            forcing,
            diffusivity,
            lapse_rate,
            sea_warming: 0.0,
            foot: EARTH_COLUMN_FOOT_M,
            aerosol_albedo,
            air_density: 1.225 * p,
        }
    }

    /// The same atmosphere over a surface whose air column stands `foot` meters above the
    /// sea. Air keeps its mass, so the level that radiates to space lies a fixed height above
    /// the column's foot. Over high ground around a low sea it is higher above the sea than on
    /// Earth, and the same radiation leaves from warmer air at sea level.
    pub fn standing_at(self, foot: f64) -> Self {
        let sea_warming = self.lapse_rate * foot - EARTH_SEA_WARMING_K;
        Self {
            forcing: self.forcing + self.b * sea_warming,
            sea_warming,
            foot,
            ..self
        }
    }

    /// Height (m) that ground `z` meters above the sea would have above Earth's sea if it
    /// stood as high above the foot of Earth's air column as it does above this one. Every
    /// climate rule with a height in it counts from here, so that a planet's climate does
    /// not depend on where its sea happens to lie.
    pub fn earth_height(&self, z: f64) -> f64 {
        z - self.foot + EARTH_COLUMN_FOOT_M
    }

    /// OLR at temperature `t` (°C).
    #[inline]
    pub fn olr(&self, t: f64) -> f64 {
        self.a - self.forcing + self.b * t
    }
}

/// Height above the sea (m) where the pressure of a standard atmosphere equals its mean
/// pressure over the ground, given surface heights (m above the sea, 0 on water) and cell
/// areas: the foot of an air column of the planet's mean mass. A little below the mean
/// height, since pressure falls ever more slowly with height.
pub fn column_foot(heights: &[f64], area: &[f64], lapse_rate: f64) -> f64 {
    // Pressure falls as this power of the temperature: g/(R·Γ), in which gravity cancels.
    const POWER: f64 = HEAT_CAPACITY / (GAS_CONSTANT * MOIST_LAPSE_SHARE);
    let total: f64 = area.iter().sum();
    let mean = |f: &dyn Fn(f64) -> f64| {
        let cells = heights.iter().zip(area);
        cells.map(|(&z, &a)| f(z.max(0.0)) * a).sum::<f64>() / total
    };
    let middle = mean(&|z| z);
    let pressure = mean(&|z| {
        let temperature = 1.0 - lapse_rate * (z - middle) / STANDARD_K;
        math::pow(temperature.max(0.05), POWER)
    });
    middle + STANDARD_K / lapse_rate * (1.0 - math::pow(pressure, 1.0 / POWER))
}

/// Moist-adjusted lapse rate (K per meter), 6.5 K/km on Earth.
const fn lapse_rate(gravity: f64) -> f64 {
    MOIST_LAPSE_SHARE * gravity / HEAT_CAPACITY
}

/// Saturation vapour pressure (hPa) over water, Magnus formula.
#[inline]
pub fn sat_vapour_hpa(t_c: f64) -> f64 {
    let t = t_c.clamp(-60.0, 60.0);
    6.112 * math::exp(17.67 * t / (t + 243.5))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earth_defaults() {
        let r = Radiative::new(&WorldConfig::default());
        assert!(r.forcing.abs() < 1e-9, "{}", r.forcing);
        assert!(
            (r.lapse_rate * 1000.0 - 6.5).abs() < 0.1,
            "{}",
            r.lapse_rate
        );
        assert!(r.aerosol_albedo.abs() < 1e-9);
        assert!((co2_forcing(560.0) - 3.708).abs() < 0.01);
        let thick = Radiative::new(&WorldConfig {
            atmosphere: crate::config::AtmosphereConfig {
                surface_pressure_bar: 3.0,
                ..Default::default()
            },
            ..Default::default()
        });
        assert!(thick.forcing > 5.0 && thick.diffusivity > 1.5 * r.diffusivity);
    }

    #[test]
    fn air_column_stands_on_the_ground() {
        let area = [3.0, 1.0];
        let foot = |heights: [f64; 2]| column_foot(&heights, &area, 0.0065);
        assert!(foot([0.0, 0.0]).abs() < 1e-6);
        assert!((foot([1500.0, 1500.0]) - 1500.0).abs() < 1e-6);
        assert!((foot([-4000.0, 1500.0]) - foot([0.0, 1500.0])).abs() < 1e-9);
        let uneven = foot([0.0, 4000.0]);
        assert!((850.0..950.0).contains(&uneven), "{uneven} m, mean 1000 m");
        assert!((foot([3000.0, 7000.0]) - uneven - 3000.0).abs() < 1e-6);
        assert!(column_foot(&[0.0, 9000.0], &area, 0.033).is_finite());
    }

    #[test]
    fn high_ground_warms_the_air_at_the_sea_by_its_lapse() {
        let r = Radiative::new(&WorldConfig::default());
        let earth = r.standing_at(EARTH_COLUMN_FOOT_M);
        assert!((earth.forcing - r.forcing).abs() < 0.01);
        assert!((earth.earth_height(1234.0) - 1234.0).abs() < 1e-9);
        let high = r.standing_at(EARTH_COLUMN_FOOT_M + 1000.0);
        let warmer = r.lapse_rate * 1000.0;
        assert!((high.olr(20.0 + warmer) - earth.olr(20.0)).abs() < 1e-9);
        assert!((high.earth_height(1500.0) - 500.0).abs() < 1e-9);
    }

    #[test]
    fn air_over_a_planet_of_water_is_the_same_at_any_gravity() {
        let forcing = [4.0, 9.81, 20.0, 30.0].map(|gravity| {
            let mut config = WorldConfig::default();
            config.planet.gravity_override = Some(gravity);
            Radiative::new(&config).standing_at(0.0).forcing
        });
        assert!(forcing.iter().all(|f| (f - forcing[0]).abs() < 1e-9));
        assert!((forcing[0] + 2.57).abs() < 0.01, "{}", forcing[0]);
    }
}
