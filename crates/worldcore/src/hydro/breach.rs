//! Outlet incision and pit breaching (after Lindsay 2016, least-cost breaching).
//!
//! A depression that overflows sends its whole surplus through one sill, and over geologic
//! time that river cuts the sill down until little of the lake is left; only structure
//! keeps a deep lake: glacially scoured beds, rift grabens and subsiding basins. A dry
//! climate keeps a basin closed because the water never reaches the sill (endorheic
//! lakes, left as they are). Every open lake therefore has an equilibrium depth below its
//! outlet, set by that structural protection, by its outflow (big rivers leave almost
//! nothing) and by its size (pits of a few cells are noise relief and drain). A lake
//! deeper than that has its outlet channel carved down along the flow path from the
//! deepest cell through the spill point, until the terrain downstream is already lower.
//! The rule depends only on the bed, so repeated passes and hydrology re-runs do not cut
//! a lake twice.

use super::NO_FLOW;
use super::lakes::Routed;
use super::water::Water;
use crate::math;
use crate::tectonics::CrustType;
use crate::world::World;

/// Depressions of fewer cells are pits of sub-cell and noise relief: they drain.
const PIT_CELLS: usize = 4;
/// Closed (endorheic) pits are breached only when shallower than this (m).
const PIT_DEPTH: f64 = 40.0;
/// Equilibrium depth (m) of an unprotected humid lake with little outflow: a shallow lake
/// filling the floor of its basin. Halved at `DRAIN_Q` m³/s of outflow.
const SHALLOW_DEPTH: f64 = 35.0;
const DRAIN_Q: f64 = 3000.0;
/// Outflow (m³/s) that halves the depth structure keeps: even a scour basin or graben
/// on a great river is cut down and filled with sediment.
const STRUCT_DRAIN_Q: f64 = 8000.0;
/// Lakes left shallower than this (m) are breached completely.
const MIN_KEEP: f64 = 8.0;
/// Drop per cell along a carved channel below the lake level (m).
const STEP: f64 = 0.05;
/// Glacial scour: full protection for beds whose present annual mean temperature lies in
/// this band (°C), i.e. under the LGM ice sheet but ice free today; it fades out towards
/// `LGM_EDGE_T` (the LGM ice margin) and `ICE_T` (still under ice: no open lakes).
const GLACIAL_BAND: (f64, f64) = (-8.0, 0.0);
const LGM_EDGE_T: f64 = -2.0 + crate::epoch::LGM_COOLING_C as f64;
const ICE_T: f64 = -14.0;
/// Depth (m) a fully protected basin keeps: scour basins, grabens, sags.
const GLACIAL_DEPTH: f64 = 400.0;
const RIFT_DEPTH: f64 = 800.0;
const SAG_DEPTH: f64 = 300.0;
/// Subsidence (m/Myr) for full sag protection.
const SAG_RATE: f64 = 400.0;
/// Scour basins and grabens span a few tens of thousands of km²; a larger depression is
/// an older structural basin that rivers drained long before glaciation or rifting, so its
/// glacial and rift protection falls off as √(`STRUCT_AREA_KM2` / area).
const STRUCT_AREA_KM2: f64 = 120_000.0;

/// Structural protection of a depression as (fraction 0–1, depth kept in m).
fn protection(world: &World, water: &Water, members: &[u32]) -> (f64, f64) {
    let n = world.mesh.len();
    let k = members.len().max(1) as f64;
    let mean = |f: &dyn Fn(usize) -> f64| members.iter().map(|&m| f(m as usize)).sum::<f64>() / k;
    let area: f64 = members
        .iter()
        .map(|&m| world.cell_area_km2(m as usize))
        .sum();
    let size = math::sqrt((STRUCT_AREA_KM2 / area.max(1.0)).min(1.0));
    let t = mean(&|c| f64::from(water.temp_ann[c]));
    let (lo, hi) = GLACIAL_BAND;
    let glacial = size
        * if t > hi {
            ((LGM_EDGE_T - t) / (LGM_EDGE_T - hi)).clamp(0.0, 1.0)
        } else if t < lo {
            ((t - ICE_T) / (lo - ICE_T)).clamp(0.0, 1.0)
        } else {
            1.0
        };
    let mut best = (glacial, glacial * GLACIAL_DEPTH);
    if let Some(g) = world.geology.as_ref().filter(|g| g.crust.len() == n) {
        let rift_crust = |c: usize| g.crust[c] == CrustType::Rift as u8;
        let rift = members.iter().any(|&m| {
            let m = m as usize;
            rift_crust(m)
                || world
                    .mesh
                    .neighbors(m)
                    .iter()
                    .any(|&j| rift_crust(j as usize))
        });
        let sag = (-mean(&|c| f64::from(g.uplift[c])) / SAG_RATE).clamp(0.0, 1.0);
        for (p, d) in [
            (if rift { size } else { 0.0 }, RIFT_DEPTH),
            (sag, SAG_DEPTH),
        ] {
            if p * d > best.1 {
                best = (p, p * d);
            }
        }
    }
    best
}

/// Lowest level (m) a channel from the lake bed at `pit` can start from and still fall by
/// `STEP` per cell to the next lake down its flow path.
fn next_lake_base(r: &Routed, pit: usize) -> f64 {
    let mut c = pit;
    let mut drop = 0.0;
    while r.lake[c] == 0 || r.lake[c] == r.lake[pit] {
        if r.flow_to[c] == NO_FLOW {
            return f64::NEG_INFINITY;
        }
        c = r.flow_to[c] as usize;
        drop += STEP;
    }
    f64::from(r.lake_level[c]) + drop
}

/// Lowers lake outlets in `h` to their equilibrium depth (see the module docs). Returns
/// the number of lakes carved; `h` keeps f32-representable values.
pub(super) fn carve(world: &World, h: &mut [f64], water: &Water, r: &Routed) -> usize {
    let n = h.len();
    let mut site_of = vec![u32::MAX; n];
    let mut carved = 0;
    for (i, (s, lake)) in r.sites.iter().zip(&r.lakes).enumerate() {
        let bed = h[s.pit];
        let depth = s.spill_level - bed;
        let pit = s.members.len() < PIT_CELLS;
        let (p, kept) = protection(world, water, &s.members);
        let mut level = if lake.endorheic {
            // Closed lakes sit below their sill; only noise pits are breached.
            if s.nested || !pit || depth >= PIT_DEPTH || p > 0.0 {
                continue;
            }
            bed
        } else {
            let q = f64::from(lake.outflow_m3s).max(0.0);
            let shallow = if pit {
                0.0
            } else {
                SHALLOW_DEPTH / (1.0 + q / DRAIN_Q)
            };
            bed + kept / (1.0 + q / STRUCT_DRAIN_Q) + (1.0 - p) * shallow
        };
        if level >= s.spill_level - 0.5 {
            continue;
        }
        if level - bed < MIN_KEEP {
            level = bed;
        }
        if s.nested {
            // The next lake down is the base level of the outlet.
            level = level.max(next_lake_base(r, s.pit));
            if level >= s.spill_level - 0.5 {
                continue;
            }
        }
        carved += 1;
        for &m in &s.members {
            site_of[m as usize] = i as u32;
        }
        // Walk pit → spill point → downstream; the level holds across the lake bed and
        // then falls by `STEP` per cell, so the channel never rises.
        let mut c = s.pit;
        let mut cur = level;
        let mut started = false;
        for _ in 0..n {
            let inside = site_of[c] == i as u32;
            let below = if s.nested {
                r.lake[c] != 0 || h[c] < cur
            } else {
                h[c] < 0.0 || r.filled[c] < cur
            };
            if !inside && below {
                break;
            }
            if h[c] > cur {
                h[c] = f64::from(cur as f32);
            }
            started |= !inside || h[c] >= cur - STEP;
            if started {
                cur -= STEP;
            }
            let next = if s.nested {
                r.flow_to[c]
            } else {
                r.open_rcv[c]
            };
            if next == NO_FLOW || next as usize == c {
                break;
            }
            c = next as usize;
        }
    }
    carved
}
