//! Settlements (SPEC §6.10 Medium+): central-place siting over the simulated density. Sites
//! are taken best-first by peak density × site bonus^1.5 (confluences, river mouths,
//! sheltered bays, passes, oases, rivers, coasts). Each cell expects a number of sites
//! proportional to its *people* (not its area), and each site needs a clear radius that
//! shrinks as √(1/density): dense river and coast cores fill with closely spaced towns,
//! thinly settled land gets a few scattered villages, and large gaps remain between
//! clusters. Sizes follow Zipf rank-size by catchment with a primate city per settlement
//! cluster; tiers are city/town/village. Occupation timelines (founding, abandonment → ruins)
//! are read off the density snapshots, plus colony lineages.

use std::collections::VecDeque;

use crate::config::PopulationDetail;
use crate::math;
use crate::rng::Key;
use crate::world::World;

use super::capacity::Env;
use super::spread::SimRecord;
use super::{Settlement, SettlementTier, SiteKind, dequantize, latlon};

/// Density (people/km²) a site needs to count as an occupied settlement.
pub const OCCUPIED: f32 = 1.0;
/// One settlement per `PEOPLE_PER_SITE_DENSITY × SITE_AREA_KM2` people (≈ 1.2 M): the
/// expected number of sites in a cell is its population over that, times site quality.
const PEOPLE_PER_SITE_DENSITY: f32 = 400.0;
const SITE_AREA_KM2: f32 = 3000.0;

fn site_kinds(env: &Env, c: usize) -> Vec<SiteKind> {
    let w = &env.water;
    let mut v = Vec::new();
    if w.river[c] && w.river_inflows[c] >= 2 {
        v.push(SiteKind::Confluence);
    }
    if w.mouth[c] {
        v.push(SiteKind::RiverMouth);
    }
    if env.bay[c] {
        v.push(SiteKind::Bay);
    }
    if env.pass[c] {
        v.push(SiteKind::Pass);
    }
    if env.oasis[c] {
        v.push(SiteKind::Oasis);
    }
    if w.river[c] {
        v.push(SiteKind::River);
    }
    if env.coastal[c] {
        v.push(SiteKind::Coast);
    }
    v
}

/// People in the cell and its 1-ring at density field `d`.
fn catchment(world: &World, env: &Env, c: usize, d: impl Fn(usize) -> f32) -> f32 {
    let mut s = d(c) * env.area_km2[c];
    for &j in world.mesh.neighbors(c) {
        s += d(j as usize) * env.area_km2[j as usize];
    }
    s
}

pub fn place(
    world: &World,
    env: &Env,
    rec: &SimRecord,
    key: Key,
    tier: PopulationDetail,
) -> Vec<Settlement> {
    let mesh = &*world.mesh;
    let n = mesh.len();
    let key = key.derive("settlements");
    // Central-place siting. Sites are taken best-first (peak density × site bonus^1.5); each
    // needs a clear radius that shrinks with local density (√(D_ref / d), so the number of
    // settlements per area follows the population, not the land area) and is accepted with a
    // probability that falls with density. Dense river/coast cores fill with closely spaced
    // towns; thinly settled land gets a few scattered villages, and large gaps remain.
    let scale = (env.radius_km / 6371.0) as f32;
    let spacing = env.spacing_km as f32;
    let peak = |c: usize| rec.peak[c].max(rec.density[c]);
    let mut cand: Vec<u32> = (0..n as u32)
        .filter(|&c| world.is_land(c as usize) && peak(c as usize) >= OCCUPIED)
        .collect();
    let score = |c: usize| {
        let b = env.site_bonus(c);
        peak(c) * b * b.sqrt()
    };
    cand.sort_by(|&a, &b| {
        score(b as usize)
            .total_cmp(&score(a as usize))
            .then(a.cmp(&b))
    });
    let r_min = (1.6 * spacing).max(40.0 * scale);
    let r_max = (900.0 * scale).max(3.0 * r_min);
    let radius =
        |c: usize| (r_min * (PEOPLE_PER_SITE_DENSITY / peak(c)).sqrt()).clamp(r_min, r_max);
    let cap = (cand.len() / 12).clamp(30, 1500);

    // Distance (km) to the nearest placed site, updated by a bounded flood from each site.
    let mut near = vec![f32::INFINITY; n];
    let mut sites: Vec<u32> = Vec::new();
    let mut queue = VecDeque::new();
    let mut place_site = |c: usize, near: &mut Vec<f32>, sites: &mut Vec<u32>| {
        sites.push(c as u32);
        near[c] = 0.0;
        queue.clear();
        queue.push_back(c);
        while let Some(x) = queue.pop_front() {
            for &j in mesh.neighbors(x) {
                let j = j as usize;
                let d = mesh.dist(c, j) as f32 * env.radius_km as f32;
                if d < near[j] && d <= r_max {
                    near[j] = d;
                    queue.push_back(j);
                }
            }
        }
    };
    for &c in &cand {
        if sites.len() >= cap {
            break;
        }
        let cu = c as usize;
        if near[cu] < radius(cu) {
            continue;
        }
        // Expected sites in this cell ∝ its people (× site quality), not its area.
        let lambda = peak(cu) * env.area_km2[cu] / (PEOPLE_PER_SITE_DENSITY * SITE_AREA_KM2)
            * env.site_bonus(cu)
            / 1.5;
        let p = lambda.min(1.0);
        if key.unit(u64::from(c), 0, 0) >= f64::from(p) {
            continue;
        }
        place_site(cu, &mut near, &mut sites);
    }
    // Small or thinly settled worlds still get a minimum of sites.
    if sites.len() < 30 {
        for &c in &cand {
            if sites.len() >= 30 {
                break;
            }
            let cu = c as usize;
            if near[cu] >= r_min {
                place_site(cu, &mut near, &mut sites);
            }
        }
    }

    // Occupation timelines from snapshots (oldest first).
    let snaps = &rec.snapshots;
    let ns = snaps.len();
    let mut out: Vec<Settlement> = Vec::new();
    for &c in &sites {
        let cu = c as usize;
        let occ: Vec<bool> = snaps
            .iter()
            .map(|(_, q)| dequantize(q[cu]) >= OCCUPIED)
            .collect();
        let Some(first) = occ.iter().position(|&o| o) else {
            continue;
        };
        let mut spans: Vec<[f32; 2]> = Vec::new();
        let mut i = first;
        while i < ns {
            if occ[i] {
                let s = i;
                while i < ns && occ[i] {
                    i += 1;
                }
                let end = if i >= ns {
                    0.0
                } else {
                    (snaps[i - 1].0 + snaps[i].0) * 0.5
                };
                spans.push([snaps[s].0, end]);
            } else {
                i += 1;
            }
        }
        let living = occ[ns - 1];
        let ll = latlon(world, cu);
        let sk = site_kinds(env, cu);
        out.push(Settlement {
            id: 0,
            cell: c,
            lat: ll[0],
            lon: ll[1],
            tier: SettlementTier::Village,
            population: 0.0,
            rank: 0,
            port: false,
            site: sk,
            name: String::new(),
            culture: u16::MAX,
            region: u16::MAX,
            founded_kyr_bp: spans[0][0],
            abandoned_kyr_bp: if living {
                None
            } else {
                Some(spans[spans.len() - 1][1])
            },
            ruin: !living,
            occupied: spans,
            colony_of: None,
            size_history: Vec::new(),
            names_by_era: Vec::new(),
        });
    }
    // Stable order: by founding time (oldest first), then cell.
    out.sort_by(|a, b| {
        b.founded_kyr_bp
            .total_cmp(&a.founded_kyr_bp)
            .then(a.cell.cmp(&b.cell))
    });
    for (i, s) in out.iter_mut().enumerate() {
        s.id = i as u32;
    }

    // Rank-size: Zipf by present catchment, then primacy (the leading place of each
    // settlement cluster draws on its whole hinterland), then final ranks and tiers.
    let cluster = clusters(world, env, &out);
    let mut living: Vec<(f32, usize)> = out
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.ruin)
        .map(|(i, s)| {
            (
                catchment(world, env, s.cell as usize, |j| rec.density[j]),
                i,
            )
        })
        .collect();
    living.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let nl = living.len();
    let p1 = living.first().map_or(0.0, |x| 0.3 * x.0);
    let mut primate = vec![false; cluster.iter().map(|&c| c as usize + 1).max().unwrap_or(0)];
    let mut sized: Vec<(f32, usize)> = living
        .iter()
        .enumerate()
        .map(|(r, &(catch, i))| {
            let mut size = (p1 / (r + 1) as f32).min(catch * 0.8).max(50.0);
            let k = cluster[i] as usize;
            if !primate[k] {
                primate[k] = true;
                size *= 1.6;
            }
            (size, i)
        })
        .collect();
    sized.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let n_city = ((nl as f32 * 0.03).ceil() as usize).max(1);
    let n_town = ((nl as f32 * 0.2).ceil() as usize).max(2);
    for (r, &(size, i)) in sized.iter().enumerate() {
        let rank = r + 1;
        let s = &mut out[i];
        s.rank = rank as u32;
        s.population = size;
        s.tier = if rank <= n_city {
            SettlementTier::City
        } else if rank <= n_town {
            SettlementTier::Town
        } else {
            SettlementTier::Village
        };
    }
    for s in &mut out {
        let c = s.cell as usize;
        s.port = env.coastal[c]
            && (s.tier != SettlementTier::Village
                || s.site.contains(&SiteKind::Bay)
                || s.site.contains(&SiteKind::RiverMouth));
        // Size history at each snapshot, relative to the catchment in the last (present)
        // snapshot: snapshots are log-quantised and saturate at 1000/km², so comparing with
        // them (not the exact density) keeps the present entry equal to the population.
        let catch_now = snaps.last().map_or_else(
            || catchment(world, env, c, |j| rec.density[j]),
            |(_, q)| catchment(world, env, c, |j| dequantize(q[j])),
        );
        let catch_now = catch_now.max(1.0);
        let ratio = if s.ruin {
            0.05
        } else {
            s.population / catch_now
        };
        // Urban share grows with the hinterland (superlinear urban scaling): a city's size
        // falls with the square of its catchment's, so cities of millions belong to the last
        // few kyr and early farming towns stay at thousands.
        s.size_history = snaps
            .iter()
            .map(|(_, q)| {
                if dequantize(q[c]) >= OCCUPIED {
                    let catch = catchment(world, env, c, |j| dequantize(q[j]));
                    let share = (catch / catch_now).min(1.0);
                    (catch * ratio * share).max(20.0)
                } else {
                    0.0
                }
            })
            .collect();
        if s.ruin {
            s.tier = if s.size_history.iter().copied().fold(0.0, f32::max) > 5000.0 {
                SettlementTier::Town
            } else {
                SettlementTier::Village
            };
        }
    }

    // Colony lineages: the nearest earlier settlement occupied at the founding time.
    if tier >= PopulationDetail::Medium {
        let max_ang = 1500.0 / env.radius_km;
        for i in 0..out.len() {
            let t = out[i].founded_kyr_bp;
            let ci = out[i].cell as usize;
            let mut best: Option<(f64, u32)> = None;
            for o in out.iter().take(i) {
                if o.founded_kyr_bp <= t {
                    continue;
                }
                let alive = o.occupied.iter().any(|sp| sp[0] >= t && sp[1] < t);
                if !alive {
                    continue;
                }
                let d = mesh.dist(ci, o.cell as usize);
                if d <= max_ang && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, o.id));
                }
            }
            out[i].colony_of = best.map(|b| b.1);
        }
    }
    out
}

/// Link distance (km) for settlement clusters: about two core spacings.
pub fn cluster_link_km(env: &Env) -> f32 {
    let scale = (env.radius_km / 6371.0) as f32;
    (220.0 * scale).max(2.6 * env.spacing_km as f32)
}

/// Single-linkage clusters of settlements (cluster id per settlement, ids dense from 0 in
/// order of each cluster's first member). Settlements on different landmasses never link.
pub fn clusters(world: &World, env: &Env, settlements: &[Settlement]) -> Vec<u32> {
    let ns = settlements.len();
    let mut parent: Vec<usize> = (0..ns).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let max_ang = f64::from(cluster_link_km(env)) / env.radius_km;
    let cos_max = math::cos(max_ang);
    let pts: Vec<[f64; 3]> = settlements
        .iter()
        .map(|s| world.mesh.points[s.cell as usize])
        .collect();
    for a in 0..ns {
        let la = env.landmass[settlements[a].cell as usize];
        for b in a + 1..ns {
            if math::dot(pts[a], pts[b]) >= cos_max
                && env.landmass[settlements[b].cell as usize] == la
            {
                let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                if ra != rb {
                    parent[ra.max(rb)] = ra.min(rb);
                }
            }
        }
    }
    let mut id = vec![u32::MAX; ns];
    let mut next = 0u32;
    let mut out = vec![0u32; ns];
    for (i, o) in out.iter_mut().enumerate() {
        let r = find(&mut parent, i);
        if id[r] == u32::MAX {
            id[r] = next;
            next += 1;
        }
        *o = id[r];
    }
    out
}
