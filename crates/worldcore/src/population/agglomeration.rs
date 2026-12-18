//! Agglomeration: increasing returns to population concentration (SPEC §6.10).
//!
//! Once farming spreads, people concentrate where trade is cheap and markets are large. Every
//! other century the model measures, relative to the density of the settled land,
//!
//! * a **local market** `x` (population smoothed over ≈ 120 km on an Earth-sized planet,
//!   relative to the median density), and
//! * a **regional potential** `y` (smoothed over ≈ 450 km, relative to the mean density,
//!   refreshed every 1000 years),
//!
//! and multiplies carrying capacity by `rural(y) · urban`:
//!
//! * `rural(y)` discounts remote land with thin markets (down to ×0.5) and intensifies farming
//!   in core regions (up to ×2), so whole regions become cores or backwaters;
//! * `urban = 1 + A · farm · w · win · core(y) · z / (1 + z / G)`, with `z = x · u / median`
//!   (own size × market: increasing returns), `w` the cell's transport access (navigable
//!   rivers, coasts, mouths, bays, confluences; [`Env::access`]) times a fixed per-cell
//!   "historical accident", and `win` a central-place competition term that gives the full
//!   boost only to the most attractive site within a city's reach.
//!
//! Places with large markets grow, which grows their markets: cores form by positive
//! feedback on well-connected sites and in well-connected regions, while large areas of
//! habitable land stay sparse. Together with capacity-seeking migration in `spread::run`
//! (flux follows crowding u/K, not density), nothing smooths the cores away; the smoothing
//! here only measures market size.

use rayon::prelude::*;

use crate::math;
use crate::rng::Key;

use super::capacity::Env;

/// Peak urban multiplier on K is about `1 + A_URBAN · G_SAT` (at access 1).
const A_URBAN: f32 = 2.5;
const G_SAT: f32 = 8.0;
/// Local market radius on an Earth-sized planet (km).
const MARKET_KM: f64 = 120.0;
/// Regional potential radius on an Earth-sized planet (km).
const REGION_KM: f64 = 450.0;
/// Regional potential refresh interval (calls; one call per two centuries).
const REGION_EVERY: u32 = 5;
/// Deepest discount of remote rural K (fraction removed at y → 0 with full farming).
const REMOTE_CUT: f32 = 0.5;
/// Strongest intensification of rural K in core regions (fraction added).
const PERI_BOOST: f32 = 1.0;
/// Reach of a city: competing sites closer than this (km, Earth-sized) are its hinterland.
const CITY_KM: f64 = 110.0;

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    math::smoothstep(f64::from(e0), f64::from(e1), f64::from(x)) as f32
}

fn hops_sq(km: f64, env: &Env, max: f64) -> usize {
    let hops = km * env.radius_km / 6371.0 / env.spacing_km.max(1e-6);
    (hops * hops).ceil().clamp(1.0, max) as usize
}

/// `iters` rounds of neighbourhood means of `pa` = (people, area) per cell.
fn blur(pa: &mut Vec<[f32; 2]>, coff: &[u32], cnbr: &[u32], iters: usize) {
    let mut next = vec![[0.0f32; 2]; pa.len()];
    for _ in 0..iters {
        next.par_iter_mut().enumerate().for_each(|(i, o)| {
            let row = coff[i] as usize..coff[i + 1] as usize;
            let k = (row.len() + 1) as f32;
            let [mut sp, mut sa] = pa[i];
            for e in row {
                let [p, a] = pa[cnbr[e] as usize];
                sp += p;
                sa += a;
            }
            *o = [sp / k, sa / k];
        });
        std::mem::swap(pa, &mut next);
    }
}

/// Per-run agglomeration state over the compact land-cell indexing of `spread::run`.
pub struct Agglomeration {
    /// Effective access per compact cell (access^1.5 × historical accident).
    weight: Vec<f32>,
    local_iters: usize,
    region_iters: usize,
    /// Neighbourhood-maximum hops for central-place competition.
    compete: usize,
    /// Regional potential `y` (cached between refreshes).
    region: Vec<f32>,
    calls: u32,
}

impl Agglomeration {
    pub fn new(env: &Env, land: &[u32], key: Key) -> Agglomeration {
        let k = key.derive("agglomeration");
        let weight: Vec<f32> = land
            .iter()
            .map(|&c| {
                let a = env.access[c as usize].clamp(0.0, 1.0);
                // Historical accident: some good sites become great cities, others do not.
                let luck = 0.45 + 1.1 * k.unit(u64::from(c), 0, 0) as f32;
                a * a.sqrt() * luck
            })
            .collect();
        let local_iters = hops_sq(MARKET_KM, env, 40.0).max(2);
        let region_iters = hops_sq(REGION_KM, env, 80.0).saturating_sub(local_iters);
        let compete = (CITY_KM * env.radius_km / 6371.0 / env.spacing_km.max(1e-6))
            .ceil()
            .clamp(1.0, 8.0) as usize;
        Agglomeration {
            region: vec![1.0; weight.len()],
            weight,
            local_iters,
            region_iters,
            compete,
            calls: 0,
        }
    }

    /// Writes the K multiplier for every compact cell into `out`, from the density `u`
    /// (people/km²), cell areas, farming development 0–1 and the land graph (`coff`/`cnbr`).
    /// Call every other century (the regional potential refreshes every `REGION_EVERY` calls).
    #[allow(clippy::too_many_arguments)]
    pub fn multipliers(
        &mut self,
        u: &[f32],
        area: &[f32],
        farm: &[f32],
        land_now: &[bool],
        coff: &[u32],
        cnbr: &[u32],
        out: &mut [f32],
    ) {
        let m = u.len();
        let call = self.calls;
        self.calls += 1;
        // Reference: median density of the settled land (typical farmland once farming
        // has spread), so `x` measures how much bigger than an ordinary rural market it is.
        let mut settled: Vec<f32> = u.iter().copied().filter(|&d| d >= 0.01).collect();
        if settled.is_empty() || farm.iter().all(|&f| f < 0.02) {
            out.iter_mut().for_each(|v| *v = 1.0);
            return;
        }
        let mid = settled.len() / 2;
        let (_, &mut median, _) = settled.select_nth_unstable_by(mid, f32::total_cmp);
        let median = median.max(1e-3);
        let mut pa: Vec<[f32; 2]> = (0..m)
            .map(|i| [u[i] * area[i], if land_now[i] { area[i] } else { 0.0 }])
            .collect();
        let density = |v: [f32; 2], reference: f32| {
            if v[1] > 0.0 {
                v[0] / v[1] / reference
            } else {
                0.0
            }
        };
        blur(&mut pa, coff, cnbr, self.local_iters);
        let x: Vec<f32> = pa.iter().map(|&v| density(v, median)).collect();
        if call.is_multiple_of(REGION_EVERY) {
            // Regional potential relative to the mean density of the settled land (cores
            // included), so regions compete: above-average regions grow, the rest thin out.
            let (mut pop, mut settled_area) = (0.0f64, 0.0f64);
            for i in 0..m {
                if u[i] >= 0.01 {
                    pop += f64::from(u[i] * area[i]);
                    settled_area += f64::from(area[i]);
                }
            }
            let mean = ((pop / settled_area.max(1e-9)) as f32).max(1e-3);
            blur(&mut pa, coff, cnbr, self.region_iters);
            self.region = pa.iter().map(|&v| density(v, mean)).collect();
        }
        // Central-place competition: only the most attractive site within a city's reach
        // (best access × luck, weighted by its own size: path dependence) gets the full
        // urban boost; its neighbours stay rural.
        let attr: Vec<f32> = (0..m)
            .map(|i| self.weight[i] * (u[i] / median + x[i]))
            .collect();
        let mut amax = attr.clone();
        for _ in 0..self.compete {
            amax = (0..m)
                .into_par_iter()
                .map(|i| {
                    (coff[i] as usize..coff[i + 1] as usize)
                        .map(|e| amax[cnbr[e] as usize])
                        .fold(amax[i], f32::max)
                })
                .collect();
        }
        let region = &self.region;
        let weight = &self.weight;
        out.par_iter_mut().enumerate().for_each(|(i, o)| {
            let f = farm[i];
            let y = region[i];
            let rural = (1.0 - REMOTE_CUT * f * (1.0 - smooth(0.05, 0.5, y)))
                * (1.0 + PERI_BOOST * f * smooth(1.0, 4.0, y));
            // Urban potential: own size (increasing returns) × market size.
            let z = x[i] * u[i] / median;
            let rel = if amax[i] > 0.0 {
                attr[i] / amax[i]
            } else {
                0.0
            };
            let win = rel * rel * rel;
            let core = smooth(0.3, 1.5, y);
            let urban = 1.0 + A_URBAN * f * weight[i] * win * core * z / (1.0 + z / G_SAT);
            *o = rural * urban;
        });
    }
}
