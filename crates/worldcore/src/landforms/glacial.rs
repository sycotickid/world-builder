//! Glacial landforms: moraines and outwash at the last-glacial-maximum ice margin,
//! moraine islands/forelands on shallow shelves, fjords, finger lakes, megaflood
//! scablands, drumlin fields and eskers. Requires the recent-epoch stage.

use super::{LandformKind as K, Sculpt, sort_desc};
use crate::epoch::{RecentEpoch, paleo};
use crate::math;

/// Moraine ridge height (m).
const RIDGE_M: f32 = 150.0;

pub(super) fn run(s: &mut Sculpt<'_>) {
    let Some(ep) = s.w.epoch.as_ref() else { return };
    if ep.ice_lgm.len() != s.n() {
        return;
    }
    // Ice sheets (not mountain glaciers): large connected areas glaciated at the LGM.
    let r = s.w.radius_km();
    let min_cells = (2.5e5 / (4.0 * math::PI * r * r / s.n() as f64))
        .ceil()
        .max(8.0) as usize;
    let (comp, list) = crate::graph::components(s.mesh, |c| iced(ep, c));
    let sheet: Vec<bool> = comp
        .iter()
        .map(|&k| k != u32::MAX && list[k as usize].len() >= min_cells)
        .collect();
    let margin = margin_cells(s, ep, &sheet);
    moraine_islands(s, ep, &margin);
    moraines(s, ep, &margin);
    fjords(s, ep, &sheet);
    finger_lakes(s, ep, &margin);
    scablands(s, ep, &margin);
    drumlins(s, ep, &margin);
    eskers(s, ep);
}

fn iced(ep: &RecentEpoch, c: usize) -> bool {
    ep.ice_lgm[c] >= 0.5
}

/// LGM ice-margin cells: glaciated at the maximum, ice free today, next to unglaciated
/// ground that was dry at the sea-level minimum.
fn margin_cells(s: &Sculpt<'_>, ep: &RecentEpoch, sheet: &[bool]) -> Vec<bool> {
    let sl = ep.sea_level_min_m;
    (0..s.n())
        .map(|c| {
            sheet[c]
                && s.lat(c).abs() >= 35.0
                && ep.ice[c] < 0.5
                && s.e0[c] >= sl
                && s.mesh.neighbors(c).iter().any(|&j| {
                    let j = j as usize;
                    !iced(ep, j) && s.e0[j] >= sl && ep.ice[j] < 0.5
                })
        })
        .collect()
}

/// Margin cells reachable from `seed` within `hops` along the margin.
fn margin_segment(
    s: &Sculpt<'_>,
    margin: &[bool],
    seed: usize,
    hops: usize,
    pass: impl Fn(usize) -> bool,
) -> Vec<usize> {
    s.rings(&[seed], hops, |j| margin[j] && pass(j))
        .into_iter()
        .map(|(c, _)| c)
        .filter(|&c| s.free(c))
        .collect()
}

/// Distal (unglaciated) rings around a set of margin cells.
fn distal(s: &Sculpt<'_>, ep: &RecentEpoch, seg: &[usize], hops: usize) -> Vec<(usize, usize)> {
    s.rings(seg, hops, |j| !iced(ep, j) && ep.ice[j] < 0.5)
        .into_iter()
        .filter(|&(_, d)| d > 0)
        .collect()
}

/// Proximal (formerly glaciated) rings inside a set of margin cells.
fn proximal(
    s: &Sculpt<'_>,
    ep: &RecentEpoch,
    seg: &[usize],
    margin: &[bool],
    hops: usize,
) -> Vec<(usize, usize)> {
    s.rings(seg, hops, |j| iced(ep, j) && !margin[j] && ep.ice[j] < 0.5)
        .into_iter()
        .filter(|&(_, d)| d > 0)
        .collect()
}

/// Long Island / Cape Cod: the ice margin crosses a shallow shelf close to the coast.
fn moraine_islands(s: &mut Sculpt<'_>, ep: &RecentEpoch, margin: &[bool]) {
    let n = s.n();
    let shelf = |s: &Sculpt<'_>, c: usize| {
        margin[c]
            && s.e0[c] < 0.0
            && s.e0[c] > -90.0
            && s.mesh
                .neighbors(c)
                .iter()
                .filter(|&&j| s.e0[j as usize] >= 0.0)
                .count()
                <= 1
    };
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| shelf(s, c))
        .filter_map(|c| {
            // Near the present coast, with more shelf margin around it.
            let near_land = s
                .rings(&[c], 2, |_| true)
                .iter()
                .any(|&(j, _)| s.e0[j] >= 0.0);
            if !near_land {
                return None;
            }
            let k = s.rings(&[c], 2, |j| shelf(s, j)).len();
            let depth = (-s.e0[c] / 90.0).clamp(0.0, 1.0);
            Some((k as f32 * (1.2 - depth), c))
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, seed) in &cand {
        if s.at_cap(K::MoraineIsland) && s.at_cap(K::MoraineForeland) {
            break;
        }
        if !s.free(seed) || s.near_claimed(seed, 4) {
            continue;
        }
        let seg = margin_segment(s, margin, seed, 3, |j| shelf(s, j));
        let span = seg
            .iter()
            .map(|&c| s.mesh.dist(seed, c))
            .fold(0.0, f64::max);
        if seg.len() < 3 || span < 1.5 * s.mesh.spacing {
            continue;
        }
        // Island or foreland: does the ridge touch present land?
        let attached = seg
            .iter()
            .any(|&c| s.mesh.neighbors(c).iter().any(|&j| s.e0[j as usize] >= 0.0));
        let kind = if attached {
            K::MoraineForeland
        } else {
            K::MoraineIsland
        };
        if s.at_cap(kind) {
            continue;
        }
        let mut cells: Vec<u32> = Vec::new();
        for &c in &seg {
            let h = 35.0 + 40.0 * (0.5 + 0.5 * s.noise(c, 11, 0.7) as f32);
            s.raise(c, h);
            cells.push(c as u32);
        }
        // Proximal sound: scoured and drowned behind the ridge.
        for (c, d) in proximal(s, ep, &seg, margin, 1) {
            if d == 1 && s.e[c] < 0.0 && s.free(c) {
                s.lower(c, -25.0 - 15.0 * (0.5 + 0.5 * s.noise(c, 12, 0.7) as f32));
            }
        }
        // Distal outwash: shoals, with low outwash land against the ridge.
        for (c, d) in distal(s, ep, &seg, 2) {
            if s.e[c] >= 0.0 || !s.free(c) {
                continue;
            }
            let touching = s
                .mesh
                .neighbors(c)
                .iter()
                .filter(|&&j| seg.contains(&(j as usize)))
                .count();
            if d == 1 && touching >= 2 && s.e0[c] > -40.0 {
                s.raise(c, 8.0);
                cells.push(c as u32);
            } else {
                // Shoals: the outwash fan shallows the shelf by up to 25 m.
                let v = (s.e[c] + 25.0 / d as f32).min(-6.0 - 4.0 * d as f32);
                s.raise(c, v);
            }
        }
        let anchor = seg[seg.len() / 2];
        s.record(kind, cells, anchor, score);
    }
}

/// Terminal moraine ridges on land with recessional ridges behind and outwash in front.
fn moraines(s: &mut Sculpt<'_>, ep: &RecentEpoch, margin: &[bool]) {
    let n = s.n();
    let ok =
        |s: &Sculpt<'_>, c: usize| margin[c] && s.e0[c] >= 0.0 && s.e0[c] < 900.0 && s.lake(c) == 0;
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| ok(s, c) && s.relief0[c] < 350.0)
        .map(|c| {
            let seg = s.rings(&[c], 3, |j| ok(s, j) && s.relief0[j] < 350.0);
            let flat = 1.0 - s.relief0[c] / 350.0;
            (seg.len() as f32 * (0.5 + flat), c)
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, seed) in &cand {
        if s.at_cap(K::TerminalMoraine) {
            break;
        }
        if score < 6.0 {
            break;
        }
        if !s.free(seed) || s.near_claimed(seed, 6) {
            continue;
        }
        let seg = margin_segment(s, margin, seed, 5, |j| ok(s, j));
        if seg.len() < 5 {
            continue;
        }
        let mut ridge = Vec::new();
        for &c in &seg {
            let river = s.order(c) > 0;
            let bead = 0.7 + 0.3 * s.noise(c, 21, 1.3) as f32;
            let h = RIDGE_M * bead * if river { 0.1 } else { 1.0 };
            let v = s.e[c] + h;
            s.raise(c, v);
            ridge.push(c as u32);
        }
        // Recessional ridge two rings inside, hummocky ground between.
        for (c, d) in proximal(s, ep, &seg, margin, 2) {
            if !s.free(c) || s.e[c] < 0.0 || s.order(c) > 0 {
                continue;
            }
            let h = if d == 2 {
                0.55 * RIDGE_M
            } else {
                0.15 * RIDGE_M
            };
            let v = s.e[c] + h * (0.6 + 0.4 * s.noise(c, 22, 1.1) as f32);
            s.raise(c, v);
            if d == 2 {
                ridge.push(c as u32);
            }
        }
        let anchor = seg[seg.len() / 2];
        if !s.record(K::TerminalMoraine, ridge, anchor, score) {
            break;
        }
        // Outwash plain: gentle apron on the distal side.
        let apron: Vec<(usize, usize)> = distal(s, ep, &seg, 3)
            .into_iter()
            .filter(|&(c, _)| s.free(c) && s.e[c] >= 0.0 && s.lake(c) == 0)
            .collect();
        if apron.len() < 4 || s.at_cap(K::OutwashPlain) {
            continue;
        }
        let mut plain = Vec::new();
        for &(c, d) in &apron {
            let t = 1.0 - math::smoothstep(0.5, 3.5, d as f64) as f32;
            let h = 0.4 * RIDGE_M * t * (0.8 + 0.2 * s.noise(c, 23, 0.8) as f32);
            let h = if s.order(c) > 0 { 0.25 * h } else { h };
            let v = s.e[c] + h;
            s.raise(c, v);
            plain.push(c as u32);
        }
        let a = plain[0] as usize;
        s.record(K::OutwashPlain, plain, a, score);
    }
}

/// Fjords: deepen glacial inlets and drown the lower valley inland.
fn fjords(s: &mut Sculpt<'_>, _ep: &RecentEpoch, sheet: &[bool]) {
    if s.hy.is_none() {
        return;
    }
    let n = s.n();
    // River mouths in formerly (or presently) glaciated, steep coastal valleys.
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&m| {
            s.e0[m] >= 0.0
                && s.lake(m) == 0
                && sheet[m]
                && s.lat(m).abs() >= 42.0
                && s.rcv(m).is_some_and(|r| s.e0[r] < 0.0)
                && s.q(m) > 0.0
        })
        .filter_map(|m| {
            let up = s.path_up(m, 4, |d| s.e0[d] < 900.0);
            let walls: f32 = up
                .iter()
                .map(|&c| {
                    s.mesh
                        .neighbors(c)
                        .iter()
                        .map(|&j| s.e0[j as usize] - s.e0[c])
                        .fold(0.0f32, f32::max)
                })
                .sum::<f32>()
                / up.len() as f32;
            (walls > 350.0 && up.len() >= 2).then(|| {
                (
                    walls * (up.len() as f32) * (1.0 + math::lnf(1.0 + s.q(m))),
                    m,
                )
            })
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, m) in &cand {
        if s.at_cap(K::Fjord) {
            break;
        }
        if !s.free(m) || s.near_claimed(m, 4) {
            continue;
        }
        let up = s.path_up(m, 4, |d| s.e0[d] < 900.0 && s.free(d));
        // Drown the lower valley (deepest inland: overdeepened basin behind a sill).
        let k = up.len();
        let mut cells = Vec::new();
        for (i, &c) in up.iter().enumerate().rev() {
            let inland = (k - 1 - i) as f32;
            if s.e0[c] > 600.0 || inland > 2.0 {
                break;
            }
            let depth = -(120.0 + 140.0 * inland) * (0.85 + 0.15 * s.noise(c, 31, 1.0) as f32);
            if !s.drown(c, depth) {
                break;
            }
            cells.push(c as u32);
        }
        if cells.is_empty() {
            continue;
        }
        // Deepen the seaward inlet.
        if let Some(r) = s.rcv(m).or_else(|| {
            s.mesh
                .neighbors(m)
                .iter()
                .map(|&j| j as usize)
                .filter(|&j| s.e0[j] < 0.0)
                .min()
        }) {
            let v = s.e[r].min(-150.0);
            s.e[r] = v;
            cells.push(r as u32);
        }
        let anchor = cells[0] as usize;
        s.record(K::Fjord, cells, anchor, score);
    }
}

/// Finger lakes: overdeepened glacial troughs just inside the former ice margin.
fn finger_lakes(s: &mut Sculpt<'_>, ep: &RecentEpoch, margin: &[bool]) {
    if s.hy.is_none() {
        return;
    }
    let n = s.n();
    // Distance (rings) inside the margin.
    let inner = s.rings(
        &(0..n)
            .filter(|&c| margin[c] && s.e0[c] >= 0.0)
            .collect::<Vec<_>>(),
        6,
        |j| iced(ep, j) && ep.ice[j] < 0.5 && s.e0[j] >= 0.0,
    );
    let mut ring = vec![usize::MAX; n];
    for (c, d) in inner {
        ring[c] = d;
    }
    let trough = |s: &Sculpt<'_>, c: usize| {
        ep.paleo[c] & paleo::FORMER_ICE != 0
            && s.lake(c) == 0
            && s.e0[c] > 40.0
            && s.e0[c] < 1200.0
            && (1..=5).contains(&ring[c])
            && s.free(c)
    };
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| trough(s, c) && s.order(c) >= 2)
        .filter_map(|c| {
            let p = s.path_down(c, 3);
            if p.len() < 3 || !p.iter().all(|&x| trough(s, x)) {
                return None;
            }
            let o = s.rcv(p[2])?;
            if s.e[o] < 3.0 {
                return None;
            }
            let relief = s.relief0[c].clamp(50.0, 600.0);
            Some((relief * f32::from(s.order(c)), c))
        })
        .collect();
    sort_desc(&mut cand);
    let mut first: Option<usize> = None;
    for &(score, c) in &cand {
        if s.at_cap(K::FingerLake) {
            break;
        }
        if let Some(f) = first {
            // Finger lakes come in a cluster.
            if s.mesh.dist(f, c) > 10.0 * s.mesh.spacing {
                continue;
            }
        }
        if !s.free(c) || s.near_claimed(c, 1) {
            continue;
        }
        let p = s.path_down(c, 3);
        if p.len() < 3 || !p.iter().all(|&x| trough(s, x)) {
            continue;
        }
        let Some(o) = s.rcv(p[2]) else { continue };
        let level = s.e[o] + 4.0;
        let depth = |i: usize| 60.0 + 50.0 * i as f32;
        let carve: Vec<f32> = (0..3).map(depth).collect();
        let path = p.clone();
        let id = s.make_lake(&p, o, level, |x| {
            let i = path.iter().position(|&y| y == x).unwrap_or(0);
            carve[i]
        });
        if id.is_some() {
            let cells = p.iter().map(|&x| x as u32).collect();
            s.record(K::FingerLake, cells, p[1], score);
            first.get_or_insert(c);
        }
    }
}

/// Channeled scablands below a drained proglacial lake or an ice-margin spillway.
fn scablands(s: &mut Sculpt<'_>, ep: &RecentEpoch, margin: &[bool]) {
    if s.hy.is_none() {
        return;
    }
    let n = s.n();
    let mut cand: Vec<(f32, usize)> = Vec::new();
    if let Some(h) = &s.hy {
        for lk in &h.lakes {
            let c = lk.center as usize;
            if lk.endorheic || ep.paleo[c] & paleo::GLACIAL_LAKE == 0 {
                continue;
            }
            let o = lk.outlet as usize;
            if o < n && s.e[o] >= 0.0 {
                cand.push(((lk.area_km2 as f32).max(1.0) * 2.0, o));
            }
        }
    }
    // Spillways: large rivers leaving the former ice sheet.
    for c in 0..n {
        if margin[c]
            && s.e0[c] >= 0.0
            && s.q(c) >= 300.0
            && let Some(r) = s.rcv(c)
            && !iced(ep, r)
            && s.e0[r] >= 0.0
        {
            cand.push((s.q(c), r));
        }
    }
    sort_desc(&mut cand);
    for &(score, start) in &cand {
        if s.at_cap(K::Scabland) {
            break;
        }
        if !s.free(start) || s.near_claimed(start, 3) || s.lake(start) != 0 {
            continue;
        }
        let path = s.path_down(start, 12);
        if path.len() < 6 || path.iter().any(|&c| !s.free(c) || iced(ep, c)) {
            continue;
        }
        let drop = s.e0[path[0]] - s.e0[*path.last().expect("len")];
        if drop < 30.0 || s.e0[path[0]] > 1500.0 {
            continue;
        }
        let k = path.len();
        s.carve_path(&path, |i, e| {
            let t = math::smoothstep(0.0, 2.0, i as f64)
                * math::smoothstep(0.0, 2.0, (k - 1 - i) as f64);
            e - (90.0 * t) as f32
        });
        let mut cells: Vec<u32> = path.iter().map(|&c| c as u32).collect();
        // Anastomosing coulees and loess islands on both banks.
        let banks: Vec<(usize, usize)> =
            s.rings(&path, 1, |j| s.e[j] >= 0.0 && s.lake(j) == 0 && s.free(j));
        for (c, d) in banks {
            if d == 0 {
                continue;
            }
            let nz = s.noise(c, 41, 1.6) as f32;
            if nz < 0.15 {
                let floor = s
                    .mesh
                    .neighbors(c)
                    .iter()
                    .filter(|&&j| path.contains(&(j as usize)))
                    .map(|&j| s.e[j as usize])
                    .fold(f32::INFINITY, f32::min);
                let v = (s.e[c] - 70.0 * (0.15 - nz).min(0.6) / 0.6).max(floor + 8.0);
                s.lower(c, v);
                cells.push(c as u32);
            }
        }
        s.record(K::Scabland, cells, path[k / 2], score);
    }
}

/// Drumlin fields: streamlined hills on low-relief former ice-sheet beds.
fn drumlins(s: &mut Sculpt<'_>, ep: &RecentEpoch, margin: &[bool]) {
    let n = s.n();
    let bed = |s: &Sculpt<'_>, c: usize| {
        ep.paleo[c] & paleo::FORMER_ICE != 0
            && !margin[c]
            && s.e0[c] > 5.0
            && s.e0[c] < 600.0
            && s.relief0[c] < 150.0
            && s.lake(c) == 0
            && s.free(c)
    };
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| bed(s, c))
        .map(|c| (s.rings(&[c], 2, |j| bed(s, j)).len() as f32, c))
        .collect();
    sort_desc(&mut cand);
    for &(score, seed) in &cand {
        if s.at_cap(K::DrumlinField) || score < 12.0 {
            break;
        }
        if !s.free(seed) || s.near_claimed(seed, 3) {
            continue;
        }
        let field: Vec<usize> = s
            .rings(&[seed], 2, |j| bed(s, j))
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        if field.iter().filter(|&&c| s.order(c) == 0).count() < 6 {
            continue;
        }
        let mut cells = Vec::new();
        for &c in &field {
            if s.order(c) > 0 {
                continue;
            }
            let h = 14.0 * (0.5 + 0.5 * s.noise(c, 51, 2.0) as f32);
            let v = s.e[c] + h;
            s.raise(c, v);
            cells.push(c as u32);
        }
        if cells.len() >= 6 {
            s.record(K::DrumlinField, cells, seed, score);
        }
    }
}

/// Eskers: sinuous gravel ridges beside former subglacial channels.
fn eskers(s: &mut Sculpt<'_>, ep: &RecentEpoch) {
    if s.hy.is_none() {
        return;
    }
    let n = s.n();
    let bed = |s: &Sculpt<'_>, c: usize| {
        ep.paleo[c] & paleo::FORMER_ICE != 0
            && s.e0[c] > 5.0
            && s.relief0[c] < 250.0
            && s.lake(c) == 0
            && s.free(c)
    };
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| {
            bed(s, c) && s.order(c) == 1 && s.donors_of(c).iter().all(|&d| s.order(d as usize) == 0)
        })
        .filter_map(|c| {
            let p = s.path_down(c, 10);
            let k = p.iter().take_while(|&&x| bed(s, x)).count();
            (k >= 6).then_some((k as f32, c))
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, c) in &cand {
        if s.at_cap(K::Esker) {
            break;
        }
        if s.near_claimed(c, 3) {
            continue;
        }
        let p: Vec<usize> = s
            .path_down(c, 10)
            .into_iter()
            .take_while(|&x| bed(s, x))
            .collect();
        let mut cells = Vec::new();
        for w in p.windows(2) {
            let (a, b) = (w[0], w[1]);
            let pa = s.mesh.points[a];
            let dir = math::sub(s.mesh.points[b], pa);
            let left = math::cross(pa, dir);
            let side = s
                .mesh
                .neighbors(a)
                .iter()
                .map(|&j| j as usize)
                .filter(|&j| {
                    !p.contains(&j)
                        && s.order(j) == 0
                        && s.e[j] >= 0.0
                        && s.lake(j) == 0
                        && s.free(j)
                })
                .max_by(|&x, &y| {
                    let fx = math::dot(math::sub(s.mesh.points[x], pa), left);
                    let fy = math::dot(math::sub(s.mesh.points[y], pa), left);
                    fx.total_cmp(&fy).then(y.cmp(&x))
                });
            if let Some(j) = side
                && !cells.contains(&(j as u32))
            {
                cells.push(j as u32);
            }
        }
        if cells.len() >= 4 {
            for &j in &cells {
                let j = j as usize;
                let v = s.e[j] + 22.0 * (0.8 + 0.2 * s.noise(j, 61, 1.0) as f32);
                s.raise(j, v);
            }
            s.record(K::Esker, cells, p[p.len() / 2], score);
        }
    }
}
