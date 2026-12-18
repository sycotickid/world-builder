//! Priority-Flood (Barnes et al. 2014) on the sculpted surface, and the depression pass
//! that turns closed basins left by the surface processes into registered lakes (glacial
//! overdeepenings, moraine-dammed valleys) or fills them, re-routing only the cells whose
//! receiver no longer runs downhill on the filled surface.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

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

/// Floods `surf` inward from the seed cells (`seed(c) = Some(level)`), raising each
/// reached cell to at least `eps` above the cell it was reached from. Cells not
/// reachable from a seed keep `surf` and have no parent.
pub fn priority_flood(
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

/// Resolves closed depressions on old land: basins where `keep(cells, depth)` holds
/// become lakes at their spill level draining through the spill cell; the rest are filled
/// to the spill surface. Cells whose receiver does not lie strictly lower on the filled
/// surface are re-routed along the flood tree. Returns the new lakes.
pub fn resolve(
    s: &mut Sculpt<'_>,
    keep: impl Fn(&Sculpt<'_>, &[u32], f32) -> bool,
) -> Vec<NewLake> {
    let Some(h) = s.hy.as_ref() else {
        return Vec::new();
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
    let fl = priority_flood(
        s.mesh,
        &surf,
        |c| (s.e[c] < 0.0 || endo(c) || !old_land(c)).then_some(surf[c]),
        1e-3,
    );
    // The same flood on the surface before the stage: basins that already existed (pits
    // beside endorheic lakes, flats) are not the processes' doing and stay as they are.
    let mut surf0 = s.e0.clone();
    for c in 0..n {
        let l = lake_of[c];
        if l != 0 {
            surf0[c] = surf0[c].max(h.lakes[l as usize - 1].level);
        }
    }
    let fl0 = priority_flood(
        s.mesh,
        &surf0,
        |c| (s.e0[c] < 0.0 || endo(c) || !old_land(c)).then_some(surf0[c]),
        1e-3,
    );
    let dep: Vec<bool> = (0..n)
        .map(|c| {
            old[c]
                && lake_of[c] == 0
                && fl.filled[c] - surf[c] > FLAT
                && (fl.filled[c] - surf[c]) - (fl0.filled[c] - surf0[c]) > FLAT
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

    // Fill the remaining depression cells to the spill surface.
    for &c in &fl.order {
        let c = c as usize;
        if dep[c] && lake_mark[c] == 0 {
            let v = fl.filled[c];
            s.raise(c, v);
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
    out
}
