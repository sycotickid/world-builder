//! Conversion between true thicknesses and the load the crust is measured by.
//!
//! Sediment, strata, volcanic piles, erosion and deposits are true metres. Crust thickness
//! (`SimState::thick`, `Geology::thickness`) is counted by load, in km at the default
//! planet's gravity: the same crust stands 1/g as high (`isostasy`), so plate forces build
//! higher ranges on small planets. Where rock moves between the two, a true metre is
//! g / g_default metres of load. It then lifts or lowers the surface by a ratio of
//! densities, whatever the gravity.

use crate::config::PlanetConfig;

use super::OCEAN_THICKNESS;
use super::surface::{ROCK_LIFT, sediment_lift};

/// See the module docs. Every conversion is exactly 1 on the default planet.
#[derive(Clone, Copy, Debug)]
pub struct Units {
    g: f32,
    load_per_metre: f32,
}

impl Units {
    pub fn new(g_rel: f32) -> Self {
        Self {
            g: g_rel,
            load_per_metre: g_rel / PlanetConfig::default().g_rel() as f32,
        }
    }

    /// Load of a true thickness, in the same unit (m or km).
    #[inline]
    pub fn load(self, thickness: f32) -> f32 {
        thickness * self.load_per_metre
    }

    /// Depth below which rock carries the pressure found at `depth` on the default planet.
    #[inline]
    pub fn same_pressure(self, depth: f32) -> f32 {
        depth / self.load_per_metre
    }

    /// Surface change (m) per true metre of sediment on crust type `crust`.
    #[inline]
    pub fn sediment_lift(self, crust: u8) -> f32 {
        self.load(sediment_lift(crust, self.g))
    }

    /// Surface change (m) per true metre of crustal rock.
    #[inline]
    pub fn rock_lift(self) -> f32 {
        self.load(ROCK_LIFT / self.g)
    }

    /// Crust (km of load) of ocean floor that melt has thickened to `km` in all.
    #[inline]
    pub fn thickened_floor(self, km: f32) -> f32 {
        OCEAN_THICKNESS + self.load(km - OCEAN_THICKNESS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
