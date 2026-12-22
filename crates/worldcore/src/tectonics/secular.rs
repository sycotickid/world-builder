//! Planet age and secular cooling (SPEC §6.2 step 9b; research R17 / early-earth S1).
//!
//! With `tectonics.secularCooling` on, the mantle cools over the run: the planet's absolute
//! age at each step sets the mantle potential temperature (Herzberg, Condie & Korenaga
//! 2010), which scales tectonic vigour (`mantle_heat`: plate speeds, rifting, arc and plume
//! output) and the melt fraction under ridges and plumes (CO₂ degassing per unit of magma,
//! used by `carbon`). All of it is a pure function of time, so checkpoints stay exact.

use super::sim::SimParams;
use crate::config::{SecularCooling, WorldConfig};
use crate::math;

/// Mantle potential temperature (°C) at absolute planet age `age_gyr`: ≈ 1600 °C up to
/// 1.5 Gyr, 1550 °C at 2.0 Gyr (the 2.5–3.0 Ga peak), 1350 °C today (4.5 Gyr), cooling on
/// at the same ≈ 80 K/Gyr afterwards (floor 1100 °C).
pub fn mantle_tp_c(age_gyr: f64) -> f64 {
    if age_gyr <= 1.5 {
        1600.0
    } else if age_gyr <= 2.0 {
        1600.0 - 100.0 * (age_gyr - 1.5)
    } else {
        (1550.0 - 80.0 * (age_gyr - 2.0)).max(1100.0)
    }
}

/// Tectonic vigour relative to today (multiplies `mantle_heat`).
pub fn vigour(mode: SecularCooling, age_gyr: f64) -> f64 {
    match mode {
        SecularCooling::Off => 1.0,
        // Korenaga 2006: thicker, dehydrated lithosphere under a hotter mantle → slower
        // plates in the past.
        SecularCooling::Sluggish => 0.5 + 0.5 * math::smoothstep(2.0, 4.5, age_gyr),
        // Boundary-layer (Nusselt–Rayleigh) scaling: faster convection when hotter.
        SecularCooling::Conventional => {
            let x = (mantle_tp_c(age_gyr) - 1000.0) / 350.0;
            (x * x).clamp(0.5, 3.0)
        }
    }
}

/// Mantle melt (and CO₂ degassing per unit of spreading or plume flux) relative to today:
/// decompression melting starts near 1100 °C, so melt productivity ∝ Tp − 1100.
pub fn degas(age_gyr: f64) -> f64 {
    ((mantle_tp_c(age_gyr) - 1100.0) / 250.0).clamp(0.3, 2.5)
}

/// The run's secular-cooling mode and planet age, enough to evaluate the vigour at any
/// simulation time. `SimState` keeps one so the plume birth schedule follows the vigour at
/// each birth without the run's parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    pub mode: SecularCooling,
    /// Planet age (Gyr) at the end of the timeline.
    pub planet_age_gyr: f64,
    pub end_myr: f64,
}

impl Clock {
    pub fn of(world: &WorldConfig) -> Self {
        Self {
            mode: world.tectonics.secular_cooling,
            planet_age_gyr: world.tectonics.planet_age_gyr,
            end_myr: world.timeline.duration_myr,
        }
    }

    /// Absolute planet age (Gyr) at simulation time `t_myr`.
    pub fn age_gyr(&self, t_myr: f64) -> f64 {
        (self.planet_age_gyr - (self.end_myr - t_myr) / 1000.0).clamp(0.05, 12.0)
    }

    /// Tectonic vigour relative to today at simulation time `t_myr` (1 with cooling off).
    pub fn vigour_at(&self, t_myr: f64) -> f64 {
        vigour(self.mode, self.age_gyr(t_myr))
    }
}

/// Absolute planet age (Gyr) at simulation time `t_myr`.
pub fn age_gyr(p: &SimParams, t_myr: f64) -> f64 {
    Clock::of(&p.world).age_gyr(t_myr)
}

/// Parameters for the step starting at `t_myr`, or `None` when secular cooling is off
/// (the run's parameters apply unchanged).
pub fn params_at(p: &SimParams, t_myr: f64) -> Option<SimParams> {
    let mode = p.world.tectonics.secular_cooling;
    if mode == SecularCooling::Off {
        return None;
    }
    let age = age_gyr(p, t_myr);
    let mut q = p.clone();
    q.mantle_heat =
        (p.world.tectonics.mantle_heat.clamp(0.1, 4.0) * vigour(mode, age)).clamp(0.05, 8.0);
    q.degas = degas(age);
    Some(q)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WorldConfig;

    #[test]
    fn today_is_neutral_and_the_past_differs_by_mode() {
        assert!((vigour(SecularCooling::Sluggish, 4.5) - 1.0).abs() < 1e-9);
        assert!((vigour(SecularCooling::Conventional, 4.5) - 1.0).abs() < 0.05);
        assert!((degas(4.5) - 1.0).abs() < 1e-9);
        // 3 Ga: sluggish plates half speed, conventional faster, more melt either way.
        assert!(vigour(SecularCooling::Sluggish, 1.5) < 0.55);
        assert!(vigour(SecularCooling::Conventional, 1.5) > 2.0);
        assert!(degas(1.5) > 1.7);
    }

    #[test]
    fn off_leaves_params_untouched_and_age_tracks_time() {
        let mut cfg = WorldConfig::default();
        let p = SimParams::from_config(&cfg);
        assert!(params_at(&p, 100.0).is_none());
        cfg.tectonics.secular_cooling = SecularCooling::Sluggish;
        cfg.tectonics.planet_age_gyr = 3.0;
        cfg.timeline.duration_myr = 1000.0;
        let p = SimParams::from_config(&cfg);
        assert!((age_gyr(&p, 0.0) - 2.0).abs() < 1e-9);
        assert!((age_gyr(&p, 1000.0) - 3.0).abs() < 1e-9);
        let early = params_at(&p, 0.0).unwrap();
        let late = params_at(&p, 1000.0).unwrap();
        assert!(early.mantle_heat < late.mantle_heat);
        assert!(early.degas > late.degas);
    }
}
