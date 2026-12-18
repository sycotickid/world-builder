//! River landforms: canyons on dry uplifted plateaus (with side canyons), gorges cut by
//! antecedent rivers through ranges, meander belts with oxbow lakes, deltas and braided
//! outwash rivers. Requires the hydrology stage.

use super::{LandformKind as K, Sculpt, sort_desc};
use crate::epoch::paleo;
use crate::math;
use crate::tectonics::CrustType;

pub(super) fn run(s: &mut Sculpt<'_>) {
    if s.hy.is_none() {
        return;
    }
    canyons(s);
    gorges(s);
    deltas(s);
    meander_belts(s);
    braided(s);
}

fn mean_ring_relief(s: &Sculpt<'_>, c: usize, hops: usize) -> f32 {
    let r = s.rings(&[c], hops, |j| s.e0[j] >= 0.0);
    r.iter().map(|&(j, _)| s.relief0[j]).sum::<f32>() / r.len().max(1) as f32
}

fn uplift(s: &Sculpt<'_>, c: usize) -> Option<f32> {
    let g = s.w.geology.as_ref()?;
    (g.uplift.len() == s.n()).then(|| g.uplift[c])
}

fn crust(s: &Sculpt<'_>, c: usize) -> Option<CrustType> {
    let g = s.w.geology.as_ref()?;
    (g.crust.len() == s.n()).then(|| CrustType::from_u8(g.crust[c]))
}

/// Grand Canyon: a large river crossing a dry, uplifted, low-relief plateau incises a
/// deep narrow canyon down towards the base level where it leaves the plateau.
fn canyons(s: &mut Sculpt<'_>) {
    let n = s.n();
    let sm = |a: f64, b: f64, x: f32| math::smoothstep(a, b, f64::from(x)) as f32;
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| s.order(c) >= 1 && s.q(c) >= 150.0 && s.e0[c] > 700.0 && s.lake(c) == 0)
        .filter_map(|c| {
            let high = sm(800.0, 1700.0, s.e0[c]);
            let flat = 1.0 - sm(350.0, 1100.0, mean_ring_relief(s, c, 2));
            let dry = s.aridity(c).map_or(0.5, |a| 1.0 - sm(0.3, 0.9, a));
            let up = uplift(s, c).map_or(0.8, |u| if u > 0.0 { 1.0 } else { 0.55 });
            let score = high * flat * dry * up * math::lnf(1.0 + s.q(c));
            (score > 0.05).then_some((score, c))
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, seed) in &cand {
        if s.at_cap(K::Canyon) {
            break;
        }
        if !s.free(seed) || s.near_claimed(seed, 4) {
            continue;
        }
        let top = s.e0[seed];
        let up = s.path_up(seed, 6, |d| {
            s.e0[d] >= 0.8 * top && s.free(d) && s.order(d) >= 2
        });
        let p0 = up[0];
        let e_top = s.e0[p0];
        let down = s.path_down(p0, 32);
        let need = (0.45 * e_top).max(700.0);
        let Some(exit) = down.iter().position(|&c| s.e0[c] <= e_top - need) else {
            continue;
        };
        if exit < 4 || down[..=exit].iter().any(|&c| !s.free(c)) {
            continue;
        }
        let path: Vec<usize> = down[..=exit].to_vec();
        let e_exit = s.e0[path[exit]];
        // Cumulative distance along the reach → concave incision profile.
        let mut along = vec![0.0f64; path.len()];
        for i in 1..path.len() {
            along[i] = along[i - 1] + s.mesh.dist(path[i - 1], path[i]);
        }
        let total = along[exit].max(1e-9);
        let floor: Vec<f32> = along
            .iter()
            .map(|&a| {
                let t = (a / total).clamp(0.0, 1.0);
                e_exit + (e_top - e_exit) * math::pow(1.0 - t, 2.6) as f32
            })
            .collect();
        let max_depth = path
            .iter()
            .zip(&floor)
            .map(|(&c, &f)| s.e0[c] - f)
            .fold(0.0f32, f32::max);
        if max_depth < 450.0 {
            continue;
        }
        let cap = 1900.0f32;
        s.carve_path(&path, |i, e| floor[i].max(e - cap));
        let mut cells: Vec<u32> = path.iter().map(|&c| c as u32).collect();
        // Benches and buttes: the walls step down towards the inner gorge.
        let walls: Vec<(usize, usize)> = s
            .rings(&path, 1, |j| {
                !path.contains(&j) && s.e[j] >= 0.0 && s.lake(j) == 0 && s.free(j)
            })
            .into_iter()
            .filter(|&(_, d)| d == 1)
            .collect();
        for (j, _) in walls {
            let Some(&p) = s
                .mesh
                .neighbors(j)
                .iter()
                .map(|&x| x as usize)
                .filter(|x| path.contains(x))
                .collect::<Vec<_>>()
                .iter()
                .min_by(|&&a, &&b| s.e[a].total_cmp(&s.e[b]).then(a.cmp(&b)))
            else {
                continue;
            };
            let depth = s.e0[p] - s.e[p];
            if depth < 300.0 {
                continue;
            }
            let butte = s.noise(j, 75, 2.0) as f32;
            let cut = depth * (0.25 + 0.2 * butte.clamp(-1.0, 1.0));
            let v = (s.e[j] - cut).max(s.e[p] + 0.45 * depth);
            s.lower(j, v);
            cells.push(j as u32);
        }
        // Side canyons along tributaries.
        for i in 1..path.len() - 1 {
            let c = path[i];
            let depth = s.e0[c] - s.e[c];
            if depth < 200.0 {
                continue;
            }
            let trib: Vec<usize> = s
                .donors_of(c)
                .iter()
                .map(|&d| d as usize)
                .filter(|&d| !path.contains(&d) && s.e[d] >= 0.0 && s.lake(d) == 0 && s.free(d))
                .collect();
            for d in trib {
                let v = (s.e[d] - 0.6 * depth).max(s.e[c] + 20.0);
                s.lower(d, v);
                cells.push(d as u32);
                let sub: Vec<usize> = s
                    .donors_of(d)
                    .iter()
                    .map(|&x| x as usize)
                    .filter(|&x| s.order(x) >= 1 && s.lake(x) == 0 && s.free(x))
                    .collect();
                for x in sub {
                    let v = (s.e[x] - 0.3 * depth).max(s.e[d] + 20.0);
                    s.lower(x, v);
                    cells.push(x as u32);
                }
            }
        }
        let anchor = *path
            .iter()
            .max_by(|&&a, &&b| {
                (s.e0[a] - s.e[a])
                    .total_cmp(&(s.e0[b] - s.e[b]))
                    .then(b.cmp(&a))
            })
            .expect("non-empty");
        s.record(K::Canyon, cells, anchor, score);
    }
}

/// Gorges / water gaps: a river that predates a range keeps its course through it.
fn gorges(s: &mut Sculpt<'_>) {
    let n = s.n();
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| {
            s.order(c) >= 1 && s.q(c) >= 150.0 && s.e0[c] > 100.0 && s.lake(c) == 0 && s.free(c)
        })
        .filter_map(|c| {
            let r = s.rcv(c)?;
            let mut lateral: Vec<f32> = s
                .mesh
                .neighbors(c)
                .iter()
                .map(|&j| j as usize)
                .filter(|&j| j != r && s.q(j) < 0.3 * s.q(c))
                .map(|j| s.e0[j])
                .collect();
            if lateral.len() < 2 {
                return None;
            }
            lateral.sort_by(|a, b| b.total_cmp(a));
            let ridge = 0.5 * (lateral[0] + lateral[1]);
            let wall = ridge - s.e0[c];
            if wall < 800.0 {
                return None;
            }
            // The river must come from lower ground behind the range.
            let up = s.path_up(c, 6, |_| true);
            if up.len() < 4 {
                return None;
            }
            let behind = up[..up.len() - 1]
                .iter()
                .map(|&x| s.e0[x])
                .fold(f32::MIN, f32::max);
            if behind > ridge - 500.0 {
                return None;
            }
            let orogen = matches!(
                crust(s, c),
                Some(CrustType::Orogen | CrustType::VolcanicArc)
            );
            let bonus = if orogen { 1.3 } else { 1.0 };
            Some((wall * bonus * math::lnf(1.0 + s.q(c)), c))
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, c) in &cand {
        if s.at_cap(K::Gorge) {
            break;
        }
        if !s.free(c) || s.near_claimed(c, 4) {
            continue;
        }
        let up = s.path_up(c, 3, |d| s.free(d));
        let down = s.path_down(c, 3);
        let mut path = up.clone();
        path.extend(down.iter().skip(1));
        if path.len() < 3 || path.iter().any(|&x| !s.free(x)) {
            continue;
        }
        let (a, b) = (s.e[path[0]], s.e[*path.last().expect("len")]);
        let k = path.len() - 1;
        s.carve_path(&path, |i, e| {
            let lin = a + (b - a) * i as f32 / k as f32;
            let t = math::sinf(math::PI as f32 * i as f32 / k as f32);
            lin.min(e) - 120.0 * t
        });
        let cells: Vec<u32> = path.iter().map(|&x| x as u32).collect();
        s.record(K::Gorge, cells, c, score);
    }
}

/// River-mouth deltas on shallow, sediment-rich coasts.
fn deltas(s: &mut Sculpt<'_>) {
    let n = s.n();
    let ice = |c: usize| s.w.epoch.as_ref().is_some_and(|e| e.ice[c] >= 0.5);
    let sed = |c: usize| s.hy.as_ref().map_or(0.0, |h| h.sediment[c]);
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&m| {
            s.e0[m] >= 0.0
                && s.q(m) >= 800.0
                && s.rcv(m).is_some_and(|r| s.e0[r] < 0.0)
                && !ice(m)
                && s.lat(m).abs() < 70.0
        })
        .filter_map(|m| {
            let shallow = s
                .mesh
                .neighbors(m)
                .iter()
                .filter(|&&j| s.e0[j as usize] < 0.0 && s.e0[j as usize] > -90.0)
                .count();
            (shallow >= 2 && s.e0[m] < 60.0)
                .then(|| (s.q(m) * (1.0 + sed(m).min(50.0) / 10.0) * shallow as f32, m))
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, m) in &cand {
        if s.at_cap(K::Delta) {
            break;
        }
        if !s.free(m) || s.near_claimed(m, 4) {
            continue;
        }
        let pm = s.mesh.points[m];
        let mut sea = [0.0; 3];
        for &j in s.mesh.neighbors(m) {
            if s.e0[j as usize] < 0.0 {
                sea = math::add(sea, math::sub(s.mesh.points[j as usize], pm));
            }
        }
        if math::len(sea) < 1e-12 {
            continue;
        }
        let sea = math::normalize(sea);
        let fan = s.rings(&[m], 2, |j| s.e0[j] < 0.0 && s.e0[j] > -90.0 && s.free(j));
        let mut cells = vec![m as u32];
        let mut land = 0;
        for (j, d) in fan {
            if d == 0 {
                continue;
            }
            let dir = math::normalize(math::sub(s.mesh.points[j], pm));
            let cos = math::dot(dir, sea);
            let nz = s.noise(j, 71, 1.5);
            if cos < 0.05 {
                continue;
            }
            if d == 1 || (cos > 0.55 && nz > -0.25) {
                s.raise(
                    j,
                    if d == 1 {
                        15.0 + 8.0 * (0.5 + 0.5 * nz as f32)
                    } else {
                        10.0
                    },
                );
                land += 1;
            } else {
                s.raise(j, -10.0);
            }
            cells.push(j as u32);
        }
        if land < 2 {
            for &c in &cells {
                s.e[c as usize] = s.e0[c as usize];
            }
            continue;
        }
        // Flatten the delta plain just upstream.
        for c in s.path_up(m, 3, |d| s.free(d) && s.e0[d] < 80.0) {
            if c != m {
                let v = s.e[c].min(4.0 + 6.0 * (0.5 + 0.5 * s.noise(c, 72, 1.0) as f32));
                s.lower(c, v);
                cells.push(c as u32);
            }
        }
        s.record(K::Delta, cells, m, score);
    }
}

/// Lateral cells of a river reach suitable for floodplain shaping.
fn banks(s: &Sculpt<'_>, path: &[usize]) -> Vec<(usize, usize)> {
    s.rings(path, 1, |j| {
        s.e[j] >= 0.0 && s.lake(j) == 0 && s.order(j) == 0 && s.free(j)
    })
    .into_iter()
    .filter(|&(_, d)| d == 1)
    .map(|(c, _)| {
        let p = s
            .mesh
            .neighbors(c)
            .iter()
            .map(|&j| j as usize)
            .filter(|j| path.contains(j))
            .min_by(|&a, &b| s.e[a].total_cmp(&s.e[b]).then(a.cmp(&b)))
            .expect("ring 1 touches the path");
        (c, p)
    })
    .collect()
}

/// Meander belts on low-gradient floodplains of big rivers, with oxbow lakes where the
/// mesh is fine enough to show them.
fn meander_belts(s: &mut Sculpt<'_>) {
    let n = s.n();
    let flood = |s: &Sculpt<'_>, c: usize| {
        s.w.epoch
            .as_ref()
            .is_none_or(|e| e.floodplain.get(c).is_some_and(|&f| f != 0))
    };
    let gentle = |s: &Sculpt<'_>, c: usize| {
        let Some(r) = s.rcv(c) else { return false };
        let slope = (s.e0[c] - s.e0[r]) / s.dist_km(c, r).max(1.0) as f32;
        s.e0[c] < 250.0
            && s.e0[r] >= 0.0
            && slope < 0.6
            && s.q(c) >= 200.0
            && s.free(c)
            && s.lake(c) == 0
    };
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| s.q(c) >= 600.0 && gentle(s, c) && flood(s, c))
        .filter_map(|c| {
            let k = s
                .path_down(c, 10)
                .iter()
                .take_while(|&&x| gentle(s, x))
                .count();
            (k >= 5).then(|| (s.q(c) * k as f32, c))
        })
        .collect();
    sort_desc(&mut cand);
    let oxbows = s.spacing_km <= 40.0;
    for &(score, c) in &cand {
        if s.at_cap(K::MeanderBelt) {
            break;
        }
        if !s.free(c) || s.near_claimed(c, 3) {
            continue;
        }
        let path: Vec<usize> = s
            .path_down(c, 10)
            .into_iter()
            .take_while(|&x| gentle(s, x))
            .collect();
        if path.len() < 5 {
            continue;
        }
        let mut cells: Vec<u32> = path.iter().map(|&x| x as u32).collect();
        let bank = banks(s, &path);
        for &(b, p) in &bank {
            if s.e0[b] > s.e[p] + 80.0 {
                continue;
            }
            let v = s.e[p] + 2.0 + 3.0 * (0.5 + 0.5 * s.noise(b, 81, 1.2) as f32);
            s.lower(b, v);
            cells.push(b as u32);
        }
        let anchor = path[path.len() / 2];
        if !s.record(K::MeanderBelt, cells, anchor, score) {
            break;
        }
        if oxbows {
            for &(b, p) in &bank {
                if s.at_cap(K::OxbowLake) {
                    break;
                }
                if s.rcv(b) != Some(p) || s.noise(b, 82, 0.9) < 0.0 {
                    continue;
                }
                let level = s.e[p] + 3.0;
                if s.make_lake(&[b], p, level, |_| 6.0).is_some() {
                    s.record(K::OxbowLake, vec![b as u32], b, score);
                }
            }
        }
    }
}

/// Braided outwash rivers: sediment-laden meltwater rivers leaving glaciers or the former
/// ice margin across moderate slopes.
fn braided(s: &mut Sculpt<'_>) {
    let Some(ep) = s.w.epoch.as_ref() else { return };
    let n = s.n();
    let source = |c: usize| ep.ice[c] >= 0.5 || ep.paleo[c] & paleo::MORAINE != 0;
    let reach = |s: &Sculpt<'_>, c: usize| {
        let Some(r) = s.rcv(c) else { return false };
        let slope = (s.e0[c] - s.e0[r]) / s.dist_km(c, r).max(1.0) as f32;
        ep.ice[c] < 0.5
            && s.e0[c] < 2000.0
            && s.e0[r] >= 0.0
            && (0.2..8.0).contains(&slope)
            && s.order(c) >= 2
            && s.lake(c) == 0
            && s.free(c)
    };
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| source(c) && s.order(c) >= 2 && s.e0[c] >= 0.0)
        .filter_map(|c| {
            let start = s.rcv(c)?;
            let k = s
                .path_down(start, 8)
                .iter()
                .take_while(|&&x| reach(s, x))
                .count();
            (k >= 4).then(|| (s.q(c) * k as f32, start))
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, start) in &cand {
        if s.at_cap(K::BraidedRiver) {
            break;
        }
        if !s.free(start) || s.near_claimed(start, 3) {
            continue;
        }
        let path: Vec<usize> = s
            .path_down(start, 8)
            .into_iter()
            .take_while(|&x| reach(s, x))
            .collect();
        if path.len() < 4 {
            continue;
        }
        let mut cells: Vec<u32> = path.iter().map(|&x| x as u32).collect();
        for (b, p) in banks(s, &path) {
            if s.e0[b] > s.e[p] + 150.0 {
                continue;
            }
            // Wide gravel valley train just above the channel.
            let v = s.e[p] + 4.0 + 6.0 * (0.5 + 0.5 * s.noise(b, 91, 1.4) as f32);
            s.lower(b, v);
            cells.push(b as u32);
        }
        s.record(K::BraidedRiver, cells, path[path.len() / 2], score);
    }
}
