//! Rule-based landforms that still lack a cheap process model: calderas with crater
//! lakes at hotspots and arcs. (Mesas, buttes and karst emerge from the layered cover:
//! `layered`.)

use super::{LandformKind as K, Sculpt, sort_desc};
use crate::tectonics::CrustType;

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
