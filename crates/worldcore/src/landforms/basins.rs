//! Priority-Flood (Barnes et al. 2014) on the sculpted surface, and the depression pass
//! that turns closed basins left by the surface processes into registered lakes (glacial
//! overdeepenings, moraine-dammed valleys) or fills them, re-routing only the cells whose
//! receiver no longer runs downhill on the filled surface.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use rayon::prelude::*;

use super::Sculpt;
use super::edit::LAND_FLOOR;
use crate::hydro::{Lake, NO_FLOW};
use crate::mesh::SphereMesh;

#[derive(Clone, Copy, PartialEq)]
struct Entry {
    key: f32,
    cell: u32,
}

impl Eq for Entry {}

impl Ord for Entry {
    fn cmp(&self, o: &Self) -> Ordering {
        o.key
            .total_cmp(&self.key)
            .then_with(|| o.cell.cmp(&self.cell))
    }
}

impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

pub struct Flood {
    /// Filled surface (seeds keep their seed value).
    pub filled: Vec<f32>,
    /// Cell each cell was flooded from (`NO_FLOW` for seeds and unreached cells).
    pub parent: Vec<u32>,
    /// Non-seed cells in pop order (each after its parent).
    pub order: Vec<u32>,
}

/// Maps an f32 to a u32 whose unsigned order equals `f32::total_cmp`.
#[inline]
fn mono(x: f32) -> u32 {
    let b = x.to_bits();
    if b >> 31 == 1 { !b } else { b | (1 << 31) }
}

#[inline]
fn unmono(k: u32) -> f32 {
    f32::from_bits(if k >> 31 == 1 { k & !(1 << 31) } else { !k })
}

/// (key, cell) packed so that integer order is the heap order.
#[inline]
fn pack(key: f32, cell: u32) -> u64 {
    (u64::from(mono(key)) << 32) | u64::from(cell)
}

/// Floods `surf` inward from the seed cells (`seed(c) = Some(level)`), raising each
/// reached cell to at least `eps` above the cell it was reached from. Cells not
/// reachable from a seed keep `surf` and have no parent.
///
/// Cells pop exactly in the order of a binary min-heap on (key, cell). The queue is split
/// three ways: the seeds pre-sorted by (level, cell); all other cells pre-sorted by
/// (surface, cell), which pop from that list when reached at their own height (most of
/// them); and a heap for raised cells and cells reached after the list cursor passed
/// them. Each pop takes the smallest head, so the sequence and every output are the plain
/// heap's.
pub fn priority_flood(
    mesh: &SphereMesh,
    surf: &[f32],
    seed: impl Fn(usize) -> Option<f32> + Sync,
    eps: f32,
) -> Flood {
    const UNREACHED: u8 = 0;
    const PENDING: u8 = 1;
    const DONE: u8 = 2;
    #[derive(Clone, Copy)]
    struct Slot {
        val: f32,
        parent: u32,
        state: u8,
    }
    let n = surf.len();
    let seeds: Vec<Option<f32>> = (0..n).into_par_iter().map(&seed).collect();
    let mut slots: Vec<Slot> = (0..n)
        .into_par_iter()
        .map(|c| match seeds[c] {
            Some(v) => Slot {
                val: v,
                parent: NO_FLOW,
                state: DONE,
            },
            None => Slot {
                val: surf[c],
                parent: NO_FLOW,
                state: UNREACHED,
            },
        })
        .collect();
    // Packed keys are unique, so the parallel sorts' results are fixed.
    let mut seed_list: Vec<u64> = (0..n)
        .into_par_iter()
        .filter_map(|c| seeds[c].map(|v| pack(v, c as u32)))
        .collect();
    seed_list.par_sort_unstable();
    let mut list: Vec<u64> = (0..n)
        .into_par_iter()
        .filter(|&c| seeds[c].is_none())
        .map(|c| pack(surf[c], c as u32))
        .collect();
    list.par_sort_unstable();
    drop(seeds);
    let mut heap: BinaryHeap<Entry> = BinaryHeap::new();
    let mut order = Vec::with_capacity(list.len());
    let (mut sp, mut ptr) = (0usize, 0usize);
    loop {
        let top = heap.peek().map(|e| pack(e.key, e.cell));
        let seed_head = seed_list.get(sp).copied();
        let other = top.unwrap_or(u64::MAX).min(seed_head.unwrap_or(u64::MAX));
        // Skip list entries that cannot pop from the list (see `hydro::flood`).
        while ptr < list.len() {
            let s = list[ptr];
            match slots[(s & 0xffff_ffff) as usize].state {
                PENDING => break,
                UNREACHED if other < s => break,
                _ => ptr += 1,
            }
        }
        let list_head = list
            .get(ptr)
            .copied()
            .filter(|&s| slots[(s & 0xffff_ffff) as usize].state == PENDING);
        let best = list_head.unwrap_or(u64::MAX).min(other);
        if best == u64::MAX {
            break;
        }
        let (key, cell) = if Some(best) == list_head {
            ptr += 1;
            slots[(best & 0xffff_ffff) as usize].state = DONE;
            (unmono((best >> 32) as u32), (best & 0xffff_ffff) as u32)
        } else if Some(best) == seed_head {
            sp += 1;
            (unmono((best >> 32) as u32), (best & 0xffff_ffff) as u32)
        } else {
            let e = heap.pop().expect("heap head");
            (e.key, e.cell)
        };
        let cursor = list.get(ptr).copied();
        for &j in mesh.neighbors(cell as usize) {
            let s = &mut slots[j as usize];
            if s.state != UNREACHED {
                continue;
            }
            let sj = s.val;
            let v = sj.max(key + eps);
            s.val = v;
            s.parent = cell;
            order.push(j);
            if v.to_bits() == sj.to_bits() && cursor.is_some_and(|cur| pack(v, j) >= cur) {
                s.state = PENDING;
            } else {
                s.state = DONE;
                heap.push(Entry { key: v, cell: j });
            }
        }
    }
    Flood {
        filled: slots.par_iter().map(|s| s.val).collect(),
        parent: slots.par_iter().map(|s| s.parent).collect(),
        order,
    }
}

/// Minimum depth (m) of a closed basin kept as a lake; shallower basins are filled.
const MIN_LAKE_DEPTH: f32 = 12.0;
/// Fill tolerance (m): basins shallower than this are flats, not depressions.
const FLAT: f32 = 0.5;

/// Lakes created by the depression pass.
pub struct NewLake {
    pub id: u32,
    pub cells: Vec<u32>,
    pub depth_m: f32,
}

/// A cell the depression pass filled, and the cell its basin spills over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BasinFill {
    pub cell: u32,
    pub spill_outlet: u32,
}

/// What the depression pass did: the lakes it created and the cells it filled.
pub struct Depressions {
    pub lakes: Vec<NewLake>,
    pub fills: Vec<BasinFill>,
}

/// Resolves closed depressions on old land: basins where `keep(cells, depth)` holds
/// become lakes at their spill level draining through the spill cell; the rest are filled
/// to the spill surface. Cells whose receiver does not lie strictly lower on the filled
/// surface are re-routed along the flood tree. Returns the new lakes and the filled cells.
pub fn resolve(s: &mut Sculpt<'_>, keep: impl Fn(&Sculpt<'_>, &[u32], f32) -> bool) -> Depressions {
    let Some(h) = s.hy.as_ref() else {
        return Depressions {
            lakes: Vec::new(),
            fills: Vec::new(),
        };
    };
    let n = s.n();
    // Existing lakes keep their water surface; endorheic lakes are sinks.
    let lake_of = h.lake.clone();
    let mut surf = s.e.clone();
    for c in 0..n {
        let l = lake_of[c];
        if l != 0 {
            surf[c] = surf[c].max(h.lakes[l as usize - 1].level);
        }
    }
    let endo = |c: usize| lake_of[c] != 0 && h.lakes[lake_of[c] as usize - 1].endorheic;
    let old: Vec<bool> = (0..n).map(|c| s.e0[c] >= 0.0 && s.e[c] >= 0.0).collect();
    let old_land = |c: usize| old[c];
    // The same flood on the surface before the stage: basins that already existed (pits
    // beside endorheic lakes, flats) are not the processes' doing and stay as they are.
    let mut surf0 = s.e0.clone();
    for c in 0..n {
        let l = lake_of[c];
        if l != 0 {
            surf0[c] = surf0[c].max(h.lakes[l as usize - 1].level);
        }
    }
    // Both floods are independent; only the filled surface of the second is needed.
    let (e, e0, mesh) = (&s.e[..], &s.e0[..], s.mesh);
    let (fl, fl0_filled) = rayon::join(
        || {
            priority_flood(
                mesh,
                &surf,
                |c| (e[c] < 0.0 || endo(c) || !old_land(c)).then_some(surf[c]),
                1e-3,
            )
        },
        || {
            priority_flood(
                mesh,
                &surf0,
                |c| (e0[c] < 0.0 || endo(c) || !old_land(c)).then_some(surf0[c]),
                1e-3,
            )
            .filled
        },
    );
    let dep: Vec<bool> = (0..n)
        .map(|c| {
            old[c]
                && lake_of[c] == 0
                && fl.filled[c] - surf[c] > FLAT
                && (fl.filled[c] - surf[c]) - (fl0_filled[c] - surf0[c]) > FLAT
        })
        .collect();

    // Depression components (old land, not in an existing lake).
    let in_dep = |c: usize| dep[c];
    let (comp, list) = crate::graph::components(s.mesh, in_dep);
    let mut lake_mark = vec![0u32; n];
    let mut lakes = Vec::new();
    for (k, cells) in list.iter().enumerate() {
        let touches_lake = cells.iter().any(|&c| {
            s.mesh
                .neighbors(c as usize)
                .iter()
                .any(|&j| lake_of[j as usize] != 0)
        });
        // Spill level: the lowest filled value in the basin (its exit).
        let level = cells
            .iter()
            .map(|&c| fl.filled[c as usize])
            .fold(f32::INFINITY, f32::min);
        let depth = cells
            .iter()
            .map(|&c| level - s.e[c as usize])
            .fold(0.0f32, f32::max);
        if touches_lake || depth < MIN_LAKE_DEPTH || level < LAND_FLOOR + 2.0 {
            continue;
        }
        // Lake cells: connected to the deepest cell below the level.
        let deepest = *cells
            .iter()
            .min_by(|&&a, &&b| s.e[a as usize].total_cmp(&s.e[b as usize]).then(a.cmp(&b)))
            .expect("non-empty");
        let mut lc = vec![deepest];
        lake_mark[deepest as usize] = u32::MAX;
        let mut i = 0;
        while i < lc.len() {
            let c = lc[i] as usize;
            i += 1;
            for &j in s.mesh.neighbors(c) {
                let ju = j as usize;
                if comp[ju] == k as u32 && lake_mark[ju] == 0 && s.e[ju] < level - 0.1 {
                    lake_mark[ju] = u32::MAX;
                    lc.push(j);
                }
            }
        }
        if !keep(s, &lc, depth) {
            for &c in &lc {
                lake_mark[c as usize] = 0;
            }
            continue;
        }
        lakes.push((lc, level, depth));
    }

    // Fill the remaining depression cells to the spill surface. Each cell takes the spill
    // outlet of its flood parent (popped earlier), ending at the first cell outside.
    let mut spill_outlet = vec![NO_FLOW; n];
    let mut fills = Vec::new();
    for &c in &fl.order {
        let c = c as usize;
        if !dep[c] {
            continue;
        }
        let parent = fl.parent[c];
        spill_outlet[c] = if parent != NO_FLOW && dep[parent as usize] {
            spill_outlet[parent as usize]
        } else {
            parent
        };
        if lake_mark[c] == 0 && fl.filled[c] > s.e[c] {
            s.raise(c, fl.filled[c]);
            fills.push(BasinFill {
                cell: c as u32,
                spill_outlet: spill_outlet[c],
            });
        }
    }

    // Register lakes.
    let mut out = Vec::new();
    for (cells, level, depth) in lakes {
        let h = s.hy.as_mut().expect("checked");
        let id = h.lakes.len() as u32 + 1;
        for &c in &cells {
            h.lake[c as usize] = id;
            h.lake_level[c as usize] = level;
            lake_mark[c as usize] = id;
        }
        // Exit: the lake cell flooded first from outside.
        let exit = *cells
            .iter()
            .filter(|&&c| {
                let p = fl.parent[c as usize];
                p != NO_FLOW && lake_mark[p as usize] != id
            })
            .min_by(|&&a, &&b| {
                fl.filled[a as usize]
                    .total_cmp(&fl.filled[b as usize])
                    .then(a.cmp(&b))
            })
            .unwrap_or(&cells[0]);
        let outlet = fl.parent[exit as usize];
        let center = *cells
            .iter()
            .min_by(|&&a, &&b| s.e[a as usize].total_cmp(&s.e[b as usize]).then(a.cmp(&b)))
            .expect("non-empty");
        let area: f64 = cells.iter().map(|&c| s.w.cell_area_km2(c as usize)).sum();
        h.lakes.push(Lake {
            id,
            level,
            endorheic: false,
            salt: false,
            outlet,
            area_km2: area,
            center,
            depth_m: depth,
            inflow_m3s: 0.0,
            outflow_m3s: 0.0,
        });
        // Rim cells that are not the outlet must hold the water.
        for &c in &cells {
            for &j in s.mesh.neighbors(c as usize) {
                let j = j as usize;
                if lake_mark[j] != id && j != outlet as usize && s.e[j] < level {
                    s.raise(j, level + 0.01);
                }
            }
        }
        out.push(NewLake {
            id,
            cells,
            depth_m: depth,
        });
    }

    // Re-route cells whose receiver is not strictly lower on the filled surface (or that
    // sit in a filled basin / new lake), along the flood tree, outlet side first.
    let mut filled = fl.filled;
    for c in 0..n {
        let l = s.hy.as_ref().expect("checked").lake[c];
        if l != 0 && lake_of[c] == 0 {
            filled[c] = s.hy.as_ref().expect("checked").lakes[l as usize - 1].level;
        }
    }
    let open: Vec<bool> = {
        let h = s.hy.as_ref().expect("checked");
        (0..n)
            .map(|c| lake_of[c] != 0 && !h.lakes[lake_of[c] as usize - 1].endorheic)
            .collect()
    };
    for &c in &fl.order {
        let c = c as usize;
        if !old[c] || lake_of[c] != 0 {
            continue;
        }
        let p = fl.parent[c];
        if p == NO_FLOW {
            continue;
        }
        let r = s.hy.as_ref().expect("checked").flow_to[c];
        // Only cells the processes touched (or that drain into touched cells).
        let touched = dep[c]
            || lake_mark[c] != 0
            || r == NO_FLOW
            || s.e[c] != s.e0[c]
            || s.e[r as usize] != s.e0[r as usize];
        let keep = lake_mark[c] == 0
            && r != NO_FLOW
            && (s.e[r as usize] < 0.0 || filled[r as usize] < filled[c]);
        if keep || !touched {
            continue;
        }
        // The flood tree first, unless it leads back into an open lake (its outlet
        // side); then the lowest neighbour below on the filled surface.
        let mut cand = Vec::with_capacity(3);
        let open_lake = |j: usize| open[j];
        if !open_lake(p as usize) {
            cand.push(p as usize);
        }
        if let Some(j) = s
            .mesh
            .neighbors(c)
            .iter()
            .map(|&j| j as usize)
            .filter(|&j| !open_lake(j) && filled[j] < filled[c])
            .min_by(|&a, &b| filled[a].total_cmp(&filled[b]).then(a.cmp(&b)))
        {
            cand.push(j);
        }
        cand.push(p as usize);
        for j in cand {
            if s.reroute(c, j) {
                break;
            }
        }
    }
    // Lake inflow / outflow from the routed discharge.
    for nl in &out {
        let h = s.hy.as_mut().expect("checked");
        let q = nl
            .cells
            .iter()
            .map(|&c| h.discharge[c as usize])
            .fold(0.0f32, f32::max);
        let lk = &mut h.lakes[nl.id as usize - 1];
        lk.inflow_m3s = q;
        lk.outflow_m3s = q;
    }
    Depressions { lakes: out, fills }
}

#[cfg(test)]
mod flood_tests {
    use super::*;

    /// The original binary-heap flood, kept as the reference.
    fn reference(
        mesh: &SphereMesh,
        surf: &[f32],
        seed: impl Fn(usize) -> Option<f32>,
        eps: f32,
    ) -> Flood {
        let n = surf.len();
        let mut filled = surf.to_vec();
        let mut parent = vec![NO_FLOW; n];
        let mut done = vec![false; n];
        let mut heap = BinaryHeap::new();
        for c in 0..n {
            if let Some(v) = seed(c) {
                filled[c] = v;
                done[c] = true;
                heap.push(Entry {
                    key: v,
                    cell: c as u32,
                });
            }
        }
        let mut order = Vec::with_capacity(n);
        while let Some(Entry { key, cell }) = heap.pop() {
            for &j in mesh.neighbors(cell as usize) {
                let j = j as usize;
                if done[j] {
                    continue;
                }
                done[j] = true;
                let v = surf[j].max(key + eps);
                filled[j] = v;
                parent[j] = cell;
                order.push(j as u32);
                heap.push(Entry {
                    key: v,
                    cell: j as u32,
                });
            }
        }
        Flood {
            filled,
            parent,
            order,
        }
    }

    #[test]
    fn split_queue_flood_matches_binary_heap() {
        let mesh = SphereMesh::build(20_000, crate::rng::Key::from_seed("basins"), 0.5, 1);
        let n = mesh.len();
        let key = crate::rng::Key::from_seed("basins-h");
        let noisy: Vec<f32> = (0..n)
            .map(|c| {
                let v =
                    crate::noise::fbm(key.0, crate::math::scale(mesh.points[c], 3.0), 5, 2.0, 0.5);
                (v * 3000.0) as f32
            })
            .collect();
        let flat: Vec<f32> = noisy.iter().map(|&v| (v / 250.0).round() * 250.0).collect();
        let zeros: Vec<f32> = flat
            .iter()
            .enumerate()
            .map(|(c, &v)| if v == 0.0 && c % 2 == 0 { -0.0 } else { v })
            .collect();
        for surf in [&noisy, &flat, &zeros] {
            for eps in [0.0f32, 1e-3] {
                // Sea seeds at their own level, at a fixed level, and a sparse set (with
                // cells unreachable behind high ground).
                let seeds: [Box<dyn Fn(usize) -> Option<f32> + Sync>; 3] = [
                    Box::new(|c| (surf[c] < 0.0).then_some(surf[c])),
                    Box::new(|c| (surf[c] < -100.0).then_some(-50.0)),
                    Box::new(|c| (c % 997 == 0 && surf[c] < 500.0).then_some(surf[c] + 3.0)),
                ];
                for sd in &seeds {
                    let a = reference(&mesh, surf, sd, eps);
                    let b = priority_flood(&mesh, surf, sd, eps);
                    assert!(
                        a.filled
                            .iter()
                            .zip(&b.filled)
                            .all(|(x, y)| x.to_bits() == y.to_bits())
                    );
                    assert_eq!(a.parent, b.parent);
                    assert_eq!(a.order, b.order);
                }
            }
        }
    }
}
