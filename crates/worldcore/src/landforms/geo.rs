//! Rock and uplift properties the surface processes read from `Geology`.
//!
//! Deep-time surface evolution (plate history) will expose per-cell rock erodibility,
//! sediment cover, recent uplift, eroded relief and exhumation on `Geology`. Until those
//! fields are merged, each accessor derives a fallback from crust type, crust age, the
//! present uplift rate and the terrain. Every accessor is marked `CONTRACT`: switching
//! to the real field is a one-line change per accessor.

use crate::tectonics::{CrustType, Geology};

use super::Sculpt;

/// Rock types the fallbacks distinguish.
fn crust(g: &Geology, c: usize) -> CrustType {
    CrustType::from_u8(g.crust[c])
}

fn ok(g: &Geology, n: usize) -> bool {
    g.crust.len() == n
}

/// Rock erodibility in [0.2, 1]: 0.2 hard basement … 0.6 volcanic … 1 soft sediment.
///
/// CONTRACT: switch to `g.erodibility[c]` once merged.
pub fn erodibility(s: &Sculpt<'_>, c: usize) -> f32 {
    let Some(g) = s.w.geology.as_ref().filter(|g| ok(g, s.n())) else {
        return soft_cover_proxy(s, c);
    };
    match crust(g, c) {
        CrustType::Craton => 0.25,
        CrustType::Orogen => 0.35,
        CrustType::VolcanicArc | CrustType::Oceanic => 0.6,
        CrustType::Rift => 0.8,
        CrustType::Continental => {
            // Young continental crust and low platforms carry soft sedimentary cover.
            let young = 1.0 - (g.crust_age[c] / 1500.0).clamp(0.0, 1.0);
            (0.4 + 0.25 * young + 0.3 * low_platform(s, c)).min(1.0)
        }
    }
}

/// Erodibility of the rock below the sediment cover (basement).
///
/// CONTRACT: derive from `g.erodibility` and `g.sediment_m` once merged (the basement is
/// the rock exposed once incision exceeds the cover).
pub fn basement_erodibility(s: &Sculpt<'_>, c: usize) -> f32 {
    match s.w.geology.as_ref().filter(|g| ok(g, s.n())) {
        Some(g) if crust(g, c) == CrustType::VolcanicArc => 0.6,
        _ => 0.2,
    }
}

/// Sediment / soft-strata thickness over basement (m).
///
/// CONTRACT: switch to `g.sediment_m[c]` once merged.
pub fn sediment_m(s: &Sculpt<'_>, c: usize) -> f32 {
    let Some(g) = s.w.geology.as_ref().filter(|g| ok(g, s.n())) else {
        return 600.0 + 900.0 * soft_cover_proxy(s, c);
    };
    match crust(g, c) {
        CrustType::Craton => 150.0,
        CrustType::Orogen => 50.0,
        CrustType::VolcanicArc | CrustType::Oceanic => 300.0,
        CrustType::Rift => 2500.0,
        CrustType::Continental => 400.0 + 1400.0 * low_platform(s, c),
    }
}

/// Cumulative surface uplift over roughly the last 20 Myr (m).
///
/// CONTRACT: switch to `g.uplift_recent_m[c]` once merged.
pub fn uplift_recent_m(s: &Sculpt<'_>, c: usize) -> f32 {
    // Present rate (m/Myr) sustained over the window, plus the height of elevated
    // low-relief plateaus (they were raised as a block; rivers on them are not yet graded
    // to it).
    let rate =
        s.w.geology
            .as_ref()
            .filter(|g| g.uplift.len() == s.n())
            .map_or(0.0, |g| g.uplift[c].max(0.0));
    let plateau = 0.6 * (s.e_smooth[c] - 350.0).max(0.0) * (1.0 - 0.5 * s.rough[c]);
    (rate * FALLBACK_WINDOW_MYR).min(4000.0).max(plateau)
}

/// Present uplift rate (m/Myr) for graded-slope estimates.
///
/// CONTRACT: `g.uplift_recent_m[c] / 20.0` (its ~20 Myr window) once merged.
pub fn uplift_rate(s: &Sculpt<'_>, c: usize) -> f32 {
    s.w.geology
        .as_ref()
        .filter(|g| g.uplift.len() == s.n())
        .map_or(0.0, |g| g.uplift[c].max(0.0))
}

/// Without the deep-time field only the uplift since the incision window began (Myr)
/// is out of equilibrium: the hydrology stage already graded the rivers to older uplift.
const FALLBACK_WINDOW_MYR: f32 = 5.0;

/// Low, smooth continental platform (0–1): where sedimentary cover is thick.
fn low_platform(s: &Sculpt<'_>, c: usize) -> f32 {
    let low = 1.0 - ((s.e_smooth[c] - 200.0) / 1800.0).clamp(0.0, 1.0);
    0.5 * low + 0.5 * (1.0 - s.rough[c])
}

/// Soft-cover proxy (0–1) without geology: smooth terrain is sediment-covered.
fn soft_cover_proxy(s: &Sculpt<'_>, c: usize) -> f32 {
    0.35 + 0.5 * (1.0 - s.rough[c])
}
