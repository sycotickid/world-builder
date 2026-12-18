//! Elevation edits that keep `Hydrology` consistent: guarded lowering/raising, land ↔ sea
//! conversion, receiver changes with discharge bookkeeping, new lakes, and the final
//! repair pass (new land routed to the sea, uphill receivers re-routed or filled, Strahler
//! order and basins recomputed).

use std::collections::{BTreeSet, VecDeque};

use super::Sculpt;
use crate::hydro::{Hydrology, Lake, NO_FLOW};
use crate::world::World;

/// Minimum elevation (m) for cells that must stay land.
pub const LAND_FLOOR: f32 = 0.5;

/// Donor lists (CSR) of a flow graph.
pub fn donors(flow_to: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let n = flow_to.len();
    let mut off = vec![0u32; n + 1];
    for &r in flow_to {
        if r != NO_FLOW {
            off[r as usize + 1] += 1;
        }
    }
    for i in 0..n {
        off[i + 1] += off[i];
    }
    let mut fill = off.clone();
    let mut don = vec![0u32; off[n] as usize];
    for (c, &r) in flow_to.iter().enumerate() {
        if r != NO_FLOW {
            don[fill[r as usize] as usize] = c as u32;
            fill[r as usize] += 1;
        }
    }
    (off, don)
}

impl Sculpt<'_> {
    /// Lowest elevation a cell may be lowered to without leaking an adjacent lake or
    /// turning land into sea.
    pub fn floor(&self, c: usize) -> f32 {
        let mut f = if self.e[c] >= 0.0 {
            LAND_FLOOR
        } else {
            f32::NEG_INFINITY
        };
        if let Some(h) = &self.hy {
            let own = h.lake[c];
            for &j in self.mesh.neighbors(c) {
                let l = h.lake[j as usize];
                if l != 0 && l != own {
                    let lk = &h.lakes[l as usize - 1];
                    // Rims hold the water; the outlet may not cut below the lake level
                    // (that would drain the lake through a stale flow graph).
                    f = f.max(if lk.outlet as usize == c {
                        lk.level
                    } else {
                        lk.level + 0.5
                    });
                }
            }
        }
        f
    }

    /// Lowers `c` towards `v` (never below `floor`). Lake cells are left alone.
    pub fn lower(&mut self, c: usize, v: f32) {
        if self.lake(c) != 0 {
            return;
        }
        let v = v.max(self.floor(c));
        if v < self.e[c] {
            self.e[c] = v;
        }
    }

    /// Raises `c` to at least `v`. Lake cells are left alone.
    pub fn raise(&mut self, c: usize, v: f32) {
        if self.lake(c) != 0 {
            return;
        }
        if v > self.e[c] {
            self.e[c] = v;
        }
    }

    /// Converts a land cell to sea floor at `depth` (< 0). Refuses lake cells and lake
    /// rims. Returns whether the cell was converted.
    pub fn drown(&mut self, c: usize, depth: f32) -> bool {
        if self.e[c] < 0.0 {
            self.e[c] = self.e[c].min(depth);
            return true;
        }
        if self.lake(c) != 0 || self.floor(c) > LAND_FLOOR {
            return false;
        }
        self.e[c] = depth.min(-1.0);
        if let Some(h) = self.hy.as_mut() {
            let q = h.discharge[c];
            let old = h.flow_to[c];
            h.flow_to[c] = NO_FLOW;
            h.discharge[c] = 0.0;
            shift_q(h, &self.e, old, -q);
        }
        true
    }

    /// Whether routing `c` into `to` would create a cycle.
    pub fn would_cycle(&self, c: usize, to: usize) -> bool {
        let Some(h) = &self.hy else { return false };
        let mut cur = to as u32;
        for _ in 0..self.n() {
            if cur as usize == c {
                return true;
            }
            if cur == NO_FLOW || self.e[cur as usize] < 0.0 {
                return false;
            }
            cur = h.flow_to[cur as usize];
        }
        true
    }

    /// Changes the receiver of `c`, moving its discharge from the old downstream path to
    /// the new one. Returns false if this would create a cycle.
    pub fn reroute(&mut self, c: usize, to: usize) -> bool {
        if self.hy.as_ref().is_none_or(|h| h.flow_to[c] == to as u32) {
            return true;
        }
        if self.would_cycle(c, to) {
            return false;
        }
        let h = self.hy.as_mut().expect("checked");
        let q = h.discharge[c];
        let old = h.flow_to[c];
        shift_q(h, &self.e, old, -q);
        h.flow_to[c] = to as u32;
        shift_q(h, &self.e, to as u32, q);
        true
    }

    /// Turns `cells` (land, connected, no lake) into an open lake at `level` draining
    /// through `outlet`. Carves each lake cell to `level − depth(cell)` and raises low rim
    /// cells into a dam. Returns the lake id, or `None` (nothing changed) if the site is
    /// unsuitable.
    pub fn make_lake(
        &mut self,
        cells: &[usize],
        outlet: usize,
        level: f32,
        depth: impl Fn(usize) -> f32,
    ) -> Option<u32> {
        let h = self.hy.as_ref()?;
        if cells.is_empty() || cells.contains(&outlet) || level < LAND_FLOOR + 2.0 {
            return None;
        }
        let inside = |c: usize| cells.contains(&c);
        for &c in cells {
            if self.e[c] < 0.0 || h.lake[c] != 0 {
                return None;
            }
            for &j in self.mesh.neighbors(c) {
                let j = j as usize;
                if inside(j) || j == outlet {
                    continue;
                }
                // Rim cells that would need a dam must be dry land off the river network.
                if self.e[j] < level + 0.5
                    && (self.e[j] < 0.0
                        || h.lake[j] != 0
                        || h.order[j] > 0
                        || self.e[j] < level - 30.0)
                {
                    return None;
                }
            }
        }
        if self.e[outlet] > level {
            return None;
        }
        let exit = *cells
            .iter()
            .filter(|&&c| self.mesh.neighbors(c).contains(&(outlet as u32)))
            .min_by_key(|&&c| (h.flow_to[c] != outlet as u32, c))?;
        // BFS tree inside the lake towards the exit.
        let mut parent = vec![(exit, outlet)];
        let mut q = VecDeque::from([exit]);
        let mut seen = BTreeSet::from([exit]);
        while let Some(c) = q.pop_front() {
            for &j in self.mesh.neighbors(c) {
                let j = j as usize;
                if inside(j) && seen.insert(j) {
                    parent.push((j, c));
                    q.push_back(j);
                }
            }
        }
        if parent.len() != cells.len() {
            return None;
        }
        // Dam low rim cells, carve the bed.
        for &c in cells {
            for &j in self.mesh.neighbors(c) {
                let j = j as usize;
                if !inside(j) && j != outlet && self.e[j] < level + 0.5 {
                    self.e[j] = level + 0.5;
                }
            }
        }
        for &c in cells {
            self.e[c] = (level - depth(c).max(1.0)).min(self.e[c]).max(LAND_FLOOR);
            if self.e[c] >= level {
                self.e[c] = level - 1.0;
            }
        }
        // Route exit first, then inner cells (each to its BFS parent).
        for &(c, p) in &parent {
            if !self.reroute(c, p) {
                // A cycle through the lake: route directly and let finalize repair.
                let h = self.hy.as_mut().expect("checked");
                h.flow_to[c] = p as u32;
            }
        }
        let area: f64 = cells.iter().map(|&c| self.w.cell_area_km2(c)).sum();
        let center = *cells
            .iter()
            .min_by(|&&a, &&b| self.e[a].total_cmp(&self.e[b]).then(a.cmp(&b)))
            .expect("non-empty");
        let h = self.hy.as_mut().expect("checked");
        let id = h.lakes.len() as u32 + 1;
        for &c in cells {
            h.lake[c] = id;
            h.lake_level[c] = level;
        }
        let inflow = h.discharge[exit];
        h.lakes.push(Lake {
            id,
            level,
            endorheic: false,
            salt: false,
            outlet: outlet as u32,
            area_km2: area,
            center: center as u32,
            depth_m: level - self.e[center],
            inflow_m3s: inflow,
            outflow_m3s: inflow,
        });
        Some(id)
    }
}

/// Adds `dq` to the discharge of `from` and every cell downstream (land only).
fn shift_q(h: &mut Hydrology, e: &[f32], from: u32, dq: f32) {
    let mut cur = from;
    for _ in 0..h.flow_to.len() {
        if cur == NO_FLOW || e[cur as usize] < 0.0 {
            return;
        }
        let d = &mut h.discharge[cur as usize];
        *d = (*d + dq).max(0.0);
        cur = h.flow_to[cur as usize];
    }
}

/// Final consistency pass on the working state (see module docs).
pub(super) fn finalize(s: &mut Sculpt<'_>) {
    let Some(mut hy) = s.hy.take() else { return };
    let h = &mut hy;
    let n = s.n();
    let mesh = s.mesh;
    // Ocean cells never route.
    for c in 0..n {
        if s.e[c] < 0.0 {
            h.flow_to[c] = NO_FLOW;
            h.discharge[c] = 0.0;
        }
    }

    // 1. New land (raised from the sea, or drowned and rebuilt): BFS from the sea.
    let newl: Vec<bool> = (0..n)
        .map(|c| {
            let endo = h.lake[c] != 0 && h.lakes[h.lake[c] as usize - 1].endorheic;
            s.e[c] >= 0.0 && (s.e0[c] < 0.0 || (h.flow_to[c] == NO_FLOW && !endo))
        })
        .collect();
    let new_land: Vec<usize> = (0..n).filter(|&c| newl[c]).collect();
    if !new_land.is_empty() {
        let is_new = |c: usize| newl[c];
        let mut visit = Vec::new();
        let mut mark = vec![false; n];
        let mut q = VecDeque::new();
        for &c in &new_land {
            let sea = mesh
                .neighbors(c)
                .iter()
                .map(|&j| j as usize)
                .filter(|&j| s.e[j] < 0.0)
                .min_by(|&a, &b| s.e[a].total_cmp(&s.e[b]).then(a.cmp(&b)));
            if let Some(j) = sea {
                h.flow_to[c] = j as u32;
                mark[c] = true;
                visit.push(c);
                q.push_back(c);
            }
        }
        while let Some(c) = q.pop_front() {
            for &j in mesh.neighbors(c) {
                let j = j as usize;
                if is_new(j) && !mark[j] {
                    mark[j] = true;
                    h.flow_to[j] = c as u32;
                    visit.push(j);
                    q.push_back(j);
                }
            }
        }
        for &c in &new_land {
            if !mark[c] {
                // Enclosed by old land: drain into the lowest neighbour that is not
                // upstream of this cell.
                let mut nb: Vec<usize> = mesh
                    .neighbors(c)
                    .iter()
                    .map(|&j| j as usize)
                    .filter(|&j| !is_new(j) || mark[j])
                    .collect();
                nb.sort_by(|&a, &b| s.e[a].total_cmp(&s.e[b]).then(a.cmp(&b)));
                let downstream_of = |j: usize| {
                    let mut cur = j as u32;
                    for _ in 0..n {
                        if cur == c as u32 {
                            return false;
                        }
                        if cur == NO_FLOW || s.e[cur as usize] < 0.0 {
                            return true;
                        }
                        cur = h.flow_to[cur as usize];
                    }
                    false
                };
                let j = nb.into_iter().find(|&j| downstream_of(j));
                h.flow_to[c] = j.map_or(NO_FLOW, |j| j as u32);
                visit.insert(0, c);
            }
            h.lake[c] = 0;
            h.lake_level[c] = 0.0;
            let (mut sum, mut k) = (0.0f32, 0u32);
            for &j in mesh.neighbors(c) {
                if s.e0[j as usize] >= 0.0 {
                    sum += h.runoff_mm[j as usize];
                    k += 1;
                }
            }
            h.runoff_mm[c] = if k > 0 { sum / k as f32 } else { 0.0 };
            h.discharge[c] = 0.0;
        }
        // Accumulate (farthest from the sea first), including old-land donors.
        for &c in visit.iter().rev() {
            let mut q =
                (f64::from(h.runoff_mm[c]) * s.w.cell_area_km2(c) * 1000.0 / 31_557_600.0) as f32;
            for &j in mesh.neighbors(c) {
                if h.flow_to[j as usize] == c as u32 && s.e[j as usize] >= 0.0 {
                    q += h.discharge[j as usize];
                }
            }
            h.discharge[c] = q;
        }
        // Enclosed new-land cells pass their water on into old land.
        for &c in &new_land {
            if !mark[c] && h.flow_to[c] != NO_FLOW && s.e[h.flow_to[c] as usize] >= 0.0 {
                let (q, r) = (h.discharge[c], h.flow_to[c]);
                shift_q(h, &s.e, r, q);
            }
        }
    }

    // 2. Uphill receivers created by the sculpting: re-route to a lower neighbour, or
    //    fill the cell just above its lowest neighbour.
    s.hy = Some(hy);
    let bad = |s: &Sculpt<'_>, c: usize| -> bool {
        let Some(h) = &s.hy else { return false };
        if s.e[c] < 0.0 || s.e0[c] < 0.0 || h.lake[c] != 0 {
            return false;
        }
        let r = h.flow_to[c];
        if r == NO_FLOW {
            return false;
        }
        let r = r as usize;
        s.e[r] >= 0.0
            && h.lake[r] == 0
            && s.e[r] > s.e[c] + 0.01
            && (s.e0[r] <= s.e0[c] + 0.01 || s.e0[r] < 0.0)
    };
    let mut work: BTreeSet<usize> = (0..n).filter(|&c| bad(s, c)).collect();
    let mut budget = 4 * n;
    while let Some(c) = work.pop_first() {
        if budget == 0 {
            break;
        }
        budget -= 1;
        if !bad(s, c) {
            continue;
        }
        let mut cand: Vec<usize> = mesh.neighbors(c).iter().map(|&j| j as usize).collect();
        cand.sort_by(|&a, &b| s.e[a].total_cmp(&s.e[b]).then(a.cmp(&b)));
        let mut done = false;
        for &j in &cand {
            if s.e[j] >= s.e[c] {
                break;
            }
            if s.reroute(c, j) {
                done = true;
                break;
            }
        }
        if done {
            continue;
        }
        // No lower outlet: breach the raised receiver back down to this cell (rivers cut
        // through new ridges); fill only where a lake rim protects the receiver.
        let r = s.hy.as_ref().expect("set").flow_to[c] as usize;
        // Never cut the receiver below its own receiver: that would just move the uphill
        // step downstream and let lower/raise ping-pong between neighbours.
        let rr = s.hy.as_ref().expect("set").flow_to[r];
        let mut target = s.e[c];
        if rr != NO_FLOW && s.e[rr as usize] >= 0.0 {
            target = target.max(s.e[rr as usize] + 0.01);
        }
        s.lower(r, target);
        if s.e[r] <= s.e[c] + 0.01 {
            work.insert(r);
            continue;
        }
        let v = s.e[r] + 0.05;
        s.raise(c, v);
        let hh = s.hy.as_ref().expect("set");
        for &d in mesh.neighbors(c) {
            if hh.flow_to[d as usize] == c as u32 {
                work.insert(d as usize);
            }
        }
    }
    let mut hy = s.hy.take().expect("set");
    let h = &mut hy;

    // 3. Order and basins on the final graph.
    let up = upstream_order(&h.flow_to);
    let is_ocean = |c: usize| s.e[c] < 0.0;
    let threshold = s.w.config.hydrology.river_threshold_m3s as f32;
    let mut order = strahler(&up, &h.flow_to, &h.discharge, threshold, &is_ocean);
    for c in 0..n {
        if h.lake[c] != 0 {
            order[c] = 0;
        }
    }
    h.order = order;
    h.basin = basins(&up, &h.flow_to, &is_ocean);
    s.hy = Some(hy);
}

/// Kahn topological order, donors first (mirrors `hydro::flow::upstream_order`).
pub fn upstream_order(rcv: &[u32]) -> Vec<u32> {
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

fn strahler(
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

fn basins(up: &[u32], rcv: &[u32], is_ocean: &impl Fn(usize) -> bool) -> Vec<u32> {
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

/// Checks the invariants the hydrology stage guarantees: ocean cells do not route, the
/// flow graph is acyclic with neighbour receivers, every land cell drains to the sea or
/// an endorheic lake, lake cells lie below their level and lakes do not leak, and
/// discharge does not drop downstream (land → land, outside lakes).
pub fn validate_hydro(world: &World) -> Result<(), String> {
    let Some(hy) = &world.hydro else {
        return Ok(());
    };
    let n = world.mesh.len();
    if upstream_order(&hy.flow_to).len() != n {
        return Err("flow graph has a cycle".into());
    }
    for c in 0..n {
        let r = hy.flow_to[c];
        if !world.is_land(c) {
            if r != NO_FLOW {
                return Err(format!("ocean cell {c} routes to {r}"));
            }
            continue;
        }
        if r == NO_FLOW {
            let l = hy.lake[c];
            if l == 0 || !hy.lakes[l as usize - 1].endorheic {
                return Err(format!("land cell {c} is a sink outside an endorheic lake"));
            }
            continue;
        }
        if !world.mesh.neighbors(c).contains(&r) {
            return Err(format!("cell {c} routes to non-neighbour {r}"));
        }
        let r = r as usize;
        if world.is_land(r) && hy.lake[r] == 0 && hy.lake[c] == 0 {
            let (a, b) = (hy.discharge[c], hy.discharge[r]);
            if b + 1e-3 + 1e-4 * a < a {
                return Err(format!("discharge drops from {c} ({a}) to {r} ({b})"));
            }
        }
    }
    for c in 0..n {
        let l = hy.lake[c];
        if l == 0 {
            continue;
        }
        if !world.is_land(c) {
            return Err(format!("lake cell {c} is ocean"));
        }
        if hy.lake_level[c] <= world.elevation[c] {
            return Err(format!("lake cell {c} above its level"));
        }
        let lk = &hy.lakes[l as usize - 1];
        for &j in world.mesh.neighbors(c) {
            let j = j as usize;
            if hy.lake[j] != lk.id
                && lk.outlet as usize != j
                && !(world.elevation[j] >= lk.level - 1e-3 || hy.lake[j] != 0 || lk.endorheic)
            {
                return Err(format!("lake {} leaks to {j}", lk.id));
            }
        }
    }
    Ok(())
}

/// Number of land, non-lake cells whose receiver is higher than themselves (diagnostic).
pub fn uphill_count(world: &World) -> usize {
    let Some(hy) = &world.hydro else { return 0 };
    (0..world.mesh.len())
        .filter(|&c| {
            let r = hy.flow_to[c];
            world.is_land(c)
                && hy.lake[c] == 0
                && r != NO_FLOW
                && world.is_land(r as usize)
                && hy.lake[r as usize] == 0
                && world.elevation[r as usize] > world.elevation[c] + 0.01
        })
        .count()
}
