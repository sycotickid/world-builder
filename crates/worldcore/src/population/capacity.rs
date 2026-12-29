//! Carrying capacity K and the static per-cell environment the population model reads
//! (SPEC §6.10). Every upstream input except mesh and elevation is optional; missing
//! fields fall back to latitude/elevation heuristics so the stage always runs.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use rayon::prelude::*;

use crate::graph;
use crate::hydro::NO_FLOW;
use crate::math;
use crate::world::World;

use super::ClimateHistory;

/// Peak carrying capacity (people/km²) of ideal farmland at full agricultural development.
pub const K_MAX: f32 = 80.0;

/// Drainage the model uses: from `world.hydro`, or a priority-flood fallback.
#[derive(Clone, Debug, Default)]
pub struct Water {
    pub flow_to: Vec<u32>,
    pub discharge: Vec<f32>,
    pub river: Vec<bool>,
    pub lake: Vec<bool>,
    pub fresh_lake: Vec<bool>,
    /// Number of river cells draining into this cell.
    pub river_inflows: Vec<u8>,
    /// River cell that drains into the sea.
    pub mouth: Vec<bool>,
}

/// Static environment per cell (present day) plus CSR edge data aligned with `mesh.nbr`.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub radius_km: f64,
    pub spacing_km: f64,
    pub area_km2: Vec<f32>,
    pub temp: Vec<f32>,
    pub precip: Vec<f32>,
    pub npp: Vec<f32>,
    pub soil: Vec<f32>,
    pub arid: Vec<f32>,
    pub water: Water,
    pub fresh: Vec<f32>,
    pub coastal: Vec<bool>,
    pub coast_km: Vec<f32>,
    /// Land at the lowest sea level the history reaches (exposed shelves included).
    pub potential_land: Vec<bool>,
    /// Indices of `potential_land` cells, ascending.
    pub land_cells: Vec<u32>,
    pub k0: Vec<f32>,
    /// Alluvial lowland strength 0–1 (floodplains, deltas, big-river valley floors).
    pub alluvial: Vec<f32>,
    /// Transport access 0–1 (rivers by discharge, coasts, mouths, confluences, lakes).
    pub access: Vec<f32>,
    pub mobility: Vec<f32>,
    /// Present-day landmass id (`u32::MAX` = ocean).
    pub landmass: Vec<u32>,
    pub landmass_cells: Vec<usize>,
    /// Edge length in km, aligned with `mesh.nbr`.
    pub edge_km: Vec<f32>,
    /// Diffusivity km²/yr per edge, aligned with `mesh.nbr` (0 = impassable).
    pub edge_d: Vec<f32>,
    /// Bonus marks for settlement siting.
    pub pass: Vec<bool>,
    pub bay: Vec<bool>,
    pub oasis: Vec<bool>,
    pub min_sea_level: f32,
}

#[derive(Clone, Copy, PartialEq)]
struct Item(f32, u32);
impl Eq for Item {}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0).then_with(|| o.1.cmp(&self.1))
    }
}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    math::smoothstep(f64::from(e0), f64::from(e1), f64::from(x)) as f32
}

/// Latitude in degrees of cell `c`.
pub fn lat_of(world: &World, c: usize) -> f32 {
    math::asin(world.mesh.points[c][2].clamp(-1.0, 1.0)).to_degrees() as f32
}

fn heuristic_temp(lat: f32, elev: f32) -> f32 {
    let s = math::sin(f64::from(lat).to_radians()) as f32;
    let s2 = s * s;
    28.0 - 18.0 * s2 - 40.0 * s2 * s2 - 6.5 * elev.max(0.0) / 1000.0
}

fn heuristic_precip(lat: f32, coast_km: f32) -> f32 {
    let a = f64::from(lat.abs());
    let p = 2200.0 * math::exp(-math::sq(a / 10.0))
        + 1000.0 * math::exp(-math::sq((a - 50.0) / 14.0))
        + 250.0;
    let interior = 0.4 + 0.6 * math::exp(-f64::from(coast_km) / 1500.0);
    (p * interior) as f32
}

/// Miami model NPP (g/m²/yr) from annual temperature and precipitation.
pub fn miami_npp(t: f32, p: f32) -> f32 {
    let nt = 3000.0 / (1.0 + math::exp(1.315 - 0.119 * f64::from(t)));
    let np = 3000.0 * (1.0 - math::exp(-0.000664 * f64::from(p.max(0.0))));
    nt.min(np) as f32
}

fn pet(t: f32) -> f32 {
    (300.0 + 50.0 * t).clamp(100.0, 2000.0)
}

impl Env {
    pub fn build(world: &World, history: &dyn ClimateHistory, start_kyr: f32) -> Env {
        let mesh = &*world.mesh;
        let n = mesh.len();
        let radius_km = world.radius_km();
        let spacing_km = mesh.spacing * radius_km;
        let elev = &world.elevation;
        let relief = world.relief();

        // Lowest sea level over the run (exposed shelves become walkable land).
        let mut min_sl = 0.0f32;
        let steps = (start_kyr * 10.0).ceil() as usize;
        for i in 0..=steps {
            min_sl = min_sl.min(history.sea_level_m(i as f32 * 0.1));
        }
        let potential_land: Vec<bool> = elev.iter().map(|&e| e >= min_sl).collect();
        let land_cells: Vec<u32> = (0..n as u32)
            .filter(|&c| potential_land[c as usize])
            .collect();

        let area_km2: Vec<f32> = (0..n).map(|c| world.cell_area_km2(c) as f32).collect();
        let edge_km: Vec<f32> = (0..n)
            .flat_map(|c| {
                mesh.neighbors(c)
                    .iter()
                    .map(move |&j| (mesh.dist(c, j as usize) * radius_km) as f32)
            })
            .collect();

        // Distance to the present coast (km), both sides.
        let coastal: Vec<bool> = (0..n)
            .into_par_iter()
            .map(|c| {
                world.is_land(c)
                    && mesh
                        .neighbors(c)
                        .iter()
                        .any(|&j| !world.is_land(j as usize))
            })
            .collect();
        let coast_sources: Vec<usize> = (0..n).filter(|&c| coastal[c]).collect();
        let coast_km: Vec<f32> =
            graph::distance_field(mesh, coast_sources, |_| true, 4000.0 / radius_km)
                .into_iter()
                .map(|d| {
                    if d.is_finite() {
                        d * radius_km as f32
                    } else {
                        4000.0
                    }
                })
                .collect();

        // Climate inputs.
        let lat: Vec<f32> = (0..n).map(|c| lat_of(world, c)).collect();
        let (temp, precip): (Vec<f32>, Vec<f32>) = match &world.climate {
            Some(cl) if cl.temp.len() == n => (0..n)
                .map(|c| (cl.annual_temp(c), cl.annual_precip(c)))
                .unzip(),
            _ => (0..n)
                .map(|c| {
                    (
                        heuristic_temp(lat[c], elev[c]),
                        heuristic_precip(lat[c], coast_km[c]),
                    )
                })
                .unzip(),
        };
        let coldest: Vec<f32> = match &world.climate {
            Some(cl) if cl.temp.len() == n => cl
                .temp
                .iter()
                .map(|m| m.iter().copied().fold(f32::INFINITY, f32::min))
                .collect(),
            _ => temp.iter().map(|t| t - 8.0).collect(),
        };
        let seasonality: Vec<f32> = match &world.climate {
            Some(cl) if cl.precip.len() == n => cl
                .precip
                .iter()
                .map(|m| {
                    let mean = m.iter().sum::<f32>() / 12.0;
                    if mean <= 0.0 {
                        return 2.0;
                    }
                    let var = m.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / 12.0;
                    var.sqrt() / mean
                })
                .collect(),
            _ => vec![0.6; n],
        };
        let npp: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|c| match &world.life {
                Some(l) if l.npp.len() == n && world.is_land(c) => l.npp[c],
                _ => miami_npp(temp[c], precip[c]),
            })
            .collect();
        let arid: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|c| match &world.epoch {
                Some(e) if e.aridity.len() == n && world.is_land(c) => e.aridity[c],
                _ => precip[c] / pet(temp[c]),
            })
            .collect();

        let water = build_water(world, &precip, &temp);
        // Fresh water access: distance to rivers / fresh lakes.
        let sources: Vec<usize> = (0..n)
            .filter(|&c| water.river[c] || water.fresh_lake[c])
            .collect();
        let dwater = graph::distance_field(mesh, sources, |c| potential_land[c], 400.0 / radius_km);
        let fresh: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|c| {
                let d = if dwater[c].is_finite() {
                    dwater[c] * radius_km as f32
                } else {
                    400.0
                };
                let river = math::exp(-f64::from(d) / 45.0) as f32;
                let big = if water.river[c] {
                    0.6 + 0.4 * smooth(20.0, 2000.0, water.discharge[c])
                } else {
                    1.0
                };
                let rain = 0.6 * smooth(250.0, 1000.0, precip[c]);
                (river * big).max(rain)
            })
            .collect();

        let soil: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|c| {
                let base = match &world.life {
                    Some(l) if l.soil.len() == n && world.is_land(c) => l.soil[c],
                    _ => 0.45 + 0.15 * smooth(300.0, 1500.0, npp[c]),
                };
                let flood = match &world.epoch {
                    Some(e) if e.floodplain.len() == n => e.floodplain[c] == 1,
                    _ => water.river[c] && elev[c] < 300.0,
                };
                let loess = match &world.epoch {
                    Some(e) if e.loess.len() == n => 0.2 * e.loess[c].clamp(0.0, 1.0),
                    _ => 0.0,
                };
                (base + loess + if flood { 0.2 } else { 0.0 }).min(1.0)
            })
            .collect();

        let atm = &world.config.atmosphere;
        let o2 = atm.o2_fraction as f32;
        let pressure = atm.surface_pressure_bar as f32;
        let fire = 1.0 - 0.3 * smooth(0.28, 0.40, o2);

        // Alluvial lowlands: floodplains, deltas and big-river valley floors, the cores of
        // agrarian civilisation (Nile, Ganges, Yangtze, Mesopotamia). 0–1.
        let big = |c: usize| {
            if water.river[c] {
                smooth(150.0, 15000.0, water.discharge[c])
            } else {
                0.0
            }
        };
        let alluvial: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|c| {
                if !world.is_land(c) || water.lake[c] {
                    return 0.0;
                }
                let mut a = big(c);
                for &j in mesh.neighbors(c) {
                    let j = j as usize;
                    if water.river[j] && elev[c] - elev[j] < 150.0 {
                        a = a.max(0.6 * big(j));
                    }
                }
                if water.mouth[c] {
                    a = a.max(0.5 + 0.5 * big(c));
                }
                if let Some(e) = &world.epoch
                    && e.floodplain.len() == n
                    && e.floodplain[c] == 1
                {
                    a = a.max(0.6);
                }
                let low = 1.0 - smooth(150.0, 900.0, elev[c]);
                let flat = math::exp(-f64::from(relief[c]) / 300.0) as f32;
                a * low * flat
            })
            .collect();
        // Transport access 0–1: navigable rivers, coasts, bays, mouths and confluences.
        let access: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|c| {
                if !world.is_land(c) {
                    return 0.0;
                }
                let mut a: f32 = 0.08;
                if water.river[c] {
                    a = a.max(0.3 + 0.6 * smooth(50.0, 20000.0, water.discharge[c]));
                    if water.river_inflows[c] >= 2 {
                        a += 0.12;
                    }
                }
                if coastal[c] {
                    a = a.max(0.5);
                }
                if water.mouth[c] {
                    a = a.max(0.7 + 0.3 * big(c));
                }
                if mesh
                    .neighbors(c)
                    .iter()
                    .any(|&j| water.fresh_lake[j as usize])
                {
                    a = a.max(0.4);
                }
                a.min(1.0)
            })
            .collect();

        let k0: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|c| {
                if !potential_land[c] {
                    return 0.0;
                }
                let e = elev[c].max(0.0);
                let f_npp = (npp[c] / 1400.0).clamp(0.0, 1.0).sqrt();
                let f_soil = (0.4 + 0.9 * soil[c]) / 1.3;
                let f_water = (0.3 + 0.9 * fresh[c]) / 1.2;
                let coast_access = if elev[c] < 0.0 {
                    1.0
                } else {
                    math::exp(-f64::from(coast_km[c]) / 60.0) as f32
                };
                let f_coast = 1.0 + 0.35 * coast_access;
                let f_rug = math::exp(-f64::from(relief[c]) / 900.0) as f32
                    / (1.0 + math::sq((e - 2000.0).max(0.0) / 1200.0));
                let t = temp[c];
                let w = if t > 16.0 { 10.0 } else { 12.0 };
                let mut f_temp = math::exp(-math::sq(f64::from((t - 16.0) / w))) as f32;
                if coldest[c] < -25.0 {
                    f_temp *= 0.5;
                }
                let eff_o2 = o2 * pressure * math::exp(-f64::from(e) / 8400.0) as f32 / 0.21;
                let f_o2 = smooth(0.45, 0.8, eff_o2) * fire;
                let drought = smooth(0.08, 0.5, arid[c]).max(
                    0.7 * fresh[c] * f32::from(u8::from(water.river[c] || water.fresh_lake[c])),
                );
                let flood_risk = match &world.epoch {
                    Some(ep) if ep.floodplain.len() == n && ep.floodplain[c] == 1 => 0.9,
                    _ => 1.0,
                };
                let f_risk = drought * flood_risk * (1.0 - 0.3 * smooth(0.8, 1.6, seasonality[c]));
                // Agricultural suitability 0–1. The 1.5 power makes K heavier-tailed (marginal
                // land supports few people, the best land very many) and alluvial lowlands
                // multiply it up to 3.5×.
                let agri = (f_npp * f_soil * f_water * f_rug * f_temp * f_risk).clamp(0.0, 1.0);
                let mut k =
                    2.75 * K_MAX * agri * agri.sqrt() * f_coast * f_o2 * (1.0 + 2.5 * alluvial[c]);
                if let Some(ep) = &world.epoch {
                    if ep.ice.len() == n {
                        k *= math::sq((1.0 - ep.ice[c]).max(0.0));
                    }
                    if ep.permafrost.len() == n && ep.permafrost[c] == 1 {
                        k *= 0.25;
                    }
                }
                if water.lake[c] {
                    k *= 0.3;
                }
                k.max(0.0)
            })
            .collect();

        let mobility: Vec<f32> = (0..n)
            .into_par_iter()
            .map(|c| {
                if !potential_land[c] {
                    return 0.0;
                }
                let mut m = math::exp(-f64::from(relief[c]) / 2000.0) as f32;
                if elev[c] > 2500.0 {
                    m *= 0.4;
                }
                m *= 0.25 + 0.75 * smooth(0.05, 0.35, arid[c]);
                if npp[c] > 1800.0 && precip[c] > 1800.0 {
                    m *= 0.6; // dense forest
                }
                if let Some(ep) = &world.epoch
                    && ep.ice.len() == n
                {
                    m *= 1.0 - 0.9 * ep.ice[c].clamp(0.0, 1.0);
                }
                if water.lake[c] {
                    m *= 0.5;
                }
                m
            })
            .collect();

        // Edge diffusivities (km²/yr). Base front speed 2√(rD) ≈ 1.3 km/yr; ×3 along rivers,
        // ×2.5 along coasts, damped by slope.
        const D_BASE: f32 = 20.0;
        let mut edge_d = vec![0.0f32; mesh.nbr.len()];
        for c in 0..n {
            let o = mesh.off[c] as usize;
            for (k, &j) in mesh.neighbors(c).iter().enumerate() {
                let j = j as usize;
                if !potential_land[c] || !potential_land[j] {
                    continue;
                }
                let dk = edge_km[o + k].max(1.0);
                let mut d = D_BASE * (mobility[c] * mobility[j]).sqrt();
                let along_river = water.river[c]
                    && water.river[j]
                    && (water.flow_to[c] == j as u32 || water.flow_to[j] == c as u32);
                if along_river {
                    d *= 3.0;
                } else if coastal[c] && coastal[j] {
                    d *= 2.5;
                }
                let grade = (elev[c].max(0.0) - elev[j].max(0.0)).abs() / dk; // m per km
                d *= math::exp(-f64::from(grade) / 30.0) as f32;
                edge_d[o + k] = d;
            }
        }

        let (landmass, comps) = graph::components(mesh, |c| world.is_land(c));
        let landmass_cells = comps.iter().map(Vec::len).collect();

        // Site bonuses.
        let pass: Vec<bool> = (0..n)
            .map(|c| {
                if !world.is_land(c) || elev[c] < 500.0 || relief[c] < 150.0 {
                    return false;
                }
                let nb = mesh.neighbors(c);
                let signs: Vec<bool> = nb.iter().map(|&j| elev[j as usize] > elev[c]).collect();
                let changes = (0..signs.len())
                    .filter(|&i| signs[i] != signs[(i + 1) % signs.len()])
                    .count();
                changes >= 4
            })
            .collect();
        let bay: Vec<bool> = (0..n)
            .map(|c| {
                coastal[c]
                    && mesh.neighbors(c).iter().any(|&o| {
                        let o = o as usize;
                        if world.is_land(o) {
                            return false;
                        }
                        let nb = mesh.neighbors(o);
                        let land = nb.iter().filter(|&&x| world.is_land(x as usize)).count();
                        land * 2 > nb.len()
                    })
            })
            .collect();
        let oasis: Vec<bool> = (0..n)
            .map(|c| {
                world.is_land(c)
                    && precip[c] < 300.0
                    && (water.river[c]
                        || water.fresh_lake[c]
                        || mesh
                            .neighbors(c)
                            .iter()
                            .any(|&j| water.fresh_lake[j as usize]))
            })
            .collect();

        Env {
            radius_km,
            spacing_km,
            area_km2,
            temp,
            precip,
            npp,
            soil,
            arid,
            water,
            fresh,
            coastal,
            coast_km,
            potential_land,
            land_cells,
            k0,
            alluvial,
            access,
            mobility,
            landmass,
            landmass_cells,
            edge_km,
            edge_d,
            pass,
            bay,
            oasis,
            min_sea_level: min_sl,
        }
    }

    /// Settlement site multiplier for cell `c`.
    pub fn site_bonus(&self, c: usize) -> f32 {
        let w = &self.water;
        let mut b = 1.0;
        if w.river[c] && w.river_inflows[c] >= 2 {
            b *= 1.6;
        }
        if w.mouth[c] {
            b *= 1.8;
        }
        if self.bay[c] {
            b *= 1.4;
        }
        if self.pass[c] {
            b *= 1.3;
        }
        if self.oasis[c] {
            b *= 2.0;
        }
        if w.river[c] {
            b *= 1.2;
        }
        if self.coastal[c] {
            b *= 1.15;
        }
        b
    }
}

/// Drainage from `world.hydro`, or a priority-flood fallback driven by (P − ½PET) runoff.
pub(super) fn build_water(world: &World, precip: &[f32], temp: &[f32]) -> Water {
    let mesh = &*world.mesh;
    let n = mesh.len();
    let thr = world.config.hydrology.river_threshold_m3s as f32;
    let (flow_to, discharge, river, lake, fresh_lake) = match &world.hydro {
        Some(h) if h.flow_to.len() == n => {
            let salt: BTreeMap<u32, bool> = h.lakes.iter().map(|l| (l.id, l.salt)).collect();
            let lake: Vec<bool> = (0..n)
                .map(|c| h.lake.get(c).is_some_and(|&l| l != 0))
                .collect();
            let fresh: Vec<bool> = (0..n)
                .map(|c| lake[c] && !salt.get(&h.lake[c]).copied().unwrap_or(false))
                .collect();
            let river: Vec<bool> = (0..n)
                .map(|c| {
                    world.is_land(c)
                        && !lake[c]
                        && !h.is_under_ice(c)
                        && (h.order.get(c).is_some_and(|&o| o > 0) || h.discharge[c] >= thr)
                })
                .collect();
            (h.flow_to.clone(), h.discharge.clone(), river, lake, fresh)
        }
        _ => {
            // Priority flood from the ocean: every land cell drains to the neighbour it was
            // reached from, so depressions route through their spill point.
            let mut flow_to = vec![NO_FLOW; n];
            let mut done = vec![false; n];
            let mut heap = BinaryHeap::new();
            for c in 0..n {
                if !world.is_land(c) {
                    done[c] = true;
                    if mesh.neighbors(c).iter().any(|&j| world.is_land(j as usize)) {
                        heap.push(Item(world.elevation[c].max(0.0), c as u32));
                    }
                }
            }
            let mut order = Vec::with_capacity(n);
            while let Some(Item(h, c)) = heap.pop() {
                for &j in mesh.neighbors(c as usize) {
                    let j = j as usize;
                    if !done[j] {
                        done[j] = true;
                        flow_to[j] = c;
                        order.push(j);
                        heap.push(Item(world.elevation[j].max(h), j as u32));
                    }
                }
            }
            let mut q = vec![0.0f32; n];
            for c in 0..n {
                if world.is_land(c) {
                    let runoff_m = (precip[c] - 0.5 * pet(temp[c])).max(0.0) / 1000.0;
                    q[c] = runoff_m * world.cell_area_km2(c) as f32 * 1e6 / 3.156e7;
                }
            }
            let mut upcount = vec![1u32; n];
            for &c in order.iter().rev() {
                let d = flow_to[c] as usize;
                if world.is_land(d) {
                    q[d] += q[c];
                    upcount[d] += upcount[c];
                }
            }
            let river: Vec<bool> = (0..n)
                .map(|c| world.is_land(c) && upcount[c] >= 8 && q[c] >= thr.max(100.0))
                .collect();
            (flow_to, q, river, vec![false; n], vec![false; n])
        }
    };
    let mut river_inflows = vec![0u8; n];
    for c in 0..n {
        let d = flow_to[c];
        if river[c] && d != NO_FLOW {
            river_inflows[d as usize] = river_inflows[d as usize].saturating_add(1);
        }
    }
    let mouth: Vec<bool> = (0..n)
        .map(|c| {
            river[c]
                && (flow_to[c] == NO_FLOW || !world.is_land(flow_to[c] as usize))
                && mesh
                    .neighbors(c)
                    .iter()
                    .any(|&j| !world.is_land(j as usize))
        })
        .collect();
    Water {
        flow_to,
        discharge,
        river,
        lake,
        fresh_lake,
        river_inflows,
        mouth,
    }
}
