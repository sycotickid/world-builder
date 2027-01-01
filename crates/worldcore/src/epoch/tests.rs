use super::*;
use crate::config::{Quality, WorldConfig};
use crate::hydro::Hydrology;
use crate::terrain;

/// Draft noise world with continental shelves restored (the noise planet deepens every
/// ocean cell by at least 200 m, which would hide sea-level effects).
fn draft_world() -> World {
    let mut w = terrain::noise_world(&WorldConfig {
        quality: Quality::Draft,
        ..Default::default()
    });
    for e in &mut w.elevation {
        if *e < 0.0 {
            *e = ((*e + 200.0) / 1.6).min(-1.0);
        }
    }
    w.elevation_changed();
    w
}

#[test]
fn series_length_and_ranges() {
    let w = draft_world();
    let ep = simulate(&w, &Ctx::silent()).unwrap();
    let s = &ep.series;
    assert_eq!(s.len(), 111);
    assert_eq!(s[0].kyr_bp, 110.0);
    assert_eq!(s[110].kyr_bp, 0.0);
    assert!(
        s.windows(2).all(|p| p[0].kyr_bp > p[1].kyr_bp),
        "oldest first"
    );
    for x in s {
        assert!((-120.0..=0.0).contains(&x.sea_level_m), "{x:?}");
        assert!((0.0..=1.0).contains(&x.glacial_index), "{x:?}");
        assert!((-8.0..=1.5).contains(&x.temp_anomaly_c), "{x:?}");
        assert!((0.6..=1.4).contains(&x.aridity_scale), "{x:?}");
    }
    let min = s.iter().map(|x| x.sea_level_m).fold(0.0, f32::min);
    assert!(
        (min + 120.0).abs() < 1e-3,
        "glacial maximum reaches -120 m: {min}"
    );
    assert_eq!(s[110].sea_level_m, 0.0);
    assert!(
        (15.0..=30.0).contains(&ep.glacial_max_kyr),
        "{}",
        ep.glacial_max_kyr
    );
    // Holocene is warm and high-stand.
    assert!(
        s.iter()
            .filter(|x| x.kyr_bp <= 9.0)
            .all(|x| x.sea_level_m > -10.0)
    );

    // Without ice-age cycles: no sea-level change, no ice-sheet growth.
    let mut w2 = w.clone();
    w2.config.climate.ice_age_cycles = false;
    let ep2 = simulate(&w2, &Ctx::silent()).unwrap();
    assert!(
        ep2.series
            .iter()
            .all(|x| x.sea_level_m == 0.0 && x.glacial_index == 0.0)
    );
    assert!(ep2.land_bridges.is_empty());
    assert_eq!(
        ep2.ice,
        ep2.ice_lgm
            .iter()
            .zip(&w2.elevation)
            .map(|(&i, &e)| if e < 0.0 { 0.0 } else { i })
            .collect::<Vec<_>>()
    );
}

#[test]
fn glacial_features_and_fields() {
    let w = draft_world();
    let ep = simulate(&w, &Ctx::silent()).unwrap();
    let n = w.mesh.len();
    let sum = |v: &[f32]| v.iter().map(|&x| f64::from(x)).sum::<f64>();
    assert!(
        sum(&ep.ice_lgm) > 1.5 * sum(&ep.ice),
        "ice sheets grow at the LGM"
    );
    assert!(
        ep.loess.iter().any(|&l| l > 0.3),
        "loess downwind of ice margins"
    );
    let flag = |f: u16| ep.paleo.iter().filter(|&&x| x & f != 0).count();
    assert!(flag(paleo::MORAINE) > 0);
    assert!(flag(paleo::FORMER_ICE) > flag(paleo::MORAINE));
    assert!(flag(paleo::EXPOSED_SHELF) > 0);
    for c in 0..n {
        assert!((0.0..=1.0).contains(&ep.ice[c]));
        assert!((0.0..=1.0).contains(&ep.sea_ice[c]));
        assert!((0.0..=1.0).contains(&ep.drought_freq[c]));
        assert!((0.0..=1.0).contains(&ep.flood_freq[c]));
        assert!(ep.aridity[c] >= 0.0 && ep.aridity[c] <= 10.0);
        if !w.is_land(c) {
            assert_eq!(ep.ice[c], 0.0);
            assert_eq!(ep.permafrost[c], 0);
        } else {
            assert_eq!(ep.sea_ice[c], 0.0);
        }
    }
    // Polar oceans freeze, tropical ones do not.
    let mut polar_sea = (0..n).filter(|&c| !w.is_land(c) && w.mesh.points[c][2].abs() > 0.97);
    assert!(polar_sea.clone().count() > 0);
    assert!(polar_sea.all(|c| ep.sea_ice[c] > 0.5));
    for b in &ep.land_bridges {
        assert!(b.connects.len() >= 2 && !b.cells.is_empty());
        assert!(b.sill_m <= 0.0 && b.sill_m >= LGM_SEA_LEVEL_M);
        assert!(b.open_at(LGM_SEA_LEVEL_M));
    }
}

#[test]
fn k_modifier_responds_to_events() {
    let w = draft_world();
    let ep = simulate(&w, &Ctx::silent()).unwrap();
    let n = w.mesh.len();
    let now = ep.k_modifier_field(&w, 0.0);
    let lgm = ep.k_modifier_field(&w, ep.glacial_max_kyr);
    assert!(now.iter().chain(&lgm).all(|&k| (0.0..=1.5).contains(&k)));
    // Formerly glaciated land is uninhabitable at the LGM but not now.
    let former: Vec<usize> = (0..n)
        .filter(|&c| ep.paleo[c] & paleo::FORMER_ICE != 0)
        .collect();
    assert!(!former.is_empty());
    assert!(former.iter().all(|&c| lgm[c] == 0.0));
    assert!(former.iter().any(|&c| now[c] > 0.0));
    // Exposed shelves are habitable only at low sea level.
    let shelf = (0..n)
        .find(|&c| {
            ep.paleo[c] & paleo::EXPOSED_SHELF != 0
                && ep.ice_lgm[c] < 0.5
                && w.mesh.points[c][2].abs() < 0.6
        })
        .unwrap();
    assert_eq!(now[shelf], 0.0);
    assert!(lgm[shelf] > 0.0);
    // Mostly neutral today on ice-free land.
    let land: Vec<f32> = (0..n)
        .filter(|&c| w.is_land(c) && ep.ice[c] < 0.5)
        .map(|c| now[c])
        .collect();
    let mean = land.iter().sum::<f32>() / land.len() as f32;
    assert!((0.8..=1.05).contains(&mean), "{mean}");
    assert_eq!(
        ep.k_modifier(&w, 17, 12.5),
        ep.k_modifier_field(&w, 12.5)[17]
    );
}

#[test]
fn uses_hydrology_fixture() {
    let mut w = draft_world();
    let n = w.mesh.len();
    // Synthetic rivers: every land cell below 400 m is a river of order 3 (big discharge).
    let mut h = Hydrology {
        flow_to: vec![crate::hydro::NO_FLOW; n],
        discharge: vec![0.0; n],
        order: vec![0; n],
        lake: vec![0; n],
        lake_level: vec![0.0; n],
        lakes: Vec::new(),
        sediment: vec![0.0; n],
        basin: vec![0; n],
        runoff_mm: vec![0.0; n],
        ..Default::default()
    };
    for c in 0..n {
        if w.is_land(c) && w.elevation[c] < 400.0 {
            h.order[c] = 3;
            h.discharge[c] = 500.0;
            h.sediment[c] = 20.0;
        }
    }
    w.hydro = Some(h);
    let ep = simulate(&w, &Ctx::silent()).unwrap();
    let fp = ep.floodplain.iter().filter(|&&f| f == 1).count();
    assert!(fp > 0);
    assert!((0..n).all(|c| ep.floodplain[c] == 0
        || w.hydro.as_ref().unwrap().order[c] > 0
        || w.elevation[c] >= 0.0));
    // Biomes then pick up alluvial soils and wetlands.
    w.epoch = Some(ep);
    let life = crate::biome::classify(&w, &Ctx::silent()).unwrap();
    assert!(life.biome.contains(&crate::biome::id::WETLAND));
}

#[test]
fn water_under_ice_is_no_former_river() {
    let mut w = draft_world();
    let n = w.mesh.len();
    let land: Vec<usize> = (0..n).filter(|&c| w.is_land(c)).collect();
    let (river, dry, iced) = (land[0], land[1], land[2]);
    let mut hydro = Hydrology {
        flow_to: vec![0; n],
        discharge: vec![0.0; n],
        order: vec![0; n],
        lake: vec![0; n],
        under_ice: vec![false; n],
        ..Default::default()
    };
    hydro.order[river] = 1;
    for c in [river, dry, iced] {
        hydro.discharge[c] = 1000.0;
    }
    hydro.under_ice[iced] = true;
    w.hydro = Some(hydro);
    let mut flags = vec![0; n];
    let once_green = vec![(0.0, 0.0, 1.0); n];
    mark_pluvial_features(&w, &vec![0.0; n], &once_green, &mut flags);
    let former = |c: usize| flags[c] & paleo::PALEO_RIVER != 0;
    assert!(former(dry) && !former(iced));
}

#[test]
fn deterministic() {
    let w = draft_world();
    let a = simulate(&w, &Ctx::silent()).unwrap();
    let b = simulate(&w, &Ctx::silent()).unwrap();
    assert_eq!(a.series, b.series);
    assert_eq!(a.ice, b.ice);
    assert_eq!(a.ice_onset, b.ice_onset);
    assert_eq!(a.loess, b.loess);
    assert_eq!(a.aridity, b.aridity);
    assert_eq!(a.paleo, b.paleo);
    assert_eq!(a.floodplain, b.floodplain);
    assert_eq!(a.land_bridges, b.land_bridges);
    // A different seed changes the series.
    let mut w2 = w.clone();
    w2.config.seed = "other".into();
    let c = simulate(&w2, &Ctx::silent()).unwrap();
    assert_ne!(a.series, c.series);
}

#[test]
fn perf_standard() {
    if cfg!(debug_assertions) {
        return;
    }
    let mut w = terrain::noise_world(&WorldConfig::default());
    assert_eq!(w.mesh.len(), 163_842);
    w.climate = Some(crate::biome::fallback_climate(&w));
    let t = std::time::Instant::now();
    let ep = simulate(&w, &Ctx::silent()).unwrap();
    let dt = t.elapsed();
    eprintln!("epoch (Standard): {dt:.2?}");
    assert_eq!(ep.ice.len(), w.mesh.len());
    assert!(dt.as_secs_f64() < 3.0, "epoch took {dt:?}");
    let t = std::time::Instant::now();
    let _ = ep.k_modifier_field(&w, 20.0);
    eprintln!("k_modifier_field (Standard): {:.2?}", t.elapsed());
}
