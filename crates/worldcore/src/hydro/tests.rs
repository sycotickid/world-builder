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
            ground_runoff_mm: runoff_mm.clone(),
            runoff_mm,
            lake_evap_mm: vec![EVAPORATION as f32; n],
            temp_ann: vec![20.0; n],
            ice: vec![None; n],
            melt_m3s: vec![0.0; n],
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
        let climb = worst_climb(&b.world.mesh, &b.h, &r.flow_to, &r.lake, &r.lake_level, &[]);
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

    /// Every chain of `cells` neighboring ridge cells that leads from one low to another:
    /// only its first cell touches `from`, only its last one touches `to`.
    fn channels(
        mesh: &SphereMesh,
        on_ridge: impl Fn(usize) -> bool,
        from: impl Fn(usize) -> bool,
        to: impl Fn(usize) -> bool,
        cells: usize,
    ) -> Vec<Vec<usize>> {
        let around = |c: usize| mesh.neighbors(c).iter().map(|&j| j as usize);
        let fits = |c: usize, index: usize| {
            on_ridge(c)
                && around(c).any(&from) == (index == 0)
                && around(c).any(&to) == (index + 1 == cells)
        };
        let mut chains: Vec<Vec<usize>> = (0..mesh.len())
            .filter(|&c| fits(c, 0))
            .map(|c| vec![c])
            .collect();
        for index in 1..cells {
            chains = chains
                .iter()
                .flat_map(|chain| {
                    around(chain[index - 1])
                        .filter(|&c| fits(c, index))
                        .map(|c| [&chain[..], &[c]].concat())
                        .collect::<Vec<_>>()
                })
                .collect();
        }
        chains
    }

    /// Hydrology of the surface `h` routed as `r`, checked like a finished world.
    fn check_routed(
        b: &Basin,
        h: &[f64],
        water: &water::Water,
        r: lakes::Routed,
    ) -> Result<(), String> {
        let mut world = b.world.clone();
        world.elevation = h.iter().map(|&v| v as f32).collect();
        world.hydro = Some(finish(&b.world, h, water.clone(), r, vec![0.0; h.len()]));
        validate_hydro(&world)
    }

    /// Where the way to the outlet is level with the lake, the lake used to end at its
    /// first cell and its water left the last.
    #[test]
    fn a_full_low_covers_the_level_ground_before_its_outlet() {
        let mut ways_worn = [0; 3];
        for (cells, half_width) in [(2, 1.5), (3, 2.2)] {
            let mut ridge = basin_with(EAST_BED);
            let mesh = ridge.world.mesh.clone();
            let nd = flow::neighbor_dists(&mesh, ridge.world.radius_km() * 1000.0);
            let longitude = |c: usize| math::to_lat_lon(mesh.points[c]).1;
            let on_ridge = |c: usize| longitude(c).abs() < half_width;
            for c in (0..mesh.len()).filter(|&c| on_ridge(c)) {
                ridge.h[c] = ridge.h[c].max(SILL + 150.0);
            }
            let west = |c: usize| ridge.h[c] < CHANNEL && ridge.west.contains(&c);
            let east = |c: usize| ridge.h[c] < CHANNEL && ridge.east.contains(&c);
            for channel in channels(&mesh, on_ridge, west, east, cells) {
                let mut water = water_of(&ridge, 800.0, 20.0);
                let mut before = ridge.h.clone();
                for &c in &channel {
                    before[c] = CHANNEL;
                    water.runoff_mm[c] = 10_000.0;
                }
                let settled = |h: &[f64]| lakes::route(&ridge.world, h, &water, &nd);
                let r = settled(&before);
                let lake = lake_of(&ridge, &r, &ridge.west).clone();
                assert_eq!(f64::from(lake.level), CHANNEL);
                let outlet = lake.outlet as usize;
                let way = channel.iter().position(|&c| c == outlet).unwrap();
                ways_worn[way] += 1;

                let mut worn = before.clone();
                assert_eq!(wear_level_sills(&mut worn, &r), way);
                let found = check_routed(&ridge, &before, &water, r);
                assert_eq!(found.is_err(), way > 0, "{found:?}");
                for c in 0..worn.len() {
                    let depth = before[c] - worn[c];
                    if channel[..way].contains(&c) {
                        assert!((0.005..0.015).contains(&depth), "{depth} m");
                    } else {
                        assert_eq!(depth, 0.0);
                    }
                }
                let r = settled(&worn);
                let lake = lake_of(&ridge, &r, &ridge.west);
                assert_eq!(lake.outlet as usize, outlet);
                assert!(channel[..way].iter().all(|&c| r.lake[c] == lake.id));
                assert_eq!(wear_level_sills(&mut worn.clone(), &r), 0);
                check_routed(&ridge, &worn, &water, r).unwrap();
            }
        }
        assert!(ways_worn.iter().all(|&ways| ways > 0), "{ways_worn:?}");
    }

    /// A lake that grows over its level way evaporates more. Two lows below it that were
    /// just full enough to share a lake then part, and the way between them is level too.
    #[test]
    fn sills_are_worn_until_none_is_left() {
        const UPPER: f64 = 390.0;
        const LOWER: f64 = 250.0;
        let mut b = basin_with(EAST_BED);
        let mesh = b.world.mesh.clone();
        let nd = flow::neighbor_dists(&mesh, b.world.radius_km() * 1000.0);
        let place = |c: usize| math::to_lat_lon(mesh.points[c]);
        let on_ridge = |c: usize| place(c).1.abs() < 1.5;
        let on_spur = |c: usize| !on_ridge(c) && place(c).1 > 0.0 && place(c).0.abs() < 1.5;
        for c in (0..mesh.len()).filter(|&c| on_ridge(c) || on_spur(c)) {
            b.h[c] = b.h[c].max(SILL + 150.0);
        }
        let west = |c: usize| b.h[c] < UPPER && b.west.contains(&c);
        let east = |c: usize, level: f64| b.h[c] < level && b.east.contains(&c);
        // Channels whose first cell has the lower id: their second cell is the outlet.
        let long_way = |ridge: &dyn Fn(usize) -> bool,
                        from: &dyn Fn(usize) -> bool,
                        to: &dyn Fn(usize) -> bool| {
            let ways = channels(&mesh, ridge, from, to, 2);
            ways.into_iter().find(|way| way[0] < way[1])
        };
        let (upper, lower) = [1.0, -1.0]
            .into_iter()
            .find_map(|side| {
                let near = |c: usize, level: f64| east(c, level) && place(c).0 * side > 0.0;
                let far = |c: usize| east(c, LOWER) && place(c).0 * side < 0.0;
                let upper = long_way(&on_ridge, &west, &|c| near(c, UPPER))?;
                let lower = long_way(&on_spur, &|c| near(c, LOWER), &far)?;
                Some((upper, lower))
            })
            .expect("two channels with a long way");
        let mut ground = b.h.clone();
        upper.iter().for_each(|&c| ground[c] = UPPER);
        lower.iter().for_each(|&c| ground[c] = LOWER);

        let mut parted = 0;
        // Each step adds less water than one more cell of the upper lake evaporates.
        for runoff in (600..1200).step_by(5) {
            let water = water_of(&b, runoff as f32, 20.0);
            let mut once = ground.clone();
            let first = lakes::route(&b.world, &once, &water, &nd);
            wear_level_sills(&mut once, &first);
            let second = lakes::route(&b.world, &once, &water, &nd);
            parted += usize::from(wear_level_sills(&mut once.clone(), &second) > 0);

            let mut h = ground.clone();
            let ctx = Ctx::silent();
            let r = route_wearing_sills(&b.world, &mut h, &water, &nd, None, &ctx).unwrap();
            assert_eq!(wear_level_sills(&mut h.clone(), &r), 0);
            check_routed(&b, &h, &water, r).unwrap();
        }
        assert!(parted > 0, "one round was always enough");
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

    const RAIN: f32 = 4000.0;

    /// Rain on both lows, with ice `rise` m high above the bed wherever `iced` holds.
    fn iced_water(b: &Basin, rise: f32, iced: impl Fn(usize) -> bool) -> water::Water {
        let mut water = water_of(b, RAIN, RAIN);
        for c in (0..b.h.len()).filter(|&c| b.h[c] >= 0.0 && iced(c)) {
            water.ice[c] = Some(rise);
        }
        water
    }

    /// Lets the ice carry its snow away and routes the rest. Returns the ice lost to the sea.
    fn route_iced(b: &Basin, water: &mut water::Water) -> (lakes::Routed, f64) {
        let nd = flow::neighbor_dists(&b.world.mesh, b.world.radius_km() * 1000.0);
        let calved = ice::drain(&b.world, &b.h, &nd, water);
        (lakes::route(&b.world, &b.h, water, &nd), calved)
    }

    fn all_rain(b: &Basin) -> f64 {
        supply(b, &b.west, RAIN) + supply(b, &b.east, RAIN)
    }

    fn assert_all_water_leaves(b: &Basin, water: &water::Water, r: &lakes::Routed, calved: f64) {
        let mesh = &b.world.mesh;
        let hydro = finish(&b.world, &b.h, water.clone(), r.clone(), vec![]);
        let to_sea: f64 = (0..mesh.len())
            .filter(|&c| b.h[c] >= 0.0)
            .filter(|&c| hydro.flow_to[c] != NO_FLOW && b.h[hydro.flow_to[c] as usize] < 0.0)
            .map(|c| f64::from(hydro.discharge[c]))
            .sum();
        let kept: f64 = r
            .lakes
            .iter()
            .map(|l| f64::from(l.inflow_m3s) - f64::from(l.outflow_m3s))
            .sum();
        let (got, all) = (to_sea + kept + calved, all_rain(b));
        assert!((got - all).abs() < 1e-5 * all, "{got} of {all} m³/s leave");
    }

    #[test]
    fn no_lake_lies_on_ice() {
        let b = basin();
        let flooded = route(&b, RAIN, RAIN);
        assert!(b.east.iter().any(|&c| flooded.lake[c] != 0));
        let mut water = iced_water(&b, 300.0, |c| b.east.contains(&c));
        let (r, calved) = route_iced(&b, &mut water);
        assert!(b.east.iter().all(|&c| r.lake[c] == 0));
        assert!(b.west.iter().any(|&c| r.lake[c] != 0));
        assert!(b.east.iter().all(|&c| water.runoff_mm[c] == 0.0));
        let melt: f64 = water.melt_m3s.iter().sum();
        let snow = supply(&b, &b.east, RAIN);
        assert_eq!(calved, 0.0);
        assert!((melt - snow).abs() < 1e-9 * snow, "{melt} of {snow} m³/s");
        assert_all_water_leaves(&b, &water, &r, calved);
        check_routed(&b, &b.h, &water, r).unwrap();
    }

    #[test]
    fn meltwater_gathers_in_front_of_the_ice() {
        let b = basin();
        let east_of = |lon: f64| {
            let mesh = b.world.mesh.clone();
            move |c: usize| math::to_lat_lon(mesh.points[c]).1 > lon
        };
        let mut water = iced_water(&b, 300.0, east_of(8.0));
        let (r, calved) = route_iced(&b, &mut water);
        let level = lake_of(&b, &route(&b, RAIN, RAIN), &b.east).level;
        let beside: Vec<usize> = (0..b.h.len())
            .filter(|&c| r.lake[c] != 0)
            .filter(|&c| {
                let near = b.world.mesh.neighbors(c);
                near.iter().any(|&j| water.ice[j as usize].is_some())
            })
            .collect();
        assert!(!beside.is_empty());
        for c in 0..b.h.len() {
            assert!(r.lake[c] == 0 || water.ice[c].is_none());
        }
        assert_eq!(r.lakes[r.lake[beside[0]] as usize - 1].level, level);
        assert_all_water_leaves(&b, &water, &r, calved);
        check_routed(&b, &b.h, &water, r).unwrap();
    }

    #[test]
    fn ice_that_covers_the_land_ends_in_the_sea() {
        let b = basin();
        let mut water = iced_water(&b, 0.0, |_| true);
        let (r, calved) = route_iced(&b, &mut water);
        assert!((calved - all_rain(&b)).abs() < 1e-9 * calved);
        assert!(water.melt_m3s.iter().all(|&m| m == 0.0) && r.lakes.is_empty());
        let mut world = b.world.clone();
        world.hydro = Some(finish(&b.world, &b.h, water, r, vec![0.0; b.h.len()]));
        validate_hydro(&world).unwrap();
        let hydro = world.hydro.as_ref().unwrap();
        assert!(hydro.order.iter().all(|&o| o == 0));
        assert!(river_polylines(&world, 0.0).is_empty());
    }

    #[test]
    fn ice_spreads_over_the_slopes_below_it_and_floats_at_the_coast() {
        let b = basin();
        let nd = flow::neighbor_dists(&b.world.mesh, b.world.radius_km() * 1000.0);
        let mesh = &b.world.mesh;
        let mut water = iced_water(&b, 0.0, |_| false);
        let peak = (0..b.h.len()).max_by(|&a, &c| b.h[a].total_cmp(&b.h[c]));
        let peak = peak.unwrap();
        water.ice[peak] = Some(500.0);
        water.runoff_mm[peak] = RAIN;
        let snow = water::mm_to_m3s(f64::from(RAIN), b.world.cell_area_km2(peak));
        ice::drain(&b.world, &b.h, &nd, &mut water);
        for &j in mesh.neighbors(peak) {
            let share = water.melt_m3s[j as usize] / snow;
            assert!(share > 0.0 && share < 0.5, "{share} of the ice at one cell");
        }

        let coast = (0..b.h.len())
            .find(|&c| {
                let near = mesh.neighbors(c).iter().map(|&j| b.h[j as usize]);
                b.h[c] > 0.0
                    && near.clone().any(|h| h < 0.0)
                    && near.clone().any(|h| h >= 0.0 && h < b.h[c])
            })
            .unwrap();
        let calved = |sea_floor: f64| {
            let mut water = iced_water(&b, 0.0, |_| false);
            water.ice[coast] = Some(0.0);
            water.runoff_mm[coast] = RAIN;
            let depth = |&h: &f64| if h < 0.0 { sea_floor } else { h };
            let h: Vec<f64> = b.h.iter().map(depth).collect();
            ice::drain(&b.world, &h, &nd, &mut water)
        };
        assert!(calved(-10.0) > 0.0);
        assert_eq!(calved(-10.0), calved(-4000.0));
    }

    /// A round basin as in [`basin`], on a planet of dry ground.
    fn basin_without_a_sea() -> Basin {
        let mut b = basin();
        b.h.iter_mut().for_each(|h| *h = h.max(1.0));
        b.world.elevation = b.h.iter().map(|&h| h as f32).collect();
        b
    }

    #[test]
    fn without_a_sea_ice_stands_above_the_lakes_beside_it() {
        let b = basin_without_a_sea();
        let mut water = water_of(&b, 1000.0, 1000.0);
        let mesh = b.world.mesh.clone();
        for &c in &b.east {
            if math::to_lat_lon(mesh.points[c]).1 > 8.0 {
                water.ice[c] = Some(500.0);
            }
        }
        let (r, calved) = route_iced(&b, &mut water);
        assert_eq!(calved, 0.0);
        assert!(b.east.iter().any(|&c| r.lake[c] != 0));
        for c in 0..b.h.len() {
            assert!(r.lake[c] == 0 || water.ice[c].is_none());
        }
        assert_water_conserved(
            &r,
            supply(&b, &b.west, 1000.0) + supply(&b, &b.east, 1000.0),
        );
    }

    #[test]
    fn a_lake_over_thin_ice_counts_its_rain_once() {
        let b = basin_without_a_sea();
        let mut water = water_of(&b, 1000.0, 1000.0);
        for &c in b.east.iter().filter(|&&c| b.h[c] < 200.0) {
            water.ice[c] = Some(0.0);
        }
        let (r, _) = route_iced(&b, &mut water);
        let covered = |&c: &usize| r.lake[c] != 0 && water.ice[c].is_some();
        assert!(b.east.iter().any(covered));
        assert_water_conserved(
            &r,
            supply(&b, &b.west, 1000.0) + supply(&b, &b.east, 1000.0),
        );
    }

    #[test]
    fn snow_that_never_melts_is_ice_without_a_sheet() {
        let b = basin();
        let high: Vec<f64> =
            b.h.iter()
                .map(|&h| h + 7000.0 * f64::from(h >= 0.0))
                .collect();
        let water = water::balance(&b.world, &high, &b.world.elevation);
        for c in 0..high.len() {
            assert_eq!(water.ice[c], (high[c] >= 7000.0).then_some(0.0));
        }
        let low = water::balance(&b.world, &b.h, &b.world.elevation);
        let tropics = |c: usize| math::to_lat_lon(b.world.mesh.points[c]).0.abs() < 30.0;
        assert!((0..b.h.len()).all(|c| !tropics(c) || low.ice[c].is_none()));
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
        let climb = worst_climb(mesh, &self.h, &flow_to, &lake, &level, &[]);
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
    under_ice: &[bool],
) -> f64 {
    let iced = |c: usize| under_ice.get(c) == Some(&true);
    let surface = |c: usize| {
        if lake[c] != 0 {
            f64::from(lake_level[c])
        } else if iced(c) {
            f64::INFINITY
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
        if !iced(r as usize) {
            worst = worst.max(surface(r as usize) - lowest[c]);
        }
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
        let climb = worst_climb(
            &w.mesh,
            &h,
            &hy.flow_to,
            &hy.lake,
            &hy.lake_level,
            &hy.under_ice,
        );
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
            let under_ice: Vec<bool> = water.ice.iter().map(Option::is_some).collect();
            let climb = worst_climb(&w.mesh, &h, &r.flow_to, &r.lake, &r.lake_level, &under_ice);
            assert!(climb < CLIMB_LIMIT, "water climbs {climb:.1} m");
            for c in 0..n {
                assert!(r.lake[c] == 0 || f64::from(r.lake_level[c]) > h[c]);
                assert!(r.lake[c] == 0 || !under_ice[c]);
                let sink = h[c] >= 0.0 && r.flow_to[c] == NO_FLOW;
                assert!(!sink || r.lakes[r.lake[c] as usize - 1].endorheic);
            }
        }
    }
}

/// A cold world with a small sea, before its climate.
fn cold_world(seed: &str) -> World {
    let mut cfg = WorldConfig {
        quality: Quality::Draft,
        seed: seed.into(),
        ..Default::default()
    };
    cfg.planet.ocean_fraction = 0.2;
    let mut history = crate::history::History::new(&cfg);
    history.run(0, 200.0, &Ctx::silent()).unwrap();
    history.finish_terrain(0, 200.0, &cfg)
}

/// What the later stages and the map make of the ice: no lakes, rivers or river valleys
/// on it, and meltwater at its margin that is not rain on the ground there.
#[test]
fn finished_worlds_have_no_running_water_on_their_ice() {
    let mut w = cold_world("serac");
    crate::pipeline::finish(&mut w, &Ctx::silent()).unwrap();
    crate::landforms::validate_hydro(&w).unwrap();
    let climate = w.climate.as_ref().unwrap();
    let hy = w.hydro.as_ref().unwrap();
    let n = w.mesh.len();
    let iced: Vec<usize> = (0..n)
        .filter(|&c| w.is_land(c) && climate.ice_thickness[c] > 0.0)
        .collect();
    assert!(iced.len() > 100);
    for &c in &iced {
        assert!(hy.is_under_ice(c));
        assert_eq!((hy.lake[c], hy.order[c], hy.runoff_mm[c]), (0, 0, 0.0));
    }
    for c in 0..n {
        assert!(w.is_land(c) || !hy.is_under_ice(c));
        let rain = climate.annual_precip(c);
        assert!(hy.local_runoff_mm(c) <= 1.001 * rain, "cell {c}");
    }
    let margins = (0..n).filter(|&c| hy.runoff_mm[c] > climate.annual_precip(c));
    assert!(margins.count() > 10);
    let coarse = crate::detail::Coarse::new(&w, &crate::detail::ReliefModel::default());
    assert!(!coarse.trunks.nodes.is_empty());
    for node in &coarse.trunks.nodes {
        assert!(!hy.is_under_ice(node.cell as usize));
    }
    let mut without_melt = w.clone();
    let hydro = without_melt.hydro.as_mut().unwrap();
    hydro.runoff_mm = (0..n).map(|c| hy.local_runoff_mm(c)).collect();
    hydro.melt_mm.fill(0.0);
    let dry = crate::detail::Coarse::new(&without_melt, &crate::detail::ReliefModel::default());
    for (wet, dry) in coarse.relief.iter().zip(&dry.relief) {
        assert_eq!(wet.sigma28, dry.sigma28);
    }
    let shaped = |&&c: &&usize| hy.ground_runoff_mm(c) > 0.5 * climate.annual_precip(c);
    assert!(iced.iter().filter(shaped).count() > 100);
    detailed_ground_near_ice(&w, &coarse);
    let m2 = |c: usize| w.mesh.area[c] * (w.radius_km() * 1000.0).powi(2);
    let mut concentrated = 0;
    for piece in &coarse.trunks.pieces {
        let c = piece.cell as usize;
        let first = piece.donor == crate::detail::trunks::NONE;
        let beyond = m2(c) * (f64::from(hy.melt_mm[c]) / 400.0 - 6.0);
        if first && beyond > 0.0 {
            assert!(piece.lake_in >= beyond, "cell {c}");
            concentrated += 1;
        }
    }
    assert!(concentrated > 0);
    let mut entering = vec![0.0; n];
    for c in (0..n).filter(|&c| hy.flow_to[c] != NO_FLOW) {
        entering[hy.flow_to[c] as usize] += coarse.area_m2[c];
    }
    for c in 0..n {
        let own = coarse.area_m2[c] - entering[c];
        let melt = m2(c) * f64::from(hy.melt_mm[c]) / 400.0;
        assert!(own >= melt - 1.0, "cell {c}: {own} of {melt} m²");
        assert!(!hy.is_under_ice(c) || own.abs() < 1.0, "cell {c}: {own} m²");
    }
}

/// The detailed ground at the ten largest meltwater rivers and the ten smallest that have a
/// channel of their own has no cliffs, under the ice or beside it, and carries their water.
fn detailed_ground_near_ice(w: &World, coarse: &crate::detail::Coarse) {
    use crate::detail::{Cascade, CascadeCache, ensure_cascade, trunks::Q_PER_KM2};
    let hy = w.hydro.as_ref().unwrap();
    let melt = |c: usize| f64::from(hy.melt_mm[c]) * w.mesh.area[c];
    let mut margins: Vec<usize> = coarse
        .trunks
        .nodes
        .iter()
        .map(|n| n.cell as usize)
        .collect();
    margins.retain(|&c| melt(c) > 0.0);
    margins.sort_by(|&a, &b| melt(b).total_cmp(&melt(a)));
    let mut small = margins.split_off(10);
    finest_level_near_ice(w, coarse, &margins);
    small.retain(|&c| hy.order[c] == 1);
    small.sort_by(|&a, &b| coarse.area_m2[a].total_cmp(&coarse.area_m2[b]));
    margins.extend(small.iter().take(10));
    let cascade = Cascade::with_top(8.0, 8.0);
    let points: Vec<_> = margins.iter().map(|&c| w.mesh.points[c]).collect();
    let mut cache = CascadeCache::default();
    ensure_cascade(w, &cascade, 0, &points, &mut cache);
    let grid = crate::detail::CubeGrid::new(w.radius_km(), 8.0);
    let mut shares = vec![0.0f64; margins.len()];
    let (mut iced, mut open) = ((0, 0.0f32), (0, 0.0f32));
    for patch in cache.sets[0].values() {
        for k in 0..patch.height.len() {
            let (i, j) = (k % patch.nx, k / patch.nx);
            let (x, y) = (patch.i0 + i as i64, patch.j0 + j as i64);
            let p = grid.point(patch.id.face, x as f64 + 0.5, y as f64 + 0.5);
            let c = w.mesh.nearest(p, None) as usize;
            if let Some(m) = margins.iter().position(|&m| m == c) {
                let river =
                    f64::from(patch.areas.water(k)) * Q_PER_KM2 / f64::from(hy.discharge[c]);
                shares[m] = shares[m].max(river);
            }
            if w.is_land(c) && i + 1 < patch.nx && j + 1 < patch.ny {
                let (cells, cliff) = if hy.is_under_ice(c) {
                    &mut iced
                } else {
                    &mut open
                };
                *cells += 1;
                let step = |to: usize| (patch.height[k] - patch.height[to]).abs();
                *cliff = cliff.max(step(k + 1)).max(step(k + patch.nx));
            }
        }
    }
    for (cells, cliff) in [iced, open] {
        assert!(cells > 100_000);
        assert!(
            cliff < 5000.0,
            "a cliff of {cliff} m on 8 km: iced {iced:?}, open {open:?}"
        );
    }
    for (c, share) in margins.iter().zip(&shares) {
        assert!(*share > 0.9, "cell {c}: {share} of its river");
    }
    let (large, small) = shares.split_at_mut(10);
    assert!(large.iter().all(|&share| share < 1.3), "{large:?}");
    // Larger rivers cross the cells of some small ones.
    small.sort_by(f64::total_cmp);
    assert!(small.len() == 10 && small[5] < 1.3, "{small:?}");
}

/// The map's finest level shows the ten largest meltwater rivers `margins` with the water of
/// the world, and none on dry ice, though a coarser level brings it the valleys there.
fn finest_level_near_ice(w: &World, coarse: &crate::detail::Coarse, margins: &[usize]) {
    use crate::detail::{Cascade, CascadeCache, ensure_cascade, trunks::Q_PER_KM2};
    let hy = w.hydro.as_ref().unwrap();
    let cascade = Cascade::with_top(8.0, 32.0);
    let prm = cascade.finest();
    let grid = crate::detail::CubeGrid::new(w.radius_km(), prm.res_km);
    let around = |c: usize| -> Vec<crate::math::Vec3> {
        let (face, i, j) = grid.cell_of(w.mesh.points[c]);
        let cells = (-12..=12).flat_map(|y| (-12..=12).map(move |x| (x, y)));
        let centers = cells.map(|(x, y): (i32, i32)| {
            let (x, y) = (f64::from(x) + f64::from(i), f64::from(y) + f64::from(j));
            grid.point(face, x + 0.5, y + 0.5)
        });
        let own = |&p: &crate::math::Vec3| w.mesh.nearest(p, None) as usize == c;
        centers.filter(own).collect()
    };
    let points: Vec<_> = margins.iter().flat_map(|&c| around(c)).collect();
    let mut cache = CascadeCache::default();
    ensure_cascade(w, &cascade, 1, &points, &mut cache);
    let set = &cache.sets[1];
    let sampled = |p: crate::math::Vec3| crate::detail::try_sample_area(w, prm, set, p);
    // A channel below sea level on this level's ground is drawn as sea.
    let at_sea = |c: usize| {
        let mut own = (0..coarse.trunks.pieces.len())
            .filter(|&k| coarse.trunks.pieces[k].cell as usize == c)
            .flat_map(|k| (0..=8).map(move |t| (k, f64::from(t) / 8.0)));
        own.all(|(k, t)| sampled(coarse.trunks.axis(k, t)).is_some_and(|(h, _)| h < 0.0))
    };
    let on_land: Vec<usize> = margins.iter().copied().filter(|&c| !at_sea(c)).collect();
    assert!(on_land.len() + 1 >= margins.len(), "{on_land:?}");
    for c in on_land {
        let areas = around(c).into_iter().map(|p| sampled(p).unwrap().1);
        let river = f64::from(areas.fold(0.0, f32::max)) * Q_PER_KM2;
        let share = river / f64::from(hy.discharge[c]);
        assert!(
            (0.9..1.3).contains(&share),
            "cell {c}: {share} of its river"
        );
    }
    let dry = |c: usize| hy.is_under_ice(c) && coarse.area_m2[c] == 0.0;
    let inland = |&c: &usize| dry(c) && w.mesh.neighbors(c).iter().all(|&j| dry(j as usize));
    let water: Vec<f32> = (0..w.mesh.len())
        .filter(inland)
        .filter_map(|c| sampled(w.mesh.points[c]))
        .map(|(_, area)| area)
        .collect();
    let wet = water.iter().filter(|&&area| area > 1.0).count();
    assert!(water.len() > 1000);
    assert!(
        100 * wet < 2 * water.len(),
        "{wet} of {} dry cells of ice carry water",
        water.len()
    );
}

/// Cold worlds with large ice sheets: no lake or river lies on the ice, lakes stand in front
/// of it, and all rain and snow leaves through rivers, lakes or icebergs.
#[test]
fn ice_sheets_carry_no_lakes_and_keep_the_water_budget() {
    let mut proglacial = 0;
    for seed in ["firn", "serac"] {
        let mut w = cold_world(seed);
        w.climate = Some(crate::climate::simulate(&w, &Ctx::silent()).unwrap());
        let mut bare = w.clone();
        bare.climate.as_mut().unwrap().ice_thickness.fill(0.0);
        simulate(&mut bare, &Ctx::silent()).unwrap();
        simulate(&mut w, &Ctx::silent()).unwrap();
        assert!(w.elevation == bare.elevation, "{seed}: ice shaped its bed");
        let thickness = w.climate.as_ref().unwrap().ice_thickness.clone();
        let hy = w.hydro.as_ref().unwrap();
        let sheet: Vec<usize> = (0..w.mesh.len())
            .filter(|&c| w.is_land(c) && thickness[c] > 0.0)
            .collect();
        assert!(sheet.len() > 100, "{seed}: {} cells of ice", sheet.len());
        for &c in &sheet {
            assert!(hy.is_under_ice(c));
            let there = (hy.lake[c], hy.order[c], hy.runoff_mm[c]);
            assert_eq!(there, (0, 0, 0.0), "{seed}: cell {c}");
        }
        proglacial += (0..w.mesh.len())
            .filter(|&c| hy.lake[c] != 0)
            .filter(|&c| {
                w.mesh
                    .neighbors(c)
                    .iter()
                    .any(|&j| thickness[j as usize] > 0.0)
            })
            .count();

        let h: Vec<f64> = w.elevation.iter().map(|&e| f64::from(e)).collect();
        let nd = flow::neighbor_dists(&w.mesh, w.radius_km() * 1000.0);
        let mut water = water::balance(&w, &h, &w.elevation);
        let given = |runoff_mm: &[f32]| -> f64 {
            (0..h.len())
                .filter(|&c| h[c] >= 0.0)
                .map(|c| water::mm_to_m3s(f64::from(runoff_mm[c]), w.cell_area_km2(c)))
                .sum()
        };
        let all = given(&water.runoff_mm);
        let calved = ice::drain(&w, &h, &nd, &mut water);
        let melt: f64 = water.melt_m3s.iter().sum();
        assert!(
            melt > 0.0 && calved > 0.0,
            "{seed}: {melt} and {calved} m³/s"
        );
        let gap = given(&water.runoff_mm) + melt + calved - all;
        assert!(gap.abs() < 1e-9 * all, "{seed}: {gap} of {all} m³/s");
        let routed = lakes::route(&w, &h, &water, &nd);
        let hy = finish(&w, &h, water, routed, vec![]);
        let to_sea: f64 = (0..h.len())
            .filter(|&c| hy.flow_to[c] != NO_FLOW && h[hy.flow_to[c] as usize] < 0.0)
            .map(|c| f64::from(hy.discharge[c]))
            .sum();
        let kept: f64 = hy
            .lakes
            .iter()
            .map(|l| f64::from(l.inflow_m3s) - f64::from(l.outflow_m3s))
            .sum();
        let gap = to_sea + kept + calved - all;
        assert!(gap.abs() < 1e-5 * all, "{seed}: {gap} of {all} m³/s");
    }
    assert!(proglacial > 0);
}
