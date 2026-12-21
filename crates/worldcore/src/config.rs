//! `WorldConfig`: everything that affects generated output (SPEC §5).
//! Serialized as camelCase JSON; the TypeScript mirror lives in `packages/engine-api`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Draft,
    #[default]
    Standard,
    High,
    Ultra,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorldConfig {
    pub engine_version: String,
    pub seed: String,
    pub quality: Quality,
    pub planet: PlanetConfig,
    pub atmosphere: AtmosphereConfig,
    pub tectonics: TectonicsConfig,
    pub timeline: TimelineConfig,
    pub climate: ClimateConfig,
    pub hydrology: HydrologyConfig,
    pub landforms: LandformsConfig,
    pub population: PopulationConfig,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            engine_version: crate::ENGINE_VERSION.to_string(),
            seed: "terraforge".into(),
            quality: Quality::Standard,
            planet: PlanetConfig::default(),
            atmosphere: AtmosphereConfig::default(),
            tectonics: TectonicsConfig::default(),
            timeline: TimelineConfig::default(),
            climate: ClimateConfig::default(),
            hydrology: HydrologyConfig::default(),
            landforms: LandformsConfig::default(),
            population: PopulationConfig::default(),
        }
    }
}

/// Axial tilt folded into 0–180° (non-finite → Earth's 23.4°).
pub fn fold_tilt(tilt_deg: f64) -> f64 {
    let t = if tilt_deg.is_finite() {
        tilt_deg.rem_euclid(360.0)
    } else {
        23.4
    };
    if t > 180.0 { 360.0 - t } else { t }
}

/// Effective obliquity (0–90°) of an axial tilt in degrees (any value): see
/// [`PlanetConfig::obliquity_deg`].
pub fn obliquity_from_tilt(tilt_deg: f64) -> f64 {
    let t = fold_tilt(tilt_deg);
    if t > 90.0 { 180.0 - t } else { t }
}

/// `v` if finite, else `default`.
fn finite_or(v: f64, default: f64) -> f64 {
    if v.is_finite() { v } else { default }
}

impl WorldConfig {
    /// A copy that is safe to simulate: non-finite numbers fall back to their defaults and
    /// values that would break the solvers (zero or negative gravity, densities, pressures,
    /// unbounded counts) are clamped. Valid configs (everything the UI can produce) come
    /// back unchanged, so this never changes output for them. Hosts call it on every
    /// config they receive over IPC or from a project file.
    pub fn sanitized(&self) -> Self {
        let mut c = self.clone();
        let d = WorldConfig::default();
        let p = &mut c.planet;
        p.radius_earths = finite_or(p.radius_earths, 1.0).clamp(0.3, 2.0);
        p.density_gcm3 = finite_or(p.density_gcm3, d.planet.density_gcm3).clamp(1.0, 15.0);
        p.gravity_override = p
            .gravity_override
            .filter(|g| g.is_finite())
            .map(|g| g.clamp(0.5, 50.0));
        p.axial_tilt_deg = finite_or(p.axial_tilt_deg, d.planet.axial_tilt_deg);
        p.rotation_period_hours = finite_or(p.rotation_period_hours, 24.0).max(1.0);
        p.orbital_eccentricity = finite_or(p.orbital_eccentricity, 0.0167).clamp(0.0, 0.9);
        p.perihelion_longitude_deg = finite_or(p.perihelion_longitude_deg, 283.0);
        p.solar_constant = p.solar_constant_wm2();
        p.ocean_fraction = finite_or(p.ocean_fraction, 0.71).clamp(0.0, 1.0);
        let a = &mut c.atmosphere;
        a.surface_pressure_bar = finite_or(a.surface_pressure_bar, 1.0).clamp(1e-3, 200.0);
        a.co2_ppm = finite_or(a.co2_ppm, 280.0).max(0.0);
        a.ch4_ppb = finite_or(a.ch4_ppb, 700.0).max(0.0);
        a.o2_fraction = finite_or(a.o2_fraction, 0.21).clamp(0.0, 1.0);
        a.aerosol_optical_depth = finite_or(a.aerosol_optical_depth, 0.1).max(0.0);
        let t = &mut c.tectonics;
        t.continental_seeds.truncate(32);
        for s in &mut t.continental_seeds {
            s.lat = finite_or(s.lat, 0.0).clamp(-90.0, 90.0);
            s.lon = finite_or(s.lon, 0.0);
            s.size = finite_or(s.size, 1.0).max(0.0);
            s.craton_age_myr = finite_or(s.craton_age_myr, 2000.0).max(0.0);
            if let Some(dr) = &mut s.drift {
                dr.bearing_deg = finite_or(dr.bearing_deg, 0.0);
                dr.cm_per_yr = finite_or(dr.cm_per_yr, 0.0);
            }
        }
        t.oceanic_plate_count = t.oceanic_plate_count.map(|n| n.min(64));
        t.hotspot_count = t.hotspot_count.min(64);
        t.continental_crust_fraction = finite_or(
            t.continental_crust_fraction,
            d.tectonics.continental_crust_fraction,
        )
        .clamp(0.0, 1.0);
        t.mantle_heat = finite_or(t.mantle_heat, d.tectonics.mantle_heat).max(0.0);
        let tl = &mut c.timeline;
        tl.duration_myr = finite_or(tl.duration_myr, 400.0).clamp(0.0, 10_000.0);
        tl.step_myr = finite_or(tl.step_myr, 2.0).clamp(0.1, 50.0);
        tl.frame_interval_myr = finite_or(tl.frame_interval_myr, 5.0).max(0.1);
        tl.checkpoint_interval_myr = finite_or(tl.checkpoint_interval_myr, 25.0).max(1.0);
        c.climate.variability = finite_or(c.climate.variability, d.climate.variability);
        let h = &mut c.hydrology;
        h.erosion_strength = finite_or(h.erosion_strength, 1.0).max(0.0);
        h.river_threshold_m3s = finite_or(h.river_threshold_m3s, 50.0).max(1e-3);
        h.lake_evaporation_factor = finite_or(h.lake_evaporation_factor, 1.0).max(0.0);
        let pp = &mut c.population;
        pp.sim_years = finite_or(pp.sim_years, 20_000.0).clamp(200.0, 200_000.0);
        pp.tech_mobility = finite_or(pp.tech_mobility, 0.5);
        for s in &mut pp.spawns {
            s.lat = finite_or(s.lat, 0.0).clamp(-90.0, 90.0);
            s.lon = finite_or(s.lon, 0.0);
            s.start_kyr_bp = finite_or(s.start_kyr_bp, default_spawn_start()).max(0.0);
            s.initial_size = finite_or(s.initial_size, default_spawn_size()).max(0.0);
        }
        c
    }
}

pub const EARTH_RADIUS_KM: f64 = 6371.0;
const G_CONST: f64 = 6.674_30e-11;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanetConfig {
    /// 0.3 – 2.0 Earth radii.
    pub radius_earths: f64,
    pub density_gcm3: f64,
    pub gravity_override: Option<f64>,
    pub axial_tilt_deg: f64,
    pub rotation_period_hours: f64,
    pub orbital_eccentricity: f64,
    pub perihelion_longitude_deg: f64,
    pub solar_constant: f64,
    pub ocean_fraction: f64,
}

impl Default for PlanetConfig {
    fn default() -> Self {
        Self {
            radius_earths: 1.0,
            density_gcm3: 5.51,
            gravity_override: None,
            axial_tilt_deg: 23.4,
            rotation_period_hours: 24.0,
            orbital_eccentricity: 0.0167,
            perihelion_longitude_deg: 283.0,
            solar_constant: 1361.0,
            ocean_fraction: 0.71,
        }
    }
}

impl PlanetConfig {
    pub fn radius_km(&self) -> f64 {
        finite_or(self.radius_earths, 1.0).clamp(0.3, 2.0) * EARTH_RADIUS_KM
    }
    /// Surface gravity (m/s²): override, or `g = 4/3·π·G·ρ·R`. Kept within 0.5–50 m/s²
    /// (density within 1–15 g/cm³): zero, negative or non-finite inputs would make
    /// isostasy and the lapse rate infinite or NaN.
    pub fn gravity(&self) -> f64 {
        let g = self
            .gravity_override
            .filter(|g| g.is_finite())
            .unwrap_or_else(|| {
                let rho = if self.density_gcm3.is_finite() {
                    self.density_gcm3.clamp(1.0, 15.0)
                } else {
                    5.51
                };
                4.0 / 3.0 * crate::math::PI * G_CONST * rho * 1000.0 * self.radius_km() * 1000.0
            });
        g.clamp(0.5, 50.0)
    }
    /// Axial tilt folded into 0–180° (a negative tilt is the same obliquity seen from the
    /// other pole; above 90° the planet rotates retrograde).
    pub fn tilt_deg(&self) -> f64 {
        fold_tilt(self.axial_tilt_deg)
    }
    /// Effective obliquity for seasons (0–90°): `asin(|sin tilt|)`. Equal to the tilt up to
    /// 90°; a retrograde tilt `t` has the seasons of `180° − t`. The maximum solar
    /// declination is this angle.
    pub fn obliquity_deg(&self) -> f64 {
        obliquity_from_tilt(self.axial_tilt_deg)
    }
    /// Solar constant (W/m²), kept positive and finite.
    pub fn solar_constant_wm2(&self) -> f64 {
        if self.solar_constant.is_finite() {
            self.solar_constant.clamp(1.0, 100_000.0)
        } else {
            1361.0
        }
    }
    /// Gravity relative to Earth (9.81 m/s²).
    pub fn g_rel(&self) -> f64 {
        self.gravity() / 9.81
    }
    /// Angular rotation rate Ω (rad/s).
    pub fn omega(&self) -> f64 {
        2.0 * crate::math::PI / (self.rotation_period_hours.max(1.0) * 3600.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AtmosphereConfig {
    pub surface_pressure_bar: f64,
    pub co2_ppm: f64,
    pub ch4_ppb: f64,
    pub o2_fraction: f64,
    pub aerosol_optical_depth: f64,
    pub co2_evolution: Co2Evolution,
}

impl Default for AtmosphereConfig {
    fn default() -> Self {
        Self {
            surface_pressure_bar: 1.0,
            co2_ppm: 280.0,
            ch4_ppb: 700.0,
            o2_fraction: 0.21,
            aerosol_optical_depth: 0.1,
            co2_evolution: Co2Evolution::Fixed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Co2Evolution {
    #[default]
    Fixed,
    Tectonic,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Drift {
    pub bearing_deg: f64,
    pub cm_per_yr: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContinentSeed {
    pub lat: f64,
    pub lon: f64,
    #[serde(default = "one")]
    pub size: f64,
    #[serde(default = "default_craton_age")]
    pub craton_age_myr: f64,
    #[serde(default)]
    pub drift: Option<Drift>,
}

fn one() -> f64 {
    1.0
}
fn default_craton_age() -> f64 {
    2000.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TectonicsConfig {
    /// User-placed continental plate seeds; empty = procedural layout.
    pub continental_seeds: Vec<ContinentSeed>,
    /// `None` = automatic (scaled by surface area).
    pub oceanic_plate_count: Option<u32>,
    pub continental_crust_fraction: f64,
    pub mantle_heat: f64,
    pub hotspot_count: u32,
    /// "Quick tectonics" (static partition, no history).
    pub quick: bool,
    /// Planet age (Gyr) at the end of the timeline ("today"); the history starts
    /// `duration_myr` earlier. Only used when `secular_cooling` is on.
    pub planet_age_gyr: f64,
    /// Secular cooling of the mantle over the run (SPEC §6.2 step 9b).
    pub secular_cooling: SecularCooling,
}

/// How mantle heat (and with it tectonic vigour) changes with planet age.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SecularCooling {
    /// Constant `mantle_heat` for the whole run.
    #[default]
    Off,
    /// Korenaga 2006: a hotter young mantle makes thick, dry, stiff lithosphere, so plates
    /// were *slower* in the past (×0.5 before 2 Gyr of age).
    Sluggish,
    /// Boundary-layer scaling: a hotter young mantle convects faster (up to ×3).
    Conventional,
}

impl Default for TectonicsConfig {
    fn default() -> Self {
        Self {
            continental_seeds: Vec::new(),
            oceanic_plate_count: None,
            continental_crust_fraction: 0.35,
            mantle_heat: 1.0,
            hotspot_count: 8,
            quick: false,
            planet_age_gyr: 4.5,
            secular_cooling: SecularCooling::Off,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TimelineConfig {
    pub duration_myr: f64,
    pub step_myr: f64,
    pub frame_interval_myr: f64,
    pub checkpoint_interval_myr: f64,
}

impl Default for TimelineConfig {
    fn default() -> Self {
        Self {
            duration_myr: 400.0,
            step_myr: 2.0,
            frame_interval_myr: 5.0,
            checkpoint_interval_myr: 25.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ClimateConfig {
    pub ice_age_cycles: bool,
    pub variability: f64,
}

impl Default for ClimateConfig {
    fn default() -> Self {
        Self {
            ice_age_cycles: true,
            variability: 0.5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HydrologyConfig {
    pub erosion_strength: f64,
    pub river_threshold_m3s: f64,
    pub lake_evaporation_factor: f64,
}

impl Default for HydrologyConfig {
    fn default() -> Self {
        Self {
            erosion_strength: 1.0,
            river_threshold_m3s: 50.0,
            lake_evaporation_factor: 1.0,
        }
    }
}

/// Landform detection and labelling (SPEC §6.8b).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LandformsConfig {
    /// Most landforms labelled on the map (allowed 10–150, clamped). Every notable
    /// feature is still generated and recorded (inspector, exports); this only limits the
    /// map labels. Standard worlds usually yield ~70–175 notable features.
    pub max_labelled: u32,
    /// Optional limit on detected features per kind (off by default). `Some(n)` scales
    /// the built-in per-kind safety caps (4; 3 for drumlins, eskers and scablands) by
    /// `n / 4`, so `Some(4)` reproduces the classic caps.
    pub per_kind_cap: Option<u32>,
}

impl LandformsConfig {
    pub const DEFAULT_MAX_LABELLED: u32 = 30;
    pub const MIN_LABELLED: u32 = 10;
    pub const MAX_LABELLED: u32 = 150;

    /// `max_labelled` clamped to the allowed range.
    pub fn max_labelled(&self) -> usize {
        self.max_labelled
            .clamp(Self::MIN_LABELLED, Self::MAX_LABELLED) as usize
    }
}

impl Default for LandformsConfig {
    fn default() -> Self {
        Self {
            max_labelled: Self::DEFAULT_MAX_LABELLED,
            per_kind_cap: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PopulationDetail {
    Off,
    Low,
    #[default]
    Medium,
    High,
    Extreme,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spawn {
    pub lat: f64,
    pub lon: f64,
    #[serde(default = "default_spawn_start")]
    pub start_kyr_bp: f64,
    #[serde(default = "default_spawn_size")]
    pub initial_size: f64,
}

fn default_spawn_start() -> f64 {
    20.0
}
fn default_spawn_size() -> f64 {
    500.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PopulationConfig {
    pub detail: PopulationDetail,
    pub eras: bool,
    /// Depth of the historical chronicle (SPEC §6.10.1), independent of `detail`; `None`
    /// (the default) follows `detail`. A chronicle tier above `detail` runs the extra
    /// bookkeeping it needs (settlements, regions, band agents) without changing the
    /// density simulation's time step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chronicle_detail: Option<PopulationDetail>,
    /// Empty = automatic spawns.
    pub spawns: Vec<Spawn>,
    pub sim_years: f64,
    pub tech_mobility: f64,
}

impl PopulationConfig {
    /// Effective chronicle tier: `chronicle_detail` when set (never `Off` while the
    /// population runs), else the population tier.
    pub fn chronicle_tier(&self) -> PopulationDetail {
        if self.detail == PopulationDetail::Off {
            return PopulationDetail::Off;
        }
        match self.chronicle_detail {
            Some(PopulationDetail::Off) => PopulationDetail::Low,
            Some(d) => d,
            None => self.detail,
        }
    }

    /// Tier of the structural bookkeeping (settlements, routes, regions, band agents):
    /// the higher of the population and chronicle tiers when eras are on.
    pub fn structure_tier(&self) -> PopulationDetail {
        if self.eras {
            self.detail.max(self.chronicle_tier())
        } else {
            self.detail
        }
    }
}

impl Default for PopulationConfig {
    fn default() -> Self {
        Self {
            detail: PopulationDetail::Medium,
            eras: true,
            chronicle_detail: None,
            spawns: Vec::new(),
            sim_years: 20_000.0,
            tech_mobility: 0.5,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earth_gravity_from_density() {
        let g = PlanetConfig::default().gravity();
        assert!((g - 9.81).abs() < 0.05, "g = {g}");
    }

    #[test]
    fn bad_planet_values_stay_finite() {
        for (g, rho) in [
            (Some(0.0), 5.5),
            (Some(-3.0), 5.5),
            (None, 0.0),
            (None, -1.0),
            (Some(f64::NAN), f64::INFINITY),
        ] {
            let p = PlanetConfig {
                gravity_override: g,
                density_gcm3: rho,
                ..Default::default()
            };
            let gr = p.g_rel();
            assert!(gr.is_finite() && gr > 0.0, "g_rel {gr} for {g:?} {rho}");
        }
    }

    #[test]
    fn sanitized_keeps_valid_configs() {
        let c = WorldConfig::default();
        assert_eq!(c.sanitized(), c);
        let mut bad = c.clone();
        bad.planet.ocean_fraction = f64::NAN;
        bad.population.sim_years = 1e12;
        let s = bad.sanitized();
        assert_eq!(s.planet.ocean_fraction, 0.71);
        assert_eq!(s.population.sim_years, 200_000.0);
    }

    #[test]
    fn tilt_folds_to_obliquity() {
        let t = |d: f64| PlanetConfig {
            axial_tilt_deg: d,
            ..Default::default()
        };
        assert!((t(-23.4).obliquity_deg() - 23.4).abs() < 1e-9);
        assert_eq!(t(120.0).obliquity_deg(), 60.0);
        assert_eq!(t(400.0).tilt_deg(), 40.0);
        assert_eq!(t(23.4).obliquity_deg(), 23.4);
    }

    #[test]
    fn partial_json_fills_defaults() {
        let c: WorldConfig =
            serde_json::from_str(r#"{"seed":"x","planet":{"radiusEarths":1.5}}"#).unwrap();
        assert_eq!(c.seed, "x");
        assert_eq!(c.planet.radius_earths, 1.5);
        assert_eq!(c.planet.axial_tilt_deg, 23.4);
        assert_eq!(c.quality, Quality::Standard);
    }
}
