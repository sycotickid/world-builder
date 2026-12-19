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
        self.radius_earths.clamp(0.3, 2.0) * EARTH_RADIUS_KM
    }
    /// Surface gravity (m/s²): override, or `g = 4/3·π·G·ρ·R`.
    pub fn gravity(&self) -> f64 {
        self.gravity_override.unwrap_or_else(|| {
            4.0 / 3.0
                * crate::math::PI
                * G_CONST
                * self.density_gcm3
                * 1000.0
                * self.radius_km()
                * 1000.0
        })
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
    fn partial_json_fills_defaults() {
        let c: WorldConfig =
            serde_json::from_str(r#"{"seed":"x","planet":{"radiusEarths":1.5}}"#).unwrap();
        assert_eq!(c.seed, "x");
        assert_eq!(c.planet.radius_earths, 1.5);
        assert_eq!(c.planet.axial_tilt_deg, 23.4);
        assert_eq!(c.quality, Quality::Standard);
    }
}
