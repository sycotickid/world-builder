//! Priority-Flood depression filling (Barnes, Lehman & Mulla 2014).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use rayon::prelude::*;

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

/// Maps an f64 to a u64 whose unsigned order equals `f64::total_cmp`.
#[inline]
fn mono(x: f64) -> u64 {
    let b = x.to_bits();
    if b >> 63 == 1 { !b } else { b | (1 << 63) }
}

#[inline]
fn unmono(k: u64) -> f64 {
    f64::from_bits(if k >> 63 == 1 { k & !(1 << 63) } else { !k })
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
///
/// Cells pop in the order of a binary min-heap on (key, cell). Most cells are reached
/// below their own height and enter at key = height, so the queue is split: all
/// candidates are pre-sorted by (height, cell) once (parallel), and a cursor walks that
/// list, popping cells reached at their own height; only raised cells (depressions, keys
/// above the height) and cells reached after the cursor passed their slot go through a
/// binary heap. Each pop takes the smaller (key, cell) of the two, so the sequence, and
/// every output, is exactly the plain heap's.
pub(super) fn priority_flood(mesh: &SphereMesh, h: &[f64], eps: f64) -> Flood {
    const UNREACHED: u8 = 0;
    /// Reached at its own height, slot at or after the cursor: pops from the list.
    const PENDING: u8 = 1;
    /// In the heap, popped, or a sea cell that never floods.
    const DONE: u8 = 2;
    /// `val`: the surface until the cell is reached, then its filled value.
    #[derive(Clone, Copy)]
    struct Slot {
        val: f64,
        parent: u32,
        state: u8,
    }
    let n = h.len();
    let is_seed = |c: usize| h[c] < 0.0 && mesh.neighbors(c).iter().any(|&j| h[j as usize] >= 0.0);
    let mut slots: Vec<Slot> = (0..n)
        .into_par_iter()
        .map(|c| Slot {
            val: h[c],
            parent: NO_FLOW,
            state: if h[c] >= 0.0 {
                UNREACHED
            } else if is_seed(c) {
                PENDING
            } else {
                DONE
            },
        })
        .collect();
    // Candidates (land and sea seeds) by (height, cell): unique keys, so the parallel
    // sort's result is fixed.
    let mut list: Vec<(u64, u32)> = (0..n)
        .into_par_iter()
        .filter(|&c| slots[c].state != DONE)
        .map(|c| (mono(h[c]), c as u32))
        .collect();
    list.par_sort_unstable();
    let land = h.par_iter().filter(|&&v| v >= 0.0).count();
    let mut heap: BinaryHeap<Entry> = BinaryHeap::new();
    let mut order = Vec::with_capacity(land);
    let mut ptr = 0usize;
    // Reads of the slots and adjacency a few list entries ahead (summed into a dummy so
    // they are not optimised away) overlap their cache misses with the current pop.
    let mut touch = 0u64;
    loop {
        // Skip list entries that cannot pop from the list: already in the heap (raised or
        // done), or unreached with nothing smaller left in the heap (if such a cell is
        // reached later, it is above its height or behind the cursor, so it goes to the
        // heap with its exact key).
        let top = heap.peek().map(|e| (mono(e.key), e.cell));
        while ptr < list.len() {
            let s = list[ptr];
            match slots[s.1 as usize].state {
                PENDING => break,
                UNREACHED if top.is_some_and(|t| t < s) => break,
                _ => ptr += 1,
            }
        }
        let from_list = ptr < list.len()
            && slots[list[ptr].1 as usize].state == PENDING
            && top.is_none_or(|t| list[ptr] < t);
        let (key, cell) = if from_list {
            let (k, c) = list[ptr];
            ptr += 1;
            if let Some(&(_, a)) = list.get(ptr + 12) {
                touch = touch
                    .wrapping_add(slots[a as usize].val.to_bits())
                    .wrapping_add(u64::from(mesh.off[a as usize]));
            }
            if let Some(&(_, b)) = list.get(ptr + 6) {
                let o = mesh.off[b as usize] as usize;
                touch = touch.wrapping_add(u64::from(mesh.nbr[o]));
            }
            slots[c as usize].state = DONE;
            (unmono(k), c)
        } else if let Some(e) = heap.pop() {
            (e.key, e.cell)
        } else {
            if order.len() >= land {
                break;
            }
            // Unreached land: seed its lowest cell as a sink.
            let seed = (0..n)
                .filter(|&c| slots[c].state == UNREACHED)
                .min_by(|&a, &b| h[a].total_cmp(&h[b]).then(a.cmp(&b)))
                .expect("unreached land exists");
            slots[seed].state = DONE;
            heap.push(Entry {
                key: h[seed],
                cell: seed as u32,
            });
            continue;
        };
        if h[cell as usize] >= 0.0 {
            order.push(cell);
        }
        // Slots at or after the cursor still pop from the list.
        let cursor = list.get(ptr).copied();
        for &j in mesh.neighbors(cell as usize) {
            let s = &mut slots[j as usize];
            if s.state != UNREACHED {
                continue;
            }
            let hj = s.val;
            let f = hj.max(key + eps);
            s.val = f;
            s.parent = cell;
            let own = (mono(f), j);
            if f.to_bits() == hj.to_bits() && cursor.is_some_and(|cur| own >= cur) {
                s.state = PENDING;
            } else {
                s.state = DONE;
                heap.push(Entry { key: f, cell: j });
            }
        }
    }
    std::hint::black_box(touch);
    let filled = slots.par_iter().map(|s| s.val).collect();
    let parent = slots.par_iter().map(|s| s.parent).collect();
    Flood {
        filled,
        order,
        parent,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BinaryHeap;

    use super::*;

    /// The original binary-heap Priority-Flood, kept as the reference.
    fn reference(mesh: &SphereMesh, h: &[f64], eps: f64) -> Flood {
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
            let seed = (0..n)
                .filter(|&c| !done[c])
                .min_by(|&a, &b| h[a].total_cmp(&h[b]).then(a.cmp(&b)))
                .unwrap();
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

    fn surfaces() -> (SphereMesh, Vec<Vec<f64>>) {
        let mesh = SphereMesh::build(20_000, crate::rng::Key::from_seed("flood"), 0.5, 1);
        let n = mesh.len();
        let key = crate::rng::Key::from_seed("flood-h");
        let noisy: Vec<f64> = (0..n)
            .map(|c| {
                let p = mesh.points[c];
                let v = crate::noise::fbm(key.0, crate::math::scale(p, 3.0), 5, 2.0, 0.5);
                f64::from((v * 3000.0) as f32)
            })
            .collect();
        // Quantised (many exact ties, flats and pits), and ocean-free (sink seeding).
        let flat: Vec<f64> = noisy.iter().map(|&v| (v / 250.0).round() * 250.0).collect();
        let dry: Vec<f64> = noisy.iter().map(|&v| v + 5000.0).collect();
        let dry_flat: Vec<f64> = flat.iter().map(|&v| v.abs()).collect();
        // Mixed signed zeros (`max` may return either).
        let zeros: Vec<f64> = flat
            .iter()
            .enumerate()
            .map(|(c, &v)| if v == 0.0 && c % 2 == 0 { -0.0 } else { v })
            .collect();
        (mesh, vec![noisy, flat, dry, dry_flat, zeros])
    }

    #[test]
    fn radix_flood_matches_binary_heap() {
        let (mesh, hs) = surfaces();
        for h in &hs {
            for eps in [1e-4, 1e-3, 0.0] {
                let a = reference(&mesh, h, eps);
                let b = priority_flood(&mesh, h, eps);
                assert!(
                    a.filled
                        .iter()
                        .zip(&b.filled)
                        .all(|(x, y)| x.to_bits() == y.to_bits())
                );
                assert_eq!(a.order, b.order);
                assert_eq!(a.parent, b.parent);
            }
        }
    }

    #[test]
    fn mono_preserves_total_order() {
        let v = [-1e300, -5.0, -0.0, 0.0, 1e-300, 2.5, 1e300];
        for w in v.windows(2) {
            assert!(mono(w[0]) < mono(w[1]));
            assert_eq!(unmono(mono(w[0])).to_bits(), w[0].to_bits());
        }
    }
}
