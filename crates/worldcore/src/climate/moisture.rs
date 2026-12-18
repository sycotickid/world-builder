//! Moisture transport and precipitation (SPEC §6.6.5). Column water vapour `W` (mm) is
//! advected semi-Lagrangian along the monthly wind and relaxed to a monthly steady state:
//! `W⁺ = (W(departure) + E·Δt)/(1 + k·Δt)`, `P = k·W⁺` plus any excess over saturation.
//! The precipitation rate `k` combines orographic lift, low-level convergence (ITCZ,
//! monsoons), fronts along the storm tracks and convection; descent and divergence dry.

use rayon::prelude::*;

use super::atmosphere::sat_vapour_hpa;
use super::circulation::Itcz;
use super::ebm::sea_ice;
use super::geom::Geo;
use crate::math::{self, smoothstep};

const DAY: f64 = 86_400.0;
pub const DAYS_PER_MONTH: f64 = 365.25 / 12.0;
const DT: f64 = 8.0 * 3600.0;
/// Eddy moisture diffusivity (m²/s): background and storm-track increment.
const EDDY_K0: f64 = 9e5;
const EDDY_K1: f64 = 1.5e6;

pub struct MoistureInput<'a> {
    pub geo: &'a Geo<'a>,
    pub radius_m: f64,
    /// Land elevation (m, ≥ 0; ocean = 0), ideally smoothed: drives orographic lift.
    pub elev: &'a [f64],
    /// Land fraction.
    pub land: &'a [f64],
    /// Surface air temperature (°C).
    pub t_surf: &'a [[f64; 12]],
    /// Sea-surface temperature (°C) for ocean evaporation.
    pub sst: &'a [[f64; 12]],
    pub wind: &'a [[[f64; 2]; 12]],
    pub itcz: &'a Itcz,
    /// Storm-track factor per cell and month.
    pub storm: &'a [[f64; 12]],
    /// Semi-Lagrangian steps per month (8 h each).
    pub steps: usize,
    /// Large-scale wind divergence (s⁻¹) per cell and month; computed from `wind` if `None`.
    pub div: Option<&'a [[f64; 12]]>,
}

pub struct MoistureOutput {
    /// mm per month.
    pub precip: Vec<[f64; 12]>,
    /// Evaporation mm per month.
    pub evap: Vec<[f64; 12]>,
}

/// Saturation column water vapour (mm) at surface temperature.
#[inline]
fn w_sat(t: f64) -> f64 {
    1.5 + 1.6 * sat_vapour_hpa(t)
}

pub fn simulate(inp: &MoistureInput) -> MoistureOutput {
    let geo = inp.geo;
    let mesh = geo.mesh;
    let n = geo.len();
    let r = inp.radius_m;
    let es20 = sat_vapour_hpa(20.0);
    let gz: Vec<[f64; 2]> = (0..n)
        .into_par_iter()
        .map(|c| {
            let g = geo.grad(inp.elev, c);
            [g[0] / r, g[1] / r]
        })
        .collect();
    let mut precip = vec![[0.0; 12]; n];
    let mut evap = vec![[0.0; 12]; n];
    let mut w: Vec<f64> = (0..n).map(|c| 0.5 * w_sat(inp.t_surf[c][0])).collect();
    let mut p_prev: Vec<f64> = vec![2.0 / DAY; n];
    // Spin up through December first so January starts from a December state.
    for (pass, m) in std::iter::once(11).chain(0..12).enumerate() {
        let u3: Vec<[f64; 3]> = (0..n).map(|c| geo.to3(c, inp.wind[c][m])).collect();
        struct Cell {
            tri: [[u32; 3]; 3],
            wt: [[f64; 3]; 3],
            rate: f64,
            e_ocean: f64,
            pet: f64,
            wsat: f64,
            /// Continuity factor 1 − ∇·u Δt: convergence piles vapour up, divergence dilutes.
            cont: f64,
        }
        let cells: Vec<Cell> = (0..n)
            .into_par_iter()
            .map(|c| {
                let p = mesh.points[c];
                let dep = math::normalize(math::sub(p, math::scale(u3[c], DT / r)));
                // Transient eddies mix moisture meridionally (strongest along storm tracks):
                // sample the departure field at ±s north/south, s = √(4·K·Δt).
                let k_eddy = EDDY_K0 + EDDY_K1 * inp.storm[c][m];
                let s = math::sqrt(4.0 * k_eddy * DT) / r;
                let off = math::scale(geo.north[c], s);
                let mut tri = [[0u32; 3]; 3];
                let mut wt = [[0.0; 3]; 3];
                for (k, q) in [dep, math::add(dep, off), math::sub(dep, off)]
                    .into_iter()
                    .enumerate()
                {
                    let (t, w, _) = mesh.locate(math::normalize(q), Some(c as u32));
                    let sw = if k == 0 { 0.5 } else { 0.25 };
                    tri[k] = t;
                    wt[k] = [w[0] * sw, w[1] * sw, w[2] * sw];
                }
                let u = inp.wind[c][m];
                let speed = math::sqrt(u[0] * u[0] + u[1] * u[1]);
                let div = match inp.div {
                    Some(d) => d[c][m],
                    None => geo.div(&u3, c) / r,
                };
                let w_oro = (u[0] * gz[c][0] + u[1] * gz[c][1]).clamp(-0.4, 0.3);
                let t = inp.t_surf[c][m];
                let land = inp.land[c];
                let lat = geo.lat[c].to_degrees();
                let d_itcz = (lat - inp.itcz.at(m, geo.lon_deg[c])) / 7.0;
                let mut rate = 0.1 / DAY / (1.0 + div.max(0.0) / 5e-6)
                    + 2.0 * (-div).max(0.0)
                    + 0.45 / DAY * math::exp(-d_itcz * d_itcz)
                    + 0.6 / DAY * inp.storm[c][m]
                    + 0.3 / DAY * smoothstep(20.0, 30.0, t) * (0.6 + 0.4 * land)
                    + 0.6 * w_oro.max(0.0) / 2500.0;
                // Descending (lee) air warms and dries.
                rate *= math::exp(-(-w_oro).max(0.0) / 0.08);
                let sst = inp.sst[c][m];
                let e_ocean = (1.0 - land)
                    * (1.0 - sea_ice(sst))
                    * 3.6
                    * math::pow(sat_vapour_hpa(sst) / es20, 0.75)
                    * (0.5 + 0.07 * speed)
                    / DAY;
                let pet = land * (0.2 + 0.16 * t.max(0.0)) / DAY;
                Cell {
                    tri,
                    wt,
                    rate,
                    e_ocean,
                    pet,
                    wsat: w_sat(t),
                    cont: (1.0 - 0.6 * div * DT).clamp(0.3, 2.0),
                }
            })
            .collect();
        let steps = if pass == 0 { inp.steps * 2 } else { inp.steps };
        let avg_from = steps / 2;
        let mut p_acc = vec![0.0; n];
        let mut e_acc = vec![0.0; n];
        let mut w_next = vec![0.0; n];
        const CHUNK: usize = 4096;
        for step in 0..steps {
            let acc = step >= avg_from;
            let w_old = &w;
            w_next
                .par_chunks_mut(CHUNK)
                .zip(p_prev.par_chunks_mut(CHUNK))
                .zip(p_acc.par_chunks_mut(CHUNK))
                .zip(e_acc.par_chunks_mut(CHUNK))
                .enumerate()
                .for_each(|(ci, (((wn_c, pp_c), pa_c), ea_c))| {
                    for i in 0..wn_c.len() {
                        let k = &cells[ci * CHUNK + i];
                        let mut wd = 0.0;
                        for s in 0..3 {
                            wd += w_old[k.tri[s][0] as usize] * k.wt[s][0]
                                + w_old[k.tri[s][1] as usize] * k.wt[s][1]
                                + w_old[k.tri[s][2] as usize] * k.wt[s][2];
                        }
                        let e = k.e_ocean + (0.6 * pp_c[i]).min(k.pet);
                        let mut wn = (wd * k.cont + e * DT) / (1.0 + k.rate * DT);
                        let mut pr = k.rate * wn;
                        if wn > k.wsat {
                            pr += (wn - k.wsat) / DT;
                            wn = k.wsat;
                        }
                        wn_c[i] = wn;
                        pp_c[i] = pr;
                        if acc {
                            pa_c[i] += pr;
                            ea_c[i] += e;
                        }
                    }
                });
            std::mem::swap(&mut w, &mut w_next);
        }
        if pass > 0 {
            let scale = DAY * DAYS_PER_MONTH / (steps - avg_from) as f64;
            for c in 0..n {
                precip[c][m] = p_acc[c] * scale;
                evap[c][m] = e_acc[c] * scale;
            }
        }
    }
    MoistureOutput { precip, evap }
}
