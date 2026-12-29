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

/// Volumetric heat capacity of sea water (J m⁻³ K⁻¹).
pub const RHO_CP_WATER: f64 = 4.18e6;
/// Sea-ice and land effective heat capacities (J m⁻² K⁻¹).
pub const C_ICE: f64 = 1.2e7;
pub const C_LAND: f64 = 5.0e6;
/// Surface albedo of an ice sheet.
pub const ICE_ALBEDO: f64 = 0.7;
/// Albedo of snow-covered forest.
pub const SNOW_FOREST_ALBEDO: f64 = 0.35;

/// Per-cell surface description for the EBM.
#[derive(Clone, Debug, Default)]
pub struct Surface {
    /// Land fraction 0..1.
    pub land: Vec<f64>,
    /// Mean elevation of the land part (m, ≥ 0).
    pub zland: Vec<f64>,
    /// Aridity 0 (humid) .. 1 (desert) of the land part.
    pub arid: Vec<f64>,
    /// Extra heating of the ocean tile from ocean heat transport anomalies (W/m², annual).
    pub ocean_flux: Vec<f64>,
    /// Share of the land part under an ice sheet (0..1).
    pub ice: Vec<f64>,
    /// Forest share of the land part (0..1): forest canopy masks lying snow.
    pub forest: Vec<f64>,
    /// Whether each hemisphere (north, south) has a circumpolar ocean channel.
    pub channel: [bool; 2],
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
    let a_l = lerp(lerp(0.13, 0.27, arid), 0.62, snow(t - lapse * zland));
    lerp(a_o, a_l, land)
}

/// Land-surface albedo with snow masked by forest canopy (boreal forest stays dark under
/// snow) and ice sheets bright year round.
#[inline]
pub fn land_albedo(t_surface: f64, arid: f64, forest: f64, ice: f64) -> f64 {
    let snow_albedo = lerp(0.62, SNOW_FOREST_ALBEDO, forest);
    let a = lerp(lerp(0.13, 0.27, arid), snow_albedo, snow(t_surface));
    lerp(a, a.max(ICE_ALBEDO), ice)
}

/// Planetary (top-of-atmosphere) albedo: clouds plus attenuated surface albedo, with a
/// zenith-angle/cloudiness term increasing poleward (Legendre P₂).
#[inline]
pub fn planetary_albedo(a_s: f64, sinlat: f64, aerosol: f64) -> f64 {
    let p2 = 0.5 * (3.0 * sinlat * sinlat - 1.0);
    (0.20 + 0.5 * a_s + 0.10 * p2 + aerosol).clamp(0.05, 0.9)
}

/// Share of the winter deepening of the mixed layer reached in each month of the northern
/// hemisphere (January first): slow convective deepening through autumn, deepest in
/// February–March, rapid restratification in April–May, shallowest in June–August
/// (de Boyer Montégut et al. 2004).
pub const MLD_SEASON: [f64; 12] = [
    0.85, 1.0, 1.0, 0.55, 0.15, 0.0, 0.0, 0.0, 0.05, 0.15, 0.35, 0.6,
];
/// Mixed-layer depth of the tropics, nearly constant through the year (m).
pub const MLD_TROPICS: f64 = 40.0;
/// Summer mixed-layer depth outside the tropics (m): a shallow layer capped by the
/// seasonal thermocline (Monin–Obukhov depth of the wind stirring against solar heating).
pub const MLD_SUMMER: f64 = 20.0;
/// Summer depth (m) under the circumpolar westerlies of a hemisphere with an
/// open-ocean channel: the strongest winds on the planet stir the layer to 50–80 m even in
/// summer (Southern Ocean; Dong et al. 2008).
pub const MLD_SUMMER_CHANNEL: f64 = 50.0;
/// Winter mixed-layer depth of the midlatitude oceans (m): convective mode-water formation
/// on the poleward sides of the subtropical gyres.
pub const MLD_WINTER: f64 = 200.0;
/// Extra winter depth (m) where a warm current gives up its heat to the air (deep
/// convection in the subpolar North Atlantic and the Nordic Seas), reached at an ocean
/// heat-transport heating of `MLD_CONVECTION_FLUX` (W/m²).
pub const MLD_CONVECTION: f64 = 250.0;
pub const MLD_CONVECTION_FLUX: f64 = 60.0;

/// Winter (deepest) mixed-layer depth (m) at a latitude (degrees) over an ocean with the
/// given heat-transport heating (W/m²). Polar seas keep a shallow halocline-capped layer.
pub fn mld_winter(lat_deg: f64, ocean_flux: f64) -> f64 {
    let la = lat_deg.abs();
    let mid = smoothstep(20.0, 40.0, la) * smoothstep(72.0, 60.0, la);
    let convection = smoothstep(0.0, MLD_CONVECTION_FLUX, ocean_flux)
        * smoothstep(35.0, 50.0, la)
        * smoothstep(82.0, 75.0, la);
    MLD_TROPICS + (MLD_WINTER - MLD_TROPICS) * mid + MLD_CONVECTION * convection
}

/// Monthly mixed-layer depths (m) at a latitude (degrees) with the given heat-transport
/// heating (W/m²), in a hemisphere with (`channel`) or without a circumpolar ocean
/// channel: the summer depth plus the seasonal share of the winter deepening.
pub fn mld_months(lat_deg: f64, ocean_flux: f64, channel: bool) -> [f64; 12] {
    let la = lat_deg.abs();
    let mut summer = MLD_TROPICS - (MLD_TROPICS - MLD_SUMMER) * smoothstep(10.0, 30.0, la);
    if channel {
        summer += (MLD_SUMMER_CHANNEL - MLD_SUMMER) * smoothstep(40.0, 55.0, la);
    }
    let winter = mld_winter(lat_deg, ocean_flux).max(summer);
    let shift = if lat_deg < 0.0 { 6 } else { 0 };
    std::array::from_fn(|m| summer + (winter - summer) * MLD_SEASON[(m + shift) % 12])
}

/// Freezing point of sea water (°C): sea ice keeps the water beneath it at this temperature.
pub const T_FREEZE: f64 = -1.8;

/// Moves the mixed layer from depth `h0` to `h1` (m) within a column of depth `h_col`,
/// conserving heat (bulk mixed layer, Kraus & Turner 1967; reemergence, Alexander & Deser
/// 1995). A deepening layer entrains water at the subsurface temperature `deep` (under sea
/// ice its heat goes into the ice); a shoaling one leaves its water behind, which mixes
/// into the subsurface layer. Returns the new (surface, subsurface) temperatures.
pub fn mix_layers(t: f64, deep: f64, h0: f64, h1: f64, h_col: f64) -> (f64, f64) {
    let water = t.max(T_FREEZE);
    if h1 > h0 {
        (t + (h1 - h0) / h1 * (deep - water), deep)
    } else if h1 < h0 {
        let below = h_col - h1;
        (t, ((h_col - h0) * deep + (h0 - h1) * water) / below)
    } else {
        (t, deep)
    }
}

/// Latent heat of fusion of sea ice per unit volume (J m⁻³).
pub const ICE_FUSION: f64 = 917.0 * 3.34e5;
/// Thickness of seasonal sea ice (m) whose latent heat the sea gives up while it freezes
/// and takes back while it melts.
pub const SEA_ICE_THICKNESS: f64 = 1.5;

/// Apparent heat capacity (J m⁻² K⁻¹) of the seasonal sea ice at a sea-level temperature
/// `t` (°C): its latent heat spread over the temperature range of the ice cover.
pub fn sea_ice_latent(t: f64) -> f64 {
    let x = ((t + 1.0) / -8.0).clamp(0.0, 1.0);
    ICE_FUSION * SEA_ICE_THICKNESS * 6.0 * x * (1.0 - x) / 8.0
}

/// Converged seasonal cycle. Each coarse cell carries two surface tiles, land and ocean,
/// with their own heat capacity and albedo; they share the cell's horizontal heat transport
/// and exchange heat through the boundary layer. A cell without land (or without sea)
/// still carries a virtual tile of the other kind: what a small island (or lake) there
/// would feel, used to interpolate land and sea temperatures across coasts.
#[derive(Clone, Debug)]
pub struct State {
    /// Monthly-mean sea-level temperature per cell, area-weighted over the tiles (°C).
    pub monthly: Vec<[f64; 12]>,
    /// Monthly-mean land-tile and ocean-tile temperatures (°C).
    pub land: Vec<[f64; 12]>,
    pub ocean: Vec<[f64; 12]>,
    /// Tile temperatures at the end of December (restart state).
    pub end: Tiles,
    pub years: usize,
    pub cg_iterations: usize,
}

/// Land and ocean tile temperatures per cell (°C), and the temperature of the water below
/// the ocean tile's mixed layer, down to its winter depth.
#[derive(Clone, Debug)]
pub struct Tiles {
    pub land: Vec<f64>,
    pub ocean: Vec<f64>,
    pub deep: Vec<f64>,
}

impl Tiles {
    /// The same temperatures, all warmer by `kelvin`.
    pub fn warmer_by(&self, kelvin: f64) -> Self {
        let warm = |tiles: &[f64]| tiles.iter().map(|t| t + kelvin).collect();
        Self {
            land: warm(&self.land),
            ocean: warm(&self.ocean),
            deep: warm(&self.deep),
        }
    }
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

/// Distances (km) of the upwind samples and the e-folding length of their weight.
const UPWIND_KM: [f64; UPWIND_TAPS] = [200.0, 450.0, 750.0, 1100.0, 1500.0, 2000.0];
const UPWIND_L_KM: f64 = 900.0;
pub const UPWIND_TAPS: usize = 6;
/// Maritime advection: heat exchange (W m⁻² K⁻¹) of a land tile with the sea surface
/// upwind of it, at full maritime fetch and a strong wind.
pub const ADVECTION_K: f64 = 20.0;
/// Heat exchange (W m⁻² K⁻¹) of an ocean tile with continental air upwind of it (full
/// continental fetch, strong wind), and the share left when that air is warmer than the
/// sea (stable surface layer).
pub const OUTBREAK_K: f64 = 10.0;
const STABLE_SHARE: f64 = 0.3;

/// Upwind sea fetch per cell and month: sample cells along the steering wind's back
/// trajectory and the wind-speed factor. Westerlies carry ocean air far inland on western
/// coasts (mild winters), while eastern coasts in the westerlies stay continental.
#[derive(Clone, Debug, Default)]
pub struct Upwind {
    pub taps: Vec<[[u32; UPWIND_TAPS]; 12]>,
    pub gain: Vec<[f64; 12]>,
}

impl Upwind {
    /// From a monthly wind (east, north; m/s) per cell.
    pub fn new(geo: &Geo, wind: &[[[f64; 2]; 12]], radius_km: f64) -> Self {
        let mesh = geo.mesh;
        let n = geo.len();
        let mut taps = vec![[[0u32; UPWIND_TAPS]; 12]; n];
        let mut gain = vec![[0.0; 12]; n];
        for c in 0..n {
            let p = mesh.points[c];
            let mut hint = None;
            for m in 0..12 {
                let u = wind[c][m];
                let s = math::sqrt(u[0] * u[0] + u[1] * u[1]);
                gain[c][m] = s / (s + 5.0);
                if s < 1e-6 {
                    taps[c][m] = [c as u32; UPWIND_TAPS];
                    continue;
                }
                let back = math::normalize(geo.to3(c, [-u[0] / s, -u[1] / s]));
                let axis = math::normalize(math::cross(p, back));
                for (k, &x) in UPWIND_KM.iter().enumerate() {
                    let q = math::normalize(math::rotate(p, axis, x / radius_km));
                    let t = mesh.nearest(q, hint);
                    hint = Some(t);
                    taps[c][m][k] = t;
                }
            }
        }
        Self { taps, gain }
    }
}

pub struct Ebm<'a> {
    pub geo: &'a Geo<'a>,
    pub rad: &'a Radiative,
    /// Monthly-mean insolation per cell.
    pub q: &'a [[f64; 12]],
    pub surf: &'a Surface,
    /// Per-slot diffusion coefficient D·ℓ/d (see [`edge_diffusivity`]).
    pub dk: &'a [f64],
    /// Upwind sea fetch for maritime advection over land (none: no advection).
    pub upwind: Option<&'a Upwind>,
}

const RTOL: f64 = 3e-3;
/// Seasonal cycle is converged when the mean yearly drift is below this (K) and no cell
/// drifts more than 20 times it.
const DRIFT_TOL: f64 = 0.03;
const MAX_CG: usize = 400;
/// Boundary-layer heat exchange between the land and ocean tiles of a cell (W m⁻² K⁻¹,
/// per unit area of the receiving tile, scaled by the other tile's share).
pub const TILE_EXCHANGE: f64 = 12.0;
/// Time-centring of the monthly steps (0.5 = Crank–Nicolson, 1 = backward Euler). Backward
/// Euler delays a fast (land) response by about half a step, i.e. two weeks; slightly
/// off-centre keeps the damping of stiff modes.
const THETA: f64 = 0.55;

impl Ebm<'_> {
    fn albedo_land(&self, c: usize, t: f64) -> f64 {
        let s = &self.surf;
        let get = |v: &[f64]| v.get(c).copied().unwrap_or(0.0);
        let a_s = land_albedo(
            t - self.rad.lapse_rate * s.zland[c],
            s.arid[c],
            get(&s.forest),
            get(&s.ice),
        );
        planetary_albedo(a_s, math::sin(self.geo.lat[c]), self.rad.aerosol_albedo)
    }

    fn albedo_ocean(&self, c: usize, t: f64) -> f64 {
        let a_s = surface_albedo(t, 0.0, 0.0, 0.0, self.rad.lapse_rate);
        planetary_albedo(a_s, math::sin(self.geo.lat[c]), self.rad.aerosol_albedo)
    }

    fn albedo(&self, c: usize, t: f64) -> f64 {
        let s = &self.surf;
        let a_s = surface_albedo(t, s.land[c], s.zland[c], s.arid[c], self.rad.lapse_rate);
        let ice = s.ice.get(c).copied().unwrap_or(0.0) * s.land[c];
        let a_s = lerp(a_s, a_s.max(ICE_ALBEDO), ice);
        planetary_albedo(a_s, math::sin(self.geo.lat[c]), self.rad.aerosol_albedo)
    }

    /// Constant forcing of the land tile and of the ocean tile (ocean heat transport).
    fn forcing_land(&self) -> f64 {
        -self.rad.a + self.rad.forcing
    }
    fn forcing_ocean(&self, c: usize) -> f64 {
        -self.rad.a + self.rad.forcing + self.surf.ocean_flux.get(c).copied().unwrap_or(0.0)
    }

    /// Annual-mean steady state of the cell mean (no heat capacity), albedo iterated with
    /// damping.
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
                28.0 - 45.0 * s * s + self.rad.sea_warming
            })
            .collect();
        let mut alb: Vec<f64> = (0..n).map(|c| self.albedo(c, t[c])).collect();
        let diag: Vec<f64> = area.iter().map(|a| a * self.rad.b).collect();
        let mut iters = 0;
        for _ in 0..6 {
            let rhs: Vec<f64> = (0..n)
                .map(|c| {
                    let f = self.surf.land[c];
                    let forcing = f * self.forcing_land() + (1.0 - f) * self.forcing_ocean(c);
                    area[c] * (qa[c] * (1.0 - alb[c]) + forcing)
                })
                .collect();
            iters += solve_cg(self.geo, &diag, self.dk, &rhs, &mut t, RTOL, MAX_CG);
            for c in 0..n {
                alb[c] = 0.5 * alb[c] + 0.5 * self.albedo(c, t[c]);
            }
        }
        (t, iters)
    }

    /// Integrates monthly θ-steps until the seasonal cycle converges. `init` is a restart
    /// state (end of December); otherwise the annual steady state is used.
    ///
    /// Each step eliminates the two tiles per cell (a 2×2 system that depends on the cell's
    /// diffusive heat convergence) and solves the remaining symmetric positive definite
    /// system for the cell-mean temperature, on which the horizontal transport acts. From
    /// the second year on, each solve starts from last year's solution for the same month
    /// shifted by the drift since then, so late years need only a few CG iterations.
    pub fn run(&self, init: Option<&Tiles>, max_years: usize) -> State {
        let n = self.geo.len();
        let mesh = self.geo.mesh;
        let area = &mesh.area;
        let b = self.rad.b;
        let th = THETA;
        let (mut tl, mut to, mut td, mut iters) = match init {
            Some(t) => (t.land.clone(), t.ocean.clone(), t.deep.clone(), 0),
            None => {
                let (t, it) = self.steady_annual();
                (t.clone(), t.clone(), t, it)
            }
        };
        // Seasonal mixed layer of each ocean tile; its column reaches the winter depth.
        let mld: Vec<[f64; 12]> = (0..n)
            .map(|c| {
                let flux = self.surf.ocean_flux.get(c).copied().unwrap_or(0.0);
                let lat = self.geo.lat[c].to_degrees();
                mld_months(lat, flux, self.surf.channel[usize::from(lat < 0.0)])
            })
            .collect();
        let h_col: Vec<f64> = mld
            .iter()
            .map(|h| h.iter().copied().fold(0.0, f64::max))
            .collect();
        let dk_imp: Vec<f64> = self.dk.iter().map(|d| d * th).collect();
        let mean = |tl: &[f64], to: &[f64]| -> Vec<f64> {
            (0..n)
                .map(|c| {
                    let f = self.surf.land[c];
                    f * tl[c] + (1.0 - f) * to[c]
                })
                .collect()
        };
        let dt = MONTH_SECONDS;
        let mut monthly = vec![[0.0; 12]; n];
        let mut mland = vec![[0.0; 12]; n];
        let mut mocean = vec![[0.0; 12]; n];
        let mut years = 0;
        let mut diag = vec![0.0; n];
        let mut rhs = vec![0.0; n];
        // Per cell: ā, b̄ and the 2×2 elimination terms.
        let mut elim = vec![[0.0f64; 7]; n];
        let mut starts: Vec<Vec<f64>> = Vec::new();
        let mut ends: Vec<Vec<f64>> = Vec::new();
        let mut prev_drift = (vec![0.0; n], vec![0.0; n]);
        for year in 0..max_years.max(1) {
            years = year + 1;
            let start_l = tl.clone();
            let start_o = to.clone();
            for m in 0..12 {
                for c in 0..n {
                    let (t, d) =
                        mix_layers(to[c], td[c], mld[c][(m + 11) % 12], mld[c][m], h_col[c]);
                    to[c] = t;
                    td[c] = d;
                }
                let tm = mean(&tl, &to);
                // Explicit part of the diffusion: (1 − θ)·L·T̄.
                let lexp: Vec<f64> = (0..n)
                    .map(|c| {
                        let mut s = 0.0;
                        for k in self.geo.slots(c) {
                            s += self.dk[k] * (tm[c] - tm[mesh.nbr[k] as usize]);
                        }
                        (1.0 - th) * s
                    })
                    .collect();
                // Upwind sea temperature and maritime share (explicit in the sea temperature).
                // Upwind land temperature and continental share for the ocean tile: cold
                // continental air flowing out over the sea draws heat from it (cold-air
                // outbreaks off the east coasts in winter); warm air over cold water forms a
                // stable layer and exchanges much less.
                let adv: Vec<(f64, f64, f64, f64)> = match self.upwind {
                    Some(up) => (0..n)
                        .map(|c| {
                            let (mut sw, mut st, mut wt) = (0.0, 0.0, 0.0);
                            let (mut lw, mut lt) = (0.0, 0.0);
                            for (k, &t) in up.taps[c][m].iter().enumerate() {
                                let t = t as usize;
                                let w = math::exp(-UPWIND_KM[k] / UPWIND_L_KM);
                                let sea = w * (1.0 - self.surf.land[t]);
                                sw += sea;
                                st += sea * to[t];
                                let land = w * self.surf.land[t];
                                lw += land;
                                lt += land * tl[t];
                                wt += w;
                            }
                            let (ka, t_up) = if sw > 1e-9 {
                                (ADVECTION_K * up.gain[c][m] * sw / wt, st / sw)
                            } else {
                                (0.0, 0.0)
                            };
                            let (ko, t_land) = if lw > 1e-9 {
                                let t_land = lt / lw;
                                let stable = if t_land < to[c] { 1.0 } else { STABLE_SHARE };
                                (OUTBREAK_K * stable * up.gain[c][m] * lw / wt, t_land)
                            } else {
                                (0.0, 0.0)
                            };
                            (ka, t_up, ko, t_land)
                        })
                        .collect(),
                    None => vec![(0.0, 0.0, 0.0, 0.0); n],
                };
                for c in 0..n {
                    let f = self.surf.land[c];
                    let cl = C_LAND;
                    let co = lerp(RHO_CP_WATER * mld[c][m], C_ICE, sea_ice(to[c]))
                        + sea_ice_latent(to[c]);
                    let kl = TILE_EXCHANGE * (1.0 - f);
                    let ko = TILE_EXCHANGE * f;
                    let (ka, t_up, kc, t_land) = adv[c];
                    let all = cl / dt + th * (b + kl + ka);
                    let alo = -th * kl;
                    let aoo = co / dt + th * (b + ko + kc);
                    let aol = -th * ko;
                    let q = self.q[c][m];
                    // Explicit diffusion enters each tile per unit area.
                    let dexp = -lexp[c] / area[c];
                    let rl = cl / dt * tl[c]
                        + q * (1.0 - self.albedo_land(c, tl[c]))
                        + self.forcing_land()
                        - (1.0 - th) * (b * tl[c] + kl * (tl[c] - to[c]) + ka * tl[c])
                        + ka * t_up
                        + dexp;
                    let ro = co / dt * to[c]
                        + q * (1.0 - self.albedo_ocean(c, to[c]))
                        + self.forcing_ocean(c)
                        - (1.0 - th) * (b * to[c] + ko * (to[c] - tl[c]) + kc * to[c])
                        + kc * t_land
                        + dexp;
                    let det = all * aoo - alo * aol;
                    let a_bar =
                        (f * (aoo * rl - alo * ro) + (1.0 - f) * (all * ro - aol * rl)) / det;
                    let b_bar = (f * (aoo - alo) + (1.0 - f) * (all - aol)) / det;
                    elim[c] = [a_bar, b_bar, rl, ro, all, alo, aoo];
                    diag[c] = area[c] / b_bar;
                    rhs[c] = area[c] * a_bar / b_bar;
                }
                let mut x: Vec<f64> = if year > 0 {
                    (0..n)
                        .map(|c| ends[m][c] + (tm[c] - starts[m][c]))
                        .collect()
                } else {
                    tm.clone()
                };
                iters += solve_cg(self.geo, &diag, &dk_imp, &rhs, &mut x, RTOL, MAX_CG);
                // Recover the tiles from the implicit diffusive convergence.
                for c in 0..n {
                    let [a_bar, b_bar, rl, ro, all, alo, aoo] = elim[c];
                    let f = self.surf.land[c];
                    let aol = -th * TILE_EXCHANGE * f;
                    let dv = (x[c] - a_bar) / b_bar;
                    let det = all * aoo - alo * aol;
                    let nl = (aoo * (rl + dv) - alo * (ro + dv)) / det;
                    let no = (all * (ro + dv) - aol * (rl + dv)) / det;
                    mland[c][m] = 0.5 * (tl[c] + nl);
                    mocean[c][m] = 0.5 * (to[c] + no);
                    monthly[c][m] = f * mland[c][m] + (1.0 - f) * mocean[c][m];
                    tl[c] = nl;
                    to[c] = no;
                }
                if year == 0 {
                    starts.push(tm);
                    ends.push(x);
                } else {
                    starts[m] = tm;
                    ends[m] = x;
                }
            }
            let drift_l: Vec<f64> = (0..n).map(|c| tl[c] - start_l[c]).collect();
            let drift_o: Vec<f64> = (0..n).map(|c| to[c] - start_o[c]).collect();
            let dmean: Vec<f64> = (0..n)
                .map(|c| {
                    let f = self.surf.land[c];
                    f * drift_l[c] + (1.0 - f) * drift_o[c]
                })
                .collect();
            let max_drift = dmean.iter().fold(0.0f64, |a, d| a.max(d.abs()));
            let mean_drift = dmean.iter().map(|d| d.abs()).sum::<f64>() / n as f64;
            if mean_drift < DRIFT_TOL && max_drift < 20.0 * DRIFT_TOL {
                break;
            }
            // Aitken extrapolation of the geometric approach to the periodic state (slow
            // ocean mixed layer), per tile where two successive drifts agree in sign.
            if year == 1 && year + 1 < max_years {
                let aitken = |t: &mut [f64], drift: &[f64], prev: &[f64]| {
                    for c in 0..n {
                        let (d, dp) = (drift[c], prev[c]);
                        if d * dp > 0.0 && d.abs() < 0.9 * dp.abs() {
                            let rho = d / dp;
                            t[c] += (d * rho / (1.0 - rho)).clamp(-4.0 * d.abs(), 4.0 * d.abs());
                        }
                    }
                };
                aitken(&mut tl, &drift_l, &prev_drift.0);
                aitken(&mut to, &drift_o, &prev_drift.1);
            }
            prev_drift = (drift_l, drift_o);
        }
        State {
            monthly,
            land: mland,
            ocean: mocean,
            end: Tiles {
                land: tl,
                ocean: to,
                deep: td,
            },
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

/// Share of the extratropical diffusivity added in a hemisphere whose ocean overturns: the
/// overturning's net poleward heat transport (about a fifth of the total at 30–60°N,
/// Trenberth & Caron 2001), which a circumpolar channel shuts off (Toggweiler & Bjornsson
/// 2000).
pub const OVERTURNING_BOOST: f64 = 0.15;

/// Extra diffusivity factor of the overturning ocean at a latitude, between the Hadley
/// edge and the subpolar seas where its warm limb sinks.
pub fn overturning_factor(lat_deg: f64, hadley_deg: f64, overturning: [bool; 2]) -> f64 {
    let la = lat_deg.abs();
    if overturning[usize::from(lat_deg < 0.0)] {
        OVERTURNING_BOOST
            * smoothstep(1.1 * hadley_deg, 1.6 * hadley_deg, la)
            * smoothstep(80.0, 60.0, la)
    } else {
        0.0
    }
}

/// Per-slot diffusion coefficients `D·f(lat_mid)·ℓ/d` (symmetric in i, j). `overturning`
/// tells which hemispheres (north, south) carry an ocean overturning.
pub fn edge_diffusivity(geo: &Geo, d: f64, hadley_deg: f64, overturning: [bool; 2]) -> Vec<f64> {
    let mesh = geo.mesh;
    let mut out = vec![0.0; geo.kw.len()];
    for c in 0..geo.len() {
        for k in geo.slots(c) {
            let j = mesh.nbr[k] as usize;
            let mid = math::normalize(math::add(mesh.points[c], mesh.points[j]));
            let lat = math::asin(mid[2].clamp(-1.0, 1.0)).to_degrees();
            out[k] = d
                * (diffusivity_factor(lat, hadley_deg)
                    + overturning_factor(lat, hadley_deg, overturning))
                * geo.kw[k];
        }
    }
    out
}
