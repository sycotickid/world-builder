//! Recent epoch: ice ages, floods, desertification (SPEC §6.8).
//!
//! Covers the last glacial cycle plus the Holocene (110 kyr BP → present) at 1 kyr steps.
//! Glacial dynamics are reduced to one scalar *glacial index* `g(t)` ∈ [0, 1] (1 at the
//! glacial maximum) that drives a per-cell temperature anomaly (with polar amplification),
//! sea level (−120 m at g = 1) and dryness. Ice-sheet growth is captured per cell as the
//! index at which the cell becomes ice covered (`ice_onset`), computed once by a Dijkstra
//! spread from nucleation cores, so the ice extent at any time is `g(t) ≥ ice_onset`.
//!
//! Uses `world.climate` / `world.hydro` / `world.geology` when present and degrades
//! gracefully (latitude-based fallback climate, no rivers) when they are absent.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use rayon::prelude::*;

use crate::biome::climate_input::{self, LAPSE};
use crate::graph;
use crate::hydro::NO_FLOW;
use crate::math::{self, Vec3};
use crate::noise;
use crate::progress::{Ctx, StageResult};
use crate::rng::Key;
use crate::world::World;

/// Oldest sample (kyr before present).
pub const OLDEST_KYR: f32 = 110.0;
/// Time step of the series (kyr).
pub const STEP_KYR: f32 = 1.0;
/// Sea-level fall at the glacial maximum (m).
pub const LGM_SEA_LEVEL_M: f32 = -120.0;
/// Global-mean cooling at the glacial maximum (°C).
pub const LGM_COOLING_C: f32 = 6.0;

/// Paleo / landform flags (`RecentEpoch::paleo` bits).
pub mod paleo {
    /// Terminal moraine at the former ice-sheet margin.
    pub const MORAINE: u16 = 1;
    /// Glacial or proglacial lake (present lake in formerly glaciated terrain, or a basin
    /// dammed against the former ice margin).
    pub const GLACIAL_LAKE: u16 = 2;
    /// Lake bed of a pluvial lake that dried out after the humid period.
    pub const FORMER_LAKE: u16 = 4;
    /// River channel active in the humid period, dry today.
    pub const PALEO_RIVER: u16 = 8;
    /// Covered by ice at the glacial maximum, ice free today (glacial till).
    pub const FORMER_ICE: u16 = 16;
    /// Ocean today, dry land at the sea-level minimum.
    pub const EXPOSED_SHELF: u16 = 32;
    /// Part of a land bridge between present landmasses.
    pub const LAND_BRIDGE: u16 = 64;
    /// Green during the Holocene humid period, desert today.
    pub const DESERTIFIED: u16 = 128;
    /// Would be desert without vegetation feedback, green today.
    pub const GREENED: u16 = 256;
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EpochSample {
    pub kyr_bp: f32,
    /// Global-mean temperature anomaly relative to present (°C).
    pub temp_anomaly_c: f32,
    /// Sea level relative to present (m).
    pub sea_level_m: f32,
    /// Global multiplier on P/PET (1 = present).
    pub aridity_scale: f32,
    /// Glacial index 0–1 (1 at the glacial maximum).
    pub glacial_index: f32,
    /// Humid-period (monsoon) strength 0–1, applied mainly in the subtropics.
    pub monsoon: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LandBridge {
    /// Exposed shelf cells forming the bridge.
    pub cells: Vec<u32>,
    /// Centroid (degrees).
    pub lat: f64,
    pub lon: f64,
    pub area_km2: f64,
    /// Present-day landmasses joined (component index of `graph::components(land)`),
    /// largest first.
    pub connects: Vec<u32>,
    /// Shallowest crossing depth (m, negative): the bridge is open while sea level ≤ this.
    pub sill_m: f32,
}

impl LandBridge {
    pub fn open_at(&self, sea_level_m: f32) -> bool {
        sea_level_m <= self.sill_m
    }
}

#[derive(Clone, Debug, Default)]
pub struct RecentEpoch {
    /// 1 = floodplain / wetland.
    pub floodplain: Vec<u8>,
    /// Aridity index P/PET (annual, final state after the Holocene vegetation feedback).
    pub aridity: Vec<f32>,
    /// Ice cover fraction 0–1 (glaciers, ice sheets).
    pub ice: Vec<f32>,
    /// Sea ice fraction 0–1 (ocean cells, annual mean).
    pub sea_ice: Vec<f32>,
    /// 1 = permafrost.
    pub permafrost: Vec<u8>,
    /// Ice cover fraction at the glacial maximum.
    pub ice_lgm: Vec<f32>,
    /// Glacial index at which the cell becomes ice covered (`INFINITY` = never).
    pub ice_onset: Vec<f32>,
    /// Loess thickness index 0–1.
    pub loess: Vec<f32>,
    /// Annual probability of a drought year (P < 75 % of mean).
    pub drought_freq: Vec<f32>,
    /// Annual probability of a flood year.
    pub flood_freq: Vec<f32>,
    /// `paleo::*` bit flags.
    pub paleo: Vec<u16>,
    /// Temperature anomaly per unit global anomaly (polar amplification factor).
    pub dt_scale: Vec<f32>,
    /// Present annual mean temperature (°C) and precipitation (mm), cached for `k_modifier`.
    pub t_ann: Vec<f32>,
    pub p_ann: Vec<f32>,
    /// Coarse region id per cell for spatially coherent drought events.
    pub event_region: Vec<u32>,
    pub event_seed: u64,
    pub series: Vec<EpochSample>,
    pub land_bridges: Vec<LandBridge>,
    pub glacial_max_kyr: f32,
    pub sea_level_min_m: f32,
    pub variability: f32,
}

// ---------------------------------------------------------------------------------------
// Time series.

fn sm(e0: f64, e1: f64, x: f64) -> f64 {
    math::smoothstep(e0, e1, x)
}

/// Humid-period (African Humid Period–like) strength at `t` kyr BP.
fn monsoon_at(t: f64) -> f64 {
    sm(11.5, 10.0, t) * sm(4.5, 6.0, t)
}

/// Milankovitch-like glacial index series, oldest first.
pub fn build_series(key: Key, ice_ages: bool, variability: f64) -> Vec<EpochSample> {
    let steps = (OLDEST_KYR / STEP_KYR).round() as usize + 1;
    let ts: Vec<f64> = (0..steps)
        .map(|i| f64::from(OLDEST_KYR) - i as f64 * f64::from(STEP_KYR))
        .collect();
    let noise_t = |i: usize, ch: u64| key.signed(i as u64, ch, 0);
    let mut g = vec![0f64; steps];
    if ice_ages {
        let t_lgm = 18.0 + 6.0 * key.unit(1, 0, 0);
        let t_end = 11.2 + 1.0 * key.unit(2, 0, 0);
        let (ph1, ph2) = (key.unit(3, 0, 0) * math::TAU, key.unit(4, 0, 0) * math::TAU);
        let base = |t: f64| {
            // Slow sawtooth build-up modulated by obliquity (41 kyr) and precession (23 kyr).
            let ramp = ((f64::from(OLDEST_KYR) - t) / (f64::from(OLDEST_KYR) - t_lgm)).max(0.0);
            let orbital = 0.5 * math::sin(math::TAU * t / 41.0 + ph1)
                + 0.5 * math::sin(math::TAU * t / 23.0 + ph2);
            // factor ≤ 1 and exactly 1 at the LGM, so the maximum falls at `t_lgm`.
            let w = sm(t_lgm, t_lgm + 10.0, t);
            (ramp * (1.0 - 0.18 * (1.0 - orbital) * w)).max(0.0)
        };
        let g_lgm = base(t_lgm);
        for (i, &t) in ts.iter().enumerate() {
            g[i] = if t >= t_lgm {
                base(t)
            } else {
                // Deglaciation with a Younger-Dryas-like stall.
                let yd =
                    0.08 * math::exp(-((t - (t_end + 0.9)) / 0.5) * ((t - (t_end + 0.9)) / 0.5));
                g_lgm * sm(t_end, t_lgm, t) + yd * sm(t_end - 0.5, t_end + 0.5, t)
            };
            g[i] += 0.03 * variability * noise_t(i, 1) * sm(t_end - 1.0, t_end + 2.0, t);
            g[i] = g[i].max(0.0);
        }
        let gmax = g.iter().copied().fold(0.0, f64::max);
        if gmax > 0.0 {
            for v in &mut g {
                *v /= gmax;
            }
        }
        g[steps - 1] = 0.0;
    }
    ts.iter()
        .enumerate()
        .map(|(i, &t)| {
            let gi = g[i];
            let mon = if ice_ages { monsoon_at(t) } else { 0.0 };
            let optimum = if ice_ages {
                0.6 * math::exp(-((t - 7.0) / 2.5) * ((t - 7.0) / 2.5)) * sm(11.5, 9.0, t)
            } else {
                0.0
            };
            let wiggle = if i + 1 == steps {
                0.0
            } else {
                0.25 * variability * noise_t(i, 2)
            };
            EpochSample {
                kyr_bp: t as f32,
                temp_anomaly_c: (-f64::from(LGM_COOLING_C) * gi + optimum + wiggle) as f32,
                sea_level_m: (f64::from(LGM_SEA_LEVEL_M) * gi) as f32,
                aridity_scale: ((1.0 - 0.3 * gi) * (1.0 + 0.25 * mon)) as f32,
                glacial_index: gi as f32,
                monsoon: mon as f32,
            }
        })
        .collect()
}

/// Polar amplification of the temperature anomaly at a position.
#[inline]
fn dt_scale_at(p: Vec3) -> f32 {
    (0.5 + 1.5 * p[2].abs()) as f32
}

/// Humid-period weight: strongest in the outer tropics / subtropics (monsoon margins).
#[inline]
fn monsoon_weight(p: Vec3) -> f32 {
    let lat = math::asin(p[2].clamp(-1.0, 1.0)).to_degrees().abs();
    let x = (lat - 18.0) / 9.0;
    (1.0 / (1.0 + x * x * x * x)) as f32
}

/// Precipitation multiplier for a cell at a sample (glacial dryness × humid period).
#[inline]
fn moisture_scale(s: &EpochSample, p: Vec3) -> f32 {
    (1.0 - 0.3 * s.glacial_index) * (1.0 + 0.6 * s.monsoon * monsoon_weight(p))
}

// ---------------------------------------------------------------------------------------
// Ice-sheet spread (Dijkstra on glacial index).

#[derive(Clone, Copy, PartialEq)]
struct Item {
    cost: f64,
    cell: u32,
}
impl Eq for Item {}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        o.cost
            .total_cmp(&self.cost)
            .then_with(|| o.cell.cmp(&self.cell))
    }
}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Glacial index needed to spread ice over 1 km of terrain.
const SPREAD_PER_KM: f64 = 1.0 / 3000.0;

/// Fraction of a land cell covered by glaciers given its warmest-month temperature.
fn glacier_fraction(t_max: f32, elev: f32, relief: f32, p_ann: f32) -> f32 {
    let sheet = if p_ann > 30.0 {
        1.0 - sm(-1.0, 2.0, f64::from(t_max)) as f32
    } else {
        0.0
    };
    let snowline = elev + t_max / LAPSE;
    let peak = elev + 0.7 * relief;
    let mountain = 0.7
        * sm(
            f64::from(snowline),
            f64::from(snowline) + 1200.0,
            f64::from(peak),
        ) as f32;
    sheet.max(mountain)
}

// ---------------------------------------------------------------------------------------

/// Logistic approximation of the standard normal CDF.
#[inline]
fn phi(x: f64) -> f64 {
    1.0 / (1.0 + math::exp(-1.702 * x))
}

#[inline]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + math::expf(-x))
}

/// Vegetation equilibrium for an effective aridity index (bistable with feedback).
const VEG_THRESHOLD: f32 = 0.32;
const VEG_WIDTH: f32 = 0.05;
const VEG_FEEDBACK: f32 = 0.6;

#[inline]
fn veg_eq(ai: f32) -> f32 {
    sigmoid((ai - VEG_THRESHOLD) / VEG_WIDTH)
}

pub fn simulate(world: &World, ctx: &Ctx) -> StageResult<RecentEpoch> {
    ctx.report("epoch", 0.0);
    ctx.check()?;
    let mesh = &world.mesh;
    let n = mesh.len();
    let r_km = world.radius_km();
    let spacing_km = mesh.spacing * r_km;
    let cfg = &world.config;
    let key = Key::from_seed(&cfg.seed).derive("epoch");
    let variability = cfg.climate.variability.clamp(0.0, 2.0);
    let tilt = cfg.planet.axial_tilt_deg;
    let hydro = world.hydro.as_ref().filter(|h| h.flow_to.len() == n);
    let relief = world.relief();
    let elev = &world.elevation;

    let series = build_series(
        key.derive("series"),
        cfg.climate.ice_age_cycles,
        variability,
    );
    // Glacial maximum: the first sample with the highest glacial index.
    let smax = series.iter().fold(series[0], |b, s| {
        if s.glacial_index > b.glacial_index {
            *s
        } else {
            b
        }
    });
    let sl_min = series.iter().map(|s| s.sea_level_m).fold(0.0, f32::min);
    let g_lgm = smax.glacial_index;
    let lgm_anom = -LGM_COOLING_C * g_lgm;

    let clim = climate_input::climate_for(world);
    ctx.check()?;
    ctx.report("epoch", 0.15);

    // Per-cell present-day statistics.
    let st: Vec<climate_input::ClimateStats> = (0..n)
        .into_par_iter()
        .map(|c| {
            let lat = climate_input::lat_deg(mesh.points[c]);
            climate_input::stats(&clim.temp[c], &clim.precip[c], lat, tilt)
        })
        .collect();
    let dt_scale: Vec<f32> = mesh.points.iter().map(|&p| dt_scale_at(p)).collect();
    ctx.check()?;
    ctx.report("epoch", 0.3);

    // --- Ice sheets --------------------------------------------------------------------
    let lgm_land = |c: usize| elev[c] >= sl_min;
    let lgm_dt = |c: usize| lgm_anom * dt_scale[c];
    let mut onset = vec![f64::INFINITY; n];
    let mut heap = BinaryHeap::new();
    for c in 0..n {
        if !lgm_land(c) {
            continue;
        }
        let tmax = st[c].t_max;
        let core = if tmax <= 0.5 {
            Some(0.0)
        } else if lgm_dt(c) < 0.0 && st[c].p_ann >= 100.0 {
            let g = f64::from((tmax - 0.5) / -lgm_dt(c));
            (g <= f64::from(g_lgm)).then_some(g)
        } else {
            None
        };
        if let Some(g) = core {
            onset[c] = g;
            heap.push(Item {
                cost: g,
                cell: c as u32,
            });
        }
    }
    while let Some(Item { cost, cell }) = heap.pop() {
        let c = cell as usize;
        if cost > onset[c] {
            continue;
        }
        for &nb in mesh.neighbors(c) {
            let nb = nb as usize;
            if !lgm_land(nb) {
                continue;
            }
            let nc = cost + mesh.dist(c, nb) * r_km * SPREAD_PER_KM;
            if nc > f64::from(g_lgm) || nc >= onset[nb] {
                continue;
            }
            // Ablation: ice cannot advance where summers stay warm at that glacial index.
            if f64::from(st[nb].t_max) + nc * f64::from(lgm_dt(nb)) >= 10.0 {
                continue;
            }
            onset[nb] = nc;
            heap.push(Item {
                cost: nc,
                cell: nb as u32,
            });
        }
    }
    let ice_onset: Vec<f32> = onset.iter().map(|&g| g as f32).collect();
    ctx.check()?;
    ctx.report("epoch", 0.45);

    // Equilibrium ice sheets from the climate stage (they survive the present climate on
    // their own height and albedo).
    let sheet = world
        .climate
        .as_ref()
        .map(|cl| cl.ice_thickness.as_slice())
        .filter(|h| h.len() == n);
    let ice: Vec<f32> = (0..n)
        .map(|c| {
            if elev[c] < 0.0 {
                return 0.0;
            }
            if sheet.is_some_and(|h| h[c] > 0.0) {
                return 1.0;
            }
            let f = glacier_fraction(st[c].t_max, elev[c], relief[c], st[c].p_ann);
            if ice_onset[c] <= 0.0 { 1.0 } else { f }
        })
        .collect();
    let ice_lgm: Vec<f32> = (0..n)
        .map(|c| {
            if !lgm_land(c) {
                return 0.0;
            }
            if ice_onset[c] <= g_lgm {
                return 1.0;
            }
            glacier_fraction(
                st[c].t_max + lgm_dt(c),
                elev[c] - sl_min,
                relief[c],
                st[c].p_ann,
            )
        })
        .collect();
    // Mountain glaciers: the glacial index at which they first cover half the cell, so
    // `ice_onset` agrees with `ice` (g = 0) and `ice_lgm` (g = g_lgm).
    let mut ice_onset = ice_onset;
    for c in 0..n {
        if ice[c] >= 0.5 {
            ice_onset[c] = 0.0;
        } else if ice_lgm[c] >= 0.5 && ice_onset[c] > g_lgm {
            let frac = |g: f32| {
                glacier_fraction(
                    st[c].t_max + g * lgm_dt(c),
                    elev[c] - LGM_SEA_LEVEL_M * g,
                    relief[c],
                    st[c].p_ann,
                )
            };
            let (mut lo, mut hi) = (0.0f32, g_lgm);
            for _ in 0..20 {
                let mid = 0.5 * (lo + hi);
                if frac(mid) >= 0.5 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            ice_onset[c] = hi;
        }
    }

    // --- Sea ice, permafrost -----------------------------------------------------------
    let sea_ice: Vec<f32> = (0..n)
        .map(|c| {
            if elev[c] >= 0.0 {
                return 0.0;
            }
            clim.temp[c]
                .iter()
                .map(|&t| ((-1.0 - t) / 5.0).clamp(0.0, 1.0))
                .sum::<f32>()
                / 12.0
        })
        .collect();
    let permafrost: Vec<u8> = (0..n)
        .map(|c| u8::from(elev[c] >= 0.0 && ice[c] < 0.5 && st[c].t_ann <= -1.0))
        .collect();

    // --- Paleo flags: glacial landforms, shelves, land bridges ------------------------
    let mut paleo_flags = vec![0u16; n];
    for c in 0..n {
        let land = elev[c] >= 0.0;
        if land && ice_lgm[c] >= 0.5 && ice[c] < 0.5 {
            paleo_flags[c] |= paleo::FORMER_ICE;
            let margin = mesh
                .neighbors(c)
                .iter()
                .any(|&nb| ice_lgm[nb as usize] < 0.5 && elev[nb as usize] >= 0.0);
            if margin {
                paleo_flags[c] |= paleo::MORAINE;
            }
        }
        if !land && elev[c] >= sl_min && sl_min < 0.0 {
            paleo_flags[c] |= paleo::EXPOSED_SHELF;
        }
    }
    let local_min = |c: usize| {
        mesh.neighbors(c)
            .iter()
            .all(|&nb| elev[nb as usize] >= elev[c])
    };
    for c in 0..n {
        if elev[c] < 0.0 || ice[c] >= 0.5 {
            continue;
        }
        let f = paleo_flags[c];
        let has_lake = hydro.is_some_and(|h| h.lake[c] != 0);
        let in_former_ice = f & paleo::FORMER_ICE != 0;
        let near_margin = mesh
            .neighbors(c)
            .iter()
            .any(|&nb| paleo_flags[nb as usize] & paleo::MORAINE != 0);
        let depression = has_lake || (hydro.is_none() && local_min(c));
        if depression && (in_former_ice || near_margin) {
            paleo_flags[c] |= paleo::GLACIAL_LAKE;
        }
    }
    let land_bridges = find_land_bridges(world, sl_min, &mut paleo_flags);
    ctx.check()?;
    ctx.report("epoch", 0.55);

    // --- Loess: dust from ice margins and glacial deserts carried downwind ------------
    let wind_dir: Vec<Vec3> = (0..n)
        .map(|c| {
            let w = if clim.wind.len() == n {
                let mut u = [0f32; 2];
                for m in &clim.wind[c] {
                    u[0] += m[0];
                    u[1] += m[1];
                }
                u
            } else {
                [0.0, 0.0]
            };
            let (e, nn) = math::tangent_basis(mesh.points[c]);
            let v = math::add(
                math::scale(e, f64::from(w[0])),
                math::scale(nn, f64::from(w[1])),
            );
            if math::len(v) < 1e-6 {
                [0.0; 3]
            } else {
                math::normalize(v)
            }
        })
        .collect();
    let src: Vec<f32> = (0..n)
        .map(|c| {
            if !lgm_land(c) || ice_lgm[c] >= 0.5 {
                return 0.0;
            }
            let margin = mesh
                .neighbors(c)
                .iter()
                .any(|&nb| ice_lgm[nb as usize] >= 0.5);
            if margin {
                1.0
            } else if st[c].ai * (1.0 - 0.3 * g_lgm) < 0.12 {
                0.4
            } else {
                0.0
            }
        })
        .collect();
    let decay = math::exp(-spacing_km / 450.0) as f32;
    let iters = ((1400.0 / spacing_km).ceil() as usize).clamp(4, 48);
    let mut loess = src.clone();
    for _ in 0..iters {
        ctx.check()?;
        loess = (0..n)
            .into_par_iter()
            .map(|c| {
                if !lgm_land(c) || ice_lgm[c] >= 0.5 {
                    return 0.0;
                }
                let mut best = src[c];
                let pc = mesh.points[c];
                for &nb in mesh.neighbors(c) {
                    let nb = nb as usize;
                    let l = loess[nb];
                    if l <= 0.0 {
                        continue;
                    }
                    let d = math::sub(pc, mesh.points[nb]);
                    let dl = math::len(d);
                    let align = if dl > 0.0 {
                        (math::dot(wind_dir[nb], d) / dl).max(0.0) as f32
                    } else {
                        0.0
                    };
                    // Mostly downwind transport, with weak diffusion in all directions.
                    let k = decay * (0.55 + 0.45 * align) * (0.75 + 0.25 * align);
                    best = best.max(l * k);
                }
                best
            })
            .collect();
    }
    for c in 0..n {
        if elev[c] < 0.0 || ice[c] >= 0.5 {
            loess[c] = 0.0;
        }
        loess[c] = loess[c].clamp(0.0, 1.0);
    }
    ctx.report("epoch", 0.7);

    // --- ENSO-like variability: drought and flood frequency ---------------------------
    let tele_seed = key.derive("teleconnection").0;
    let region_seed = key.derive("event-region").0;
    let event_seed = key.derive("events").0;
    type Var = (f32, f32, u32);
    let var: Vec<Var> = (0..n)
        .into_par_iter()
        .map(|c| {
            let p = mesh.points[c];
            let lat = climate_input::lat_deg(p);
            let tele = noise::fbm(tele_seed, math::scale(p, 1.3), 3, 2.0, 0.5);
            let w_lat = math::exp(-(lat / 25.0) * (lat / 25.0)) + 0.25;
            let p_ann = f64::from(st[c].p_ann);
            let cv =
                0.10 + 0.30 * math::exp(-p_ann / 700.0) + 0.35 * variability * tele.abs() * w_lat;
            let drought = phi(-0.25 / cv);
            let cv_q = 1.6 * cv;
            let river = match hydro {
                Some(h) => sm(0.0, 4.0, f64::from(h.order[c])),
                None => 0.3,
            };
            let flat = 1.0 - 0.7 * sm(30.0, 300.0, f64::from(relief[c]));
            let flood = (1.0 - phi(0.5 / cv_q)) * (0.3 + 0.7 * river) * flat;
            let region = noise::worley3(region_seed, math::scale(p, 3.0), 1.0).id as u32;
            (drought as f32, flood as f32, region)
        })
        .collect();
    let drought_freq: Vec<f32> = var.iter().map(|v| v.0).collect();
    let flood_freq: Vec<f32> = var.iter().map(|v| v.1).collect();
    let event_region: Vec<u32> = var.iter().map(|v| v.2).collect();
    ctx.check()?;

    // --- Floodplains and wetlands -----------------------------------------------------
    let floodplain: Vec<u8> = (0..n)
        .map(|c| {
            if elev[c] < 0.0 || ice[c] >= 0.5 {
                return 0;
            }
            let r = relief[c];
            let ok = match hydro {
                Some(h) => {
                    let o = h.order[c];
                    let river = o >= 2 && h.discharge[c] > 0.0;
                    let main = river && r < 60.0 + 40.0 * f32::from(o) && flood_freq[c] > 0.02;
                    let beside_big = r < 40.0
                        && mesh
                            .neighbors(c)
                            .iter()
                            .any(|&nb| h.order[nb as usize] >= 5);
                    let shore = r < 20.0
                        && h.lake[c] == 0
                        && mesh.neighbors(c).iter().any(|&nb| h.lake[nb as usize] != 0);
                    main || beside_big || shore
                }
                None => r < 35.0 && elev[c] < 250.0 && st[c].ai > 1.0 && flood_freq[c] > 0.05,
            };
            u8::from(ok)
        })
        .collect();
    ctx.report("epoch", 0.8);

    // --- Holocene aridity with vegetation–albedo feedback -----------------------------
    let holo: Vec<&EpochSample> = series.iter().filter(|s| s.kyr_bp <= 11.0 + 1e-3).collect();
    let pulse_key = Key(event_seed).derive("holocene-pulses");
    type Holo = (f32, f32, f32);
    let veg: Vec<Holo> = (0..n)
        .into_par_iter()
        .map(|c| {
            let ai0 = st[c].ai;
            let v0 = veg_eq(ai0);
            let p = mesh.points[c];
            let region = u64::from(event_region[c]);
            let mut v = veg_eq(ai0 * moisture_scale(holo[0], p));
            let mut vmax = v;
            for (j, s) in holo.iter().enumerate() {
                let h = pulse_key.unit(region, j as u64, 0);
                let pulse = if h < 0.12 {
                    -1.0
                } else if h > 0.92 {
                    1.0
                } else {
                    0.0
                };
                let scale = moisture_scale(s, p) * (1.0 + 0.4 * variability as f32 * pulse);
                for _ in 0..3 {
                    let ai_eff = ai0 * scale * (1.0 + VEG_FEEDBACK * (v - v0));
                    v += 0.6 * (veg_eq(ai_eff) - v);
                }
                vmax = vmax.max(v);
            }
            let ai_final = (ai0 * (1.0 + VEG_FEEDBACK * (v - v0))).min(10.0);
            (ai_final, v, vmax)
        })
        .collect();
    let aridity: Vec<f32> = veg.iter().map(|h| h.0).collect();
    for c in 0..n {
        if elev[c] < 0.0 {
            continue;
        }
        let (_, v, vmax) = veg[c];
        let v0 = veg_eq(st[c].ai);
        if vmax > 0.5 && v < 0.5 {
            paleo_flags[c] |= paleo::DESERTIFIED;
        }
        if v > 0.5 && v0 < 0.5 {
            paleo_flags[c] |= paleo::GREENED;
        }
    }
    mark_pluvial_features(world, &aridity, &veg, &mut paleo_flags);
    ctx.report("epoch", 0.95);
    ctx.check()?;

    let glacial_max_kyr = smax.kyr_bp;
    let ep = RecentEpoch {
        floodplain,
        aridity,
        ice,
        sea_ice,
        permafrost,
        ice_lgm,
        ice_onset,
        loess,
        drought_freq,
        flood_freq,
        paleo: paleo_flags,
        dt_scale,
        t_ann: st.iter().map(|s| s.t_ann).collect(),
        p_ann: st.iter().map(|s| s.p_ann).collect(),
        event_region,
        event_seed,
        series,
        land_bridges,
        glacial_max_kyr,
        sea_level_min_m: sl_min,
        variability: variability as f32,
    };
    ctx.report("epoch", 1.0);
    Ok(ep)
}

/// Former pluvial lakes in now-arid depressions and paleo-rivers that fed them.
fn mark_pluvial_features(
    world: &World,
    aridity: &[f32],
    veg: &[(f32, f32, f32)],
    flags: &mut [u16],
) {
    let mesh = &world.mesh;
    let n = mesh.len();
    let elev = &world.elevation;
    let hydro = world.hydro.as_ref().filter(|h| h.flow_to.len() == n);
    let was_wet = |c: usize| veg[c].2 > 0.5 && aridity[c] < 0.5;
    // Sinks: endorheic basin bottoms.
    let sinks: Vec<usize> = (0..n)
        .filter(|&c| {
            if elev[c] < 0.0 || !was_wet(c) {
                return false;
            }
            match hydro {
                Some(h) => {
                    h.flow_to[c] == NO_FLOW
                        || h.lake[c] != 0
                            && h.lakes
                                .iter()
                                .find(|l| l.id == h.lake[c])
                                .is_some_and(|l| l.endorheic)
                }
                None => mesh
                    .neighbors(c)
                    .iter()
                    .all(|&nb| elev[nb as usize] > elev[c]),
            }
        })
        .collect();
    const RISE_M: f32 = 60.0;
    const MAX_CELLS: usize = 400;
    let mut seen = BTreeSet::new();
    for s in sinks {
        let level = elev[s] + RISE_M;
        let mut stack = vec![s];
        let mut count = 0;
        seen.clear();
        seen.insert(s);
        while let Some(c) = stack.pop() {
            flags[c] |= paleo::FORMER_LAKE;
            count += 1;
            if count >= MAX_CELLS {
                break;
            }
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if elev[nb] >= 0.0 && elev[nb] < level && seen.insert(nb) {
                    stack.push(nb);
                }
            }
        }
    }
    // Paleo rivers: channels that carried enough water in the humid period.
    if let Some(h) = hydro {
        let threshold = (0..n)
            .filter(|&c| h.order[c] > 0)
            .map(|c| h.discharge[c])
            .fold(f32::INFINITY, f32::min);
        if threshold.is_finite() {
            for c in 0..n {
                if elev[c] >= 0.0
                    && h.order[c] == 0
                    && !h.is_under_ice(c)
                    && was_wet(c)
                    && h.discharge[c] * 4.0 >= threshold
                {
                    flags[c] |= paleo::PALEO_RIVER;
                }
            }
        }
    }
}

/// Land bridges: connected exposed-shelf regions at the sea-level minimum that join two
/// or more present landmasses.
fn find_land_bridges(world: &World, sl_min: f32, flags: &mut [u16]) -> Vec<LandBridge> {
    if sl_min >= 0.0 {
        return Vec::new();
    }
    let mesh = &world.mesh;
    let elev = &world.elevation;
    let (land_id, lands) = graph::components(mesh, |c| elev[c] >= 0.0);
    let (shelf_id, shelves) = graph::components(mesh, |c| elev[c] < 0.0 && elev[c] >= sl_min);
    const MIN_LAND_CELLS: usize = 3;
    let mut out = Vec::new();
    for (si, cells) in shelves.iter().enumerate() {
        let mut touch: BTreeSet<u32> = BTreeSet::new();
        for &c in cells {
            for &nb in mesh.neighbors(c as usize) {
                let l = land_id[nb as usize];
                if l != u32::MAX && lands[l as usize].len() >= MIN_LAND_CELLS {
                    touch.insert(l);
                }
            }
        }
        if touch.len() < 2 {
            continue;
        }
        let mut connects: Vec<u32> = touch.into_iter().collect();
        connects.sort_by(|&a, &b| {
            lands[b as usize]
                .len()
                .cmp(&lands[a as usize].len())
                .then(a.cmp(&b))
        });
        let (a, b) = (connects[0], connects[1]);
        let adj = |c: usize, l: u32| {
            mesh.neighbors(c)
                .iter()
                .any(|&nb| land_id[nb as usize] == l)
        };
        // Minimax depth path from landmass a to landmass b through the shelf.
        let mut best: BTreeMap<u32, f64> = BTreeMap::new();
        let mut heap = BinaryHeap::new();
        for &c in cells {
            if adj(c as usize, a) {
                let d = f64::from(-elev[c as usize]);
                best.insert(c, d);
                heap.push(Item { cost: d, cell: c });
            }
        }
        let mut sill = f64::from(-sl_min);
        while let Some(Item { cost, cell }) = heap.pop() {
            if best.get(&cell).is_some_and(|&b| cost > b) {
                continue;
            }
            if adj(cell as usize, b) {
                sill = cost;
                break;
            }
            for &nb in mesh.neighbors(cell as usize) {
                if shelf_id[nb as usize] != si as u32 {
                    continue;
                }
                let nc = cost.max(f64::from(-elev[nb as usize]));
                if best.get(&nb).is_none_or(|&b| nc < b) {
                    best.insert(nb, nc);
                    heap.push(Item { cost: nc, cell: nb });
                }
            }
        }
        let mut centroid = [0.0; 3];
        let mut area = 0.0;
        for &c in cells {
            centroid = math::add(centroid, mesh.points[c as usize]);
            area += world.cell_area_km2(c as usize);
            flags[c as usize] |= paleo::LAND_BRIDGE;
        }
        let (lat, lon) = math::to_lat_lon(math::normalize(centroid));
        out.push(LandBridge {
            cells: cells.clone(),
            lat,
            lon,
            area_km2: area,
            connects,
            sill_m: -sill as f32,
        });
    }
    out
}

// ---------------------------------------------------------------------------------------
// Queries used by the population stage.

impl RecentEpoch {
    /// Linearly interpolated series sample at `kyr_bp` (clamped to the covered range).
    pub fn sample_at(&self, kyr_bp: f32) -> EpochSample {
        let s = &self.series;
        match s.len() {
            0 => EpochSample {
                kyr_bp,
                aridity_scale: 1.0,
                ..Default::default()
            },
            1 => s[0],
            len => {
                let step = s[0].kyr_bp - s[1].kyr_bp;
                let x = ((s[0].kyr_bp - kyr_bp) / step).clamp(0.0, (len - 1) as f32);
                let i = (x.floor() as usize).min(len - 2);
                let f = x - i as f32;
                let (a, b) = (s[i], s[i + 1]);
                let l = |u: f32, v: f32| u + (v - u) * f;
                EpochSample {
                    kyr_bp,
                    temp_anomaly_c: l(a.temp_anomaly_c, b.temp_anomaly_c),
                    sea_level_m: l(a.sea_level_m, b.sea_level_m),
                    aridity_scale: l(a.aridity_scale, b.aridity_scale),
                    glacial_index: l(a.glacial_index, b.glacial_index),
                    monsoon: l(a.monsoon, b.monsoon),
                }
            }
        }
    }

    /// Whether the cell is ice covered at `kyr_bp`.
    pub fn ice_at(&self, cell: usize, kyr_bp: f32) -> bool {
        self.ice[cell] >= 0.5 || self.sample_at(kyr_bp).glacial_index >= self.ice_onset[cell]
    }

    /// Whether a regional drought is active at the cell at `kyr_bp` (century resolution).
    pub fn drought_at(&self, cell: usize, kyr_bp: f32) -> bool {
        let century = (kyr_bp.max(0.0) * 10.0).floor() as u64;
        let h = Key(self.event_seed).unit(u64::from(self.event_region[cell]), century, 11) as f32;
        h < self.drought_freq[cell] * (0.5 + 0.5 * self.variability)
    }

    /// Carrying-capacity multiplier (0–1.5) for the population stage: ice cover and
    /// periglacial conditions, temperature change, glacial dryness and the humid period,
    /// century-scale regional droughts, and shelves exposed by low sea level.
    pub fn k_modifier(&self, world: &World, cell: usize, kyr_bp: f32) -> f32 {
        let s = self.sample_at(kyr_bp);
        self.k_modifier_with(world, cell, &s)
    }

    /// Carrying-capacity multiplier for every cell at `kyr_bp` (parallel, order-preserving).
    pub fn k_modifier_field(&self, world: &World, kyr_bp: f32) -> Vec<f32> {
        let s = self.sample_at(kyr_bp);
        (0..world.mesh.len())
            .into_par_iter()
            .map(|c| self.k_modifier_with(world, c, &s))
            .collect()
    }

    fn k_modifier_with(&self, world: &World, cell: usize, s: &EpochSample) -> f32 {
        let e = world.elevation[cell];
        let base = if e >= 0.0 {
            1.0
        } else if e >= s.sea_level_m {
            0.85 // exposed coastal plain
        } else {
            return 0.0;
        };
        if self.ice[cell] >= 0.5 {
            return 0.0;
        }
        let g = s.glacial_index;
        let onset = self.ice_onset[cell];
        if g >= onset {
            return 0.0;
        }
        let peri = if g >= onset - 0.15 { 0.5 } else { 1.0 };
        let t0 = self.t_ann[cell];
        let t = t0 + s.temp_anomaly_c * self.dt_scale[cell];
        let f_t = (comfort(t) / comfort(t0)).clamp(0.0, 1.5);
        let p = world.mesh.points[cell];
        let scale = moisture_scale(s, p);
        let m = (1.0 - self.p_ann[cell] / 2500.0).clamp(0.0, 1.0);
        let f_p = (1.0 + 1.2 * m * (scale - 1.0)).clamp(0.1, 1.5);
        let drought = if self.drought_at(cell, s.kyr_bp) {
            1.0 - (0.3 + 0.3 * self.variability.min(1.0))
        } else {
            1.0
        };
        (base * peri * f_t * f_p * drought).clamp(0.0, 1.5)
    }
}

/// Piecewise-linear thermal comfort / productivity for annual mean temperature (°C).
#[inline]
fn comfort(t: f32) -> f32 {
    if t < 15.0 {
        ((t + 12.0) / 27.0).clamp(0.05, 1.0)
    } else if t > 28.0 {
        (1.0 - (t - 28.0) / 15.0).clamp(0.3, 1.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests;
