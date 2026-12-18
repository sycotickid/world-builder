//! Coastal landforms: barrier islands with lagoons, tombolos, rias and sea cliffs.

use super::{LandformKind as K, Sculpt, sort_desc};
use crate::graph;
use crate::math;

pub(super) fn run(s: &mut Sculpt<'_>) {
    barrier_islands(s);
    tombolos(s);
    rias(s);
    sea_cliffs(s);
}

fn ice_free(s: &Sculpt<'_>, c: usize) -> bool {
    s.w.epoch
        .as_ref()
        .is_none_or(|e| e.ice[c] < 0.5 && e.sea_ice[c] < 0.3)
}

fn land_nbrs(s: &Sculpt<'_>, c: usize) -> usize {
    s.mesh
        .neighbors(c)
        .iter()
        .filter(|&&j| s.e[j as usize] >= 0.0)
        .count()
}

/// Sediment supply near a coastal cell: river mouths and sediment on the adjacent land.
fn supply(s: &Sculpt<'_>, c: usize) -> f32 {
    let Some(h) = &s.hy else { return 0.5 };
    s.rings(&[c], 3, |_| true)
        .iter()
        .map(|&(j, _)| {
            if s.e0[j] >= 0.0 && s.rcv(j).is_some_and(|r| s.e0[r] < 0.0) {
                math::lnf(1.0 + h.discharge[j]) + h.sediment[j].min(30.0) / 30.0
            } else {
                0.0
            }
        })
        .sum()
}

/// Barrier islands fronting a lagoon on low, sediment-rich passive coasts.
fn barrier_islands(s: &mut Sculpt<'_>) {
    let n = s.n();
    let lagoon_ok = |s: &Sculpt<'_>, c: usize| {
        s.e0[c] < 0.0
            && s.e0[c] > -45.0
            && s.free(c)
            && ice_free(s, c)
            && s.lat(c).abs() < 55.0
            && s.mesh.neighbors(c).iter().any(|&j| {
                let j = j as usize;
                s.e0[j] >= 0.0 && s.e0[j] < 40.0 && s.relief0[j] < 80.0
            })
    };
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| lagoon_ok(s, c))
        .filter_map(|c| {
            let run = s.rings(&[c], 3, |j| lagoon_ok(s, j)).len();
            let sup = supply(s, c);
            (run >= 5 && sup > 0.5).then_some((run as f32 * sup, c))
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, seed) in &cand {
        if s.at_cap(K::BarrierIsland) {
            break;
        }
        if !s.free(seed) || s.near_claimed(seed, 5) {
            continue;
        }
        let lagoon: Vec<usize> = s
            .rings(&[seed], 3, |j| lagoon_ok(s, j))
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        // Barrier: next ring seaward, not touching the mainland.
        let barrier: Vec<usize> = s
            .rings(&lagoon, 1, |j| {
                s.e0[j] < 0.0 && s.e0[j] > -70.0 && s.free(j) && land_nbrs(s, j) == 0
            })
            .into_iter()
            .filter(|&(_, d)| d == 1)
            .map(|(c, _)| c)
            .collect();
        if barrier.len() < 4 {
            continue;
        }
        let mut cells = Vec::new();
        let mut land = 0;
        for &c in &barrier {
            let nz = s.noise(c, 101, 1.3);
            if nz < -0.35 {
                // Tidal inlet.
                s.e[c] = s.e[c].max(-20.0);
            } else {
                s.raise(c, 22.0 + 10.0 * (0.5 + 0.5 * nz as f32));
                land += 1;
            }
            cells.push(c as u32);
        }
        if land < 3 {
            for &c in &barrier {
                s.e[c] = s.e0[c];
            }
            continue;
        }
        for &c in &lagoon {
            s.e[c] = s.e[c]
                .max(-28.0 + 4.0 * s.noise(c, 102, 1.0) as f32)
                .min(-16.0);
            cells.push(c as u32);
        }
        let anchor = barrier[barrier.len() / 2];
        s.record(K::BarrierIsland, cells, anchor, score);
    }
}

/// Tombolos: a sand bar ties a small near-shore island to the mainland.
fn tombolos(s: &mut Sculpt<'_>) {
    let n = s.n();
    let (comp, list) = graph::components(s.mesh, |c| s.e[c] >= 0.0);
    let mut cand: Vec<(f32, usize)> = Vec::new();
    for c in 0..n {
        if s.e[c] >= 0.0 || s.e[c] < -20.0 || !s.free(c) || !ice_free(s, c) || s.lat(c).abs() > 60.0
        {
            continue;
        }
        let mut small = None;
        let mut big = None;
        for &j in s.mesh.neighbors(c) {
            let j = j as usize;
            if s.e[j] < 0.0 {
                continue;
            }
            let k = comp[j] as usize;
            if list[k].len() <= 3 {
                small = Some(k);
            } else if list[k].len() >= 40 {
                big = Some(k);
            }
        }
        if let (Some(a), Some(_)) = (small, big)
            && list[a].iter().all(|&x| s.free(x as usize))
        {
            cand.push((35.0 + s.e[c], c));
        }
    }
    sort_desc(&mut cand);
    for &(score, c) in &cand {
        if s.at_cap(K::Tombolo) {
            break;
        }
        if !s.free(c) || s.near_claimed(c, 3) {
            continue;
        }
        let island: Vec<u32> = s
            .mesh
            .neighbors(c)
            .iter()
            .map(|&j| j as usize)
            .filter(|&j| s.e[j] >= 0.0 && list[comp[j] as usize].len() <= 3)
            .flat_map(|j| list[comp[j] as usize].clone())
            .collect();
        s.raise(c, 18.0);
        let mut cells = vec![c as u32];
        cells.extend(island);
        cells.dedup();
        s.record(K::Tombolo, cells, c, score);
    }
}

/// Rias: drowned river valleys on submergent, unglaciated hilly coasts.
fn rias(s: &mut Sculpt<'_>) {
    if s.hy.is_none() {
        return;
    }
    let n = s.n();
    let glaciated = |c: usize| s.w.epoch.as_ref().is_some_and(|e| e.ice_lgm[c] >= 0.5);
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&m| {
            s.e0[m] >= 0.0
                && s.e0[m] < 120.0
                && s.order(m) >= 2
                && s.lake(m) == 0
                && s.rcv(m).is_some_and(|r| s.e0[r] < 0.0)
                && !glaciated(m)
                && s.free(m)
        })
        .filter_map(|m| {
            let up = s.path_up(m, 3, |d| s.e0[d] < 250.0);
            let walls: f32 = up
                .iter()
                .map(|&c| {
                    let mut v: Vec<f32> = s
                        .mesh
                        .neighbors(c)
                        .iter()
                        .map(|&j| s.e0[j as usize])
                        .collect();
                    v.sort_by(|a, b| b.total_cmp(a));
                    0.5 * (v[0] + v[1]) - s.e0[c]
                })
                .sum::<f32>()
                / up.len() as f32;
            let sinking =
                s.w.geology
                    .as_ref()
                    .filter(|g| g.uplift.len() == n)
                    .map_or(1.0, |g| if g.uplift[m] <= 0.0 { 1.3 } else { 0.8 });
            (walls > 250.0 && up.len() >= 2).then(|| (walls * sinking * math::lnf(1.0 + s.q(m)), m))
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, m) in &cand {
        if s.at_cap(K::Ria) {
            break;
        }
        if !s.free(m) || s.near_claimed(m, 4) {
            continue;
        }
        let up = s.path_up(m, 2, |d| s.e0[d] < 120.0 && s.free(d));
        let mut cells = Vec::new();
        for (i, &c) in up.iter().rev().enumerate() {
            let depth = -35.0 + 12.0 * i as f32 + 6.0 * s.noise(c, 111, 1.0) as f32;
            if !s.drown(c, depth.min(-6.0)) {
                break;
            }
            cells.push(c as u32);
        }
        if !cells.is_empty() {
            s.record(K::Ria, cells, m, score);
        }
    }
}

/// Sea cliffs on high coasts facing strong onshore winds and deep water.
fn sea_cliffs(s: &mut Sculpt<'_>) {
    let Some(cl) = s.w.climate.as_ref() else {
        return;
    };
    let n = s.n();
    if cl.wind.len() != n {
        return;
    }
    let wind = |c: usize| {
        let mut u = [0f64; 2];
        for m in &cl.wind[c] {
            u[0] += f64::from(m[0]) / 12.0;
            u[1] += f64::from(m[1]) / 12.0;
        }
        let (e, nn) = math::tangent_basis(s.mesh.points[c]);
        math::add(math::scale(e, u[0]), math::scale(nn, u[1]))
    };
    let exposure = |s: &Sculpt<'_>, c: usize| -> f32 {
        // Onshore wind speed from the deepest adjacent sea cell.
        let pc = s.mesh.points[c];
        s.mesh
            .neighbors(c)
            .iter()
            .map(|&j| j as usize)
            .filter(|&j| s.e0[j] < -120.0)
            .map(|j| {
                let d = math::normalize(math::sub(pc, s.mesh.points[j]));
                math::dot(wind(j), d) as f32
            })
            .fold(0.0, f32::max)
    };
    let ok = |s: &Sculpt<'_>, c: usize| {
        s.e0[c] > 40.0 && s.free(c) && s.lake(c) == 0 && ice_free(s, c) && exposure(s, c) > 4.0
    };
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| ok(s, c))
        .map(|c| {
            let run = s.rings(&[c], 2, |j| ok(s, j)).len();
            (
                exposure(s, c) * run as f32 * (s.e0[c].min(400.0) / 100.0),
                c,
            )
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, seed) in &cand {
        if s.at_cap(K::SeaCliff) {
            break;
        }
        if !s.free(seed) || s.near_claimed(seed, 5) {
            continue;
        }
        let seg: Vec<usize> = s
            .rings(&[seed], 2, |j| ok(s, j))
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        if seg.len() < 3 {
            continue;
        }
        let mut cells = Vec::new();
        for &c in &seg {
            // Cliff top: raise towards the inland neighbours, never above donors.
            let inland = s
                .mesh
                .neighbors(c)
                .iter()
                .map(|&j| s.e0[j as usize])
                .filter(|&v| v >= 0.0)
                .fold(0.0f32, f32::max);
            let donors_min = s
                .donors_of(c)
                .iter()
                .map(|&d| s.e[d as usize])
                .fold(f32::INFINITY, f32::min);
            let v = (0.5 * (s.e[c] + inland)).max(s.e[c] + 40.0).min(donors_min);
            s.raise(c, v);
            cells.push(c as u32);
            // Wave-cut platform drops straight into deep water.
            let sea: Vec<usize> = s
                .mesh
                .neighbors(c)
                .iter()
                .map(|&j| j as usize)
                .filter(|&j| s.e[j] < 0.0 && s.free(j))
                .collect();
            for j in sea {
                s.e[j] = s.e[j].min(-80.0);
            }
        }
        s.record(K::SeaCliff, cells, seed, score);
    }
}
