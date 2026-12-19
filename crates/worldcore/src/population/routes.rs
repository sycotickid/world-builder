//! Routes (SPEC §6.10 Medium+): least-cost land paths (A* on the mesh; slope, river
//! crossings, terrain; cheaper along river valleys, coastal plains and alluvial lowlands) in
//! two levels: local relative-neighbourhood networks inside each settlement cluster, and
//! trunk routes between cluster hubs; plus sea lanes between port hubs and port towns.
//! Traffic follows a gravity model; heavily used links become roads and trade routes. Routes
//! whose endpoint was abandoned are kept as abandoned routes.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use rayon::prelude::*;

use crate::config::PopulationDetail;
use crate::math;
use crate::rng::Key;
use crate::world::World;

use super::capacity::Env;
use super::spread::sea_cap_km;
use super::{Route, RouteKind, Settlement, SettlementTier, latlon};

const MAX_EXPANSIONS: usize = 60_000;

#[derive(Clone, Copy, PartialEq)]
struct Node {
    f: f32,
    cell: u32,
}
impl Eq for Node {}
impl Ord for Node {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.total_cmp(&self.f).then_with(|| o.cell.cmp(&self.cell))
    }
}
impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Cost (km-equivalent) of a land step `a → b` (edge index `e` in the CSR of `a`).
fn land_cost(world: &World, env: &Env, a: usize, b: usize, e: usize) -> f32 {
    let d = env.edge_km[e].max(1.0);
    let ea = world.elevation[a].max(0.0);
    let eb = world.elevation[b].max(0.0);
    let grade = (eb - ea).abs() / (d * 1000.0);
    let mut f = 1.0 + 40.0 * grade + if eb > 2500.0 { 1.0 } else { 0.0 };
    if env.npp[b] > 1800.0 && env.precip[b] > 1800.0 {
        f += 0.6;
    }
    if env.arid[b] < 0.1 && !env.oasis[b] {
        f += 0.4;
    }
    if env.water.lake[b] {
        f += 3.0;
    }
    let w = &env.water;
    let along = w.flow_to[a] == b as u32 || w.flow_to[b] == a as u32;
    let crossing = if w.river[b] && !along {
        10.0 + 40.0 * math::smoothstep(100.0, 5000.0, f64::from(w.discharge[b])) as f32
    } else {
        0.0
    };
    // Valley floors and coastal plains are the natural corridors.
    let corridor = if w.river[a] && w.river[b] && along {
        0.6
    } else if env.coastal[a] && env.coastal[b] {
        0.75
    } else if env.alluvial[b] > 0.3 {
        0.85
    } else {
        1.0
    };
    d * f * corridor + crossing
}

fn astar(world: &World, env: &Env, from: usize, to: usize, sea: bool) -> Option<(Vec<u32>, f32)> {
    let mesh = &*world.mesh;
    let r = env.radius_km as f32;
    let goal_p = mesh.points[to];
    let h = |c: usize| (math::angle(mesh.points[c], goal_p) as f32) * r;
    let mut g: HashMap<u32, (f32, u32)> = HashMap::new();
    let mut heap = BinaryHeap::new();
    g.insert(from as u32, (0.0, u32::MAX));
    heap.push(Node {
        f: h(from),
        cell: from as u32,
    });
    let mut expansions = 0;
    while let Some(Node { f, cell }) = heap.pop() {
        let c = cell as usize;
        let gc = g[&cell].0;
        if f > gc + h(c) + 1e-3 {
            continue;
        }
        if c == to {
            let mut path = vec![cell];
            let mut cur = cell;
            while let Some(&(_, p)) = g.get(&cur) {
                if p == u32::MAX {
                    break;
                }
                path.push(p);
                cur = p;
            }
            path.reverse();
            return Some((path, gc));
        }
        expansions += 1;
        if expansions > MAX_EXPANSIONS {
            return None;
        }
        let o = mesh.off[c] as usize;
        for (k, &j) in mesh.neighbors(c).iter().enumerate() {
            let ju = j as usize;
            let cost = if sea {
                // Sea lanes run over water; only the endpoints are land.
                if world.is_land(ju) && ju != to {
                    continue;
                }
                env.edge_km[o + k]
            } else {
                if !world.is_land(ju) {
                    continue;
                }
                land_cost(world, env, c, ju, o + k)
            };
            let ng = gc + cost;
            if g.get(&j).is_none_or(|&(old, _)| ng < old) {
                g.insert(j, (ng, cell));
                heap.push(Node {
                    f: ng + h(ju),
                    cell: j,
                });
            }
        }
    }
    None
}

/// Relative-neighbourhood graph over `nodes` (indices into `pts`), restricted to pairs within
/// `max_km` that satisfy `ok`. Witnesses come from each endpoint's 10 nearest candidates.
fn rng_edges(
    world: &World,
    env: &Env,
    cells: &[u32],
    nodes: &[usize],
    max_km: f32,
    ok: impl Fn(usize, usize) -> bool,
) -> Vec<(usize, usize)> {
    let mesh = &*world.mesh;
    let r = env.radius_km as f32;
    let d = |a: usize, b: usize| mesh.dist(cells[a] as usize, cells[b] as usize) as f32 * r;
    let near: Vec<Vec<(f32, usize)>> = nodes
        .par_iter()
        .map(|&a| {
            let mut v: Vec<(f32, usize)> = nodes
                .iter()
                .filter(|&&b| b != a)
                .map(|&b| (d(a, b), b))
                .filter(|x| x.0 <= max_km)
                .collect();
            v.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            v.truncate(10);
            v
        })
        .collect();
    let mut idx = HashMap::new();
    for (i, &a) in nodes.iter().enumerate() {
        idx.insert(a, i);
    }
    let mut out = Vec::new();
    for (i, &a) in nodes.iter().enumerate() {
        for &(dab, b) in &near[i] {
            if b <= a || !ok(a, b) {
                continue;
            }
            let j = idx[&b];
            let blocked = near[i]
                .iter()
                .chain(near[j].iter())
                .any(|&(_, c)| c != a && c != b && d(a, c).max(d(b, c)) < dab);
            if !blocked {
                out.push((a, b));
            }
        }
    }
    out
}

fn interval(s: &Settlement) -> (f32, f32) {
    (s.founded_kyr_bp, s.abandoned_kyr_bp.unwrap_or(0.0))
}

pub fn build(
    world: &World,
    env: &Env,
    settlements: &[Settlement],
    _key: Key,
    tier: PopulationDetail,
) -> Vec<Route> {
    let ns = settlements.len();
    if ns < 2 {
        return Vec::new();
    }
    let cells: Vec<u32> = settlements.iter().map(|s| s.cell).collect();
    let scale = (env.radius_km / 6371.0) as f32;
    let lm = |i: usize| env.landmass[cells[i] as usize];
    // Pairs need overlapping lifetimes.
    let overlap = |a: usize, b: usize| {
        let (fa, ea) = interval(&settlements[a]);
        let (fb, eb) = interval(&settlements[b]);
        fa.min(fb) > ea.max(eb)
    };
    // Two levels: local networks inside each settlement cluster (relative-neighbourhood
    // graph of its members), and trunk routes between cluster hubs (the largest place of
    // each cluster). Clusters are linked to each other, not every village to every village,
    // so the network follows the settled cores and the valleys and coasts between them.
    let cluster = super::settlements::clusters(world, env, settlements);
    let peak_size = |s: &Settlement| s.size_history.iter().copied().fold(s.population, f32::max);
    let nclus = cluster.iter().map(|&c| c as usize + 1).max().unwrap_or(0);
    let mut hub: Vec<Option<usize>> = vec![None; nclus];
    for i in 0..ns {
        let k = cluster[i] as usize;
        let better = hub[k].is_none_or(|h| {
            let (si, sh) = (&settlements[i], &settlements[h]);
            (!si.ruin, peak_size(si)) > (!sh.ruin, peak_size(sh))
        });
        if better {
            hub[k] = Some(i);
        }
    }
    let is_hub: Vec<bool> = (0..ns)
        .map(|i| hub[cluster[i] as usize] == Some(i))
        .collect();
    let all: Vec<usize> = (0..ns).collect();
    let link = super::settlements::cluster_link_km(env);
    let mut land_pairs = rng_edges(world, env, &cells, &all, link * 1.6, |a, b| {
        cluster[a] == cluster[b] && overlap(a, b)
    });
    let hubs: Vec<usize> = (0..ns).filter(|&i| is_hub[i]).collect();
    land_pairs.extend(rng_edges(
        world,
        env,
        &cells,
        &hubs,
        1500.0 * scale,
        |a, b| lm(a) == lm(b) && overlap(a, b),
    ));
    let land_paths: Vec<Option<(Vec<u32>, f32)>> = land_pairs
        .par_iter()
        .map(|&(a, b)| astar(world, env, cells[a] as usize, cells[b] as usize, false))
        .collect();

    let mut routes: Vec<(usize, usize, RouteKind, Vec<u32>)> = Vec::new();
    let mut linked = vec![false; ns];
    for (&(a, b), p) in land_pairs.iter().zip(land_paths) {
        if let Some((path, _)) = p {
            linked[a] = true;
            linked[b] = true;
            routes.push((a, b, RouteKind::Track, path));
        }
    }
    // Sea lanes between ports on different landmasses (or unlinked ports).
    let cap = sea_cap_km(world.config.population.tech_mobility) * 1.5;
    if cap > 0.0 {
        let ports: Vec<usize> = (0..ns)
            .filter(|&i| {
                let s = &settlements[i];
                s.port && (is_hub[i] || s.tier != SettlementTier::Village)
            })
            .collect();
        let sea_pairs = rng_edges(
            world,
            env,
            &cells,
            &ports,
            cap.max(300.0 * scale),
            |a, b| (lm(a) != lm(b) || !linked[a] || !linked[b]) && overlap(a, b),
        );
        let sea_paths: Vec<Option<(Vec<u32>, f32)>> = sea_pairs
            .par_iter()
            .map(|&(a, b)| astar(world, env, cells[a] as usize, cells[b] as usize, true))
            .collect();
        for (&(a, b), p) in sea_pairs.iter().zip(sea_paths) {
            if let Some((path, _)) = p {
                routes.push((a, b, RouteKind::SeaLane, path));
            }
        }
    }

    let mesh = &*world.mesh;
    let r = env.radius_km as f32;
    let mut out: Vec<Route> = routes
        .into_iter()
        .enumerate()
        .map(|(id, (a, b, kind, cells_path))| {
            let length_km: f32 = cells_path
                .windows(2)
                .map(|w| mesh.dist(w[0] as usize, w[1] as usize) as f32 * r)
                .sum();
            let (sa, sb) = (&settlements[a], &settlements[b]);
            let (fa, ea) = interval(sa);
            let (fb, eb) = interval(sb);
            let from = fa.min(fb);
            let to = ea.max(eb);
            let abandoned = to > 0.0;
            let traffic = peak_size(sa) * peak_size(sb) / crate::math::sq(length_km.max(50.0));
            let traffic_history = if tier == PopulationDetail::Extreme {
                sa.size_history
                    .iter()
                    .zip(&sb.size_history)
                    .map(|(x, y)| x * y / crate::math::sq(length_km.max(50.0)))
                    .collect()
            } else {
                Vec::new()
            };
            Route {
                id: id as u32,
                a: sa.id,
                b: sb.id,
                kind,
                path: cells_path
                    .iter()
                    .map(|&c| latlon(world, c as usize))
                    .collect(),
                cells: cells_path,
                length_km,
                traffic,
                active_from_kyr_bp: from,
                active_to_kyr_bp: abandoned.then_some(to),
                abandoned,
                traffic_history,
            }
        })
        .collect();
    // Classify land routes by traffic quantile.
    let mut tr: Vec<f32> = out
        .iter()
        .filter(|r| r.kind != RouteKind::SeaLane)
        .map(|r| r.traffic)
        .collect();
    tr.sort_by(|a, b| b.total_cmp(a));
    if !tr.is_empty() {
        let q15 = tr[(tr.len() as f32 * 0.15) as usize];
        let q50 = tr[(tr.len() as f32 * 0.5) as usize];
        for route in out.iter_mut().filter(|r| r.kind != RouteKind::SeaLane) {
            let major = |i: u32| settlements[i as usize].tier != SettlementTier::Village;
            route.kind = if route.traffic > q15 {
                RouteKind::TradeRoute
            } else if route.traffic > q50 || (major(route.a) && major(route.b)) {
                RouteKind::Road
            } else {
                RouteKind::Track
            };
        }
    }
    out
}
