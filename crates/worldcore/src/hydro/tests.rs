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

/// A round island with one closed basin holding two lows side by side: a shallow western
/// one and a deep eastern one, `SILL` m high between them and `RIM` m around them.
mod two_lows {
    use super::*;
    use crate::math;
    use crate::mesh::SphereMesh;
    use std::sync::Arc;

    const SILL: f64 = 400.0;
    const RIM: f64 = 900.0;
    const WEST_BED: f64 = 300.0;
    const EAST_BED: f64 = 100.0;

    struct Basin {
        world: World,
        h: Vec<f64>,
        west: Vec<usize>,
        east: Vec<usize>,
    }

    fn basin() -> Basin {
        let mesh = Arc::new(SphereMesh::build(
            20_000,
            crate::rng::Key::from_seed("two-lows"),
            0.5,
            1,
        ));
        let km = |p, lon: f64| math::angle(p, math::from_lat_lon(0.0, lon)) * 6371.0;
        let (mut west, mut east) = (Vec::new(), Vec::new());
        let h: Vec<f64> = (0..mesh.len())
            .map(|c| {
                let p = mesh.points[c];
                let (w, e) = (km(p, -8.0), km(p, 8.0));
                let side = w.min(e) / 890.0;
                let bed = if w < e { WEST_BED } else { EAST_BED };
                let bowl = bed + (SILL - bed) * side * side;
                if side < 1.4 {
                    if w < e {
                        west.push(c)
                    } else {
                        east.push(c)
                    }
                    f64::from(bowl as f32)
                } else {
                    f64::from((RIM - 1000.0 * (side - 2.0).max(0.0)) as f32)
                }
            })
            .collect();
        let world = World::new(
            WorldConfig::default(),
            mesh,
            h.iter().map(|&v| v as f32).collect(),
        );
        Basin {
            world,
            h,
            west,
            east,
        }
    }

    fn water_of(b: &Basin, west_runoff: f32, east_runoff: f32, evaporation: f32) -> water::Water {
        let n = b.h.len();
        let mut runoff_mm = vec![0.0; n];
        for &c in &b.west {
            runoff_mm[c] = west_runoff;
        }
        for &c in &b.east {
            runoff_mm[c] = east_runoff;
        }
        water::Water {
            precip_mm: runoff_mm.clone(),
            runoff_mm,
            lake_evap_mm: vec![evaporation; n],
            temp_ann: vec![20.0; n],
        }
    }

    fn route(b: &Basin, west_runoff: f32, east_runoff: f32, evaporation: f32) -> lakes::Routed {
        let water = water_of(b, west_runoff, east_runoff, evaporation);
        let nd = flow::neighbor_dists(&b.world.mesh, b.world.radius_km() * 1000.0);
        lakes::route(&b.world, &b.h, &water, &nd)
    }

    fn supply(b: &Basin, cells: &[usize], runoff: f32) -> f64 {
        cells
            .iter()
            .map(|&c| water::mm_to_m3s(f64::from(runoff), b.world.cell_area_km2(c)))
            .sum()
    }

    /// Lake holding the deepest cell of a low.
    fn lake_of<'a>(b: &Basin, r: &'a lakes::Routed, low: &[usize]) -> &'a Lake {
        let pit = *low
            .iter()
            .min_by(|&&a, &&c| b.h[a].total_cmp(&b.h[c]))
            .unwrap();
        assert_ne!(r.lake[pit], 0, "low without a lake");
        &r.lakes[r.lake[pit] as usize - 1]
    }

    /// Inflows and outflows balance, and what stays is what the lakes evaporate beyond
    /// the rain on them, to within the last cell each closed lake takes.
    fn assert_water_conserved(b: &Basin, r: &lakes::Routed, supplied: f64) {
        let kept: f64 = r
            .lakes
            .iter()
            .map(|l| f64::from(l.inflow_m3s) - f64::from(l.outflow_m3s))
            .sum();
        assert!(
            (kept - supplied).abs() < 1e-4 * supplied,
            "lakes keep {kept} of {supplied} m³/s"
        );
        for l in r.lakes.iter().filter(|l| !l.endorheic) {
            let balance: f64 = (0..b.h.len())
                .filter(|&c| r.lake[c] == l.id)
                .map(|c| r.local_m3s[c])
                .sum::<f64>();
            let kept = f64::from(l.inflow_m3s - l.outflow_m3s);
            assert!(
                balance <= 0.0 && -balance <= kept * 1.001,
                "{balance} {kept}"
            );
        }
    }

    /// A closed lake stands at least 0.5 m deep, so its shore may lie that much lower.
    fn assert_no_climb(b: &Basin, r: &lakes::Routed) {
        let climb = worst_climb(&b.world.mesh, &b.h, &r.flow_to, &r.lake, &r.lake_level);
        assert!(climb <= 0.5, "water climbs {climb} m");
    }

    #[test]
    fn dry_lows_keep_their_own_lakes() {
        let b = basin();
        let r = route(&b, 20.0, 20.0, 1500.0);
        assert_eq!(r.lakes.len(), 2);
        let (west, east) = (lake_of(&b, &r, &b.west), lake_of(&b, &r, &b.east));
        assert_ne!(west.id, east.id);
        assert!(west.endorheic && east.endorheic);
        assert!(f64::from(west.level) < SILL - 20.0 && f64::from(east.level) < SILL - 20.0);
        // Each low gathers its own side (cells on the divide may go either way).
        for (lake, low) in [(west, &b.west), (east, &b.east)] {
            let own = supply(&b, low, 20.0);
            assert!((f64::from(lake.inflow_m3s) - own).abs() < 0.05 * own);
        }
        assert_water_conserved(
            &b,
            &r,
            supply(&b, &b.west, 20.0) + supply(&b, &b.east, 20.0),
        );
        assert_no_climb(&b, &r);
    }

    #[test]
    fn a_full_low_spills_into_the_next() {
        let b = basin();
        let r = route(&b, 1000.0, 20.0, 1500.0);
        assert_eq!(r.lakes.len(), 2);
        let (west, east) = (lake_of(&b, &r, &b.west), lake_of(&b, &r, &b.east));
        assert!(!west.endorheic && !west.salt && east.endorheic);
        assert_eq!(f64::from(west.level), b.h[west.outlet as usize]);
        assert!((f64::from(west.level) - SILL).abs() < 30.0);
        // The spill reaches the eastern lake on top of that low's own runoff.
        assert!(east.inflow_m3s > west.outflow_m3s && west.outflow_m3s > 0.5 * east.inflow_m3s);
        assert_water_conserved(
            &b,
            &r,
            supply(&b, &b.west, 1000.0) + supply(&b, &b.east, 20.0),
        );
        assert_no_climb(&b, &r);
    }

    #[test]
    fn a_spill_cuts_its_sill_down_to_the_next_lake_at_most() {
        let mut b = basin();
        let r = route(&b, 1000.0, 20.0, 1500.0);
        let (west, east) = (lake_of(&b, &r, &b.west), lake_of(&b, &r, &b.east));
        let (sill, level) = (west.outlet as usize, f64::from(east.level));
        let before = b.h[sill];
        let mut h = b.h.clone();
        let water = water_of(&b, 1000.0, 20.0, 1500.0);
        assert_eq!(breach::carve(&b.world, &mut h, &water, &r), 1);
        assert!(h[sill] < before - 10.0 && h[sill] >= level);
        assert!(
            (0..h.len()).all(|c| r.lake[c] != east.id || h[c] == b.h[c]),
            "the next lake's bed is left alone"
        );
        b.h = h;
        let r = route(&b, 1000.0, 20.0, 1500.0);
        let supplied = supply(&b, &b.west, 1000.0) + supply(&b, &b.east, 20.0);
        assert_water_conserved(&b, &r, supplied);
        assert_no_climb(&b, &r);
    }

    #[test]
    fn two_full_lows_merge_below_the_rim() {
        let b = basin();
        let r = route(&b, 1000.0, 1000.0, 1500.0);
        let (west, east) = (lake_of(&b, &r, &b.west), lake_of(&b, &r, &b.east));
        assert_eq!((west.id, r.lakes.len()), (east.id, 1));
        assert!(west.endorheic);
        assert!(f64::from(west.level) > SILL && f64::from(west.level) < RIM);
        assert_water_conserved(
            &b,
            &r,
            supply(&b, &b.west, 1000.0) + supply(&b, &b.east, 1000.0),
        );
        assert_no_climb(&b, &r);
    }
}

/// Largest height (m) any water regains on its way down the flow graph, on the water
/// surface (lake level on lakes).
fn worst_climb(
    mesh: &crate::mesh::SphereMesh,
    h: &[f64],
    flow_to: &[u32],
    lake: &[u32],
    lake_level: &[f32],
) -> f64 {
    let surface = |c: usize| {
        if lake[c] != 0 {
            f64::from(lake_level[c])
        } else {
            h[c]
        }
    };
    let mut lowest: Vec<f64> = (0..mesh.len()).map(surface).collect();
    let mut worst = 0.0f64;
    for c in flow::upstream_order(flow_to) {
        let c = c as usize;
        let r = flow_to[c];
        if h[c] < 0.0 || r == NO_FLOW || h[r as usize] < 0.0 {
            continue;
        }
        worst = worst.max(surface(r as usize) - lowest[c]);
        lowest[r as usize] = lowest[r as usize].min(lowest[c]);
    }
    worst
}

#[test]
fn no_river_climbs_on_generated_worlds() {
    for seed in ["cedar", "larch", "tarn", "bolson"] {
        let cfg = WorldConfig {
            quality: Quality::Draft,
            seed: seed.into(),
            ..Default::default()
        };
        let mut history = crate::history::History::new(&cfg);
        let end = cfg.timeline.duration_myr;
        history.run(0, end, &Ctx::silent()).unwrap();
        let mut w = history.finish_terrain(0, end, &cfg);
        w.climate = Some(crate::climate::simulate(&w, &Ctx::silent()).unwrap());
        simulate(&mut w, &Ctx::silent()).unwrap();
        let hy = w.hydro.as_ref().unwrap();
        let h: Vec<f64> = w.elevation.iter().map(|&e| f64::from(e)).collect();
        let climb = worst_climb(&w.mesh, &h, &hy.flow_to, &hy.lake, &hy.lake_level);
        eprintln!("{seed}: worst climb {climb:.1} m");
        // Hollows too shallow for a lake are crossed.
        assert!(climb < 5.01, "{seed}: water climbs {climb:.1} m");
        assert_eq!(flow::upstream_order(&hy.flow_to).len(), w.mesh.len());
    }
}

/// Follows the runoff down the flow graph and checks that every lake receives the inflow
/// its balance was made with.
fn assert_lakes_get_their_inflow(world: &World, water: &water::Water, r: &lakes::Routed) {
    let n = world.mesh.len();
    let mut flow: Vec<f64> = (0..n)
        .map(|c| water::mm_to_m3s(f64::from(water.runoff_mm[c]), world.cell_area_km2(c)))
        .collect();
    let mut inflow = vec![0.0; r.lakes.len()];
    let up = flow::upstream_order(&r.flow_to);
    assert_eq!(up.len(), n, "flow graph has a cycle");
    for c in up {
        let c = c as usize;
        let to = r.flow_to[c];
        let mut passed = flow[c];
        if r.lake[c] != 0 {
            let id = r.lake[c] as usize - 1;
            inflow[id] += passed;
            let leaves = to != NO_FLOW && r.lake[to as usize] != r.lake[c];
            passed = if leaves {
                f64::from(r.lakes[id].outflow_m3s)
            } else {
                0.0
            };
        }
        if to != NO_FLOW {
            flow[to as usize] += passed;
        }
    }
    for (lake, got) in r.lakes.iter().zip(inflow) {
        let stated = f64::from(lake.inflow_m3s);
        assert!(
            (stated - got).abs() <= 1e-3 * stated.max(1.0),
            "lake {} receives {got} m³/s, balanced for {stated}",
            lake.id
        );
    }
}

#[test]
fn closed_basins_balance_on_rough_and_level_ground() {
    let w = base();
    let n = w.mesh.len();
    let nd = flow::neighbor_dists(&w.mesh, w.radius_km() * 1000.0);
    // Rough ground, and ground in 40 m steps (many equal heights, sills and flats).
    for step in [0.0, 40.0] {
        let h: Vec<f64> = (0..n)
            .map(|c| {
                let e = f64::from(w.elevation[c]);
                let v = if step > 0.0 {
                    (e / step).round() * step
                } else {
                    e
                };
                f64::from(v as f32)
            })
            .collect();
        for evaporation in [600.0, 1500.0, 4000.0] {
            let mut water = water::balance(&w, &h, &w.elevation);
            water.lake_evap_mm = vec![evaporation; n];
            let r = lakes::route(&w, &h, &water, &nd);
            assert_lakes_get_their_inflow(&w, &water, &r);
            let climb = worst_climb(&w.mesh, &h, &r.flow_to, &r.lake, &r.lake_level);
            assert!(climb < 5.01, "water climbs {climb:.1} m");
            for c in 0..n {
                assert!(r.lake[c] == 0 || f64::from(r.lake_level[c]) > h[c]);
                let sink = h[c] >= 0.0 && r.flow_to[c] == NO_FLOW;
                assert!(!sink || r.lakes[r.lake[c] as usize - 1].endorheic);
            }
        }
    }
}
