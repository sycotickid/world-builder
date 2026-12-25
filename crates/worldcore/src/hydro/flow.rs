//! Flow-graph utilities: neighbour distances, steepest descent, topological order,
//! accumulation, Strahler order and basins.

use std::collections::VecDeque;

use rayon::prelude::*;

use super::NO_FLOW;
use crate::mesh::SphereMesh;

/// Great-circle distance (m) for every CSR neighbour entry (aligned with `mesh.nbr`).
pub(super) fn neighbor_dists(mesh: &SphereMesh, radius_m: f64) -> Vec<f64> {
    (0..mesh.len())
        .into_par_iter()
        .map(|c| {
            mesh.neighbors(c)
                .iter()
                .map(|&j| mesh.dist(c, j as usize) * radius_m)
                .collect::<Vec<f64>>()
        })
        .collect::<Vec<_>>()
        .concat()
}

/// Steepest-descent receiver on `surf`. Cells where `is_base` holds, and cells without a
/// strictly lower neighbour, receive themselves. Ties break by lower cell id.
pub(super) fn steepest(
    mesh: &SphereMesh,
    nd: &[f64],
    surf: &[f64],
    is_base: impl Fn(usize) -> bool + Sync,
) -> Vec<u32> {
    (0..mesh.len())
        .into_par_iter()
        .map(|c| {
            if is_base(c) {
                return c as u32;
            }
            steepest_neighbor(mesh, nd, c, surf[c], |j| surf[j]).unwrap_or(c as u32)
        })
        .collect()
}

/// The neighbour of `c` (at height `from`) with the steepest descent, if any lies strictly
/// lower. Ties break by lower cell id.
#[inline]
pub(super) fn steepest_neighbor(
    mesh: &SphereMesh,
    nd: &[f64],
    c: usize,
    from: f64,
    height: impl Fn(usize) -> f64,
) -> Option<u32> {
    let off = mesh.off[c] as usize;
    let mut best = None;
    let mut best_s = 0.0f64;
    for (k, &j) in mesh.neighbors(c).iter().enumerate() {
        let dz = from - height(j as usize);
        if dz <= 0.0 {
            continue;
        }
        let s = dz / nd[off + k];
        if s > best_s || (s == best_s && best.is_some_and(|b| j < b)) {
            best_s = s;
            best = Some(j);
        }
    }
    best
}

/// [`steepest`] plus the distance (m) to the chosen receiver (0 for self-receivers).
pub(super) fn steepest_dist(
    mesh: &SphereMesh,
    nd: &[f64],
    surf: &[f64],
    is_base: impl Fn(usize) -> bool + Sync,
) -> (Vec<u32>, Vec<f64>) {
    (0..mesh.len())
        .into_par_iter()
        .map(|c| {
            if is_base(c) {
                return (c as u32, 0.0);
            }
            let off = mesh.off[c] as usize;
            let mut best = c as u32;
            let mut best_s = 0.0f64;
            let mut best_d = 0.0f64;
            for (k, &j) in mesh.neighbors(c).iter().enumerate() {
                let dz = surf[c] - surf[j as usize];
                if dz <= 0.0 {
                    continue;
                }
                let s = dz / nd[off + k];
                if s > best_s || (s == best_s && best != c as u32 && j < best) {
                    best_s = s;
                    best = j;
                    best_d = nd[off + k];
                }
            }
            (best, best_d)
        })
        .unzip()
}

/// Kahn topological order with every cell after all of its donors (upstream first).
/// `rcv[c]` is `NO_FLOW` or `c` for roots. Cells on cycles are omitted, so a complete
/// order (`len == n`) proves the graph is acyclic.
pub(super) fn upstream_order(rcv: &[u32]) -> Vec<u32> {
    let n = rcv.len();
    let mut indeg = vec![0u32; n];
    for (c, &r) in rcv.iter().enumerate() {
        if r != NO_FLOW && r as usize != c {
            indeg[r as usize] += 1;
        }
    }
    let mut q: VecDeque<u32> = (0..n as u32).filter(|&c| indeg[c as usize] == 0).collect();
    let mut order = Vec::with_capacity(n);
    while let Some(c) = q.pop_front() {
        order.push(c);
        let r = rcv[c as usize];
        if r != NO_FLOW && r != c {
            indeg[r as usize] -= 1;
            if indeg[r as usize] == 0 {
                q.push_back(r);
            }
        }
    }
    order
}

/// Accumulates local water (m³/s, may be negative on lakes) downstream; discharge is
/// clamped at zero. Open lakes pass on their own balance, given in `exits` as (last
/// cell, outflow): arms of a lake without inflow lose water that only the whole lake can
/// cover. Ocean cells report 0.
pub(super) fn accumulate(
    up: &[u32],
    rcv: &[u32],
    local: &[f64],
    exits: &[(u32, f64)],
    is_ocean: &impl Fn(usize) -> bool,
) -> Vec<f32> {
    let n = rcv.len();
    let mut acc = local.to_vec();
    let mut q = vec![0.0f32; n];
    let mut outflow = vec![None; n];
    for &(exit, leaving) in exits {
        outflow[exit as usize] = Some(leaving);
    }
    for &c in up {
        let c = c as usize;
        if is_ocean(c) {
            continue;
        }
        let v = outflow[c].unwrap_or(acc[c].max(0.0));
        q[c] = v as f32;
        let r = rcv[c];
        if r != NO_FLOW && r as usize != c {
            acc[r as usize] += v;
        }
    }
    q
}

/// Strahler order for land cells with discharge ≥ `threshold`.
pub(super) fn strahler(
    up: &[u32],
    rcv: &[u32],
    q: &[f32],
    threshold: f32,
    is_ocean: &impl Fn(usize) -> bool,
) -> Vec<u8> {
    let n = rcv.len();
    let mut order = vec![0u8; n];
    let mut max_in = vec![0u8; n];
    let mut cnt = vec![0u8; n];
    for &c in up {
        let c = c as usize;
        if is_ocean(c) || q[c] < threshold {
            continue;
        }
        let o = match (max_in[c], cnt[c]) {
            (0, _) => 1,
            (m, k) if k >= 2 => m.saturating_add(1),
            (m, _) => m,
        };
        order[c] = o;
        let r = rcv[c];
        if r != NO_FLOW && r as usize != c {
            let r = r as usize;
            if o > max_in[r] {
                max_in[r] = o;
                cnt[r] = 1;
            } else if o == max_in[r] {
                cnt[r] = cnt[r].saturating_add(1);
            }
        }
    }
    order
}

/// Basin id per cell: the mouth (last land cell before the sea) or the terminal sink.
pub(super) fn basins(up: &[u32], rcv: &[u32], is_ocean: &impl Fn(usize) -> bool) -> Vec<u32> {
    let mut basin: Vec<u32> = (0..rcv.len() as u32).collect();
    for &c in up.iter().rev() {
        let c = c as usize;
        if is_ocean(c) {
            continue;
        }
        let r = rcv[c];
        basin[c] = if r == NO_FLOW || r as usize == c || is_ocean(r as usize) {
            c as u32
        } else {
            basin[r as usize]
        };
    }
    basin
}
