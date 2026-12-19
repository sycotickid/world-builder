//! Equilibrium ice sheets (SPEC §6.6, §6.8). Ice sheets are bistable: a thick sheet stands
//! high in cold air and reflects most sunlight, so it survives a climate in which bare ground
//! would never glaciate (Greenland today). The extent is therefore found from a glacial
//! starting state and the surface mass balance of the sheet itself:
//!
//! 1. **Start.** With ice-age cycles, every land cell connected to an accumulation area and
//!    cool enough in summer at the glacial maximum is ice covered (the glacial extent).
//!    Without them, only cells that gain mass as bare, snow-covered ground start iced.
//! 2. **Thickness.** A perfectly plastic (Nye) profile `H = √(2·h₀·d)` from the distance `d`
//!    to the ice margin, `h₀ = τ/(ρ_i·g)` for a 100 kPa yield stress, capped at 4 km. Bedrock
//!    sinks isostatically by `ρ_i/ρ_m ≈ 0.3·H`, so the surface rises by `0.7·H`.
//! 3. **Mass balance.** Monthly snowfall (precipitation below about +1 °C) minus
//!    positive-degree-day melt (degree-day factor 7 mm w.e. K⁻¹ day⁻¹ with a 4 K
//!    within-month spread), at the ice-surface temperature: lapse-rate cooling of the raised
//!    surface plus the absorbed sunlight the ice reflects in months when bare ground would
//!    be snow free.
//! 4. **Equilibrium.** A sheet whose integrated balance is negative loses its ablating
//!    margin; one in surplus advances into land that gains mass as a thin margin. Repeat,
//!    recomputing thickness, until the extent stops changing.
//!
//! Small mountain glaciers are left to the epoch stage; the sheets found here feed back on
//! the climate (albedo and surface height) and set the recent epoch's present-day ice.

use crate::graph;
use crate::math::{self, smoothstep};
use crate::mesh::SphereMesh;

/// Nye yield height `τ/(ρ_i·g)` (m) at Earth gravity.
const NYE_H0: f64 = 100.0e3 / (917.0 * 9.81);
/// Maximum sheet thickness (m).
const MAX_THICKNESS: f64 = 4000.0;
/// Share of the thickness that raises the surface (the rest depresses the bed).
pub const SURFACE_RISE: f64 = 0.7;
/// Degree-day factor (mm w.e. per K per day) and within-month temperature spread (K).
const DDF: f64 = 7.0;
const PDD_SIGMA: f64 = 4.0;
/// Summer cooling (K per W/m² of top-of-atmosphere insolation) of an ice surface relative
/// to snow-free bare ground: about half the albedo contrast (0.75 vs 0.15) reaches the
/// planetary albedo, damped by ≈ 15 W m⁻² K⁻¹ of local radiative and transport response.
const ALBEDO_COOLING: f64 = 0.5 * 0.6 / 15.0;
/// Glacial maximum: global cooling (K, scaled by polar amplification) and dryness.
const LGM_COOLING: f64 = 6.0;
const LGM_PRECIP: f64 = 0.7;
/// Summers warmer than this (°C, bare ground at the glacial maximum) stop the glacial sheet.
const LGM_ABLATION_T: f64 = 10.0;
/// Iteration cap for the equilibrium search.
const MAX_ITER: usize = 48;

pub struct IceInput<'a> {
    pub mesh: &'a SphereMesh,
    pub radius_km: f64,
    pub gravity_rel: f64,
    pub land: &'a [bool],
    /// Bare-ground surface temperature (°C) per cell and month.
    pub t_surf: &'a [[f64; 12]],
    /// Precipitation (mm per month).
    pub precip: &'a [[f64; 12]],
    /// Top-of-atmosphere insolation (W/m²) per cell and month.
    pub insolation: &'a [[f64; 12]],
    pub lapse: f64,
    pub ice_ages: bool,
    /// The elevation already includes the ice (imported ice-surface topography): thickness
    /// is still estimated, but does not raise the surface.
    pub surface_includes_ice: bool,
}

#[inline]
fn pdd(t: f64) -> f64 {
    // Expected positive part of a normally distributed temperature (logistic-CDF form).
    let s = PDD_SIGMA;
    let x = t / s;
    let cdf = 1.0 / (1.0 + math::exp(-1.702 * x));
    let pdf = math::exp(-0.5 * x * x) / math::sqrt(math::TAU);
    (s * pdf + t * cdf).max(0.0)
}

const DAYS: f64 = 365.25 / 12.0;

impl IceInput<'_> {
    /// Annual surface mass balance (mm w.e.) of an ice surface raised by `rise` metres,
    /// with an extra uniform temperature offset `dt` and precipitation factor `pf`.
    fn balance(&self, c: usize, rise: f64, dt: f64, pf: f64) -> f64 {
        let mut b = 0.0;
        for m in 0..12 {
            let bare = self.t_surf[c][m] + dt;
            // Bare ground is snow covered (and as bright as ice) below about −5 °C.
            let snow_free = smoothstep(-5.0, 1.0, bare);
            let t = bare - self.lapse * rise - ALBEDO_COOLING * self.insolation[c][m] * snow_free;
            let snow = smoothstep(2.5, -0.5, t);
            b += pf * self.precip[c][m] * snow - DDF * DAYS * pdd(t);
        }
        b
    }

    fn rise(&self, h: f64) -> f64 {
        if self.surface_includes_ice {
            0.0
        } else {
            SURFACE_RISE * h
        }
    }

    /// Nye thickness for every cell of `ice` (0 elsewhere).
    fn thickness(&self, ice: &[bool]) -> Vec<f64> {
        let mesh = self.mesh;
        let n = mesh.len();
        // Margin: cells outside the sheet next to it; distances run through the sheet.
        let margin: Vec<usize> = (0..n)
            .filter(|&c| !ice[c] && mesh.neighbors(c).iter().any(|&nb| ice[nb as usize]))
            .collect();
        let r_m = self.radius_km * 1000.0;
        let h0 = NYE_H0 / self.gravity_rel.max(0.1);
        let max_d = (MAX_THICKNESS * MAX_THICKNESS / (2.0 * h0)) / r_m;
        let d = graph::distance_field(mesh, margin, |c| ice[c], max_d);
        let half = 0.5 * mesh.spacing * r_m;
        (0..n)
            .map(|c| {
                if !ice[c] {
                    return 0.0;
                }
                let dm = if d[c].is_finite() {
                    f64::from(d[c]) * r_m
                } else {
                    max_d * r_m
                };
                // Distance to the margin itself (half a cell inside the boundary edge).
                let dm = (dm - half).max(half);
                math::sqrt(2.0 * h0 * dm).min(MAX_THICKNESS)
            })
            .collect()
    }

    /// Equilibrium ice-sheet thickness (m) per cell.
    ///
    /// A sheet survives while its *integrated* surface mass balance is non-negative: the
    /// interior's accumulation flows out to feed an ablation zone at the margin (Greenland).
    /// A sheet with a net loss retreats, dropping its ablating margin ring by ring until the
    /// balance closes; a sheet in surplus advances into neighbouring land that would gain
    /// mass as a thin margin.
    pub fn equilibrium(&self) -> Vec<f32> {
        let mesh = self.mesh;
        let n = mesh.len();
        let margin_h = math::sqrt(2.0 * NYE_H0 * 0.5 * mesh.spacing * self.radius_km * 1e3);
        let mut ice = self.start();
        let mut prev: Vec<bool> = Vec::new();
        let mut h = vec![0.0; n];
        for _ in 0..MAX_ITER {
            h = self.thickness(&ice);
            let b: Vec<f64> = (0..n)
                .map(|c| {
                    if ice[c] {
                        self.balance(c, self.rise(h[c]), 0.0, 1.0)
                    } else {
                        0.0
                    }
                })
                .collect();
            let mut next = ice.clone();
            // Connected sheets, in cell order.
            let mut comp = vec![u32::MAX; n];
            let mut members: Vec<usize> = Vec::new();
            let mut stack: Vec<usize> = Vec::new();
            for seed in 0..n {
                if !ice[seed] || comp[seed] != u32::MAX {
                    continue;
                }
                members.clear();
                comp[seed] = seed as u32;
                stack.push(seed);
                while let Some(c) = stack.pop() {
                    members.push(c);
                    for &nb in mesh.neighbors(c) {
                        let nb = nb as usize;
                        if ice[nb] && comp[nb] == u32::MAX {
                            comp[nb] = seed as u32;
                            stack.push(nb);
                        }
                    }
                }
                members.sort_unstable();
                let mut total: f64 = members.iter().map(|&c| mesh.area[c] * b[c]).sum();
                if total >= 0.0 {
                    // Advance: thin new margin cells that gain mass.
                    for &c in &members {
                        for &nb in mesh.neighbors(c) {
                            let nb = nb as usize;
                            if self.land[nb]
                                && !ice[nb]
                                && !next[nb]
                                && self.balance(nb, self.rise(margin_h), 0.0, 1.0) >= 0.0
                            {
                                next[nb] = true;
                            }
                        }
                    }
                    continue;
                }
                // Retreat: drop ablating margin rings (at the current thickness) until the
                // sheet's balance closes or no ablating margin is left.
                loop {
                    let ring: Vec<usize> = members
                        .iter()
                        .copied()
                        .filter(|&c| {
                            next[c]
                                && b[c] < 0.0
                                && mesh.neighbors(c).iter().any(|&nb| !next[nb as usize])
                        })
                        .collect();
                    if ring.is_empty() {
                        break;
                    }
                    for &c in &ring {
                        next[c] = false;
                        total -= mesh.area[c] * b[c];
                    }
                    if total >= 0.0 {
                        break;
                    }
                }
            }
            if next == ice || next == prev {
                break;
            }
            prev = std::mem::replace(&mut ice, next);
        }
        if ice.iter().any(|&i| i) {
            h = self.thickness(&ice);
        }
        h.into_iter().map(|v| v as f32).collect()
    }

    /// Starting extent: glacial maximum (with ice ages) or bare-ground accumulation areas.
    fn start(&self) -> Vec<bool> {
        let mesh = self.mesh;
        let n = mesh.len();
        if !self.ice_ages {
            return (0..n)
                .map(|c| self.land[c] && self.balance(c, 0.0, 0.0, 1.0) >= 0.0)
                .collect();
        }
        // Glacial cooling with polar amplification (as the recent-epoch stage).
        let cool = |c: usize| -LGM_COOLING * (0.5 + 1.5 * mesh.points[c][2].abs());
        let summer_ok = |c: usize| {
            let tmax = self.t_surf[c].iter().copied().fold(f64::MIN, f64::max);
            tmax + cool(c) < LGM_ABLATION_T
        };
        let mut ice = vec![false; n];
        let mut stack: Vec<usize> = (0..n)
            .filter(|&c| {
                self.land[c] && summer_ok(c) && self.balance(c, 0.0, cool(c), LGM_PRECIP) >= 0.0
            })
            .collect();
        for &c in &stack {
            ice[c] = true;
        }
        while let Some(c) = stack.pop() {
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if !ice[nb] && self.land[nb] && summer_ok(nb) {
                    ice[nb] = true;
                    stack.push(nb);
                }
            }
        }
        ice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdd_limits() {
        assert!(pdd(-20.0) < 1e-3);
        assert!((pdd(20.0) - 20.0).abs() < 1e-2);
        assert!((pdd(0.0) - PDD_SIGMA / math::sqrt(math::TAU)).abs() < 1e-9);
    }

    #[test]
    fn nye_thickness_scale() {
        // ≈ 3.3 km of ice 500 km inside the margin.
        let h = math::sqrt(2.0 * NYE_H0 * 500e3);
        assert!(h > 3000.0 && h < 3600.0, "{h}");
    }
}
