//! What gravity does to the crust.
//!
//! Crust thickness (`SimState::thick`, `Geology::thickness`) is true km, and sediment, strata,
//! volcanic piles, erosion and deposits are true metres. How far a metre of rock lifts the
//! surface is a ratio of densities, the same at any gravity. Gravity sets how thick crust can
//! get before it spreads or founders ([`Units::thickness_limit`]), and how deep cover must be
//! buried to turn into rock ([`Units::same_pressure`]).

use super::surface::{ROCK_LIFT, sediment_lift};
use super::{CONT_THICKNESS, DEFAULT_GRAVITY};

/// See the module docs. Every conversion is exact on the default planet.
#[derive(Clone, Copy, Debug)]
pub struct Units {
    /// Gravity relative to the default planet's.
    gravity: f32,
}

impl Units {
    pub fn new(g_rel: f32) -> Self {
        Self {
            gravity: g_rel / DEFAULT_GRAVITY,
        }
    }

    /// Depth below which rock carries the pressure found at `depth` on the default planet.
    #[inline]
    pub fn same_pressure(self, depth: f32) -> f32 {
        depth / self.gravity
    }

    /// Thickness (km) at which crust pushes outward as hard as crust `km` thick does on the
    /// default planet. The push of thick crust against normal crust grows with gravity and
    /// with the difference of the squared thicknesses (Molnar & Lyon-Caen 1988), and plates
    /// are taken to push back equally hard on every planet.
    #[inline]
    pub fn thickness_limit(self, km: f32) -> f32 {
        let normal = CONT_THICKNESS * CONT_THICKNESS;
        (normal + (km * km - normal) / self.gravity).sqrt()
    }

    /// Surface change (m) per metre of sediment on crust type `crust`.
    #[inline]
    pub fn sediment_lift(self, crust: u8) -> f32 {
        sediment_lift(crust)
    }

    /// Surface change (m) per metre of crustal rock.
    #[inline]
    pub fn rock_lift(self) -> f32 {
        ROCK_LIFT / DEFAULT_GRAVITY
    }
}

#[cfg(test)]
impl Units {
    pub fn load(self, thickness: f32) -> f32 {
        thickness * self.gravity
    }

    pub fn thickened_floor(self, km: f32) -> f32 {
        super::OCEAN_THICKNESS + self.load(km - super::OCEAN_THICKNESS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PlanetConfig;
    use crate::tectonics::CrustType;

    #[test]
    fn nothing_is_converted_on_the_default_planet() {
        let g = PlanetConfig::default().g_rel() as f32;
        let units = Units::new(g);
        for x in [0.1, 23.0, 1234.5] {
            assert_eq!((units.load(x), units.same_pressure(x)), (x, x));
        }
        assert_eq!(units.thickened_floor(32.0), 32.0);
        assert_eq!(units.rock_lift(), ROCK_LIFT / g);
    }

    /// Lift is a ratio of densities, so a true metre does the same at any gravity.
    #[test]
    fn a_true_metre_lifts_the_same_at_any_gravity() {
        let earth = Units::new(1.0);
        for g in [0.05, 0.3, 2.0, 5.0] {
            let units = Units::new(g);
            for crust in [CrustType::Continental as u8, CrustType::Oceanic as u8] {
                let ratio = units.sediment_lift(crust) / earth.sediment_lift(crust);
                assert!((ratio - 1.0).abs() < 1e-5, "{ratio} at {g} g");
            }
            assert!((units.rock_lift() / earth.rock_lift() - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn the_default_planet_has_the_default_gravity() {
        assert_eq!(PlanetConfig::default().g_rel() as f32, DEFAULT_GRAVITY);
    }

    /// The push of thick crust against normal crust, relative to the default planet.
    #[test]
    fn crust_at_its_limit_pushes_as_hard_on_any_planet() {
        let push =
            |thick: f32, gravity: f32| gravity * (thick * thick - CONT_THICKNESS * CONT_THICKNESS);
        for km in [52.0, 65.0, 80.0] {
            let earth = Units::new(DEFAULT_GRAVITY).thickness_limit(km);
            assert_eq!(earth, km);
            for gravity in [0.05, 0.3, 0.5, 2.0, 5.0] {
                let limit = Units::new(gravity * DEFAULT_GRAVITY).thickness_limit(km);
                let ratio = push(limit, gravity) / push(km, 1.0);
                assert!(
                    (ratio - 1.0).abs() < 1e-3,
                    "{ratio} for {km} km at {gravity} g"
                );
            }
        }
    }
}
