//! Moisture transport and precipitation (SPEC §6.6.5). Column water vapour `W` (mm) is
//! advected semi-Lagrangian along the monthly lower-tropospheric (steering) wind, mixed by
//! transient eddies, and relaxed to a monthly steady state:
//! `W⁺ = (W(departure)·cont + E·Δt)/(1 + k·Δt)`, `P = k·W⁺` plus any excess over saturation.
//!
//! The precipitation rate `k` has a dynamic part (orographic lift, low-level convergence,
//! fronts along the storm tracks) and a thermodynamic part (ITCZ and local convection), both
//! scaled by the column relative humidity `r = W/W_sat`: humid columns rain efficiently, dry
//! ones carry their vapour further inland. Descending (lee) air dries.
//!
//! Evaporation over the sea follows SST and wind speed. Over land, evapotranspiration recycles
//! a share of the recent rainfall (a soil-moisture memory of about a month) up to the
//! potential rate, so vegetated interiors stay humid far from the coast.

use rayon::prelude::*;

use super::atmosphere::sat_vapour_hpa;
use super::circulation::{Itcz, zonal_gradient, zonal_profile};
use super::ebm::sea_ice;
use super::geom::Geo;
use crate::math::{self, smoothstep};

const DAY: f64 = 86_400.0;
pub const DAYS_PER_MONTH: f64 = 365.25 / 12.0;
const DT: f64 = 8.0 * 3600.0;
/// Eddy moisture diffusivity (m²/s): background and storm-track increment.
const EDDY_K0: f64 = 7.8e6;
const EDDY_K1: f64 = 5.4e6;
/// Share of the background eddy diffusivity left in the deep tropics.
const TROPICAL_EDDY: f64 = 0.73;
/// Ocean evaporation scale (mm/day at 20 °C SST and calm-ish wind).
const E_OCEAN: f64 = 3.0;
/// Share of recent rainfall returned by evapotranspiration (land), and the soil-moisture
/// memory time scale.
const RECYCLE: f64 = 0.79;
const SOIL_TAU: f64 = 40.0 * DAY;
/// Mean gust speed (m/s): monthly mean winds miss the weather, which keeps the sea evaporating
/// where they are weak (Beljaars 1995).
const GUST: f64 = 2.2;
/// Ceiling of the evaporation gain over very dry air, relative to air at 60 % humidity.
const DRY_AIR_LIMIT: f64 = 1.2;
/// Column relative humidity at which the humidity factor is 1.
const R_REF: f64 = 0.8;
/// Ceiling of the humidity factor.
const HUMIDITY_LIMIT: f64 = 1.9;
/// Background convection rates (per day): everywhere, at the ITCZ, and over warm ground.
const CONVECTION_BASE: f64 = 0.26;
const CONVECTION_ITCZ: f64 = 0.8;
const CONVECTION_WARM: f64 = 0.76;
/// Fall of convection per K of surface coldness against the zonal mean.
const COLD_STABILITY: f64 = 0.39;
/// Rain rate per unit of large-scale convergence, and the share of convergence (and of
/// divergence) that changes the column's vapor.
const CONVERGENCE_RAIN: f64 = 0.37;
const CONVERGENCE_MOISTENS: f64 = 0.18;
const DIVERGENCE_DRIES: f64 = 0.29;
/// Rain rate per unit of upslope ascent over the vapor scale height, and the descent (m/s)
/// over which a lee slope cuts rain by a factor of e.
const OROGRAPHIC_RAIN: f64 = 0.6;
const LEE_DESCENT: f64 = 0.08;
/// Precipitation rate (per day) per K/day of large-scale warm advection (slantwise ascent of
/// air moving poleward up the temperature gradient).
const WARM_ADV_K: f64 = 0.25;
/// Share of the lift-driven rate that does not need a humid column (dry air must be lifted
/// to saturation before it rains).
const DYN_FLOOR: f64 = 0.35;
/// Divergence (s⁻¹) at which subsidence (the trade inversion) halves background convection.
const SUBSIDENCE_DIV: f64 = 3e-6;
/// Front precipitation rate (per day) at storm-track factor 1.
const FRONT_K: f64 = 1.2;
/// Ceiling (per day) of the shared slantwise-ascent budget of fronts and warm advection.
const SLANT_MAX: f64 = 1.0;
/// Eddy-mixing barrier: terrain this far (m) above the lower end of a mixing path starts to
/// insulate, with this e-folding height (m) (Boos & Kuang 2010).
const BARRIER_Z0: f64 = 300.0;
const BARRIER_H: f64 = 1500.0;
/// Marine-inversion strength proxy (K): per K of sea-surface coldness against the zonal
/// mean, and per unit of subsidence divergence in units of `SUBSIDENCE_DIV` (max 3).
const INV_COLD: f64 = 1.0;
const INV_SUBSIDE: f64 = 1.5;
/// Sea-surface coldness (K below the zonal mean) over which the subsidence term turns on.
const INV_COLD_GATE: f64 = 2.0;
/// Inversion strength (K) above which onshore rain is capped, and the e-folding of the cap.
const INV_ONSET: f64 = 0.6;
const INV_SCALE: f64 = 1.2;
/// Inland fade length (m) of the inversion along the flow, and the extra capping per km of
/// terrain (upslope air above the inversion base is subsiding and dry).
const INV_FADE_M: f64 = 800e3;
const INV_PER_KM: f64 = 0.8;
/// Semi-Lagrangian steps used to carry the inversion strength inland.
const INV_STEPS: usize = 10;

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
    /// Surface wind (m/s), for evaporation.
    pub wind: Winds<'a>,
    /// Lower-tropospheric steering wind (m/s) that carries the vapour.
    pub transport: Winds<'a>,
    pub itcz: &'a Itcz,
    /// Storm-track factor per cell and month.
    pub storm: &'a [[f64; 12]],
    /// Semi-Lagrangian steps per month (8 h each).
    pub steps: usize,
    /// Large-scale wind divergence (s⁻¹) per cell and month; computed from `wind` if `None`.
    pub div: Option<&'a [[f64; 12]]>,
}

/// A monthly wind field (m/s, east/north): f64 on the coarse grid, f32 storage on the
/// fine mesh (f64 would cost 192 B per cell per field, about 0.5 GB at Ultra).
#[derive(Clone, Copy)]
pub enum Winds<'a> {
    F64(&'a [[[f64; 2]; 12]]),
    F32(&'a [[[f32; 2]; 12]]),
}

impl Winds<'_> {
    #[inline]
    fn at(self, c: usize, m: usize) -> [f64; 2] {
        match self {
            Winds::F64(w) => w[c][m],
            Winds::F32(w) => [f64::from(w[c][m][0]), f64::from(w[c][m][1])],
        }
    }
}

pub struct MoistureOutput {
    /// mm per month.
    pub precip: Vec<[f64; 12]>,
}

/// Saturation column water vapour (mm) at surface temperature.
#[inline]
fn w_sat(t: f64) -> f64 {
    1.5 + 1.6 * sat_vapour_hpa(t)
}

/// Precipitation efficiency factor from column relative humidity.
#[inline]
fn humidity_factor(r: f64) -> f64 {
    let x = r / R_REF;
    (x * math::sqrt(x)).min(HUMIDITY_LIMIT)
}

/// Departure points sampled per cell: the advected point and four eddy-mixing offsets.
const TAPS: usize = 5;

struct Cell {
    tri: [[u32; 3]; TAPS],
    wt: [[f64; 3]; TAPS],
    /// Rate (s⁻¹) from lift: orography, convergence, fronts (humidity-scaled partly).
    k_dyn: f64,
    /// Rate (s⁻¹) from ITCZ and convection (humidity-scaled fully).
    k_th: f64,
    /// Lee drying factor.
    lee: f64,
    e_ocean: f64,
    pet: f64,
    wsat: f64,
    /// Continuity factor 1 − ∇·u Δt: convergence piles vapour up, divergence dilutes.
    cont: f64,
    /// Barycentric weights of the advected departure point (unscaled), for tracers.
    dep_w: [f64; 3],
    /// Marine-inversion strength source (K) over open sea; negative on land.
    inv_src: f64,
    /// Share of the inversion strength kept per step over land.
    inv_keep: f64,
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
    // The transport state lives in a spatially coherent cell order (slot k holds cell
    // `order[k]`) so the stencil gathers and walks hit cache. Every cell is computed with
    // the same operands in the same order, so results do not depend on the permutation.
    let order = spatial_order(geo);
    let mut pos = vec![0u32; n];
    for (k, &c) in order.iter().enumerate() {
        pos[c as usize] = k as u32;
    }
    let mut precip = vec![[0.0; 12]; n];
    let mut w: Vec<f64> = order
        .iter()
        .map(|&c| 0.5 * w_sat(inp.t_surf[c as usize][0]))
        .collect();
    let mut soil: Vec<f64> = vec![2.0 / DAY; n];
    let soil_k = DT / SOIL_TAU;
    let mut cells: Vec<Cell> = Vec::new();
    let cube = CubeZ::new(mesh, inp.elev);
    // Spin up through November and December first so January starts from a winter state.
    for (pass, m) in [10, 11].into_iter().chain(0..12).enumerate() {
        let u3: Vec<[f64; 3]> = (0..n)
            .into_par_iter()
            .map(|c| geo.to3(c, inp.transport.at(c, m)))
            .collect();
        // Warm anomalies (warm pools, summer continents) destabilise the column; cold ones
        // (upwelling coasts, winter continents) suppress convection.
        let zonal = zonal_profile(geo, |c| inp.sst[c][m]);
        // Meridional temperature gradient of the zonal mean (K per radian): poleward flow up
        // it is warm advection (slantwise ascent).
        let dtdy = zonal_gradient(geo, |c| inp.sst[c][m]);
        // The ~240 B/cell `Cell` array is allocated once and refilled in place each month.
        let make = |c: u32| -> Cell {
            {
                let c = c as usize;
                let p = mesh.points[c];
                let dep = math::normalize(math::sub(p, math::scale(u3[c], DT / r)));
                // Transient eddies mix moisture (strongest along storm tracks, more zonally
                // than meridionally): sample the departure field at offsets √(4·K·Δt).
                // They are a baroclinic (extratropical) process: the deep tropics mix moisture
                // far less, which keeps desert margins sharp.
                let baroclinic = TROPICAL_EDDY
                    + (1.0 - TROPICAL_EDDY) * smoothstep(12.0, 32.0, geo.lat[c].to_degrees().abs());
                let k_eddy = EDDY_K0 * baroclinic + EDDY_K1 * inp.storm[c][m];
                let s = math::sqrt(4.0 * k_eddy * DT) / r;
                let off_n = math::scale(geo.north[c], s);
                let east = math::normalize(math::cross(geo.north[c], p));
                let off_e = math::scale(east, 1.3 * s);
                let mut tri = [[0u32; 3]; TAPS];
                let mut wt = [[0.0; 3]; TAPS];
                let mut dep_w = [0.0; 3];
                let taps = [
                    dep,
                    math::add(dep, off_n),
                    math::sub(dep, off_n),
                    math::add(dep, off_e),
                    math::sub(dep, off_e),
                ];
                // Eddy weight per tap: high terrain between the departure point and a tap
                // insulates the air on either side from eddy mixing (Boos & Kuang 2010):
                // the blocked share stays with the advected air.
                let mut sw = [0.4, 0.15, 0.15, 0.15, 0.15];
                for k in 1..TAPS {
                    let dz = cube.barrier(dep, taps[k]);
                    let keep = math::exp(-(dz - BARRIER_Z0).max(0.0) / BARRIER_H);
                    sw[0] += sw[k] * (1.0 - keep);
                    sw[k] *= keep;
                }
                for (k, q) in taps.into_iter().enumerate() {
                    // Taps lie many cells away at fine resolution: start from the mesh's
                    // lat/lon lookup (O(1) walk) rather than walking from `c`. The greedy
                    // walk ends at the nearest site whatever the start.
                    let (t, w, _) = mesh.locate(math::normalize(q), None);
                    if k == 0 {
                        dep_w = w;
                    }
                    tri[k] = t.map(|v| pos[v as usize]);
                    wt[k] = [w[0] * sw[k], w[1] * sw[k], w[2] * sw[k]];
                }
                let u = inp.transport.at(c, m);
                let us = inp.wind.at(c, m);
                let speed = math::sqrt(us[0] * us[0] + us[1] * us[1] + GUST * GUST);
                let div = match inp.div {
                    Some(d) => d[c][m],
                    None => geo.div(&u3, c) / r,
                };
                let w_oro = (u[0] * gz[c][0] + u[1] * gz[c][1]).clamp(-0.4, 0.3);
                let t = inp.t_surf[c][m];
                let land = inp.land[c];
                let lat = geo.lat[c].to_degrees();
                let d_itcz = (lat - inp.itcz.at(m, geo.lon_deg[c])) / 7.0;
                // Temperature advection by the steering wind (K/day, positive = warm).
                let adv = -u[1] * dtdy[c] / r * DAY;
                // Fronts and warm advection are both slantwise ascent along the same
                // baroclinic zones: they share one ascent budget.
                let slant = FRONT_K / DAY * inp.storm[c][m] + WARM_ADV_K * adv.max(0.0) / DAY;
                let slant = slant / (1.0 + slant / (SLANT_MAX / DAY));
                let k_dyn = CONVERGENCE_RAIN * (-div).max(0.0)
                    + slant
                    + OROGRAPHIC_RAIN * w_oro.max(0.0) / 2500.0;
                // Background convection is capped by the trade inversion where the air sinks
                // (divergence); daytime heating of land drives deeper convection than the sea.
                let k_th = CONVECTION_BASE / DAY / (1.0 + div.max(0.0) / SUBSIDENCE_DIV)
                    + CONVECTION_ITCZ / DAY * math::exp(-d_itcz * d_itcz)
                    + CONVECTION_WARM / DAY * smoothstep(14.0, 27.0, t) * (0.4 + 0.8 * land);
                let cold = zonal[c] - inp.sst[c][m];
                let k_th = k_th * math::exp(-COLD_STABILITY * cold).clamp(0.35, 2.5);
                let lee = math::exp(-(-w_oro).max(0.0) / LEE_DESCENT);
                let sst = inp.sst[c][m];
                let e_ocean = (1.0 - land)
                    * (1.0 - sea_ice(sst))
                    * E_OCEAN
                    // Open water never cools below freezing (−1.8 °C) under cold air.
                    * math::pow(sat_vapour_hpa(sst.max(-1.8)) / es20, 0.75)
                    * (0.35 + 0.09 * speed)
                    / DAY;
                let pet = land * (0.25 + 0.17 * t.max(0.0)) / DAY;
                // Marine inversion (lower-tropospheric stability): over the subtropical sea,
                // cold water under subsiding air (Klein & Hartmann 1993; Wood & Bretherton
                // 2006). The free troposphere is nearly zonally uniform in the tropics, so
                // the stability anomaly is the coldness of the sea against the zonal mean.
                let inv_src = if land < 0.5 {
                    let sub = (div / SUBSIDENCE_DIV).clamp(0.0, 3.0);
                    // Subsidence deepens the inversion only over water colder than the zonal
                    // mean: over warm water the boundary layer convects through it (no
                    // stratocumulus deck on the western sides of the oceans).
                    let upwelled = smoothstep(0.0, INV_COLD_GATE, cold);
                    (INV_COLD * cold.max(0.0) + INV_SUBSIDE * sub * upwelled)
                        * smoothstep(3.0, 10.0, lat.abs())
                        * smoothstep(42.0, 30.0, lat.abs())
                } else {
                    -1.0
                };
                let u_speed = math::sqrt(u[0] * u[0] + u[1] * u[1]);
                Cell {
                    tri,
                    wt,
                    k_dyn,
                    k_th,
                    lee,
                    e_ocean,
                    pet,
                    wsat: w_sat(t),
                    cont: (1.0
                        - if div > 0.0 {
                            DIVERGENCE_DRIES
                        } else {
                            CONVERGENCE_MOISTENS
                        } * div
                            * DT)
                        .clamp(0.3, 2.0),
                    dep_w,
                    inv_src,
                    inv_keep: math::exp(-u_speed * DT / INV_FADE_M),
                }
            }
        };
        if cells.is_empty() {
            cells = order.par_iter().map(|&c| make(c)).collect();
        } else {
            cells
                .par_iter_mut()
                .zip(order.par_iter())
                .for_each(|(slot, &c)| *slot = make(c));
        }
        // The inversion is carried onshore with the flow and fades inland. Where it is
        // strong, onshore air above it is subsiding and dry and the boundary-layer moisture
        // below it yields drizzle and fog rather than rain; terrain rising through the
        // inversion base meets only the dry air above it. The open sea keeps its own rain
        // (the trade-inversion cap on convection already covers it).
        let mut eis: Vec<f64> = cells.iter().map(|k| k.inv_src.max(0.0)).collect();
        for _ in 0..INV_STEPS {
            eis = cells
                .par_iter()
                .map(|k| {
                    if k.inv_src >= 0.0 {
                        k.inv_src
                    } else {
                        let t = &k.tri[0];
                        (eis[t[0] as usize] * k.dep_w[0]
                            + eis[t[1] as usize] * k.dep_w[1]
                            + eis[t[2] as usize] * k.dep_w[2])
                            * k.inv_keep
                    }
                })
                .collect();
        }
        cells
            .par_iter_mut()
            .zip(&eis)
            .zip(&order)
            .for_each(|((k, &e), &c)| {
                if k.inv_src < 0.0 {
                    let e = e * (1.0 + INV_PER_KM * inp.elev[c as usize] / 1000.0);
                    let cap = math::exp(-(e - INV_ONSET).max(0.0) / INV_SCALE);
                    k.k_dyn *= cap;
                    k.k_th *= cap;
                }
            });
        let cells: &[Cell] = &cells;
        let steps = if pass == 0 { inp.steps * 2 } else { inp.steps };
        let avg_from = steps / 2;
        let mut p_acc = vec![0.0; n];
        let mut w_next = vec![0.0; n];
        const CHUNK: usize = 4096;
        for step in 0..steps {
            let acc = step >= avg_from;
            let w_old = &w;
            w_next
                .par_chunks_mut(CHUNK)
                .zip(soil.par_chunks_mut(CHUNK))
                .zip(p_acc.par_chunks_mut(CHUNK))
                .enumerate()
                .for_each(|(ci, ((wn_c, sm_c), pa_c))| {
                    for i in 0..wn_c.len() {
                        let k = &cells[ci * CHUNK + i];
                        let mut wd = 0.0;
                        for s in 0..TAPS {
                            wd += w_old[k.tri[s][0] as usize] * k.wt[s][0]
                                + w_old[k.tri[s][1] as usize] * k.wt[s][1]
                                + w_old[k.tri[s][2] as usize] * k.wt[s][2];
                        }
                        let r = wd / k.wsat;
                        // Bulk formula: evaporation grows with the humidity deficit of the air.
                        let e = k.e_ocean * ((1.4 - r).clamp(0.2, DRY_AIR_LIMIT) / 0.8)
                            + (RECYCLE * sm_c[i]).min(k.pet);
                        let h = humidity_factor(r);
                        let rate =
                            (k.k_dyn * (DYN_FLOOR + (1.0 - DYN_FLOOR) * h) + k.k_th * h) * k.lee;
                        let mut wn = (wd * k.cont + e * DT) / (1.0 + rate * DT);
                        let mut pr = rate * wn;
                        if wn > k.wsat {
                            pr += (wn - k.wsat) / DT;
                            wn = k.wsat;
                        }
                        wn_c[i] = wn;
                        sm_c[i] += (pr - sm_c[i]) * soil_k;
                        if acc {
                            pa_c[i] += pr;
                        }
                    }
                });
            std::mem::swap(&mut w, &mut w_next);
        }
        if pass > 1 {
            let scale = DAY * DAYS_PER_MONTH / (steps - avg_from) as f64;
            for c in 0..n {
                precip[c][m] = p_acc[pos[c] as usize] * scale;
            }
        }
    }
    MoistureOutput { precip }
}

/// Cells sorted along a Z-order curve over latitude/longitude bins of about one cell
/// spacing (ties by cell id). Only memory locality depends on it, never results.
fn spatial_order(geo: &Geo) -> Vec<u32> {
    let n = geo.len();
    let h = (math::sqrt(n as f64 / 2.0) as u32).clamp(1, 1 << 15);
    let spread = |v: u32| -> u64 {
        let mut x = u64::from(v);
        x = (x | (x << 16)) & 0x0000_ffff_0000_ffff;
        x = (x | (x << 8)) & 0x00ff_00ff_00ff_00ff;
        x = (x | (x << 4)) & 0x0f0f_0f0f_0f0f_0f0f;
        x = (x | (x << 2)) & 0x3333_3333_3333_3333;
        (x | (x << 1)) & 0x5555_5555_5555_5555
    };
    let mut keyed: Vec<(u64, u32)> = (0..n)
        .into_par_iter()
        .map(|c| {
            let y = ((geo.lat[c].to_degrees() + 90.0) / 180.0 * f64::from(h)) as u32;
            let x = ((geo.lon_deg[c] + 180.0) / 360.0 * f64::from(2 * h)) as u32;
            let key = spread(y.min(h - 1)) | (spread(x.min(2 * h - 1)) << 1);
            (key, c as u32)
        })
        .collect();
    keyed.par_sort_unstable();
    keyed.into_iter().map(|(_, c)| c).collect()
}

/// Terrain height on a cube map: an O(1) lookup without trigonometry, for testing the
/// terrain between two points (eddy-mixing barriers). Texels hold the elevation at their
/// centre (≈ 1° at the face centre).
struct CubeZ {
    n: usize,
    z: Vec<f32>,
}

impl CubeZ {
    const N: usize = 96;

    fn new(mesh: &crate::mesh::SphereMesh, elev: &[f64]) -> Self {
        let n = Self::N;
        let z = (0..6 * n * n)
            .into_par_iter()
            .map(|k| {
                let (face, j, i) = (k / (n * n), (k / n) % n, k % n);
                let u = (i as f64 + 0.5) / n as f64 * 2.0 - 1.0;
                let v = (j as f64 + 0.5) / n as f64 * 2.0 - 1.0;
                let s = if face % 2 == 0 { 1.0 } else { -1.0 };
                let p = match face / 2 {
                    0 => [s, u, v],
                    1 => [u, s, v],
                    _ => [u, v, s],
                };
                let (t, w, _) = mesh.locate(math::normalize(p), None);
                (elev[t[0] as usize] * w[0]
                    + elev[t[1] as usize] * w[1]
                    + elev[t[2] as usize] * w[2]) as f32
            })
            .collect();
        Self { n, z }
    }

    /// Height at direction `p` (any length > 0).
    #[inline]
    fn at(&self, p: [f64; 3]) -> f64 {
        let (ax, ay, az) = (p[0].abs(), p[1].abs(), p[2].abs());
        let (face, u, v) = if ax >= ay && ax >= az {
            (usize::from(p[0] < 0.0), p[1] / ax, p[2] / ax)
        } else if ay >= az {
            (2 + usize::from(p[1] < 0.0), p[0] / ay, p[2] / ay)
        } else {
            (4 + usize::from(p[2] < 0.0), p[0] / az, p[1] / az)
        };
        let n = self.n;
        let i = (((u + 1.0) * 0.5 * n as f64) as usize).min(n - 1);
        let j = (((v + 1.0) * 0.5 * n as f64) as usize).min(n - 1);
        f64::from(self.z[face * n * n + j * n + i])
    }

    /// Height of the highest terrain on the chord from `a` to `b` above the lower end (m).
    fn barrier(&self, a: [f64; 3], b: [f64; 3]) -> f64 {
        let (za, zb) = (self.at(a), self.at(b));
        let d = math::sub(b, a);
        // About two samples per texel.
        let k = ((math::len(d) / (1.0 / self.n as f64)).ceil() as usize).clamp(1, 16);
        let mut top = za.max(zb);
        for s in 1..k {
            let q = math::add(a, math::scale(d, s as f64 / k as f64));
            top = top.max(self.at(q));
        }
        top - za.min(zb)
    }
}
