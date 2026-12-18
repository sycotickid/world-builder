//! Rule-based landforms that still lack a cheap process model: calderas with crater
//! lakes at hotspots and arcs, mesas and buttes on dry stripped plateaus (seeded next to
//! simulated canyon incision), and tower karst in the wet tropics.

use super::{LandformKind as K, Sculpt, Trace, sort_desc};
use crate::math;
use crate::tectonics::CrustType;

pub(super) fn mesas_and_karst(s: &mut Sculpt<'_>, t: &Trace) {
    mesas(s, t);
    karst(s);
}

fn crust(s: &Sculpt<'_>, c: usize) -> Option<CrustType> {
    let g = s.w.geology.as_ref()?;
    (g.crust.len() == s.n()).then(|| CrustType::from_u8(g.crust[c]))
}

fn ice(s: &Sculpt<'_>, c: usize) -> bool {
    s.w.epoch.as_ref().is_some_and(|e| e.ice[c] >= 0.5)
}

/// Calderas at hotspots and volcanic arcs: a collapsed summit holding a crater lake.
pub(super) fn calderas(s: &mut Sculpt<'_>) {
    let Some(g) = s.w.geology.as_ref() else {
        return;
    };
    if s.hy.is_none() || g.crust.len() != s.n() {
        return;
    }
    let n = s.n();
    let hot: Vec<usize> = g
        .hotspots
        .iter()
        .map(|&p| s.mesh.nearest(p, None) as usize)
        .collect();
    let near_hot = |c: usize| {
        hot.iter()
            .any(|&h| s.mesh.dist(h, c) < 2.5 * s.mesh.spacing)
    };
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| {
            s.e0[c] > 700.0
                && s.lake(c) == 0
                && !ice(s, c)
                && s.mesh
                    .neighbors(c)
                    .iter()
                    .all(|&j| s.e0[j as usize] <= s.e0[c])
                && (near_hot(c)
                    || (crust(s, c) == Some(CrustType::VolcanicArc) && s.e0[c] > 1500.0))
        })
        .map(|c| {
            let bonus = if near_hot(c) { 1.5 } else { 1.0 };
            (s.e0[c] * bonus, c)
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, c) in &cand {
        if s.at_cap(K::Caldera) {
            break;
        }
        if !s.free(c) || s.near_claimed(c, 4) {
            continue;
        }
        let rim: Vec<usize> = s.mesh.neighbors(c).iter().map(|&j| j as usize).collect();
        if rim
            .iter()
            .any(|&j| s.lake(j) != 0 || s.e[j] < 0.0 || !s.free(j))
        {
            continue;
        }
        let outlet = *rim
            .iter()
            .min_by(|&&a, &&b| s.e[a].total_cmp(&s.e[b]).then(a.cmp(&b)))
            .expect("rim");
        let saved: Vec<(usize, f32)> = rim.iter().map(|&j| (j, s.e[j])).collect();
        // Steepen the rim (except the breach), then collapse the floor.
        for &j in &rim {
            if j != outlet {
                let v = s.e[j] + 60.0 + 40.0 * (0.5 + 0.5 * s.noise(j, 121, 1.0) as f32);
                s.raise(j, v);
            }
        }
        let level = s.e[outlet];
        let depth = (0.3 * (s.e0[c] - level) + 250.0).clamp(250.0, 700.0);
        if s.make_lake(&[c], outlet, level, |_| depth).is_some() {
            let mut cells = vec![c as u32];
            cells.extend(rim.iter().map(|&j| j as u32));
            s.record(K::Caldera, cells, c, score);
        } else {
            for (j, v) in saved {
                s.e[j] = v;
            }
        }
    }
}

/// Mesas and buttes: flat-topped remnants on dry, stripped sedimentary plateaus.
fn mesas(s: &mut Sculpt<'_>, t: &Trace) {
    let n = s.n();
    let ok = |s: &Sculpt<'_>, c: usize| {
        s.e0[c] > 500.0
            && s.e0[c] < 2600.0
            && s.relief0[c] > 60.0
            && s.relief0[c] < 700.0
            && s.lake(c) == 0
            && s.free(c)
            && t.incision[c] < 50.0
            && s.aridity(c).is_some_and(|a| a < 0.3)
            && s.t_ann(c) > 5.0
            && !matches!(
                crust(s, c),
                Some(CrustType::VolcanicArc | CrustType::Oceanic)
            )
    };
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| ok(s, c))
        .map(|c| {
            let k = s.rings(&[c], 2, |j| ok(s, j)).len();
            // Prefer plateaus next to a canyon.
            let canyon = s
                .rings(&[c], 3, |_| true)
                .iter()
                .any(|&(j, _)| t.incision[j] > 300.0);
            (k as f32 * if canyon { 2.0 } else { 1.0 }, c)
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, seed) in &cand {
        if s.at_cap(K::Mesa) || score < 10.0 {
            break;
        }
        if !s.free(seed) || s.near_claimed(seed, 2) || !apart(s, K::Mesa, seed) {
            continue;
        }
        let region: Vec<usize> = s
            .rings(&[seed], 2, |j| ok(s, j))
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        let step = 220.0f32;
        let mut cells = Vec::new();
        for &c in &region {
            // Caprock terraces; stripped ground between mesas drops a step.
            let e = s.e[c];
            let terrace = (e / step).floor() * step + 0.15 * step;
            let stripped = s.order(c) > 0 || s.noise(c, 131, 1.8) < -0.05;
            let v = if stripped {
                terrace - step
            } else {
                terrace.min(e)
            };
            s.lower(c, v.min(e));
            cells.push(c as u32);
        }
        s.record(K::Mesa, cells, seed, score);
    }
}

/// Tower karst: limestone pinnacles in warm, wet lowlands on old continental shelves.
fn karst(s: &mut Sculpt<'_>) {
    let n = s.n();
    let ok = |s: &Sculpt<'_>, c: usize| {
        s.e0[c] > 20.0
            && s.e0[c] < 700.0
            && s.relief0[c] < 400.0
            && s.lake(c) == 0
            && s.free(c)
            && s.t_ann(c) > 19.0
            && s.aridity(c).is_some_and(|a| a > 1.0)
            && matches!(
                crust(s, c),
                Some(CrustType::Continental | CrustType::Craton)
            )
    };
    let mut cand: Vec<(f32, usize)> = (0..n)
        .filter(|&c| ok(s, c))
        .map(|c| {
            (
                s.rings(&[c], 2, |j| ok(s, j)).len() as f32 + s.aridity(c).unwrap_or(1.0).min(3.0),
                c,
            )
        })
        .collect();
    sort_desc(&mut cand);
    for &(score, seed) in &cand {
        if s.at_cap(K::Karst) || score < 12.0 {
            break;
        }
        if !s.free(seed) || s.near_claimed(seed, 3) || !apart(s, K::Karst, seed) {
            continue;
        }
        let region: Vec<usize> = s
            .rings(&[seed], 2, |j| ok(s, j))
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        if region.iter().filter(|&&c| s.order(c) == 0).count() < 6 {
            continue;
        }
        let mut cells = Vec::new();
        for &c in &region {
            if s.order(c) > 0 {
                continue;
            }
            let t = s.noise(c, 141, 2.2);
            if t > 0.05 {
                let v = s.e[c] + (140.0 * math::smoothstep(0.05, 0.5, t)) as f32;
                s.raise(c, v);
            }
            cells.push(c as u32);
        }
        if cells.len() >= 6 {
            s.record(K::Karst, cells, seed, score);
        }
    }
}

/// Rule-placed kinds name separate provinces: no two within 2000 km of each other.
fn apart(s: &Sculpt<'_>, kind: K, c: usize) -> bool {
    s.features
        .iter()
        .filter(|f| f.kind == kind)
        .all(|f| s.dist_km(c, f.name_hint_cell as usize) > 2000.0)
}
