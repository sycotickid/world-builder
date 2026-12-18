//! Priority-Flood depression filling (Barnes, Lehman & Mulla 2014).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use super::NO_FLOW;
use crate::mesh::SphereMesh;

/// Min-heap entry ordered by (key, cell): ties break deterministically by cell id.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Entry {
    pub key: f64,
    pub cell: u32,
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

pub(super) struct Flood {
    /// Filled surface. Ocean cells keep their elevation.
    pub filled: Vec<f64>,
    /// Land cells in pop order: every cell comes after the cell it was flooded from, and
    /// with `eps > 0` after every cell with a lower filled value (downstream first).
    pub order: Vec<u32>,
    /// Cell each land cell was flooded from (`NO_FLOW` for ocean cells and land sinks).
    pub parent: Vec<u32>,
}

/// Floods the surface `h` inward from the ocean (`h < 0`). With `eps > 0` every land cell
/// ends up strictly above the cell it was reached from (epsilon filling), so steepest
/// descent on `filled` always reaches the sea. Land with no route to an ocean (an
/// ocean-free planet) is seeded from its lowest cell, which becomes a sink.
pub(super) fn priority_flood(mesh: &SphereMesh, h: &[f64], eps: f64) -> Flood {
    let n = h.len();
    let mut filled = h.to_vec();
    let mut parent = vec![NO_FLOW; n];
    let mut done = vec![false; n];
    let mut heap = BinaryHeap::new();
    let mut land = 0usize;
    for c in 0..n {
        if h[c] < 0.0 {
            done[c] = true;
            if mesh.neighbors(c).iter().any(|&j| h[j as usize] >= 0.0) {
                heap.push(Entry {
                    key: h[c],
                    cell: c as u32,
                });
            }
        } else {
            land += 1;
        }
    }
    let mut order = Vec::with_capacity(land);
    loop {
        while let Some(Entry { key, cell }) = heap.pop() {
            let c = cell as usize;
            if h[c] >= 0.0 {
                order.push(cell);
            }
            for &j in mesh.neighbors(c) {
                let j = j as usize;
                if done[j] {
                    continue;
                }
                done[j] = true;
                let f = h[j].max(key + eps);
                filled[j] = f;
                parent[j] = cell;
                heap.push(Entry {
                    key: f,
                    cell: j as u32,
                });
            }
        }
        if order.len() >= land {
            break;
        }
        // Unreached land: seed its lowest cell as a sink.
        let seed = (0..n)
            .filter(|&c| !done[c])
            .min_by(|&a, &b| h[a].total_cmp(&h[b]).then(a.cmp(&b)))
            .expect("unreached land exists");
        done[seed] = true;
        heap.push(Entry {
            key: h[seed],
            cell: seed as u32,
        });
    }
    Flood {
        filled,
        order,
        parent,
    }
}
