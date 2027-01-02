use super::koppen::{self, KOPPEN_COUNT, KOPPEN_OCEAN};
use super::*;
use crate::config::{Quality, WorldConfig};
use crate::palette;
use crate::progress::Ctx;
use crate::terrain;

/// Monthly series `mean + amp * cos(2π(m - 6)/12)` (peak in July).
fn seasonal(mean: f32, amp: f32) -> [f32; 12] {
    std::array::from_fn(|m| mean + amp * math::cos(math::TAU * (m as f64 - 6.0) / 12.0) as f32)
}

fn kc(t: [f32; 12], p: [f32; 12], north: bool) -> &'static str {
    koppen_code(koppen::classify(&t, &p, north))
}

#[test]
fn koppen_spot_checks() {
    // Af: hot and wet all year.
    assert_eq!(kc([27.0; 12], [250.0; 12], true), "Af");
    // BWh: hot desert.
    assert_eq!(kc(seasonal(25.0, 8.0), [5.0; 12], true), "BWh");
    // Csb: mild, dry summer (Apr–Sep in the north).
    let p: [f32; 12] = std::array::from_fn(|m| if (3..=8).contains(&m) { 10.0 } else { 120.0 });
    assert_eq!(kc(seasonal(15.0, 5.0), p, true), "Csb");
    // Same series in the southern hemisphere: the "dry" months are now winter → Cwb.
    assert_eq!(kc(seasonal(15.0, 5.0), p, false), "Cwb");
    // Dfc: subarctic.
    assert_eq!(kc(seasonal(-2.5, 17.5), [50.0; 12], true), "Dfc");
    // ET and EF.
    assert_eq!(kc(seasonal(-10.0, 15.0), [20.0; 12], true), "ET");
    assert_eq!(kc(seasonal(-22.0, 17.0), [10.0; 12], true), "EF");
    // Am: monsoon with one short dry season.
    let p: [f32; 12] = std::array::from_fn(|m| if m < 2 { 40.0 } else { 350.0 });
    assert_eq!(kc([27.0; 12], p, true), "Am");
    // Aw: long dry winter.
    let p: [f32; 12] = std::array::from_fn(|m| if (4..=9).contains(&m) { 220.0 } else { 10.0 });
    assert_eq!(kc(seasonal(26.0, 2.0), p, true), "Aw");
    // Cfa and Dfb.
    assert_eq!(kc(seasonal(16.0, 11.0), [90.0; 12], true), "Cfa");
    assert_eq!(kc(seasonal(5.0, 14.0), [60.0; 12], true), "Dfb");
    assert_eq!(koppen_code(KOPPEN_OCEAN), "Ocean");
    assert_eq!(
        (0..KOPPEN_COUNT as u8)
            .map(koppen_code)
            .filter(|c| *c != "?")
            .count(),
        31
    );
}

#[test]
fn miami_npp_values() {
    let close = |a: f32, b: f32| (a - b).abs() < 1.0;
    assert!(
        close(miami_npp(10.0, 1000.0), 1406.3),
        "{}",
        miami_npp(10.0, 1000.0)
    );
    assert!(
        close(miami_npp(25.0, 3000.0), 2520.8),
        "{}",
        miami_npp(25.0, 3000.0)
    );
    assert!(
        close(miami_npp(-10.0, 200.0), 226.6),
        "{}",
        miami_npp(-10.0, 200.0)
    );
    // Water-limited branch.
    assert!(
        close(miami_npp(25.0, 300.0), 541.8),
        "{}",
        miami_npp(25.0, 300.0)
    );
    assert_eq!(miami_npp(20.0, 0.0), 0.0);
}

#[test]
fn pet_is_sane() {
    // Temperate: PET of a few hundred mm, zero in frozen months.
    let t = seasonal(10.0, 10.0);
    let pet = pet_thornthwaite(&t, 45.0, 23.44);
    let total: f32 = pet.iter().sum();
    assert!((450.0..900.0).contains(&total), "{total}");
    assert_eq!(pet[0], 0.0);
    // Tropics.
    let total: f32 = pet_thornthwaite(&[27.0; 12], 5.0, 23.44).iter().sum();
    assert!((1400.0..2200.0).contains(&total), "{total}");
}

pub(super) fn draft_world() -> World {
    terrain::noise_world(&WorldConfig {
        quality: Quality::Draft,
        ..Default::default()
    })
}

/// Fraction of land cells in a latitude band whose biome is in `set`.
fn band_fraction(w: &World, life: &Life, lat0: f64, lat1: f64, set: &[u8]) -> f64 {
    let (mut hit, mut tot) = (0usize, 0usize);
    for c in 0..w.mesh.len() {
        let lat = climate_input::lat_deg(w.mesh.points[c]).abs();
        if w.is_land(c) && lat >= lat0 && lat < lat1 && w.elevation[c] < 1200.0 {
            tot += 1;
            hit += usize::from(set.contains(&life.biome[c]));
        }
    }
    assert!(tot > 20, "too few land cells in band {lat0}–{lat1}");
    hit as f64 / tot as f64
}

#[test]
fn biome_sanity_latitudinal() {
    use id::*;
    let w = draft_world();
    let life = classify(&w, &Ctx::silent()).unwrap();
    let tropical = band_fraction(
        &w,
        &life,
        0.0,
        6.0,
        &[TROPICAL_RAINFOREST, TROPICAL_DRY_FOREST, MANGROVE, WETLAND],
    );
    let desert = band_fraction(
        &w,
        &life,
        20.0,
        30.0,
        &[HOT_DESERT, XERIC_SHRUBLAND, COLD_DESERT],
    );
    let polar = band_fraction(&w, &life, 72.0, 90.0, &[TUNDRA, ICE, ALPINE]);
    eprintln!("tropical {tropical:.2} desert {desert:.2} polar {polar:.2}");
    assert!(tropical > 0.6, "tropical forest near equator: {tropical}");
    assert!(desert > 0.5, "deserts around 25°: {desert}");
    assert!(polar > 0.8, "tundra/ice at poles: {polar}");
    // Ocean cells use the sentinels; NPP and soil in range.
    for c in 0..w.mesh.len() {
        if w.is_land(c) {
            assert!(life.koppen[c] < KOPPEN_COUNT as u8);
            assert!(life.biome[c] != OCEAN);
        } else {
            assert_eq!(life.koppen[c], KOPPEN_OCEAN);
            assert_eq!(life.biome[c], OCEAN);
        }
        assert!((0.0..=3000.0).contains(&life.npp[c]));
        assert!((0.0..=1.0).contains(&life.soil[c]));
    }
    // Several distinct biomes and Köppen classes appear.
    let distinct = |v: &[u8]| {
        let mut s: Vec<u8> = v.to_vec();
        s.sort_unstable();
        s.dedup();
        s.len()
    };
    assert!(distinct(&life.biome) >= 12, "{}", distinct(&life.biome));
    assert!(distinct(&life.koppen) >= 15, "{}", distinct(&life.koppen));
}

#[test]
fn high_oxygen_burns_forests() {
    let w = draft_world();
    let mut hi = w.clone();
    hi.config.atmosphere.o2_fraction = 0.30;
    let a = classify(&w, &Ctx::silent()).unwrap();
    let b = classify(&hi, &Ctx::silent()).unwrap();
    let count = |l: &Life, b: u8| l.biome.iter().filter(|&&x| x == b).count();
    assert!(count(&b, id::TROPICAL_RAINFOREST) < count(&a, id::TROPICAL_RAINFOREST));
    assert!(count(&b, id::TROPICAL_SAVANNA) > count(&a, id::TROPICAL_SAVANNA));
}

#[test]
fn uses_climate_when_present() {
    // A uniformly hot, wet synthetic climate makes every lowland cell tropical.
    let mut w = draft_world();
    let n = w.mesh.len();
    w.climate = Some(crate::climate::Climate {
        temp: vec![[27.0; 12]; n],
        precip: vec![[300.0; 12]; n],
        ..Default::default()
    });
    let life = classify(&w, &Ctx::silent()).unwrap();
    for (c, &k) in life.koppen.iter().enumerate() {
        if w.is_land(c) {
            assert_eq!(koppen_code(k), "Af");
        }
    }
}

#[test]
fn deterministic_and_satellite() {
    let mut w = draft_world();
    let a = classify(&w, &Ctx::silent()).unwrap();
    let b = classify(&w, &Ctx::silent()).unwrap();
    assert_eq!(a.biome, b.biome);
    assert_eq!(a.koppen, b.koppen);
    assert_eq!(a.npp, b.npp);
    assert_eq!(a.soil, b.soil);
    // Fallback without life: elevation colours.
    let p = w.mesh.points[0];
    assert_eq!(
        satellite_color(&w, p, 0, w.elevation[0]),
        palette::elevation(w.elevation[0])
    );
    w.life = Some(a);
    let land = (0..w.mesh.len()).find(|&c| w.elevation[c] > 100.0).unwrap();
    let sea = (0..w.mesh.len())
        .find(|&c| w.elevation[c] < -3000.0)
        .unwrap();
    let cl = satellite_color(&w, w.mesh.points[land], land, w.elevation[land]);
    let cs = satellite_color(&w, w.mesh.points[sea], sea, w.elevation[sea]);
    assert!(cs[2] > cs[0], "deep ocean is blue: {cs:?}");
    assert_ne!(cl, cs);
    assert_eq!(
        cl,
        satellite_color(&w, w.mesh.points[land], land, w.elevation[land])
    );
}

#[test]
fn the_class_with_the_larger_share_prevails() {
    let at = |weights| prevailing_class([0, 1, 2], weights, &[7, 9, 9]);
    assert_eq!(at([0.6, 0.2, 0.2]), 7);
    assert_eq!(at([0.45, 0.3, 0.25]), 9);
}

/// A world with the same hot climate everywhere, its annual rain set to reach `aridity`.
fn uniformly_dry_world(aridity: f32) -> World {
    let mut w = draft_world();
    let n = w.mesh.len();
    let temp = [26.0; 12];
    w.climate = Some(crate::climate::Climate {
        temp: vec![temp; n],
        precip: (0..n)
            .map(|c| {
                let lat = climate_input::lat_deg(w.mesh.points[c]);
                let demand: f32 = pet_thornthwaite(&temp, lat, 23.44).iter().sum();
                [demand * aridity / 12.0; 12]
            })
            .collect(),
        ..Default::default()
    });
    w.life = Some(classify(&w, &Ctx::silent()).unwrap());
    w
}

fn inland_lowland(w: &World) -> usize {
    (0..w.mesh.len())
        .find(|&c| {
            let near = |&j: &u32| w.elevation[j as usize] > 50.0;
            w.elevation[c] < 600.0
                && w.relief()[c] < 120.0
                && near(&(c as u32))
                && w.mesh.neighbors(c).iter().all(near)
        })
        .unwrap()
}

fn brightness(w: &World, c: usize) -> f32 {
    let color = satellite_color(w, w.mesh.points[c], c, w.elevation[c]);
    color.iter().map(|&v| f32::from(v)).sum::<f32>() / 3.0
}

#[test]
fn a_desert_edge_has_no_color_step() {
    let (dry, less_dry) = (uniformly_dry_world(0.195), uniformly_dry_world(0.205));
    let c = inland_lowland(&dry);
    let biome = |w: &World| w.life.as_ref().unwrap().biome[c];
    assert_eq!(
        (biome(&dry), biome(&less_dry)),
        (id::HOT_DESERT, id::XERIC_SHRUBLAND)
    );
    let step = (brightness(&dry, c) - brightness(&less_dry, c)).abs();
    assert!(step < 5.0, "{step}");
}

#[test]
fn land_darkens_gradually_from_desert_to_forest() {
    let levels = [0.03, 0.1, 0.2, 0.35, 0.6, 1.0, 1.8].map(|aridity| {
        let w = uniformly_dry_world(aridity);
        brightness(&w, inland_lowland(&w))
    });
    assert!(levels.windows(2).all(|l| l[0] > l[1]), "{levels:?}");
    assert!(levels[0] - levels[6] > 80.0, "{levels:?}");
}

#[test]
fn desert_ground_shows_its_rock_and_rivers_green_it() {
    use crate::tectonics::strata::Lith;
    let mut w = uniformly_dry_world(0.03);
    let c = inland_lowland(&w);
    let n = w.mesh.len();
    let mut with_rock = |rock: Lith| {
        let g = w.geology.as_mut().unwrap();
        g.lith_top = vec![rock as u8; n];
        g.lith_top_m = vec![200.0; n];
        brightness(&w, c)
    };
    let (sand, basalt) = (with_rock(Lith::Sand), with_rock(Lith::Basalt));
    assert!(sand > basalt + 40.0, "sand {sand}, basalt {basalt}");

    with_rock(Lith::Sand);
    let mut hydro = crate::hydro::Hydrology {
        flow_to: vec![crate::hydro::NO_FLOW; n],
        discharge: vec![0.0; n],
        lake: vec![0; n],
        sediment: vec![0.0; n],
        ..Default::default()
    };
    hydro.flow_to[c] = w.mesh.neighbors(c)[0];
    hydro.discharge[c] = 3000.0;
    w.hydro = Some(hydro);
    assert!(brightness(&w, c) < sand - 40.0);
}

#[test]
fn perf_standard() {
    if cfg!(debug_assertions) {
        return;
    }
    let w = terrain::noise_world(&WorldConfig::default());
    assert_eq!(w.mesh.len(), 163_842);
    let t = std::time::Instant::now();
    let life = classify(&w, &Ctx::silent()).unwrap();
    let dt = t.elapsed();
    eprintln!("biomes (Standard, fallback climate): {dt:.2?}");
    assert_eq!(life.biome.len(), w.mesh.len());
    assert!(dt.as_secs_f64() < 2.0, "biomes took {dt:?}");
}
