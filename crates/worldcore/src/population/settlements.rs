//! Settlements (SPEC §6.10 Medium+): local maxima of peak density × site bonus
//! (confluences, river mouths, sheltered bays, passes, oases), Poisson-thinned with a
//! minimum spacing, sized by Zipf rank, tiered city/town/village, with occupation timelines
//! (founding, abandonment → ruins) read off the density snapshots, and colony lineages.

use std::collections::VecDeque;

use crate::config::PopulationDetail;
use crate::rng::Key;
use crate::world::World;

use super::capacity::Env;
use super::spread::SimRecord;
use super::{Settlement, SettlementTier, SiteKind, dequantize, latlon};

/// Density (people/km²) a site needs to count as an occupied settlement.
pub const OCCUPIED: f32 = 1.0;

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
    let score: Vec<f32> = (0..n)
        .map(|c| {
            if world.is_land(c) && rec.peak[c] >= OCCUPIED {
                rec.peak[c] * env.site_bonus(c)
            } else {
                0.0
            }
        })
        .collect();
    let mut cand: Vec<u32> = (0..n as u32)
        .filter(|&c| {
            let c = c as usize;
            if score[c] <= 0.0 {
                return false;
            }
            let local_max = mesh.neighbors(c).iter().all(|&j| {
                let j = j as usize;
                score[j] < score[c] || (score[j] == score[c] && j > c)
            });
            local_max || env.site_bonus(c) >= 1.5
        })
        .collect();
    cand.sort_by(|&a, &b| {
        score[b as usize]
            .total_cmp(&score[a as usize])
            .then(a.cmp(&b))
    });
    let settled = (0..n).filter(|&c| score[c] > 0.0).count();
    let target = (settled / 25).clamp(30, 1500);
    let hops = ((100.0 / env.spacing_km).round() as usize).max(1);
    let sref = cand
        .get(cand.len() / 10)
        .map_or(1.0, |&c| score[c as usize])
        .max(1e-6);

    let mut blocked = vec![false; n];
    let mut sites: Vec<u32> = Vec::new();
    let mut queue = VecDeque::new();
    for &c in &cand {
        if sites.len() >= target {
            break;
        }
        let cu = c as usize;
        if blocked[cu] {
            continue;
        }
        // Poisson thinning: strong sites almost always survive.
        let p = (0.3 + 0.7 * (score[cu] / sref).sqrt()).min(1.0);
        if key.unit(u64::from(c), 0, 0) >= f64::from(p) {
            continue;
        }
        sites.push(c);
        // Block the spacing neighbourhood.
        queue.clear();
        queue.push_back((cu, 0usize));
        blocked[cu] = true;
        while let Some((x, d)) = queue.pop_front() {
            if d == hops {
                continue;
            }
            for &j in mesh.neighbors(x) {
                let j = j as usize;
                if !blocked[j] {
                    blocked[j] = true;
                    queue.push_back((j, d + 1));
                }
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

    // Zipf rank-size among living settlements, by present catchment.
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
    let n_city = ((nl as f32 * 0.03).ceil() as usize).max(1);
    let n_town = ((nl as f32 * 0.2).ceil() as usize).max(2);
    for (r, &(catch, i)) in living.iter().enumerate() {
        let rank = r + 1;
        let s = &mut out[i];
        s.rank = rank as u32;
        s.population = (p1 / rank as f32).min(catch * 0.8).max(50.0);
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
        // Size history at each snapshot.
        let catch_now = catchment(world, env, c, |j| rec.density[j]).max(1.0);
        let ratio = if s.ruin {
            0.05
        } else {
            s.population / catch_now
        };
        s.size_history = snaps
            .iter()
            .map(|(_, q)| {
                if dequantize(q[c]) >= OCCUPIED {
                    catchment(world, env, c, |j| dequantize(q[j])) * ratio.min(1.0)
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
