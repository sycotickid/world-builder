//! Depressions, lakes and the final flow graph.
//!
//! Depressions are the connected cells that Priority-Flood (no epsilon) raises above the
//! bed; all of them share one spill level. Every depression first drains through its
//! spill point (open routing). Depressions are then visited in upstream-to-downstream
//! order, so each sees the surplus of the lakes above it: if the inflow covers the
//! evaporation of the full lake it becomes an open lake, otherwise an endorheic lake
//! whose level balances inflow and evaporation, and its catchment is re-routed into it.

use std::collections::{BinaryHeap, VecDeque};

use super::flood::{self, Entry};
use super::flow;
use super::water::{Water, mm_to_m3s};
use super::{Lake, NO_FLOW};
use crate::world::World;

/// Depressions shallower than this (m) are routed through without a lake.
const MIN_LAKE_DEPTH: f64 = 5.0;
const EPS: f64 = 1e-4;

pub(super) struct Routed {
    pub flow_to: Vec<u32>,
    pub lake: Vec<u32>,
    pub lake_level: Vec<f32>,
    pub lakes: Vec<Lake>,
    /// Local net water per cell (m³/s): runoff on land, P − E on lakes.
    pub local_m3s: Vec<f64>,
    /// One entry per lake (same order as `lakes`): the depression behind it, for breaching.
    pub sites: Vec<Site>,
    /// Open routing (every depression drains through its spill point) and the
    /// epsilon-filled surface it descends on.
    pub open_rcv: Vec<u32>,
    pub filled: Vec<f64>,
}

/// The depression holding a lake.
pub(super) struct Site {
    pub members: Vec<u32>,
    /// Deepest bed cell.
    pub pit: usize,
    /// Spill level of the full depression (m).
    pub spill_level: f64,
}

struct Depression {
    members: Vec<u32>,
    exit: usize,
    spill: u32,
    level: f64,
    pit: usize,
}

pub(super) fn route(world: &World, h: &[f64], water: &Water, nd: &[f64]) -> Routed {
    let mesh = &*world.mesh;
    let n = mesh.len();
    let ocean = |c: usize| h[c] < 0.0;
    let area_km2: Vec<f64> = (0..n).map(|c| world.cell_area_km2(c)).collect();
    // The epsilon flood (routing) and the plain fill (spill levels) are independent.
    let (fe, w) = rayon::join(
        || flood::priority_flood(mesh, h, EPS),
        || flood::priority_flood(mesh, h, 0.0).filled,
    );
    let mut marks = Marks::new(n);
    let mut pos = vec![u32::MAX; n];
    for (i, &c) in fe.order.iter().enumerate() {
        pos[c as usize] = i as u32;
    }

    // Label depressions (adjacent flooded cells always share the spill level).
    let flooded: Vec<bool> = (0..n).map(|c| !ocean(c) && w[c] > h[c]).collect();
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
            level: w[exit],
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
                mm_to_m3s(f64::from(water.runoff_mm[c]), area_km2[c])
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
    let mut endorheic: Vec<(usize, u32)> = Vec::new();
    let mut site_dep: Vec<usize> = Vec::new();
    for &c in &up {
        let c = c as usize;
        if ocean(c) {
            continue;
        }
        if exit_of[c] != u32::MAX {
            let di = exit_of[c] as usize;
            let d = &deps[di];
            let inflow = acc[c].max(0.0);
            let full_loss: f64 = d.members.iter().map(|&m| loss[m as usize]).sum();
            let id = lakes.len() as u32 + 1;
            site_dep.push(di);
            if inflow >= full_loss {
                let mut a = 0.0;
                for &m in &d.members {
                    lake[m as usize] = id;
                    lake_level[m as usize] = d.level as f32;
                    a += area_km2[m as usize];
                }
                let outflow = inflow - full_loss;
                acc[c] = outflow;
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
            } else {
                // Grow the lake from the deepest cell until evaporation balances inflow.
                let mut heap = BinaryHeap::new();
                let mut seen = Vec::new();
                marks.reset();
                marks.insert(d.pit as u32);
                heap.push(Entry {
                    key: h[d.pit],
                    cell: d.pit as u32,
                });
                let mut cum = 0.0;
                let mut last = h[d.pit];
                while let Some(Entry { key, cell }) = heap.pop() {
                    last = last.max(key);
                    seen.push(cell);
                    cum += loss[cell as usize];
                    if cum >= inflow {
                        break;
                    }
                    for &j in mesh.neighbors(cell as usize) {
                        if dep[j as usize] == di as u32 && marks.insert(j) {
                            heap.push(Entry {
                                key: h[j as usize].max(key),
                                cell: j,
                            });
                        }
                    }
                }
                let next = heap.peek().map_or(d.level, |e| e.key).min(d.level);
                let level = (0.5 * (last + next)).max(last + 0.5).min(d.level);
                let (mut a, mut ev, mut pr) = (0.0, 0.0, 0.0);
                for &m in &seen {
                    let m = m as usize;
                    lake[m] = id;
                    lake_level[m] = level as f32;
                    a += area_km2[m];
                    ev += f64::from(water.lake_evap_mm[m]) * area_km2[m];
                    pr += f64::from(water.precip_mm[m]) * area_km2[m];
                }
                let full_area: f64 = d.members.iter().map(|&m| area_km2[m as usize]).sum();
                let salt = a < 0.25 * full_area || ev > 3.0 * pr;
                acc[c] = 0.0;
                endorheic.push((di, id));
                lakes.push(Lake {
                    id,
                    level: level as f32,
                    endorheic: true,
                    salt,
                    outlet: NO_FLOW,
                    area_km2: a,
                    center: d.pit as u32,
                    depth_m: (level - h[d.pit]) as f32,
                    inflow_m3s: inflow as f32,
                    outflow_m3s: 0.0,
                });
            }
        }
        let r = rcv[c];
        if r != NO_FLOW {
            acc[r as usize] += acc[c].max(0.0);
        }
    }

    let open_rcv = rcv.clone();
    // Endorheic re-routing: lake cells drain to the deepest cell, the rest of the
    // depression drains into the lake.
    for &(di, id) in &endorheic {
        let d = &deps[di];
        rcv[d.pit] = NO_FLOW;
        let lake_cells = bfs_tree(
            mesh,
            &[d.pit as u32],
            |c| lake[c] == id,
            &mut rcv,
            &mut marks,
        );
        bfs_tree(
            mesh,
            &lake_cells,
            |c| dep[c] == di as u32 && lake[c] != id,
            &mut rcv,
            &mut marks,
        );
    }

    let local_m3s: Vec<f64> = (0..n)
        .map(|c| {
            if lake[c] != 0 {
                let mm = f64::from(water.precip_mm[c]) - f64::from(water.lake_evap_mm[c]);
                mm_to_m3s(mm, area_km2[c])
            } else {
                runoff[c]
            }
        })
        .collect();

    let mut deps: Vec<Option<Depression>> = deps.into_iter().map(Some).collect();
    let sites = site_dep
        .iter()
        .map(|&di| {
            let d = deps[di].take().expect("one lake per depression");
            Site {
                members: d.members,
                pit: d.pit,
                spill_level: d.level,
            }
        })
        .collect();

    Routed {
        flow_to: rcv,
        lake,
        lake_level,
        lakes,
        local_m3s,
        sites,
        open_rcv,
        filled: fe.filled,
    }
}

/// Visited set over cell ids, cleared in O(1) by bumping a generation stamp.
struct Marks {
    stamp: Vec<u32>,
    generation: u32,
}

impl Marks {
    fn new(n: usize) -> Self {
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
fn bfs_tree(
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
