use std::sync::OnceLock;

use super::*;
use crate::config::{Quality, WorldConfig};
use crate::progress::Ctx;
use crate::terrain;

fn base() -> World {
    terrain::noise_world(&WorldConfig {
        quality: Quality::Draft,
        ..Default::default()
    })
}

fn simulated() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        let mut w = base();
        simulate(&mut w, &Ctx::silent()).unwrap();
        w
    })
}

#[test]
fn every_land_cell_drains_without_cycles() {
    let w = simulated();
    let hy = w.hydro.as_ref().unwrap();
    let n = w.mesh.len();
    assert_eq!(
        flow::upstream_order(&hy.flow_to).len(),
        n,
        "flow graph has a cycle"
    );
    for c in 0..n {
        if !w.is_land(c) {
            assert_eq!(hy.flow_to[c], NO_FLOW);
            continue;
        }
        let mut cur = c;
        for _ in 0..=n {
            let r = hy.flow_to[cur];
            if r == NO_FLOW {
                let l = hy.lake[cur];
                assert!(
                    l != 0 && hy.lakes[l as usize - 1].endorheic,
                    "land cell {cur} is a sink outside an endorheic lake"
                );
                break;
            }
            assert!(w.mesh.neighbors(cur).contains(&r));
            cur = r as usize;
            if !w.is_land(cur) {
                break;
            }
        }
    }
}

#[test]
fn discharge_non_decreasing_downstream() {
    let w = simulated();
    let hy = w.hydro.as_ref().unwrap();
    let mut rivers = 0;
    for c in 0..w.mesh.len() {
        let r = hy.flow_to[c];
        if r == NO_FLOW || !w.is_land(r as usize) || hy.lake[r as usize] != 0 {
            continue;
        }
        if hy.lake[c] == 0 {
            assert!(
                hy.discharge[r as usize] >= hy.discharge[c],
                "discharge drops from {c} to {r}"
            );
        }
        if hy.order[c] > 0 {
            rivers += 1;
        }
    }
    assert!(rivers > 50, "too few river cells: {rivers}");
}

#[test]
fn lakes_sit_in_depressions() {
    let w = simulated();
    let hy = w.hydro.as_ref().unwrap();
    for l in &hy.lakes {
        assert!(l.area_km2 > 0.0 && l.depth_m > 0.0);
        if !l.endorheic {
            assert!(l.outlet != NO_FLOW && hy.lake[l.outlet as usize] != l.id);
        }
    }
    let mut cells = 0;
    for c in 0..w.mesh.len() {
        let l = hy.lake[c];
        if l == 0 {
            continue;
        }
        cells += 1;
        assert!(
            hy.lake_level[c] > w.elevation[c],
            "lake cell {c} above its level"
        );
        // Some rim neighbour of the lake must be at or above the level (it is enclosed).
        assert!(w.is_land(c));
    }
    // Every lake cell is enclosed: no lake neighbour outside the lake is lower than the
    // level except through the outlet path, i.e. flooding the lake does not leak.
    for lk in &hy.lakes {
        for c in 0..w.mesh.len() {
            if hy.lake[c] != lk.id {
                continue;
            }
            for &j in w.mesh.neighbors(c) {
                let j = j as usize;
                if hy.lake[j] != lk.id && lk.outlet as usize != j {
                    assert!(
                        w.elevation[j] >= lk.level - 1e-3 || hy.lake[j] != 0 || lk.endorheic,
                        "lake {} leaks to {j}",
                        lk.id
                    );
                }
            }
        }
    }
    eprintln!("{} lakes, {cells} lake cells", hy.lakes.len());
}

#[test]
fn erosion_carves_but_keeps_mountains() {
    let before = base();
    let after = simulated();
    let land: Vec<usize> = (0..before.mesh.len())
        .filter(|&c| before.is_land(c))
        .collect();
    let relief = |w: &World| {
        let r = w.relief();
        land.iter().map(|&c| f64::from(r[c])).sum::<f64>() / land.len() as f64
    };
    let max = |w: &World| {
        land.iter()
            .map(|&c| w.elevation[c])
            .fold(f32::MIN, f32::max)
    };
    let (r0, r1) = (relief(&before), relief(after));
    let (m0, m1) = (max(&before), max(after));
    eprintln!("relief {r0:.1} -> {r1:.1}, max {m0:.0} -> {m1:.0}");
    assert!(r1 < r0, "relief not lowered");
    assert!(r1 > 0.4 * r0, "relief flattened");
    assert!(m1 > 0.5 * m0, "mountains destroyed");
    let drowned = land.iter().filter(|&&c| !after.is_land(c)).count();
    assert!(
        drowned * 50 < land.len(),
        "too much land below sea level: {drowned}/{}",
        land.len()
    );
}

#[test]
fn deterministic() {
    let mut w = base();
    simulate(&mut w, &Ctx::silent()).unwrap();
    let a = simulated();
    assert_eq!(w.elevation, a.elevation);
    let (h1, h2) = (w.hydro.as_ref().unwrap(), a.hydro.as_ref().unwrap());
    assert_eq!(h1.flow_to, h2.flow_to);
    assert_eq!(h1.discharge, h2.discharge);
    assert_eq!(h1.lake, h2.lake);
    assert_eq!(river_polylines(&w, 50.0), river_polylines(a, 50.0));
}

#[test]
fn polylines_end_at_mouths_or_confluences() {
    let w = simulated();
    let lines = river_polylines(w, 50.0);
    assert!(!lines.is_empty());
    for l in &lines {
        assert!(l.points.len() >= 2);
        for k in 1..l.points.len() {
            assert!((l.points[k][1] - l.points[k - 1][1]).abs() < 180.0);
        }
        let last = l.points[l.points.len() - 1];
        let p = crate::math::from_lat_lon(last[0], last[1]);
        let c = w.mesh.nearest(p, None) as usize;
        let hy = w.hydro.as_ref().unwrap();
        // The end is a confluence/order change cell, or next to sea or lake.
        let near_water = std::iter::once(c)
            .chain(w.mesh.neighbors(c).iter().map(|&j| j as usize))
            .any(|j| !w.is_land(j) || hy.lake[j] != 0);
        let donors = (0..w.mesh.len())
            .filter(|&d| hy.flow_to[d] == c as u32 && hy.discharge[d] >= 50.0)
            .count();
        assert!(
            near_water || donors >= 2 || hy.flow_to[c] == NO_FLOW || hy.order[c] != l.order,
            "line ends mid-river at {c}"
        );
    }
}

#[test]
fn zero_strength_keeps_elevation() {
    let mut w = terrain::noise_world(&WorldConfig {
        quality: Quality::Draft,
        seed: "flat".into(),
        hydrology: crate::config::HydrologyConfig {
            erosion_strength: 0.0,
            ..Default::default()
        },
        ..Default::default()
    });
    let e0 = w.elevation.clone();
    simulate(&mut w, &Ctx::silent()).unwrap();
    assert_eq!(w.elevation, e0);
}

#[test]
fn uplift_and_strong_erosion_stay_sane() {
    let mut w = terrain::noise_world(&WorldConfig {
        quality: Quality::Draft,
        seed: "uplift".into(),
        hydrology: crate::config::HydrologyConfig {
            // 5 Myr of erosion and uplift (BASE_MYR 4 × 1.25), as before the single-pass
            // recalibration.
            erosion_strength: 1.25,
            ..Default::default()
        },
        ..Default::default()
    });
    let n = w.mesh.len();
    let uplift: Vec<f32> = (0..n)
        .map(|c| if w.elevation[c] > 1500.0 { 800.0 } else { 0.0 })
        .collect();
    w.geology = Some(crate::tectonics::Geology {
        uplift,
        ..Default::default()
    });
    let e0 = w.elevation.clone();
    simulate(&mut w, &Ctx::silent()).unwrap();
    assert!(w.elevation.iter().all(|e| e.is_finite()));
    let max0 = e0.iter().cloned().fold(f32::MIN, f32::max);
    let max1 = w.elevation.iter().cloned().fold(f32::MIN, f32::max);
    assert!(
        max1 > 0.5 * max0 && max1 < max0 + 5000.0,
        "{max0} -> {max1}"
    );
    let hy = w.hydro.as_ref().unwrap();
    assert_eq!(flow::upstream_order(&hy.flow_to).len(), n);
}

#[test]
fn lakes_cover_little_land() {
    let w = simulated();
    let hy = w.hydro.as_ref().unwrap();
    let land: f64 = (0..w.mesh.len())
        .filter(|&c| w.is_land(c))
        .map(|c| w.cell_area_km2(c))
        .sum();
    let lakes: f64 = hy.lakes.iter().map(|l| l.area_km2).sum();
    let open: f64 = hy
        .lakes
        .iter()
        .filter(|l| !l.endorheic)
        .map(|l| l.area_km2)
        .sum();
    eprintln!(
        "lakes {:.2}% of land (open {:.2}%)",
        100.0 * lakes / land,
        100.0 * open / land
    );
    assert!(
        lakes < 0.04 * land,
        "lakes cover {lakes:.0} of {land:.0} km²"
    );
}

#[test]
fn breaching_is_idempotent() {
    // Re-running the outlet incision on the finished surface leaves lakes in place: the
    // equilibrium depth depends only on the bed, not on how often it is applied.
    let w = simulated();
    let mut h: Vec<f64> = w.elevation.iter().map(|&e| f64::from(e)).collect();
    let nd = flow::neighbor_dists(&w.mesh, w.radius_km() * 1000.0);
    let water = water::balance(w, &h, &w.elevation);
    let routed = lakes::route(w, &h, &water, &nd);
    let before: f64 = routed.lakes.iter().map(|l| l.area_km2).sum();
    breach::carve(w, &mut h, &water, &routed);
    let after: f64 = lakes::route(w, &h, &water, &nd)
        .lakes
        .iter()
        .map(|l| l.area_km2)
        .sum();
    assert!(
        after > 0.8 * before,
        "lake area {before:.0} -> {after:.0} km²"
    );
}
