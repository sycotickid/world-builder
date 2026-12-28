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
fn erosion_keeps_the_water_of_the_sea() {
    let (before, after) = (base(), simulated());
    let water = |w: &World| water_volume(&w.elevation, &w.mesh.area, 0.0);
    let held = water(after) / water(&before);
    assert!((held - 1.0).abs() < 1e-4, "{held} of the water");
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

/// A dry world, where the arms of large lakes lose more water than they gather.
#[test]
fn rivers_leave_lakes_with_their_outflow() {
    let (mut open, mut corrected) = (0, 0);
    for seed in ["terraforge", "cedar", "larch", "tarn"] {
        let mut cfg = WorldConfig {
            quality: Quality::Draft,
            seed: seed.into(),
            ..Default::default()
        };
        cfg.hydrology.lake_evaporation_factor = 2.0;
        let mut w = terrain::noise_world(&cfg);
        simulate(&mut w, &Ctx::silent()).unwrap();
        let hy = w.hydro.as_ref().unwrap();
        for lake in hy.lakes.iter().filter(|l| !l.endorheic) {
            let gathered: f32 = (0..w.mesh.len())
                .filter(|&c| hy.lake[c] == lake.id)
                .flat_map(|c| w.mesh.neighbors(c).iter().map(move |&j| (c, j as usize)))
                .filter(|&(c, j)| hy.flow_to[j] == c as u32 && hy.lake[j] != lake.id)
                .map(|(_, j)| hy.discharge[j])
                .sum();
            let exits: Vec<usize> = (0..w.mesh.len())
                .filter(|&c| hy.lake[c] == lake.id && hy.flow_to[c] == lake.outlet)
                .collect();
            assert_eq!(exits.len(), 1, "{seed}: lake {}", lake.id);
            let leaving = hy.discharge[exits[0]];
            assert_eq!(leaving, lake.outflow_m3s, "{seed}: below lake {}", lake.id);
            open += 1;
            corrected += usize::from(gathered > 1.1 * leaving + 1.0);
        }
    }
    assert!(
        open > 20 && corrected > 0,
        "{open} open, {corrected} losing"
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
    use crate::landforms::validate_hydro;
    use crate::math;
    use crate::mesh::SphereMesh;
    use std::sync::Arc;

    const SILL: f64 = 400.0;
    const RIM: f64 = 900.0;
    const WEST_BED: f64 = 300.0;
    const EAST_BED: f64 = 100.0;
    const EVAPORATION: f64 = 1500.0;
    /// Bed of a channel through the ridge between two deep lows (m).
    const CHANNEL: f64 = 300.0;

    struct Basin {
        world: World,
        h: Vec<f64>,
        west: Vec<usize>,
        east: Vec<usize>,
    }

    fn basin() -> Basin {
        basin_with(WEST_BED)
    }

    fn basin_with(west_bed: f64) -> Basin {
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
                let bed = if w < e { west_bed } else { EAST_BED };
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

    fn water_of(b: &Basin, west_runoff: f32, east_runoff: f32) -> water::Water {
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
            lake_evap_mm: vec![EVAPORATION as f32; n],
            temp_ann: vec![20.0; n],
        }
    }

    fn route(b: &Basin, west_runoff: f32, east_runoff: f32) -> lakes::Routed {
        let water = water_of(b, west_runoff, east_runoff);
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

    /// The supply stays in the lakes, and each lake's area evaporates (rain equals runoff
    /// here) exactly what it keeps.
    fn assert_water_conserved(r: &lakes::Routed, supplied: f64) {
        let mut total = 0.0;
        for l in &r.lakes {
            let kept = f64::from(l.inflow_m3s) - f64::from(l.outflow_m3s);
            let evaporated = water::mm_to_m3s(EVAPORATION, l.area_km2);
            assert!(
                (evaporated - kept).abs() < 1e-4 * kept,
                "lake {} evaporates {evaporated} of {kept} m³/s",
                l.id
            );
            total += kept;
        }
        assert!(
            (total - supplied).abs() < 1e-4 * supplied,
            "lakes keep {total} of {supplied} m³/s"
        );
    }

    fn assert_no_climb(b: &Basin, r: &lakes::Routed) {
        let climb = worst_climb(&b.world.mesh, &b.h, &r.flow_to, &r.lake, &r.lake_level);
        assert!(climb <= 0.01 + ROUNDING, "water climbs {climb} m");
    }

    #[test]
    fn dry_lows_keep_their_own_lakes() {
        let b = basin();
        let r = route(&b, 20.0, 20.0);
        assert_eq!(r.lakes.len(), 2);
        let (west, east) = (lake_of(&b, &r, &b.west), lake_of(&b, &r, &b.east));
        assert_ne!(west.id, east.id);
        assert!(west.endorheic && east.endorheic);
        assert!(
            west.salt && east.salt,
            "lakes far below their sills are salt"
        );
        assert!(f64::from(west.level) < SILL - 20.0 && f64::from(east.level) < SILL - 20.0);
        // Each low gathers its own side (cells on the divide may go either way).
        for (lake, low) in [(west, &b.west), (east, &b.east)] {
            let own = supply(&b, low, 20.0);
            assert!((f64::from(lake.inflow_m3s) - own).abs() < 0.05 * own);
        }
        assert_water_conserved(&r, supply(&b, &b.west, 20.0) + supply(&b, &b.east, 20.0));
        assert_no_climb(&b, &r);
    }

    #[test]
    fn a_full_low_spills_into_the_next() {
        let b = basin();
        let r = route(&b, 1000.0, 20.0);
        assert_eq!(r.lakes.len(), 2);
        let (west, east) = (lake_of(&b, &r, &b.west), lake_of(&b, &r, &b.east));
        assert!(!west.endorheic && !west.salt && east.endorheic);
        assert_eq!(f64::from(west.level), b.h[west.outlet as usize]);
        assert!((f64::from(west.level) - SILL).abs() < 30.0);
        // The spill reaches the eastern lake on top of that low's own runoff.
        assert!(east.inflow_m3s > west.outflow_m3s && west.outflow_m3s > 0.5 * east.inflow_m3s);
        assert_water_conserved(&r, supply(&b, &b.west, 1000.0) + supply(&b, &b.east, 20.0));
        assert_no_climb(&b, &r);
    }

    #[test]
    fn a_spill_cuts_its_sill_down_to_the_next_lake_at_most() {
        let mut b = basin();
        let r = route(&b, 1000.0, 20.0);
        let (west, east) = (lake_of(&b, &r, &b.west), lake_of(&b, &r, &b.east));
        let (sill, level) = (west.outlet as usize, f64::from(east.level));
        let before = b.h[sill];
        let mut h = b.h.clone();
        let water = water_of(&b, 1000.0, 20.0);
        assert_eq!(breach::carve(&b.world, &mut h, &water, &r), 1);
        assert!(h[sill] < before - 10.0 && h[sill] >= level);
        assert!(
            (0..h.len()).all(|c| r.lake[c] != east.id || h[c] == b.h[c]),
            "the next lake's bed is left alone"
        );
        b.h = h;
        let r = route(&b, 1000.0, 20.0);
        let supplied = supply(&b, &b.west, 1000.0) + supply(&b, &b.east, 20.0);
        assert_water_conserved(&r, supplied);
        assert_no_climb(&b, &r);
    }

    /// A deep low spilling into a lake that stands high above its bed.
    #[test]
    fn a_high_next_lake_stops_the_cut() {
        let b = basin_with(EAST_BED);
        let r = route(&b, 1000.0, 200.0);
        let (west, east) = (lake_of(&b, &r, &b.west), lake_of(&b, &r, &b.east));
        assert!(!west.endorheic && east.endorheic);
        let (sill, level) = (west.outlet as usize, f64::from(east.level));
        assert!(level > EAST_BED + 100.0 && b.h[sill] > level + 10.0);
        let mut h = b.h.clone();
        let water = water_of(&b, 1000.0, 200.0);
        assert_eq!(breach::carve(&b.world, &mut h, &water, &r), 1);
        assert!(
            (level..level + 1.0).contains(&h[sill]),
            "{} {level}",
            h[sill]
        );
        assert!((0..h.len()).all(|c| h[c] == b.h[c] || h[c] >= level));
    }

    /// Two deep lows with a ridge between them, and every pair of neighboring ridge cells
    /// that leads from one to the other: the first touches only the western low, the
    /// second only the eastern one.
    fn lows_behind_a_ridge() -> (Basin, Vec<[usize; 2]>) {
        let mut b = basin_with(EAST_BED);
        let mesh = b.world.mesh.clone();
        let longitude = |c: usize| math::to_lat_lon(mesh.points[c]).1;
        let on_ridge = |c: usize| longitude(c).abs() < 1.5;
        for c in (0..mesh.len()).filter(|&c| on_ridge(c)) {
            b.h[c] = b.h[c].max(SILL + 150.0);
        }
        let low_beside = |low: &[usize], c: usize| {
            let mut around = mesh.neighbors(c).iter().map(|&j| j as usize);
            around.any(|j| !on_ridge(j) && low.contains(&j) && b.h[j] < CHANNEL)
        };
        let mut pairs = Vec::new();
        for first in (0..mesh.len()).filter(|&c| on_ridge(c)) {
            for second in mesh.neighbors(first).iter().map(|&j| j as usize) {
                if on_ridge(second)
                    && low_beside(&b.west, first)
                    && !low_beside(&b.east, first)
                    && low_beside(&b.east, second)
                    && !low_beside(&b.west, second)
                {
                    pairs.push([first, second]);
                }
            }
        }
        (b, pairs)
    }

    /// Where the way to the outlet is level with the lake for two cells, the lake used to
    /// end at the first and its water left the second.
    #[test]
    fn a_full_low_covers_the_level_ground_before_its_outlet() {
        let (ridge, pairs) = lows_behind_a_ridge();
        let nd = flow::neighbor_dists(&ridge.world.mesh, ridge.world.radius_km() * 1000.0);
        let (mut long, mut short) = (0, 0);
        for channel in pairs {
            let mut water = water_of(&ridge, 800.0, 20.0);
            let mut before = ridge.h.clone();
            for c in channel {
                before[c] = CHANNEL;
                water.runoff_mm[c] = 10_000.0;
            }
            let settled = |h: &[f64]| lakes::route(&ridge.world, h, &water, &nd);
            let checked = |h: &[f64]| {
                let routed = settled(h);
                let west = lake_of(&ridge, &routed, &ridge.west).clone();
                assert_eq!(f64::from(west.level), CHANNEL);
                let mut world = ridge.world.clone();
                world.elevation = h.iter().map(|&v| v as f32).collect();
                let sediment = vec![0.0; h.len()];
                world.hydro = Some(finish(&ridge.world, h, water.clone(), routed, sediment));
                (west, validate_hydro(&world))
            };
            let mut worn = before.clone();
            let lowered = wear_level_sills(&mut worn, &settled(&before));
            let (west, found) = checked(&before);
            if lowered == 0 {
                short += 1;
                assert_eq!(west.outlet as usize, channel[0]);
                found.unwrap();
                continue;
            }
            long += 1;
            assert_eq!(west.outlet as usize, channel[1]);
            found.unwrap_err();
            for c in (0..worn.len()).filter(|&c| worn[c] != before[c]) {
                assert_eq!(c, channel[0]);
                assert!((0.005..0.015).contains(&(before[c] - worn[c])));
            }
            let routed = settled(&worn);
            assert_eq!(routed.lake[channel[0]], routed.lake[west.center as usize]);
            assert_eq!(routed.flow_to[channel[0]] as usize, channel[1]);
            assert_eq!(wear_level_sills(&mut worn.clone(), &routed), 0);
            let (covered, found) = checked(&worn);
            assert_eq!(covered.outlet as usize, channel[1]);
            found.unwrap();
        }
        assert!(long > 0 && short > 0, "{long} long and {short} short ways");
    }

    /// Level ground between two parts of a lake does not lead to the outlet and stays.
    #[test]
    fn level_ground_between_parts_of_a_lake_is_not_worn() {
        let mut b = basin();
        let mut r = route(&b, 1000.0, 20.0);
        let west = lake_of(&b, &r, &b.west).clone();
        let next = |c: usize| r.flow_to[c] as usize;
        let between = (0..b.h.len())
            .filter(|&c| r.lake[c] == west.id && r.lake[next(c)] == west.id)
            .map(next)
            .find(|&c| r.lake[next(c)] == west.id)
            .expect("three cells of the lake in a row");
        r.lake[between] = 0;
        b.h[between] = f64::from(west.level);
        assert_eq!(wear_level_sills(&mut b.h, &r), 0);
    }

    /// A pit of one cell on the slope of the eastern low, too dry to overflow.
    #[test]
    fn closed_pits_inside_a_basin_are_left_alone() {
        let mut b = basin();
        let mesh = b.world.mesh.clone();
        let ring = |c: usize| mesh.neighbors(c).iter().map(|&j| b.h[j as usize]);
        let pit = *b
            .east
            .iter()
            .find(|&&c| ring(c).all(|h| h > EAST_BED + 60.0 && h < SILL - 60.0))
            .unwrap();
        b.h[pit] = f64::from((ring(pit).fold(f64::INFINITY, f64::min) - 20.0) as f32);
        let r = route(&b, 20.0, 20.0);
        let lake = &r.lakes[r.lake[pit] as usize - 1];
        assert!(lake.endorheic && lake.center as usize == pit);
        assert_eq!(r.lakes.len(), 3);
        let mut h = b.h.clone();
        let water = water_of(&b, 20.0, 20.0);
        assert_eq!(breach::carve(&b.world, &mut h, &water, &r), 0);
        assert_eq!(h, b.h);
    }

    #[test]
    fn two_full_lows_merge_below_the_rim() {
        let b = basin();
        let r = route(&b, 1000.0, 1000.0);
        let (west, east) = (lake_of(&b, &r, &b.west), lake_of(&b, &r, &b.east));
        assert_eq!((west.id, r.lakes.len()), (east.id, 1));
        assert!(west.endorheic);
        assert!(f64::from(west.level) > SILL && f64::from(west.level) < RIM);
        assert_water_conserved(
            &r,
            supply(&b, &b.west, 1000.0) + supply(&b, &b.east, 1000.0),
        );
        assert_no_climb(&b, &r);
    }
}

/// A closed basin on ground level at `LevelGround::SILL`, with one-cell lows two cells
/// apart in a row. Every cell loses 1 m³/s as lake surface.
struct LevelGround {
    world: World,
    h: Vec<f64>,
    members: Vec<u32>,
    lows: [usize; 3],
}

struct Settled {
    lakes: Vec<lows::LowLake>,
    flow_to: Vec<u32>,
    climb: f64,
}

impl LevelGround {
    const SILL: f64 = 500.0;

    fn new() -> Self {
        let world = base();
        let mesh = world.mesh.clone();
        let hops = |from: usize| {
            let mut distance = vec![usize::MAX; mesh.len()];
            distance[from] = 0;
            let mut reached = vec![from];
            let mut i = 0;
            while i < reached.len() && distance[reached[i]] < 5 {
                let c = reached[i];
                i += 1;
                for &j in mesh.neighbors(c) {
                    if distance[j as usize] == usize::MAX {
                        distance[j as usize] = distance[c] + 1;
                        reached.push(j as usize);
                    }
                }
            }
            distance
        };
        let second = mesh.len() / 2;
        let from_second = hops(second);
        let first = from_second.iter().position(|&d| d == 2).unwrap();
        let from_first = hops(first);
        let third = (0..mesh.len())
            .find(|&c| from_second[c] == 2 && from_first[c] == 4)
            .unwrap();
        let members: Vec<u32> = (0..mesh.len() as u32)
            .filter(|&c| from_second[c as usize] <= 4)
            .collect();
        let mut h = vec![1000.0; mesh.len()];
        for &c in &members {
            h[c as usize] = Self::SILL;
        }
        Self {
            world,
            h,
            members,
            lows: [first, second, third],
        }
    }

    fn level_cells(&self) -> Vec<usize> {
        let cells = self.members.iter().map(|&c| c as usize);
        cells.filter(|&c| self.h[c] == Self::SILL).collect()
    }

    /// Settles the basin with `water` (cell, m³/s) and checks that every lake evaporates
    /// what it keeps and drains to one sink or its outlet.
    fn settle(&self, water: &[(usize, f64)]) -> Settled {
        let mesh = &*self.world.mesh;
        let n = mesh.len();
        let mut entering = vec![0.0; n];
        for &(c, inflow) in water {
            entering[c] += inflow;
        }
        let nd = flow::neighbor_dists(mesh, self.world.radius_km() * 1000.0);
        let basin = lows::ClosedBasin {
            mesh,
            nd: &nd,
            h: &self.h,
            members: &self.members,
            rim: 600.0,
            entering: &entering,
            loss: &vec![1.0; n],
        };
        let mut flow_to = vec![NO_FLOW; n];
        let lakes = lows::settle(
            &basin,
            &mut vec![NO_FLOW; n],
            &mut flow_to,
            &mut lakes::Marks::new(n),
            &Ctx::silent(),
        )
        .unwrap();
        for lake in &lakes {
            let sinks = lake
                .cells
                .iter()
                .filter(|&&c| flow_to[c as usize] == NO_FLOW);
            let expected = usize::from(lake.outlet == NO_FLOW);
            assert_eq!(sinks.count(), expected, "{water:?}");
            let evaporated: f64 = lake.wet.iter().sum();
            let kept = lake.inflow - lake.outflow;
            assert!(
                (evaporated - kept).abs() < 1e-9,
                "{water:?}: a lake keeps {kept} and evaporates {evaporated}"
            );
        }
        let kept: f64 = lakes.iter().map(|l| l.inflow - l.outflow).sum();
        let supplied: f64 = water.iter().map(|&(_, inflow)| inflow).sum();
        assert!((kept - supplied).abs() < 1e-9, "{water:?}: {kept}");
        let (mut lake, mut level) = (vec![0; n], vec![0.0; n]);
        for (id, l) in lakes.iter().enumerate() {
            for &c in &l.cells {
                lake[c as usize] = id as u32 + 1;
                level[c as usize] = l.level as f32;
            }
        }
        let climb = worst_climb(mesh, &self.h, &flow_to, &lake, &level);
        Settled {
            lakes,
            flow_to,
            climb,
        }
    }
}

/// Water on the sill between the first two lows fills both to the brim, or nearly, and
/// that brim is also their sill to the third.
#[test]
fn lows_that_merge_at_a_level_sill_share_one_sink() {
    let mut ground = LevelGround::new();
    let [first, second, third] = ground.lows;
    for pit in [first, second, third] {
        ground.h[pit] = 450.0;
    }
    for source in ground.members.clone() {
        for inflow in [0.8, 1.5] {
            let settled = ground.settle(&[(first, 0.5), (second, 0.5), (source as usize, inflow)]);
            assert!(settled.climb <= 0.01 + ROUNDING, "{}", settled.climb);
        }
    }
}

/// A shallow hollow beside a full low fills to the same level and belongs to its lake.
#[test]
fn a_full_low_floods_the_hollows_beside_it() {
    let mut ground = LevelGround::new();
    let [first, second, _] = ground.lows;
    ground.h[first] = 450.0;
    ground.h[second] = 450.0;
    let mut flooded = 0;
    for hollow in ground.level_cells() {
        ground.h[hollow] = LevelGround::SILL - 3.0;
        let settled = ground.settle(&[(first, 2.5)]);
        for lake in settled.lakes.iter().filter(|l| l.outlet != NO_FLOW) {
            let mut c = hollow;
            while c != lake.exit as usize && settled.flow_to[c] != NO_FLOW {
                c = settled.flow_to[c] as usize;
            }
            if c == lake.exit as usize {
                assert!(lake.cells.contains(&(hollow as u32)), "hollow {hollow}");
                flooded += 1;
            }
        }
        ground.h[hollow] = LevelGround::SILL;
    }
    assert!(flooded > 0);
}

/// Water leaving a hollow just too shallow for a lake climbs to a lake on level ground.
#[test]
fn a_lake_on_level_ground_adds_no_climb() {
    let mut ground = LevelGround::new();
    let [first, second, _] = ground.lows;
    ground.h[first] = 450.0;
    ground.h[second] = LevelGround::SILL - 4.99;
    let mut worst = 0.0f64;
    for cells in 0..ground.members.len() - 1 {
        let settled = ground.settle(&[(first, cells as f64 + 0.5)]);
        worst = worst.max(settled.climb);
    }
    assert!(
        worst > 4.98 && worst < CLIMB_LIMIT,
        "water climbs {worst} m"
    );
}

/// A canceled run stops before the lows of a basin are balanced.
#[test]
fn canceling_stops_the_routing() {
    let w = base();
    let h: Vec<f64> = w.elevation.iter().map(|&e| f64::from(e)).collect();
    let nd = flow::neighbor_dists(&w.mesh, w.radius_km() * 1000.0);
    let mut water = water::balance(&w, &h, &w.elevation);
    water.lake_evap_mm = vec![4000.0; h.len()];
    let canceled = std::sync::atomic::AtomicBool::new(true);
    let ctx = Ctx::new(&|_, _| {}, &canceled);
    assert!(lakes::route_with(&w, &h, &water, &nd, &ctx).is_err());
}

/// Heights are stored as f32 (m).
const ROUNDING: f64 = 1e-3;

/// Water climbs out of hollows up to 5 m deep, which hold no lake, and at most 1 cm more to
/// a lake on level ground (m). Written out so that no constant of the model can move it.
const CLIMB_LIMIT: f64 = 5.01 + ROUNDING;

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
        assert!(climb < CLIMB_LIMIT, "{seed}: water climbs {climb:.1} m");
        assert_eq!(flow::upstream_order(&hy.flow_to).len(), w.mesh.len());
    }
}

#[test]
fn a_routed_surface_has_no_outlets_left_to_cut() {
    for seed in ["dr-12", "dr-23"] {
        let cfg = WorldConfig {
            quality: Quality::Draft,
            seed: seed.into(),
            ..Default::default()
        };
        let mut history = crate::history::History::new(&cfg);
        let end = cfg.timeline.duration_myr;
        history.run(0, end, &Ctx::silent()).unwrap();
        let mut w = history.finish_terrain(0, end, &cfg);
        let climate = |w: &World| Some(crate::climate::simulate(w, &Ctx::silent()).unwrap());
        w.climate = climate(&w);
        simulate(&mut w, &Ctx::silent()).unwrap();
        w.climate = climate(&w);
        route(&mut w, &Ctx::silent()).unwrap();
        let settled = w.elevation.clone();
        route(&mut w, &Ctx::silent()).unwrap();
        assert!(w.elevation == settled, "{seed}: a repeat cut deeper");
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

/// Every lake keeps what its cells lose, closed lakes lose no more than their inflow and
/// drain to a single sink, and the river below an open lake starts with its outflow.
fn assert_lakes_balance(world: &World, h: &[f64], water: &water::Water, r: &lakes::Routed) {
    let n = world.mesh.len();
    let up = flow::upstream_order(&r.flow_to);
    let discharge = flow::accumulate(&up, &r.flow_to, &r.local_m3s, &r.exits, &|c: usize| {
        h[c] < 0.0
    });
    let mut lost = vec![0.0; r.lakes.len()];
    let mut ends = vec![0; r.lakes.len()];
    for c in (0..n).filter(|&c| r.lake[c] != 0) {
        let id = r.lake[c] as usize - 1;
        let runoff = water::mm_to_m3s(f64::from(water.runoff_mm[c]), world.cell_area_km2(c));
        lost[id] += runoff - r.local_m3s[c];
        let to = r.flow_to[c];
        if to == NO_FLOW || r.lake[to as usize] != r.lake[c] {
            ends[id] += 1;
        }
    }
    let open: Vec<&Lake> = r.lakes.iter().filter(|l| !l.endorheic).collect();
    assert_eq!(open.len(), r.exits.len());
    for (lake, &(exit, _)) in open.iter().zip(&r.exits) {
        assert_eq!(r.flow_to[exit as usize], lake.outlet);
        assert_eq!(
            discharge[exit as usize], lake.outflow_m3s,
            "below lake {}",
            lake.id
        );
    }
    for (id, lake) in r.lakes.iter().enumerate() {
        let kept = f64::from(lake.inflow_m3s) - f64::from(lake.outflow_m3s);
        let scale = f64::from(lake.inflow_m3s).max(1.0);
        assert!(
            (lost[id] - kept).abs() <= 1e-4 * scale,
            "lake {} loses {} of {kept} m³/s",
            lake.id,
            lost[id]
        );
        assert_eq!(ends[id], 1, "lake {} has one outlet or sink", lake.id);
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
            assert_lakes_balance(&w, &h, &water, &r);
            let climb = worst_climb(&w.mesh, &h, &r.flow_to, &r.lake, &r.lake_level);
            assert!(climb < CLIMB_LIMIT, "water climbs {climb:.1} m");
            for c in 0..n {
                assert!(r.lake[c] == 0 || f64::from(r.lake_level[c]) > h[c]);
                let sink = h[c] >= 0.0 && r.flow_to[c] == NO_FLOW;
                assert!(!sink || r.lakes[r.lake[c] as usize - 1].endorheic);
            }
        }
    }
}
