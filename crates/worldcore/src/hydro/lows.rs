//! The lows of a dry (closed) depression and the water each one holds.
//!
//! A depression that evaporates all its inflow is rarely one bowl: inner sills split it
//! into lows, like the valleys of the Great Basin. Each low gathers its own catchment and
//! holds its own closed lake; a low whose inflow covers the evaporation of its full lake
//! spills over its lowest sill into the next low, and lows that fill up to a shared sill
//! merge into one lake (Fill–Spill–Merge on a depression hierarchy, Barnes et al. 2020,
//! 2021, with evaporation as the loss).
//!
//! Cells are ranked by (height, id). Adding them in that order grows one component per
//! low, and a cell that touches several components is the sill joining them, which gives
//! the tree of lows. Every cell drains to a neighbour of lower rank, so only lows too
//! shallow for a lake are crossed uphill.

use super::flow;
use super::lakes::{Marks, bfs_tree};
use super::{MIN_LAKE_DEPTH, NO_FLOW};
use crate::mesh::SphereMesh;
use crate::progress::{Ctx, StageResult};

const NONE: usize = usize::MAX;

/// Least height (m) of a closed lake above its highest covered cell, where the next cell is
/// level with it.
pub(super) const MIN_CLOSED_DEPTH: f64 = 0.01;

/// A closed depression and the water reaching it.
pub(super) struct ClosedBasin<'a> {
    pub mesh: &'a SphereMesh,
    /// Neighbour distances (m), aligned with `mesh.nbr`.
    pub nd: &'a [f64],
    pub h: &'a [f64],
    pub members: &'a [u32],
    /// Spill level of the whole depression (m).
    pub rim: f64,
    /// Water entering the depression at each cell (m³/s): runoff plus rivers from outside.
    pub entering: &'a [f64],
    /// Extra water loss when a cell becomes lake surface (m³/s).
    pub loss: &'a [f64],
}

/// The lake of one low (or of several lows merged above their sills).
pub(super) struct LowLake {
    pub cells: Vec<u32>,
    /// Share of each cell under water.
    pub wet: Vec<f64>,
    pub level: f64,
    /// Deepest bed cell.
    pub pit: usize,
    /// Cells below the low's own rim, and that rim's height (m).
    pub members: Vec<u32>,
    pub rim: f64,
    /// Sill the low overflows through, and the cell all its water leaves for the sill from;
    /// `NO_FLOW` for a closed lake.
    pub outlet: u32,
    pub exit: u32,
    pub inflow: f64,
    pub outflow: f64,
}

/// A low (no children) or the union of the lows that meet at a sill.
struct Node {
    parent: usize,
    children: Vec<usize>,
    /// Per child, the neighbour of the sill through which water enters it.
    entries: Vec<usize>,
    /// Child the sill cell drains to by itself.
    natural: usize,
    /// Rank of the pit (low) or of the sill cell (union).
    anchor: usize,
    /// Lowest rank inside.
    pit: usize,
    /// Cells added above the children as (rank, level that floods them), in flooding order.
    cells: Vec<(usize, f64)>,
    /// Too shallow for a lake: its cells belong to the node it drains into.
    absorbed: bool,
}

struct Tree<'a> {
    basin: &'a ClosedBasin<'a>,
    /// Member cells by (height, id).
    order: Vec<u32>,
    nodes: Vec<Node>,
    /// Receiver of each rank (`NONE` for pits).
    down: Vec<usize>,
}

/// Node now holding the component that `node` was built as.
fn holder(held_by: &mut [usize], node: usize) -> usize {
    let mut top = node;
    while held_by[top] != top {
        top = held_by[top];
    }
    let mut cur = node;
    while held_by[cur] != top {
        cur = std::mem::replace(&mut held_by[cur], top);
    }
    top
}

impl<'a> Tree<'a> {
    /// `rank_of` maps member cells to ranks and every other cell to `NO_FLOW`.
    fn build(basin: &'a ClosedBasin<'a>, order: Vec<u32>, rank_of: &[u32]) -> Self {
        let (mesh, h) = (basin.mesh, basin.h);
        let m = order.len();
        let mut nodes: Vec<Node> = Vec::new();
        let mut held_by: Vec<usize> = Vec::new();
        let mut node_of = vec![NONE; m];
        let mut down = vec![NONE; m];
        // Water surface that routing descends on: the bed, raised in lows without a lake.
        let mut surface: Vec<f64> = order.iter().map(|&c| h[c as usize]).collect();
        let mut near: Vec<(usize, usize)> = Vec::new();
        for r in 0..m {
            let c = order[r] as usize;
            near.clear();
            for &j in mesh.neighbors(c) {
                let q = rank_of[j as usize] as usize;
                if q < r {
                    near.push((q, holder(&mut held_by, node_of[q])));
                }
            }
            let mut meeting: Vec<usize> = near.iter().map(|&(_, k)| k).collect();
            meeting.sort_unstable_by_key(|&k| nodes[k].pit);
            meeting.dedup();
            let mut shallow = Vec::new();
            for i in (1..meeting.len()).rev() {
                let bed = h[order[nodes[meeting[i]].pit] as usize];
                if h[c] - bed < MIN_LAKE_DEPTH {
                    shallow.push(meeting.remove(i));
                }
            }
            let entry = |k: Option<usize>| {
                let height = |j: usize| {
                    near.iter()
                        .find(|&&(q, of)| {
                            order[q] as usize == j
                                && k.map_or_else(|| meeting.contains(&of), |k| k == of)
                        })
                        .map_or(f64::INFINITY, |&(q, _)| surface[q])
                };
                let j = flow::steepest_neighbor(mesh, basin.nd, c, h[c], height)?;
                Some(rank_of[j as usize] as usize)
            };
            // Level neighbours only: the lowest rank leads down.
            let lowest = |k: Option<usize>| {
                near.iter()
                    .filter(|&&(_, of)| k.map_or_else(|| meeting.contains(&of), |k| k == of))
                    .map(|&(q, _)| q)
                    .min()
                    .expect("component touches the cell")
            };
            let id = if meeting.len() == 1 {
                down[r] = entry(None).unwrap_or_else(|| lowest(None));
                meeting[0]
            } else {
                let mut node = Node {
                    parent: NONE,
                    children: meeting.clone(),
                    entries: Vec::new(),
                    natural: 0,
                    anchor: r,
                    pit: r,
                    cells: Vec::new(),
                    absorbed: false,
                };
                if !meeting.is_empty() {
                    node.pit = nodes[meeting[0]].pit;
                    node.entries = meeting
                        .iter()
                        .map(|&k| entry(Some(k)).unwrap_or_else(|| lowest(Some(k))))
                        .collect();
                    let first = entry(None).unwrap_or_else(|| lowest(None));
                    node.natural = node.entries.iter().position(|&e| e == first).unwrap_or(0);
                    down[r] = node.entries[node.natural];
                }
                let id = nodes.len();
                for &k in &meeting {
                    nodes[k].parent = id;
                    held_by[k] = id;
                }
                nodes.push(node);
                held_by.push(id);
                id
            };
            node_of[r] = id;
            nodes[id].cells.push((r, h[c]));
            // Lows without a lake fill to this cell and drain over it.
            let mut i = 0;
            let mut reached = vec![r];
            while i < reached.len() {
                let q = reached[i];
                i += 1;
                for &j in mesh.neighbors(order[q] as usize) {
                    let t = rank_of[j as usize] as usize;
                    if t < r && shallow.contains(&node_of[t]) {
                        node_of[t] = id;
                        down[t] = q;
                        surface[t] = h[c];
                        nodes[id].cells.push((t, h[c]));
                        reached.push(t);
                    }
                }
            }
            for k in shallow {
                held_by[k] = id;
                nodes[k].absorbed = true;
            }
        }
        Self {
            basin,
            order,
            nodes,
            down,
        }
    }

    fn rim(&self, node: usize) -> f64 {
        match self.nodes[node].parent {
            NONE => self.basin.rim,
            p => self.height(self.nodes[p].anchor),
        }
    }

    fn height(&self, rank: usize) -> f64 {
        self.basin.h[self.order[rank] as usize]
    }

    /// Whether `node` is a union whose rim is level with its sill: its lows only meet at
    /// the brim, over ground that stays dry.
    fn level_sill(&self, node: usize) -> bool {
        !self.nodes[node].children.is_empty()
            && self.height(self.nodes[node].anchor) >= self.rim(node)
    }

    /// The nodes of the subtree of `node`, children before parents.
    fn subtree(&self, node: usize) -> Vec<usize> {
        let mut all = vec![node];
        let mut i = 0;
        while i < all.len() {
            all.extend(&self.nodes[all[i]].children);
            i += 1;
        }
        all.reverse();
        all
    }

    /// Cells of `node` that its full lake covers, in flooding order.
    fn covered(&self, node: usize) -> Vec<(usize, f64)> {
        let rim = self.rim(node);
        self.subtree(node)
            .iter()
            .flat_map(|&k| &self.nodes[k].cells)
            .copied()
            .filter(|&(r, _)| self.height(r) < rim)
            .collect()
    }

    fn loss(&self, rank: usize) -> f64 {
        self.basin.loss[self.order[rank] as usize]
    }

    /// Water (m³/s) landing at each node: at its pit, or on its sill cell.
    fn landing(&self) -> (Vec<f64>, Vec<usize>) {
        let m = self.order.len();
        let mut lands_at = vec![NONE; m];
        for (k, node) in self.nodes.iter().enumerate() {
            if !node.absorbed {
                lands_at[node.anchor] = k;
            }
        }
        let mut path = Vec::new();
        for r in 0..m {
            let mut cur = r;
            while lands_at[cur] == NONE {
                path.push(cur);
                cur = self.down[cur];
            }
            let k = lands_at[cur];
            for q in path.drain(..) {
                lands_at[q] = k;
            }
        }
        let mut water = vec![0.0; self.nodes.len()];
        for (r, &k) in lands_at.iter().enumerate() {
            water[k] += self.basin.entering[self.order[r] as usize];
        }
        (water, lands_at)
    }

    /// Steady state from empty lows: which nodes hold a single lake, the water reaching
    /// each node, and the child every remaining sill drains to.
    fn balance(&self, ctx: &Ctx) -> StageResult<Balance> {
        let count = self.nodes.len();
        let (mut gathered, lands_at) = self.landing();
        let mut single: Vec<bool> = self.nodes.iter().map(|k| k.children.is_empty()).collect();
        // Topmost single node above each node: the lake that water landing there joins.
        let mut lake_of: Vec<usize> = (0..count).collect();
        // Loss of all cells of a node, and of those its full lake covers.
        let own_loss = |k: usize, below: f64| -> f64 {
            let cells = self.nodes[k].cells.iter();
            cells
                .filter(|&&(r, _)| self.height(r) < below)
                .map(|&(r, _)| self.loss(r))
                .sum()
        };
        let mut whole: Vec<f64> = (0..count).map(|k| own_loss(k, f64::INFINITY)).collect();
        let mut capacity: Vec<f64> = (0..count).map(|k| own_loss(k, self.rim(k))).collect();
        // Parents before children: a low receives water only from the sills above it.
        let mut split: Vec<usize> = (0..count).rev().filter(|&k| !single[k]).collect();
        loop {
            ctx.check()?;
            let mut water = gathered.clone();
            let mut surplus = vec![f64::NEG_INFINITY; count];
            let mut target = vec![NONE; count];
            let mut merged = false;
            for &k in &split {
                let node = &self.nodes[k];
                let mut spilling = water[k];
                for &child in &node.children {
                    if single[child] {
                        surplus[child] = water[child] - capacity[child];
                        spilling += surplus[child].max(0.0);
                    }
                }
                let holds = |&i: &usize| surplus[node.children[i]] < -spilling;
                match std::iter::once(node.natural)
                    .chain(0..node.children.len())
                    .find(holds)
                {
                    Some(i) => {
                        target[k] = i;
                        water[holder(&mut lake_of, lands_at[node.entries[i]])] += spilling;
                    }
                    None => {
                        single[k] = true;
                        merged = true;
                    }
                }
            }
            if !merged {
                return Ok(Balance {
                    single,
                    capacity,
                    water,
                    surplus,
                    target,
                });
            }
            for &k in split.iter().filter(|&&k| single[k]) {
                for &child in &self.nodes[k].children {
                    lake_of[child] = k;
                    gathered[k] += gathered[child];
                    whole[k] += whole[child];
                    capacity[k] += if self.level_sill(k) {
                        capacity[child]
                    } else {
                        whole[child]
                    };
                }
            }
            split.retain(|&k| !single[k]);
        }
    }

    /// Surface level, cells and wet share of each cell of the closed lake that evaporates
    /// `inflow`. The mesh gives every lake whole cells, of which the inflow may support
    /// only a part.
    fn closed_lake(&self, node: usize, inflow: f64) -> (f64, Vec<usize>, Vec<f64>) {
        let rim = self.rim(node);
        let covered = self.covered(node);
        let below_sill = covered.len()
            - self.nodes[node]
                .cells
                .iter()
                .filter(|&&(r, _)| self.height(r) < rim)
                .count();
        let mut left = inflow;
        let mut wet = Vec::new();
        for &(r, _) in &covered {
            if wet.len() > below_sill && left <= 0.0 {
                break;
            }
            let loss = self.loss(r);
            if loss > left {
                wet.push((left / loss).max(0.0));
                left = 0.0;
            } else {
                wet.push(1.0);
                left -= loss;
            }
        }
        let last = covered[wet.len() - 1].1;
        let next = covered.get(wet.len()).map_or(rim, |&(_, key)| key);
        let level = if self.level_sill(node) {
            rim
        } else {
            (0.5 * (last + next)).max(last + MIN_CLOSED_DEPTH).min(rim)
        };
        let cells = covered[..wet.len()].iter().map(|&(r, _)| r).collect();
        (level, cells, wet)
    }
}

struct Balance {
    /// Whether the node's lows hold one lake (always true for a single low).
    single: Vec<bool>,
    /// Water (m³/s) lost by the full lake of each single node.
    capacity: Vec<f64>,
    /// Water reaching the lake of each single node and the sill of every other, spills
    /// included.
    water: Vec<f64>,
    /// Inflow minus `capacity` of each single node below a sill.
    surplus: Vec<f64>,
    /// Child each other node's sill drains to.
    target: Vec<usize>,
}

/// Finds the lakes of a closed depression, deepest low first, and routes its cells in
/// `rcv`: down to the lake of their low, and through the sill where a low overflows.
/// `rank_of` is scratch space, all `NO_FLOW` before and after (unless canceled).
pub(super) fn settle(
    basin: &ClosedBasin<'_>,
    rank_of: &mut [u32],
    rcv: &mut [u32],
    marks: &mut Marks,
    ctx: &Ctx,
) -> StageResult<Vec<LowLake>> {
    let (mesh, h) = (basin.mesh, basin.h);
    let mut order = basin.members.to_vec();
    order.sort_unstable_by(|&a, &b| h[a as usize].total_cmp(&h[b as usize]).then(a.cmp(&b)));
    for (r, &c) in order.iter().enumerate() {
        rank_of[c as usize] = r as u32;
    }
    let tree = Tree::build(basin, order, rank_of);
    let balance = tree.balance(ctx)?;
    let cell = |r: usize| tree.order[r];
    for (r, &d) in tree.down.iter().enumerate() {
        rcv[cell(r) as usize] = if d == NONE { NO_FLOW } else { cell(d) };
    }
    for (k, node) in tree.nodes.iter().enumerate() {
        if balance.target[k] != NONE {
            rcv[cell(node.anchor) as usize] = cell(node.entries[balance.target[k]]);
        }
    }

    let mut holders: Vec<usize> = (0..tree.nodes.len())
        .filter(|&k| {
            let p = tree.nodes[k].parent;
            !tree.nodes[k].absorbed && balance.single[k] && (p == NONE || !balance.single[p])
        })
        .collect();
    holders.sort_unstable_by_key(|&k| tree.nodes[k].pit);
    let mut holds = vec![NONE; tree.order.len()];
    let mut lakes = Vec::with_capacity(holders.len());
    for k in holders {
        let subtree = tree.subtree(k);
        let inflow = balance.water[k];
        let pit = cell(tree.nodes[k].pit);
        let covered: Vec<usize> = tree.covered(k).iter().map(|&(r, _)| r).collect();
        let members: Vec<u32> = covered.iter().map(|&r| cell(r)).collect();
        let rim = tree.rim(k);
        let inside =
            |c: usize, holds: &[usize]| rank_of[c] != NO_FLOW && holds[rank_of[c] as usize] == k;
        let spills = balance.surplus[k] >= 0.0;
        // Ground level with the rim is dry but may lie between the lake and its sill, or
        // between the lows of a level union.
        if spills || tree.level_sill(k) {
            for &(r, _) in subtree.iter().flat_map(|&s| &tree.nodes[s].cells) {
                holds[r] = k;
            }
        }
        let lake = if spills {
            let above = &tree.nodes[tree.nodes[k].parent];
            let outlet = cell(above.anchor);
            let side = above.children.iter().position(|&i| i == k);
            let exit = cell(above.entries[side.expect("child of its parent")]);
            rcv[exit as usize] = outlet;
            bfs_tree(mesh, &[exit], |c| inside(c, &holds), rcv, marks);
            LowLake {
                cells: members.clone(),
                wet: vec![1.0; members.len()],
                level: rim,
                pit: pit as usize,
                members,
                rim,
                outlet,
                exit,
                inflow,
                outflow: (inflow - balance.capacity[k]).max(0.0),
            }
        } else {
            let (level, ranks, wet) = tree.closed_lake(k, inflow);
            for &r in &ranks {
                holds[r] = k;
            }
            rcv[pit as usize] = NO_FLOW;
            bfs_tree(mesh, &[pit], |c| inside(c, &holds), rcv, marks);
            LowLake {
                cells: ranks.iter().map(|&r| cell(r)).collect(),
                wet,
                level,
                pit: pit as usize,
                members,
                rim,
                outlet: NO_FLOW,
                exit: NO_FLOW,
                inflow,
                outflow: 0.0,
            }
        };
        lakes.push(lake);
    }
    for &c in &tree.order {
        rank_of[c as usize] = NO_FLOW;
    }
    Ok(lakes)
}
