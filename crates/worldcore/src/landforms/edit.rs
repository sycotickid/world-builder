//! Elevation edits that keep `Hydrology` consistent: guarded lowering/raising, land ↔ sea
//! conversion, receiver changes with discharge bookkeeping, and new lakes. The working
//! hydrology only steers the processes; the finished surface is routed again afterwards
//! (`hydro::reroute`).

use std::collections::{BTreeSet, VecDeque};

use super::Sculpt;
use crate::hydro::{Hydrology, Lake, NO_FLOW};
use crate::world::World;

/// Minimum elevation (m) for cells that must stay land.
pub const LAND_FLOOR: f32 = 0.5;

/// Most that water may climb (m): out of hollows up to 5 m deep, which hold no lake, and
/// 1 cm more to a lake on level ground.
const MAX_CLIMB: f32 = 5.02;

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
                // A cycle through the lake: the re-routing after the stage resolves it.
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

/// Whether `c` is a dry cell exactly at the level of `lake` that passes the water of one
/// part of the lake on to another.
fn joins_lake_parts(world: &World, hy: &Hydrology, c: usize, lake: &Lake) -> bool {
    hy.lake[c] == 0
        && world.elevation[c] == lake.level
        && hy.lake.get(hy.flow_to[c] as usize) == Some(&lake.id)
}

/// Checks the invariants the hydrology stage guarantees: ocean cells do not route, the
/// flow graph is acyclic with neighbour receivers, every land cell drains to the sea or
/// an endorheic lake, lake cells lie below their level and lakes do not leak, water climbs
/// at most out of hollows too shallow for a lake, the river below an open lake carries the
/// lake's outflow, and discharge does not drop downstream (land → land, outside lakes).
pub fn validate_hydro(world: &World) -> Result<(), String> {
    let Some(hy) = &world.hydro else {
        return Ok(());
    };
    let n = world.mesh.len();
    let up = upstream_order(&hy.flow_to);
    if up.len() != n {
        return Err("flow graph has a cycle".into());
    }
    // Water under the ice runs up and down with its pressure, so only what goes in and what
    // comes out are compared.
    let surface = |c: usize| match hy.lake[c] {
        0 if hy.is_under_ice(c) => f32::INFINITY,
        0 => world.elevation[c],
        _ => hy.lake_level[c],
    };
    let mut lowest: Vec<f32> = (0..n).map(surface).collect();
    for c in up {
        let c = c as usize;
        let r = hy.flow_to[c];
        if r == NO_FLOW || !world.is_land(r as usize) {
            continue;
        }
        let r = r as usize;
        let climb = surface(r) - lowest[c];
        if climb > MAX_CLIMB && !hy.is_under_ice(r) {
            return Err(format!("water climbs {climb} m from {c} to {r}"));
        }
        lowest[r] = lowest[r].min(lowest[c]);
        if let Some(lk) = hy.lakes.get((hy.lake[c] as usize).wrapping_sub(1))
            && hy.lake[r] != lk.id
            && !joins_lake_parts(world, hy, r, lk)
        {
            let (river, outflow) = (hy.discharge[c], lk.outflow_m3s);
            if r != lk.outlet as usize || (river - outflow).abs() > 1e-3 * outflow.max(1.0) {
                return Err(format!(
                    "lake {} sends {outflow} m³/s to {}, but {river} m³/s flow to {r}",
                    lk.id, lk.outlet
                ));
            }
        }
    }
    let oceanless = (0..n).all(|c| world.is_land(c));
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
            // Water ends in an endorheic lake. Without an ocean, a low no water reaches
            // holds none.
            let dry = oceanless && l == 0 && hy.discharge[c] <= 0.0;
            if !dry && (l == 0 || !hy.lakes[l as usize - 1].endorheic) {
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
                && !(world.elevation[j] >= lk.level - 1e-3
                    || hy.lake[j] != 0
                    || hy.is_under_ice(j)
                    || lk.endorheic)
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
