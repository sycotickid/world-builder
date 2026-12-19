//! Deterministic graph algorithms on the sphere mesh: Dijkstra distance fields and
//! multi-source weighted region growth (plate/continent flood fills).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use rayon::prelude::*;

use crate::mesh::SphereMesh;

/// Min-heap entry ordered by (cost, cell) so ties break deterministically by cell id.
#[derive(Clone, Copy, PartialEq)]
struct Entry {
    cost: f64,
    cell: u32,
    label: u32,
}

impl Eq for Entry {}

impl Ord for Entry {
    fn cmp(&self, o: &Self) -> Ordering {
        o.cost
            .total_cmp(&self.cost)
            .then_with(|| o.cell.cmp(&self.cell))
            .then_with(|| o.label.cmp(&self.label))
    }
}

impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Great-circle distance (radians) from the nearest source, travelling only through cells
/// where `passable` holds (sources are always included). Unreached cells get `f32::INFINITY`.
/// Stops expanding beyond `max_dist` radians.
///
/// Unbounded searches (`max_dist` ≥ π) visit most of the sphere, so the neighbour
/// distances are computed up front in parallel instead of per relaxation; the values and
/// the result are identical (Dijkstra's distances do not depend on the pop order of
/// equal keys).
pub fn distance_field(
    mesh: &SphereMesh,
    sources: impl IntoIterator<Item = usize>,
    passable: impl Fn(usize) -> bool,
    max_dist: f64,
) -> Vec<f32> {
    let table: Option<Vec<f64>> = (max_dist >= crate::math::PI).then(|| {
        (0..mesh.len())
            .into_par_iter()
            .flat_map_iter(|c| {
                mesh.neighbors(c)
                    .iter()
                    .map(move |&j| mesh.dist(c, j as usize))
            })
            .collect()
    });
    let mut dist = vec![f64::INFINITY; mesh.len()];
    let mut heap = BinaryHeap::new();
    for s in sources {
        if dist[s] > 0.0 {
            dist[s] = 0.0;
            heap.push(Entry {
                cost: 0.0,
                cell: s as u32,
                label: 0,
            });
        }
    }
    while let Some(Entry { cost, cell, .. }) = heap.pop() {
        let c = cell as usize;
        if cost > dist[c] {
            continue;
        }
        let off = mesh.off[c] as usize;
        for (k, &n) in mesh.neighbors(c).iter().enumerate() {
            let n = n as usize;
            if !passable(n) {
                continue;
            }
            let d = match &table {
                Some(t) => t[off + k],
                None => mesh.dist(c, n),
            };
            let nc = cost + d;
            if nc < dist[n] && nc <= max_dist {
                dist[n] = nc;
                heap.push(Entry {
                    cost: nc,
                    cell: n as u32,
                    label: 0,
                });
            }
        }
    }
    dist.into_iter().map(|d| d as f32).collect()
}

/// Multi-source region growth. Each seed `(cell, label)` grows by cheapest path, where
/// `step_cost(label, from, to)` gives the cost of entering `to`. `accept(label, cell)` may
/// refuse a cell (e.g. once a label reached its area budget); refused cells stay open for
/// other labels. Returns the label per cell (`u32::MAX` = unclaimed).
pub fn grow_regions(
    mesh: &SphereMesh,
    seeds: &[(usize, u32)],
    step_cost: impl Fn(u32, usize, usize) -> f64,
    mut accept: impl FnMut(u32, usize) -> bool,
) -> Vec<u32> {
    let mut label = vec![u32::MAX; mesh.len()];
    let mut heap = BinaryHeap::new();
    for &(c, l) in seeds {
        heap.push(Entry {
            cost: 0.0,
            cell: c as u32,
            label: l,
        });
    }
    while let Some(Entry {
        cost,
        cell,
        label: l,
    }) = heap.pop()
    {
        let c = cell as usize;
        if label[c] != u32::MAX || !accept(l, c) {
            continue;
        }
        label[c] = l;
        for &n in mesh.neighbors(c) {
            let n = n as usize;
            if label[n] == u32::MAX {
                heap.push(Entry {
                    cost: cost + step_cost(l, c, n),
                    cell: n as u32,
                    label: l,
                });
            }
        }
    }
    label
}

/// Connected components of cells satisfying `pred`. Returns (component id per cell or
/// `u32::MAX`, list of components as cell lists), in order of lowest cell id.
pub fn components(mesh: &SphereMesh, pred: impl Fn(usize) -> bool) -> (Vec<u32>, Vec<Vec<u32>>) {
    let mut comp = vec![u32::MAX; mesh.len()];
    let mut list = Vec::new();
    let mut stack = Vec::new();
    for s in 0..mesh.len() {
        if comp[s] != u32::MAX || !pred(s) {
            continue;
        }
        let id = list.len() as u32;
        let mut cells = Vec::new();
        comp[s] = id;
        stack.push(s);
        while let Some(c) = stack.pop() {
            cells.push(c as u32);
            for &n in mesh.neighbors(c) {
                let n = n as usize;
                if comp[n] == u32::MAX && pred(n) {
                    comp[n] = id;
                    stack.push(n);
                }
            }
        }
        list.push(cells);
    }
    (comp, list)
}
