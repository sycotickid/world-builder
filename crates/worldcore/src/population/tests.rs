use std::time::Instant;

use crate::biome::Life;
use crate::climate::Climate;
use crate::config::{PopulationDetail, Quality, Spawn, WorldConfig};
use crate::hashing::Fingerprint;
use crate::hydro::{Hydrology, NO_FLOW};
use crate::math;
use crate::progress::Ctx;
use crate::terrain;
use crate::world::World;

use super::names::pronounceable;
use super::*;

fn world(detail: PopulationDetail, seed: &str) -> World {
    let mut cfg = WorldConfig {
        seed: seed.into(),
        quality: Quality::Draft,
        ..Default::default()
    };
    cfg.population.detail = detail;
    terrain::noise_world(&cfg)
}

fn run(w: &World) -> People {
    simulate(w, &FlatHistory, &Ctx::silent()).unwrap()
}

fn fingerprint(w: &World, p: &People) -> String {
    let mut f = Fingerprint::default();
    f.f32s(&p.density);
    f.u32s(&p.region.iter().map(|&r| u32::from(r)).collect::<Vec<_>>());
    f.f64s(&p.series.population);
    for s in &p.settlements {
        f.u32s(&[s.cell, s.rank])
            .bytes(s.name.as_bytes())
            .f32s(&s.size_history);
        for n in &s.names_by_era {
            f.bytes(n.as_bytes());
        }
    }
    for r in &p.routes {
        f.u32s(&r.cells).f32s(&[r.traffic]);
    }
    for c in &p.cultures {
        f.bytes(c.name.as_bytes());
    }
    for m in &p.migrations {
        f.bytes(m.name.as_bytes());
        for q in &m.path {
            f.f32s(q);
        }
    }
    if let Some(e) = &p.eras {
        for era in &e.global {
            f.bytes(era.name.as_bytes()).f32s(&[era.start_kyr_bp]);
        }
        for ev in &e.events {
            f.bytes(ev.text.as_bytes());
        }
    }
    f.bytes(p.chronicle_markdown(w).as_bytes());
    f.hex()
}

#[test]
fn off_tier_is_empty() {
    let w = world(PopulationDetail::Off, "off");
    let p = run(&w);
    assert!(p.density.iter().all(|&d| d == 0.0));
    assert!(p.region.iter().all(|&r| r == u16::MAX));
    assert!(p.eras.is_none());
}

#[test]
fn density_zero_in_ocean_and_spreads_from_spawns() {
    let mut w = world(PopulationDetail::Low, "spread");
    w.config.population.sim_years = 6000.0;
    let p = run(&w);
    for (c, &d) in p.density.iter().enumerate() {
        assert!(d >= 0.0 && d.is_finite());
        if !w.is_land(c) {
            assert_eq!(d, 0.0, "ocean cell {c} has people");
        }
    }
    assert!(!p.spawns.is_empty());
    // Population grows far beyond the founders and occupies many cells.
    let founders: f32 = p.spawns.iter().map(|s| s.initial_size).sum();
    assert!(p.total_population > 100.0 * f64::from(founders));
    let occupied = p.density.iter().filter(|&&d| d > 0.01).count();
    assert!(occupied > 200, "occupied {occupied}");
    // Each spawn's neighbourhood is settled and the series grows from the start.
    for s in &p.spawns {
        assert!(p.density[s.cell as usize] > 0.0);
    }
    assert!(p.series.population[0] < p.series.population[p.series.population.len() - 1]);
    assert_eq!(p.series.kyr_bp.len(), 61);
}

#[test]
fn user_spawn_spreads_and_uninhabitable_is_flagged() {
    let mut w = world(PopulationDetail::Low, "spawns");
    w.config.population.sim_years = 4000.0;
    // A good land cell and an ocean cell.
    let env = capacity::Env::build(&w, &FlatHistory, 4.0);
    let best = (0..w.mesh.len())
        .filter(|&c| w.is_land(c))
        .max_by(|&a, &b| env.k0[a].total_cmp(&env.k0[b]).then(b.cmp(&a)))
        .unwrap();
    let ocean = (0..w.mesh.len())
        .find(|&c| w.elevation[c] < -2000.0)
        .unwrap();
    let ll = |c: usize| math::to_lat_lon(w.mesh.points[c]);
    let (la, lo) = ll(best);
    let (oa, oo) = ll(ocean);
    w.config.population.spawns = vec![
        Spawn {
            lat: la,
            lon: lo,
            start_kyr_bp: 4.0,
            initial_size: 1000.0,
        },
        Spawn {
            lat: oa,
            lon: oo,
            start_kyr_bp: 9.0,
            initial_size: 1000.0,
        },
    ];
    let p = run(&w);
    assert!(p.spawns[0].habitable);
    assert!(!p.spawns[1].habitable);
    assert!(p.warnings.iter().any(|m| m.contains("uninhabitable")));
    assert!(p.warnings.iter().any(|m| m.contains("clamped")));
    // People spread outward from the habitable spawn over time.
    let first = p.series.settled_km2[1];
    let last = *p.series.settled_km2.last().unwrap();
    assert!(last > 5.0 * first, "{first} → {last}");
    assert!(p.density[best] > 0.0);
}

#[test]
fn settlements_on_land_spaced_and_routes_connected() {
    let w = world(PopulationDetail::Medium, "towns");
    let p = run(&w);
    assert!(p.settlements.len() > 20, "{}", p.settlements.len());
    let cells: Vec<usize> = p.settlements.iter().map(|s| s.cell as usize).collect();
    for (i, &c) in cells.iter().enumerate() {
        assert!(w.is_land(c));
        for &d in &cells[i + 1..] {
            assert_ne!(c, d);
            assert!(
                !w.mesh.neighbors(c).contains(&(d as u32)),
                "adjacent settlements"
            );
        }
    }
    let living: Vec<_> = p.settlements.iter().filter(|s| !s.ruin).collect();
    assert!(living.iter().any(|s| s.tier == SettlementTier::City));
    assert!(living.iter().all(|s| s.population > 0.0 && s.rank > 0));
    // Zipf: population non-increasing with rank.
    let mut by_rank = living.clone();
    by_rank.sort_by_key(|s| s.rank);
    for w2 in by_rank.windows(2) {
        assert!(w2[0].population >= w2[1].population);
    }
    assert!(!p.routes.is_empty());
    for r in &p.routes {
        let (a, b) = (&p.settlements[r.a as usize], &p.settlements[r.b as usize]);
        assert_eq!(r.cells[0], a.cell);
        assert_eq!(*r.cells.last().unwrap(), b.cell);
        assert_eq!(r.path.len(), r.cells.len());
        for e in r.cells.windows(2) {
            assert!(w.mesh.neighbors(e[0] as usize).contains(&e[1]), "route gap");
        }
        if r.kind != RouteKind::SeaLane {
            assert!(r.cells.iter().all(|&c| w.is_land(c as usize)));
        } else {
            let inner = &r.cells[1..r.cells.len() - 1];
            assert!(inner.iter().all(|&c| !w.is_land(c as usize)));
        }
        assert!(r.length_km > 0.0);
    }
    // The route network links most living settlements.
    let mut touched = vec![false; p.settlements.len()];
    for r in &p.routes {
        touched[r.a as usize] = true;
        touched[r.b as usize] = true;
    }
    let linked = living.iter().filter(|s| touched[s.id as usize]).count();
    assert!(linked * 10 >= living.len() * 7, "{linked}/{}", living.len());
}

/// Settlement names are unique world-wide, and feature names (rivers, ranges, landforms …)
/// don't reuse a settlement's stem.
#[test]
fn settlement_names_unique_and_features_avoid_them() {
    for (tier, seed) in [
        (PopulationDetail::Medium, "names"),
        (PopulationDetail::High, "avos"),
    ] {
        let p = run(&world(tier, seed));
        assert!(p.settlements.len() >= 20, "{seed}: {}", p.settlements.len());
        let mut seen = std::collections::BTreeSet::new();
        for s in &p.settlements {
            assert!(
                seen.insert(s.name.clone()),
                "{seed}: duplicate settlement {}",
                s.name
            );
        }
        for s in &p.settlements {
            for kind in [
                FeatureKind::River,
                FeatureKind::Range,
                FeatureKind::Settlement,
            ] {
                let f = p.name_feature(kind, s.cell as usize);
                let stem = match kind {
                    FeatureKind::River => f.trim_end_matches(" River"),
                    FeatureKind::Range => f.trim_end_matches(" Mountains"),
                    _ => f.as_str(),
                };
                assert!(
                    !seen.contains(stem),
                    "{seed}: feature {f} reuses a settlement name"
                );
            }
        }
    }
}

#[test]
fn names_deterministic_and_pronounceable() {
    let w = world(PopulationDetail::High, "names");
    let p = run(&w);
    assert!(!p.regions.is_empty() && !p.cultures.is_empty());
    let check = |s: &str| {
        assert!(s.chars().all(|c| c.is_ascii_alphabetic()), "{s}");
        assert!((3..=13).contains(&s.len()), "{s}");
        assert!(s.chars().next().unwrap().is_ascii_uppercase(), "{s}");
        assert!(pronounceable(&s.to_ascii_lowercase()), "{s}");
    };
    for s in &p.settlements {
        // Last-resort qualified forms ("New Avos") keep a pronounceable stem.
        check(s.name.rsplit(' ').next().unwrap());
    }
    for r in &p.regions {
        check(&r.name);
    }
    for c in &p.cultures {
        check(&c.name);
    }
    for kind in [
        FeatureKind::River,
        FeatureKind::Range,
        FeatureKind::Sea,
        FeatureKind::Continent,
    ] {
        let a = p.name_feature(kind, 123);
        assert_eq!(a, p.name_feature(kind, 123));
        assert!(
            a.chars().all(|c| c.is_ascii_alphabetic() || c == ' '),
            "{a}"
        );
    }
    // Different cultures speak differently.
    let mut distinct = std::collections::BTreeSet::new();
    for r in &p.regions {
        distinct.insert(p.naming.stem(r.culture, 7));
    }
    assert!(distinct.len() > 1 || p.regions.len() == 1);
    let q = run(&w);
    let names = |p: &People| {
        p.settlements
            .iter()
            .map(|s| s.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&p), names(&q));
}

fn check_eras(w: &World, p: &People) {
    let e = p.eras.as_ref().expect("eras");
    assert!((3..=6).contains(&e.global.len()), "{} eras", e.global.len());
    assert_eq!(e.global[0].start_kyr_bp, p.start_kyr_bp);
    assert_eq!(e.global.last().unwrap().end_kyr_bp, 0.0);
    for w in e.global.windows(2) {
        assert_eq!(w[0].end_kyr_bp, w[1].start_kyr_bp, "gap between eras");
        assert!(w[0].start_kyr_bp > w[0].end_kyr_bp);
    }
    let names: std::collections::BTreeSet<_> = e.global.iter().map(|x| x.name.clone()).collect();
    assert_eq!(names.len(), e.global.len(), "era names must be unique");
    for r in &e.regional {
        assert_eq!(r.eras[0].start_kyr_bp, p.start_kyr_bp);
        assert_eq!(r.eras.last().unwrap().end_kyr_bp, 0.0);
        for w in r.eras.windows(2) {
            assert_eq!(w[0].end_kyr_bp, w[1].start_kyr_bp);
        }
    }
    assert!(p.chronicle_markdown(w).contains(&e.global[0].name));
}

#[test]
fn eras_cover_the_period_low_and_medium() {
    for d in [PopulationDetail::Low, PopulationDetail::Medium] {
        let w = world(d, "eras");
        let p = run(&w);
        check_eras(&w, &p);
        if d == PopulationDetail::Medium {
            let e = p.eras.as_ref().unwrap();
            assert_eq!(e.snapshots.len(), e.global.len());
        }
    }
}

#[test]
fn glacial_history_drives_disturbances_and_regional_eras() {
    let w = world(PopulationDetail::High, "glacial");
    let h = GlacialHistory::new(&w);
    let p = simulate(&w, &h, &Ctx::silent()).unwrap();
    check_eras(&w, &p);
    let e = p.eras.as_ref().unwrap();
    assert!(!e.regional.is_empty());
    assert_eq!(e.maps.len(), e.global.len());
    assert!(!e.events.is_empty());
    assert!(
        p.disturbances
            .iter()
            .any(|d| matches!(d.kind, DisturbanceKind::Warming | DisturbanceKind::Cooling))
    );
    // Lowered sea level reported in the series.
    assert!(p.series.sea_level_m[0] < -50.0);
    assert!(!p.snapshots.is_empty() && p.snapshots[0].density.len() == w.mesh.len());
}

#[test]
fn determinism_low_medium_high() {
    for d in [
        PopulationDetail::Low,
        PopulationDetail::Medium,
        PopulationDetail::High,
    ] {
        let w = world(d, "determinism");
        assert_eq!(
            fingerprint(&w, &run(&w)),
            fingerprint(&w, &run(&w)),
            "{d:?}"
        );
    }
}

#[test]
fn extreme_bands_cultures_and_determinism() {
    let w = world(PopulationDetail::Extreme, "extreme");
    let h = GlacialHistory::new(&w);
    let a = simulate(&w, &h, &Ctx::silent()).unwrap();
    let b = simulate(&w, &h, &Ctx::silent()).unwrap();
    assert_eq!(fingerprint(&w, &a), fingerprint(&w, &b));
    check_eras(&w, &a);
    assert!(a.band_peak > 0 && a.band_peak as usize <= bands::MAX_BANDS);
    assert!(a.cultures.len() > a.spawns.len(), "no culture drift");
    for c in &a.cultures {
        if let Some(p) = c.parent {
            assert!(p < c.id);
            assert_eq!(a.cultures[p as usize].root, c.root);
            assert_eq!(a.cultures[p as usize].depth + 1, c.depth);
        }
    }
    for m in &a.migrations {
        assert!(m.path.len() >= 2 && !m.name.is_empty());
        assert!(m.start_kyr_bp >= m.end_kyr_bp);
    }
    for s in &a.settlements {
        assert_eq!(s.names_by_era.len(), a.eras.as_ref().unwrap().global.len());
    }
    let md = a.chronicle_markdown(&w);
    assert!(md.contains("## Great Migrations"), "{md}");
}

#[test]
fn synthetic_fixtures_are_used() {
    let mut w = world(PopulationDetail::Medium, "fixtures");
    let n = w.mesh.len();
    let base = run(&w);
    // Hot, wet tropics everywhere; rich soils; one long synthetic river chain.
    w.climate = Some(Climate {
        temp: vec![[18.0; 12]; n],
        precip: vec![[90.0; 12]; n],
        ..Default::default()
    });
    w.life = Some(Life {
        biome: vec![0; n],
        koppen: vec![0; n],
        npp: vec![1400.0; n],
        soil: vec![0.9; n],
        snowline_m: vec![4000.0; n],
        ..Default::default()
    });
    let mut flow_to = vec![NO_FLOW; n];
    let mut order = vec![0u8; n];
    let mut discharge = vec![0.0f32; n];
    let start = (0..n)
        .find(|&c| w.is_land(c) && w.elevation[c] > 300.0)
        .unwrap();
    let mut c = start;
    for _ in 0..30 {
        let next = *w
            .mesh
            .neighbors(c)
            .iter()
            .min_by(|&&a, &&b| w.elevation[a as usize].total_cmp(&w.elevation[b as usize]))
            .unwrap() as usize;
        if !w.is_land(next) || order[next] > 0 || next == c {
            break;
        }
        order[c] = 2;
        discharge[c] = 500.0;
        flow_to[c] = next as u32;
        c = next;
    }
    w.hydro = Some(Hydrology {
        flow_to,
        discharge,
        order: order.clone(),
        lake: vec![0; n],
        lake_level: vec![0.0; n],
        lakes: Vec::new(),
        sediment: vec![0.0; n],
        basin: vec![0; n],
        runoff_mm: vec![0.0; n],
        ..Default::default()
    });
    let p = run(&w);
    // Uniformly benign climate raises capacity across the land.
    let mean = |v: &[f32]| v.iter().map(|&x| f64::from(x)).sum::<f64>() / n as f64;
    assert!(mean(&p.capacity) > mean(&base.capacity));
    // Capacity is higher on the river than in the land average.
    let river_k: Vec<f32> = (0..n)
        .filter(|&c| order[c] > 0)
        .map(|c| p.capacity[c])
        .collect();
    let land_k: Vec<f32> = (0..n)
        .filter(|&c| w.is_land(c))
        .map(|c| p.capacity[c])
        .collect();
    assert!(mean(&river_k) * land_k.len() as f64 > mean(&land_k) * river_k.len() as f64);
}

#[test]
fn water_under_ice_is_no_river() {
    let mut w = world(PopulationDetail::Low, "under-ice");
    let n = w.mesh.len();
    let land: Vec<usize> = (0..n).filter(|&c| w.is_land(c)).collect();
    let (open, iced) = (land[0], land[1]);
    let mut hydro = Hydrology {
        flow_to: vec![NO_FLOW; n],
        discharge: vec![0.0; n],
        under_ice: vec![false; n],
        ..Default::default()
    };
    hydro.discharge[open] = 1e4;
    hydro.discharge[iced] = 1e4;
    hydro.under_ice[iced] = true;
    w.hydro = Some(hydro);
    let river = capacity::build_water(&w, &[], &[]).river;
    assert!(river[open] && !river[iced]);
}

#[test]
fn quantize_round_trip() {
    for d in [0.002f32, 0.1, 1.0, 37.0, 900.0, 30_000.0] {
        let r = dequantize(quantize(d));
        assert!((r / d - 1.0).abs() < 0.04, "{d} → {r}");
    }
    assert_eq!(quantize(0.0), 0);
    assert_eq!(dequantize(0), 0.0);
}

#[test]
fn perf_draft_tiers() {
    // Smoke guard against gross regressions only: other tests share the rayon pool, so
    // timings here are noisy. `perf_standard_budgets` checks the SPEC budgets.
    for (d, budget_s) in [
        (PopulationDetail::Low, 30.0),
        (PopulationDetail::Medium, 60.0),
        (PopulationDetail::High, 90.0),
    ] {
        let w = world(d, "perf");
        let t = Instant::now();
        let _ = run(&w);
        let s = t.elapsed().as_secs_f64();
        assert!(s < budget_s, "{d:?} took {s:.2}s");
    }
}

/// Standard-quality timings against SPEC budgets (eras included). Run with `--ignored`.
#[test]
#[ignore]
fn perf_standard_budgets() {
    for (d, budget_s) in [
        (PopulationDetail::Low, 1.2),
        (PopulationDetail::Medium, 4.5),
        (PopulationDetail::High, 12.0),
        (PopulationDetail::Extreme, 70.0),
    ] {
        let mut cfg = WorldConfig {
            quality: Quality::Standard,
            ..Default::default()
        };
        cfg.population.detail = d;
        let w = terrain::noise_world(&cfg);
        let t = Instant::now();
        let _ = run(&w);
        let s = t.elapsed().as_secs_f64();
        eprintln!("{d:?}: {s:.2}s");
        assert!(s < budget_s * 1.5, "{d:?} took {s:.2}s");
    }
}
