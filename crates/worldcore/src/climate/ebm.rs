//! 2D Budyko–Sellers energy balance model on the coarse climate grid (SPEC §6.6.1):
//! `C·∂T/∂t = Q(1 − α) − (A − ΔF + B·T) + ∇·(D∇T) + F_ocean`.
//!
//! The state is the sea-level-equivalent air temperature `T` (°C); surface temperature is
//! `T − Γ·z`. Monthly backward-Euler steps; each step solves a symmetric positive definite
//! system (area-weighted, finite-volume diffusion with weights ℓ/d) by Jacobi-preconditioned
//! conjugate gradients with sequential (deterministic) reductions.

use rayon::prelude::*;

use super::atmosphere::Radiative;
use super::geom::Geo;
use super::solar::MONTH_SECONDS;
use crate::math::{self, lerp, smoothstep};

/// Ocean mixed layer (40 m of water), sea ice, and land effective heat capacities (J m⁻² K⁻¹).
pub const C_OCEAN: f64 = 4.18e6 * 40.0;
pub const C_ICE: f64 = 1.2e7;
pub const C_LAND: f64 = 5.0e6;

/// Per-cell surface description for the EBM.
#[derive(Clone, Debug, Default)]
pub struct Surface {
    /// Land fraction 0..1.
    pub land: Vec<f64>,
    /// Mean elevation of the land part (m, ≥ 0).
    pub zland: Vec<f64>,
    /// Aridity 0 (humid) .. 1 (desert) of the land part.
    pub arid: Vec<f64>,
    /// Extra heating from ocean heat transport anomalies (W/m², annual).
    pub ocean_flux: Vec<f64>,
}

/// Sea-ice cover (0..1) from the sea-level temperature of an ocean cell.
#[inline]
pub fn sea_ice(t: f64) -> f64 {
    smoothstep(-1.0, -9.0, t)
}

/// Snow cover (0..1) from land surface temperature.
#[inline]
pub fn snow(t_surface: f64) -> f64 {
    smoothstep(1.0, -9.0, t_surface)
}

/// Surface albedo of a (possibly mixed) cell.
#[inline]
pub fn surface_albedo(t: f64, land: f64, zland: f64, arid: f64, lapse: f64) -> f64 {
    let a_o = lerp(0.08, 0.55, sea_ice(t));
    let a_l = lerp(lerp(0.15, 0.32, arid), 0.62, snow(t - lapse * zland));
    lerp(a_o, a_l, land)
}

/// Planetary (top-of-atmosphere) albedo: clouds plus attenuated surface albedo, with a
/// zenith-angle/cloudiness term increasing poleward (Legendre P₂).
#[inline]
pub fn planetary_albedo(a_s: f64, sinlat: f64, aerosol: f64) -> f64 {
    let p2 = 0.5 * (3.0 * sinlat * sinlat - 1.0);
    (0.20 + 0.5 * a_s + 0.10 * p2 + aerosol).clamp(0.05, 0.9)
}

#[inline]
pub fn heat_capacity(t: f64, land: f64) -> f64 {
    lerp(lerp(C_OCEAN, C_ICE, sea_ice(t)), C_LAND, land)
}

/// Converged seasonal cycle.
#[derive(Clone, Debug)]
pub struct State {
    /// Monthly-mean sea-level temperature per cell (°C).
    pub monthly: Vec<[f64; 12]>,
    /// Temperature at the end of December (restart state).
    pub end: Vec<f64>,
    pub years: usize,
    pub cg_iterations: usize,
}

/// Jacobi-preconditioned CG for `(diag + L)·x = b`, `L` the graph Laplacian with per-slot
/// weights `dk`.
/// Stops when the preconditioned residual (≈ temperature error, K) is below `tol` in every
/// cell. Returns the iteration count.
pub fn solve_cg(
    geo: &Geo,
    diag: &[f64],
    dk: &[f64],
    b: &[f64],
    x: &mut [f64],
    tol: f64,
    max_iter: usize,
) -> usize {
    const CHUNK: usize = 2048;
    let n = x.len();
    let mesh = geo.mesh;
    let matvec = |v: &[f64], out: &mut [f64]| {
        out.par_chunks_mut(CHUNK)
            .enumerate()
            .for_each(|(ci, chunk)| {
                for (k, o) in chunk.iter_mut().enumerate() {
                    let i = ci * CHUNK + k;
                    let vi = v[i];
                    let mut s = 0.0;
                    for k in geo.slots(i) {
                        s += dk[k] * (vi - v[mesh.nbr[k] as usize]);
                    }
                    *o = diag[i] * vi + s;
                }
            });
    };
    let dot = |a: &[f64], b: &[f64]| -> f64 { a.iter().zip(b).map(|(x, y)| x * y).sum() };
    let pre: Vec<f64> = (0..n)
        .map(|i| 1.0 / (diag[i] + geo.slots(i).map(|k| dk[k]).sum::<f64>()))
        .collect();
    let mut ap = vec![0.0; n];
    matvec(x, &mut ap);
    let mut r: Vec<f64> = (0..n).map(|i| b[i] - ap[i]).collect();
    let mut z: Vec<f64> = (0..n).map(|i| r[i] * pre[i]).collect();
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    for it in 0..max_iter {
        if z.iter().all(|v| v.abs() < tol) {
            return it;
        }
        matvec(&p, &mut ap);
        let pap = dot(&p, &ap);
        if pap <= 0.0 {
            return it;
        }
        let alpha = rz / pap;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
            z[i] = r[i] * pre[i];
        }
        let rz_new = dot(&r, &z);
        let beta = rz_new / rz;
        rz = rz_new;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
    }
    max_iter
}

pub struct Ebm<'a> {
    pub geo: &'a Geo<'a>,
    pub rad: &'a Radiative,
    /// Monthly-mean insolation per cell.
    pub q: &'a [[f64; 12]],
    pub surf: &'a Surface,
    /// Per-slot diffusion coefficient D·ℓ/d (see [`edge_diffusivity`]).
    pub dk: &'a [f64],
}

const RTOL: f64 = 3e-3;
/// Seasonal cycle is converged when the mean yearly drift is below this (K) and no cell
/// drifts more than 20 times it.
const DRIFT_TOL: f64 = 0.03;
const MAX_CG: usize = 400;

impl Ebm<'_> {
    fn albedo(&self, c: usize, t: f64) -> f64 {
        let s = &self.surf;
        let a_s = surface_albedo(t, s.land[c], s.zland[c], s.arid[c], self.rad.lapse_rate);
        planetary_albedo(a_s, math::sin(self.geo.lat[c]), self.rad.aerosol_albedo)
    }

    fn forcing(&self, c: usize) -> f64 {
        -self.rad.a + self.rad.forcing + self.surf.ocean_flux.get(c).copied().unwrap_or(0.0)
    }

    /// Annual-mean steady state (no heat capacity), albedo iterated with damping.
    pub fn steady_annual(&self) -> (Vec<f64>, usize) {
        let n = self.geo.len();
        let area = &self.geo.mesh.area;
        let qa: Vec<f64> = self
            .q
            .iter()
            .map(|m| m.iter().sum::<f64>() / 12.0)
            .collect();
        let mut t: Vec<f64> = (0..n)
            .map(|c| {
                let s = math::sin(self.geo.lat[c]);
                28.0 - 45.0 * s * s
            })
            .collect();
        let mut alb: Vec<f64> = (0..n).map(|c| self.albedo(c, t[c])).collect();
        let diag: Vec<f64> = area.iter().map(|a| a * self.rad.b).collect();
        let mut iters = 0;
        for _ in 0..6 {
            let rhs: Vec<f64> = (0..n)
                .map(|c| area[c] * (qa[c] * (1.0 - alb[c]) + self.forcing(c)))
                .collect();
            iters += solve_cg(self.geo, &diag, self.dk, &rhs, &mut t, RTOL, MAX_CG);
            for c in 0..n {
                alb[c] = 0.5 * alb[c] + 0.5 * self.albedo(c, t[c]);
            }
        }
        (t, iters)
    }

    /// Integrates monthly steps until the seasonal cycle converges. `init` is a restart
    /// state (end of December); otherwise the annual steady state is used. From the second
    /// year on, each solve starts from last year's solution for the same month shifted by
    /// the drift since then, so late years need only a few CG iterations.
    pub fn run(&self, init: Option<&[f64]>, max_years: usize) -> State {
        let n = self.geo.len();
        let area = &self.geo.mesh.area;
        let (mut t, mut iters) = match init {
            Some(t) => (t.to_vec(), 0),
            None => self.steady_annual(),
        };
        let dt = MONTH_SECONDS;
        let mut monthly = vec![[0.0; 12]; n];
        let mut years = 0;
        let mut diag = vec![0.0; n];
        let mut rhs = vec![0.0; n];
        let mut starts: Vec<Vec<f64>> = Vec::new();
        let mut ends: Vec<Vec<f64>> = Vec::new();
        let mut prev_drift = vec![0.0; n];
        for year in 0..max_years.max(1) {
            years = year + 1;
            let t_start = t.clone();
            for m in 0..12 {
                for c in 0..n {
                    let cap = heat_capacity(t[c], self.surf.land[c]);
                    let a = self.albedo(c, t[c]);
                    diag[c] = area[c] * (cap / dt + self.rad.b);
                    rhs[c] =
                        area[c] * (cap / dt * t[c] + self.q[c][m] * (1.0 - a) + self.forcing(c));
                }
                let mut x: Vec<f64> = if year > 0 {
                    (0..n).map(|c| ends[m][c] + (t[c] - starts[m][c])).collect()
                } else {
                    t.clone()
                };
                iters += solve_cg(self.geo, &diag, self.dk, &rhs, &mut x, RTOL, MAX_CG);
                for c in 0..n {
                    monthly[c][m] = 0.5 * (t[c] + x[c]);
                }
                let start = std::mem::replace(&mut t, x);
                if year == 0 {
                    starts.push(start);
                    ends.push(t.clone());
                } else {
                    starts[m] = start;
                    ends[m].copy_from_slice(&t);
                }
            }
            let mut max_drift: f64 = 0.0;
            for c in 0..n {
                max_drift = max_drift.max((t[c] - t_start[c]).abs());
            }
            let mean_drift = (0..n).map(|c| (t[c] - t_start[c]).abs()).sum::<f64>() / n as f64;
            if mean_drift < DRIFT_TOL && max_drift < 20.0 * DRIFT_TOL {
                break;
            }
            // Aitken extrapolation of the geometric approach to the periodic state (slow
            // ocean mixed layer), per cell where two successive drifts agree in sign.
            let drift: Vec<f64> = (0..n).map(|c| t[c] - t_start[c]).collect();
            if year == 1 && year + 1 < max_years {
                for c in 0..n {
                    let (d, dp) = (drift[c], prev_drift[c]);
                    if d * dp > 0.0 && d.abs() < 0.9 * dp.abs() {
                        let rho = d / dp;
                        t[c] += (d * rho / (1.0 - rho)).clamp(-4.0 * d.abs(), 4.0 * d.abs());
                    }
                }
            }
            prev_drift = drift;
        }
        State {
            monthly,
            end: t,
            years,
            cg_iterations: iters,
        }
    }
}

/// Tropical heat transport enhancement: the Hadley circulation flattens the tropical
/// temperature profile, so diffusivity is raised inside the Hadley cells.
pub const TROPICAL_BOOST: f64 = 2.0;

/// Diffusivity factor at a latitude (degrees) for a Hadley edge.
pub fn diffusivity_factor(lat_deg: f64, hadley_deg: f64) -> f64 {
    1.0 + TROPICAL_BOOST * (1.0 - smoothstep(0.6 * hadley_deg, 1.1 * hadley_deg, lat_deg.abs()))
}

/// Per-slot diffusion coefficients `D·f(lat_mid)·ℓ/d` (symmetric in i, j).
pub fn edge_diffusivity(geo: &Geo, d: f64, hadley_deg: f64) -> Vec<f64> {
    let mesh = geo.mesh;
    let mut out = vec![0.0; geo.kw.len()];
    for c in 0..geo.len() {
        for k in geo.slots(c) {
            let j = mesh.nbr[k] as usize;
            let mid = math::normalize(math::add(mesh.points[c], mesh.points[j]));
            let lat = math::asin(mid[2].clamp(-1.0, 1.0)).to_degrees();
            out[k] = d * diffusivity_factor(lat, hadley_deg) * geo.kw[k];
        }
    }
    out
}
