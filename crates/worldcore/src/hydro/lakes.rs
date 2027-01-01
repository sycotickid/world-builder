//! Depressions, lakes and the final flow graph.
//!
//! Depressions are the connected cells that Priority-Flood (no epsilon) raises above the
//! bed; all of them share one spill level. Every depression first drains through its
//! spill point (open routing). Depressions are then visited in upstream-to-downstream
//! order, so each sees the surplus of the lakes above it: if the inflow covers the
//! evaporation of the full lake it becomes an open lake. Otherwise it stays closed, and
//! each of its lows holds its own lake, spilling into the next low only when full (`lows`).
//! A planet without an ocean is one closed depression with no spill point, whose lows hold
//! lakes only where water reaches them.
//!
//! Ice fills the lows of its bed (`ice`), so lakes are found on the bed with the ice in it.

use std::collections::VecDeque;

use super::flood;
use super::flow;
use super::ice;
use super::lows::{self, ClosedBasin};
use super::water::{Water, mm_to_m3s};
use super::{Lake, MIN_LAKE_DEPTH, NO_FLOW};
use crate::progress::{Ctx, StageResult};
use crate::world::World;

const EPS: f64 = 1e-4;

#[derive(Clone)]
pub(super) struct Routed {
    pub flow_to: Vec<u32>,
    pub lake: Vec<u32>,
    pub lake_level: Vec<f32>,
    pub lakes: Vec<Lake>,
    /// Local net water per cell (m³/s): runoff on land, P − E on the water of lakes.
    pub local_m3s: Vec<f64>,
    /// Per open lake, the cell all its water leaves through and that outflow (m³/s).
    pub exits: Vec<(u32, f64)>,
    /// One entry per lake (same order as `lakes`): the depression behind it, for breaching.
    pub sites: Vec<Site>,
    /// Open routing (every depression drains through its spill point) and the
    /// epsilon-filled surface it descends on.
    pub open_rcv: Vec<u32>,
    pub filled: Vec<f64>,
}

/// The depression holding a lake.
#[derive(Clone)]
pub(super) struct Site {
    pub members: Vec<u32>,
    /// Deepest bed cell.
    pub pit: usize,
    /// Spill level of the full depression (m).
    pub spill_level: f64,
    /// A low inside a closed depression, spilling into another low of it.
    pub nested: bool,
}

struct Depression {
    members: Vec<u32>,
    exit: usize,
    spill: u32,
    level: f64,
    pit: usize,
}

#[cfg(test)]
pub(super) fn route(world: &World, h: &[f64], water: &Water, nd: &[f64]) -> Routed {
    route_with(world, h, water, nd, &Ctx::silent()).expect("never canceled")
}

pub(super) fn route_with(
    world: &World,
    h: &[f64],
    water: &Water,
    nd: &[f64],
    ctx: &Ctx,
) -> StageResult<Routed> {
    route_in_channels(world, h, water, nd, None, ctx)
}

/// Routes the surface `h`. Rivers of an earlier flow graph (`channels`) stay in their
/// channels wherever these still run downhill.
pub(super) fn route_in_channels(
    world: &World,
    h: &[f64],
    water: &Water,
    nd: &[f64],
    channels: Option<&[u32]>,
    ctx: &Ctx,
) -> StageResult<Routed> {
    let mesh = &*world.mesh;
    let n = mesh.len();
    let ocean = |c: usize| h[c] < 0.0;
    let area_km2: Vec<f64> = (0..n).map(|c| world.cell_area_km2(c)).collect();
    let oceanless = !(0..n).any(ocean);
    let iced = water.ice.iter().any(Option::is_some);
    let (bed, fe, w);
    let h = if iced {
        // Filling some cells up to their spill level leaves every other spill level as it is.
        w = flood::priority_flood(mesh, h, 0.0).filled;
        bed = (0..n)
            .map(|c| match water.ice[c] {
                None => h[c],
                Some(_) if oceanless => ice::surface(h, water, c),
                Some(_) => w[c],
            })
            .collect::<Vec<f64>>();
        fe = flood::priority_flood(mesh, &bed, EPS);
        &bed[..]
    } else {
        // The epsilon flood (routing) and the plain fill (spill levels) are independent.
        (fe, w) = rayon::join(
            || flood::priority_flood(mesh, h, EPS),
            || flood::priority_flood(mesh, h, 0.0).filled,
        );
        h
    };
    let mut marks = Marks::new(n);
    let mut pos = vec![u32::MAX; n];
    for (i, &c) in fe.order.iter().enumerate() {
        pos[c as usize] = i as u32;
    }

    // Label depressions (adjacent flooded cells always share the spill level).
    let summit = h.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let flooded: Vec<bool> = (0..n)
        .map(|c| oceanless || (!ocean(c) && w[c] > h[c]))
        .collect();
    let mut dep = vec![u32::MAX; n];
    let mut deps: Vec<Depression> = Vec::new();
    for s in 0..n {
        if !flooded[s] || dep[s] != u32::MAX {
            continue;
        }
        let id = deps.len() as u32;
        let mut members = vec![s as u32];
        dep[s] = id;
        let mut i = 0;
        while i < members.len() {
            let c = members[i] as usize;
            i += 1;
            for &j in mesh.neighbors(c) {
                if flooded[j as usize] && dep[j as usize] == u32::MAX {
                    dep[j as usize] = id;
                    members.push(j);
                }
            }
        }
        let exit = members
            .iter()
            .map(|&c| c as usize)
            .min_by_key(|&c| pos[c])
            .expect("non-empty");
        let pit = members
            .iter()
            .map(|&c| c as usize)
            .min_by(|&a, &b| h[a].total_cmp(&h[b]).then(a.cmp(&b)))
            .expect("non-empty");
        deps.push(Depression {
            spill: fe.parent[exit],
            level: if oceanless {
                summit + MIN_LAKE_DEPTH
            } else {
                w[exit]
            },
            members,
            exit,
            pit,
        });
    }

    // Open routing: steepest descent on the epsilon-filled surface outside depressions;
    // inside each depression a BFS tree towards the exit cell, which spills to the cell it
    // was flooded from.
    let mut rcv = flow::steepest(mesh, nd, &fe.filled, ocean);
    for (c, r) in rcv.iter_mut().enumerate() {
        if *r as usize == c {
            *r = NO_FLOW;
        }
        if let Some(channel) = channels.map(|flow_to| flow_to[c])
            && channel != NO_FLOW
            && !ocean(c)
            && fe.filled[channel as usize] < fe.filled[c]
        {
            *r = channel;
        }
    }
    for (id, d) in deps.iter().enumerate() {
        rcv[d.exit] = d.spill;
        bfs_tree(
            mesh,
            &[d.exit as u32],
            |c| dep[c] == id as u32,
            &mut rcv,
            &mut marks,
        );
    }

    let runoff: Vec<f64> = (0..n)
        .map(|c| {
            if ocean(c) {
                0.0
            } else {
                mm_to_m3s(f64::from(water.runoff_mm[c]), area_km2[c]) + water.melt_m3s[c]
            }
        })
        .collect();
    // Extra water loss when a land cell becomes lake surface.
    let loss: Vec<f64> = (0..n)
        .map(|c| {
            let mm = f64::from(water.lake_evap_mm[c]) - f64::from(water.precip_mm[c])
                + f64::from(water.runoff_mm[c]);
            mm_to_m3s(mm, area_km2[c])
        })
        .collect();

    let mut exit_of = vec![u32::MAX; n];
    for (id, d) in deps.iter().enumerate() {
        if d.level - h[d.pit] >= MIN_LAKE_DEPTH {
            exit_of[d.exit] = id as u32;
        }
    }

    let up = flow::upstream_order(&rcv);
    let mut acc = runoff.clone();
    let mut lake = vec![0u32; n];
    let mut lake_level = vec![0.0f32; n];
    let mut lakes: Vec<Lake> = Vec::new();
    let mut sites: Vec<Site> = Vec::new();
    let mut exits: Vec<(u32, f64)> = Vec::new();
    let mut wet = vec![1.0f64; n];
    let mut entering = runoff.clone();
    let mut rank_of = vec![NO_FLOW; n];
    let open_rcv = rcv.clone();
    for &c in &up {
        let c = c as usize;
        if ocean(c) {
            continue;
        }
        if exit_of[c] != u32::MAX {
            let d = &deps[exit_of[c] as usize];
            let inflow = acc[c].max(0.0);
            let full_loss: f64 = d.members.iter().map(|&m| loss[m as usize]).sum();
            if inflow >= full_loss && d.spill != NO_FLOW {
                let id = lakes.len() as u32 + 1;
                let mut a = 0.0;
                for &m in &d.members {
                    lake[m as usize] = id;
                    lake_level[m as usize] = d.level as f32;
                    a += area_km2[m as usize];
                }
                let outflow = inflow - full_loss;
                acc[c] = outflow;
                exits.push((d.exit as u32, outflow));
                lakes.push(Lake {
                    id,
                    level: d.level as f32,
                    endorheic: false,
                    salt: false,
                    outlet: d.spill,
                    area_km2: a,
                    center: d.pit as u32,
                    depth_m: (d.level - h[d.pit]) as f32,
                    inflow_m3s: inflow as f32,
                    outflow_m3s: outflow as f32,
                });
                sites.push(Site {
                    members: d.members.clone(),
                    pit: d.pit,
                    spill_level: d.level,
                    nested: false,
                });
            } else {
                acc[c] = 0.0;
                let basin = ClosedBasin {
                    mesh,
                    nd,
                    h,
                    members: &d.members,
                    rim: d.level,
                    entering: &entering,
                    loss: &loss,
                };
                for low in lows::settle(&basin, &mut rank_of, &mut rcv, &mut marks, ctx)? {
                    if oceanless && low.inflow <= 0.0 {
                        continue;
                    }
                    let id = lakes.len() as u32 + 1;
                    let endorheic = low.outlet == NO_FLOW;
                    let (mut a, mut ev, mut pr) = (0.0, 0.0, 0.0);
                    if !endorheic {
                        exits.push((low.exit, low.outflow));
                    }
                    for (&m, &share) in low.cells.iter().zip(&low.wet) {
                        let m = m as usize;
                        let area = share * area_km2[m];
                        wet[m] = share;
                        lake[m] = id;
                        lake_level[m] = low.level as f32;
                        a += area;
                        ev += f64::from(water.lake_evap_mm[m]) * area;
                        pr += f64::from(water.precip_mm[m]) * area;
                    }
                    let full_area: f64 = low.members.iter().map(|&m| area_km2[m as usize]).sum();
                    lakes.push(Lake {
                        id,
                        level: low.level as f32,
                        endorheic,
                        salt: endorheic && (a < 0.25 * full_area || ev > 3.0 * pr),
                        outlet: low.outlet,
                        area_km2: a,
                        center: low.pit as u32,
                        depth_m: (low.level - h[low.pit]) as f32,
                        inflow_m3s: low.inflow as f32,
                        outflow_m3s: low.outflow as f32,
                    });
                    // The terminal lake of the deepest low stands for the whole depression.
                    sites.push(if endorheic && low.pit == d.pit {
                        Site {
                            members: d.members.clone(),
                            pit: d.pit,
                            spill_level: d.level,
                            nested: false,
                        }
                    } else {
                        Site {
                            members: low.members,
                            pit: low.pit,
                            spill_level: low.rim,
                            nested: true,
                        }
                    });
                }
            }
        }
        let r = open_rcv[c];
        if r != NO_FLOW {
            acc[r as usize] += acc[c].max(0.0);
            if dep[r as usize] != dep[c] {
                entering[r as usize] += acc[c].max(0.0);
            }
        }
    }

    let local_m3s: Vec<f64> = (0..n)
        .map(|c| {
            if lake[c] != 0 {
                runoff[c] - wet[c] * loss[c]
            } else {
                runoff[c]
            }
        })
        .collect();

    Ok(Routed {
        flow_to: rcv,
        lake,
        lake_level,
        lakes,
        local_m3s,
        exits,
        sites,
        open_rcv,
        filled: fe.filled,
    })
}

/// Visited set over cell ids, cleared in O(1) by bumping a generation stamp.
pub(super) struct Marks {
    stamp: Vec<u32>,
    generation: u32,
}

impl Marks {
    pub(super) fn new(n: usize) -> Self {
        Self {
            stamp: vec![0; n],
            generation: 1,
        }
    }

    fn reset(&mut self) {
        self.generation += 1;
    }

    /// Marks `c`; true if it was not marked yet (like `BTreeSet::insert`).
    #[inline]
    fn insert(&mut self, c: u32) -> bool {
        let s = &mut self.stamp[c as usize];
        if *s == self.generation {
            false
        } else {
            *s = self.generation;
            true
        }
    }
}

/// BFS from `seeds` over cells where `inside` holds (seeds excluded), setting each newly
/// reached cell's receiver to the cell it was reached from. Returns seeds + reached cells
/// in visit order.
pub(super) fn bfs_tree(
    mesh: &crate::mesh::SphereMesh,
    seeds: &[u32],
    inside: impl Fn(usize) -> bool,
    rcv: &mut [u32],
    mark: &mut Marks,
) -> Vec<u32> {
    let mut visited: Vec<u32> = seeds.to_vec();
    mark.reset();
    for &s in seeds {
        mark.insert(s);
    }
    let mut q: VecDeque<u32> = seeds.iter().copied().collect();
    while let Some(c) = q.pop_front() {
        for &j in mesh.neighbors(c as usize) {
            if inside(j as usize) && mark.insert(j) {
                rcv[j as usize] = c;
                visited.push(j);
                q.push_back(j);
            }
        }
    }
    visited
}
