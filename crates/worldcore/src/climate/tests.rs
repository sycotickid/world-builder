//! Validation on Earth-like worlds (M4 acceptance).

use std::sync::{Arc, OnceLock};
use std::time::Instant;

use super::*;
use crate::config::{Quality, WorldConfig};
use crate::math;
use crate::progress::Ctx;
use crate::terrain;

fn draft() -> WorldConfig {
    WorldConfig {
        quality: Quality::Draft,
        ..Default::default()
    }
}

fn earth() -> &'static (World, Climate) {
    static W: OnceLock<(World, Climate)> = OnceLock::new();
    W.get_or_init(|| {
        let w = terrain::noise_world(&draft());
        let t = Instant::now();
        let c = simulate(&w, &Ctx::silent()).unwrap();
        eprintln!("draft climate in {:.2?}", t.elapsed());
        (w, c)
    })
}

fn lat_of(w: &World, c: usize) -> f64 {
    math::to_lat_lon(w.mesh.points[c]).0
}

/// Area-weighted mean of `f` over cells with `lo ≤ |lat| < hi` passing `pred`.
fn band_mean(
    w: &World,
    lo: f64,
    hi: f64,
    pred: impl Fn(usize) -> bool,
    f: impl Fn(usize) -> f64,
) -> f64 {
    let (mut s, mut a) = (0.0, 0.0);
    for c in 0..w.mesh.len() {
        let l = lat_of(w, c).abs();
        if l >= lo && l < hi && pred(c) {
            s += f(c) * w.mesh.area[c];
            a += w.mesh.area[c];
        }
    }
    s / a
}

#[test]
fn earth_like_temperatures() {
    let (w, cl) = earth();
    let eq = band_mean(w, 0.0, 5.0, |_| true, |c| f64::from(cl.annual_temp(c)));
    let eq_sl = band_mean(
        w,
        0.0,
        5.0,
        |_| true,
        |c| f64::from(cl.annual_temp(c)) + 0.0065 * f64::from(w.elevation[c].max(0.0)),
    );
    let np = band_mean(
        w,
        80.0,
        90.1,
        |c| lat_of(w, c) > 0.0,
        |c| f64::from(cl.annual_temp(c)),
    );
    let sp = band_mean(
        w,
        80.0,
        90.1,
        |c| lat_of(w, c) < 0.0,
        |c| f64::from(cl.annual_temp(c)),
    );
    eprintln!(
        "equator {eq:.1} (sea level {eq_sl:.1}), poles N {np:.1} S {sp:.1}, global {:.2}, cells {}, hadley {:.1}, basins {}",
        cl.global_mean_c, cl.hadley_cells, cl.hadley_edge_deg, cl.ocean_basins
    );
    for l in (0..90).step_by(10) {
        let t = band_mean(
            w,
            l as f64,
            l as f64 + 10.0,
            |_| true,
            |c| f64::from(cl.annual_temp(c)),
        );
        let p = band_mean(
            w,
            l as f64,
            l as f64 + 10.0,
            |_| true,
            |c| f64::from(cl.annual_precip(c)),
        );
        let po = band_mean(
            w,
            l as f64,
            l as f64 + 10.0,
            |c| !w.is_land(c),
            |c| f64::from(cl.annual_precip(c)),
        );
        let jan = band_mean(
            w,
            l as f64,
            l as f64 + 10.0,
            |c| lat_of(w, c) > 0.0,
            |c| f64::from(cl.temp[c][0]),
        );
        let jul = band_mean(
            w,
            l as f64,
            l as f64 + 10.0,
            |c| lat_of(w, c) > 0.0,
            |c| f64::from(cl.temp[c][6]),
        );
        let ue = band_mean(
            w,
            l as f64,
            l as f64 + 10.0,
            |c| lat_of(w, c) > 0.0,
            |c| cl.wind[c].iter().map(|u| f64::from(u[0])).sum::<f64>() / 12.0,
        );
        eprintln!(
            "|lat| {l:2}-{:2}: T {t:6.1}  P {p:6.0} (ocean {po:6.0})  NH Jan {jan:6.1} Jul {jul:6.1}  NH u {ue:5.1}",
            l + 10
        );
    }
    assert!((eq - 26.0).abs() < 3.5, "equator {eq}");
    assert!(np < -15.0 && sp < -15.0, "poles {np} {sp}");
    assert!(
        (cl.global_mean_c - 14.0).abs() < 4.0,
        "global {}",
        cl.global_mean_c
    );
    assert_eq!(cl.hadley_cells, 3);
    // Seasonal cycle: NH midlatitude land warmer in July (and more so than the ocean).
    let nh_land = |c: usize| lat_of(w, c) > 0.0 && w.is_land(c);
    let jan = band_mean(w, 40.0, 60.0, nh_land, |c| f64::from(cl.temp[c][0]));
    let jul = band_mean(w, 40.0, 60.0, nh_land, |c| f64::from(cl.temp[c][6]));
    eprintln!("NH 40-60 land: Jan {jan:.1} Jul {jul:.1}");
    assert!(jul > jan + 10.0, "jan {jan} jul {jul}");
    // Fields are complete and finite.
    let n = w.mesh.len();
    assert_eq!(cl.temp.len(), n);
    assert_eq!(cl.precip.len(), n);
    assert_eq!(cl.jets.len(), 12);
    assert!(
        cl.precip
            .iter()
            .flatten()
            .all(|p| p.is_finite() && *p >= 0.0)
    );
    assert!(cl.temp.iter().flatten().all(|t| t.is_finite()));
    let gp = band_mean(w, 0.0, 90.1, |_| true, |c| f64::from(cl.annual_precip(c)));
    eprintln!("global precipitation {gp:.0} mm/yr");
    assert!(gp > 500.0 && gp < 2000.0, "global precip {gp}");
}

#[test]
fn subtropics_drier_than_itcz_over_ocean() {
    let (w, cl) = earth();
    let itcz = band_mean(
        w,
        0.0,
        10.0,
        |c| !w.is_land(c),
        |c| f64::from(cl.annual_precip(c)),
    );
    let sub = band_mean(
        w,
        20.0,
        30.0,
        |c| !w.is_land(c),
        |c| f64::from(cl.annual_precip(c)),
    );
    eprintln!("ocean precip: ITCZ {itcz:.0} mm/yr, subtropics {sub:.0} mm/yr");
    assert!(sub < 0.7 * itcz, "itcz {itcz} subtropics {sub}");
}

#[test]
fn winds_and_currents_are_plausible() {
    let (w, cl) = earth();
    let u = |lo: f64, hi: f64| {
        band_mean(
            w,
            lo,
            hi,
            |c| !w.is_land(c),
            |c| cl.wind[c].iter().map(|u| f64::from(u[0])).sum::<f64>() / 12.0,
        )
    };
    let (trades, westerlies) = (u(8.0, 22.0), u(40.0, 55.0));
    eprintln!("trades {trades:.1} m/s, westerlies {westerlies:.1} m/s");
    assert!(trades < -2.0 && westerlies > 2.0);
    let max_cur = cl
        .current
        .iter()
        .map(|v| math::sqrt(f64::from(v[0] * v[0] + v[1] * v[1])))
        .fold(0.0, f64::max);
    let mean_up = band_mean(
        w,
        0.0,
        90.1,
        |c| !w.is_land(c),
        |c| f64::from(cl.upwelling[c]),
    );
    eprintln!("max current {max_cur:.2} m/s, mean upwelling {mean_up:.3} m/day");
    assert!(max_cur > 0.2 && max_cur <= 2.5);
    // Jets: 4 per month on a 3-cell planet, polar jets poleward of subtropical ones.
    for month in &cl.jets {
        assert_eq!(month.len(), 4);
        for line in month {
            assert_eq!(line.len(), 73);
        }
    }
}

#[test]
fn co2_quadrupling_warms() {
    let (w, base) = earth();
    let mut cfg = draft();
    cfg.atmosphere.co2_ppm = 1120.0;
    let hot = World::new(cfg.clone(), w.mesh.clone(), w.elevation.clone());
    let warm = simulate(&hot, &Ctx::silent()).unwrap();
    let dt = warm.global_mean_c - base.global_mean_c;
    let q0 = quick_annual(&draft(), &w.mesh, &w.elevation, 280.0);
    let q1 = quick_annual(&cfg, &w.mesh, &w.elevation, 1120.0);
    let dq = q1.global_mean_c - q0.global_mean_c;
    eprintln!(
        "4×CO₂: full {:.2} → {:.2} (Δ {dt:.2} K); quick {:.2} → {:.2} (Δ {dq:.2} K)",
        base.global_mean_c, warm.global_mean_c, q0.global_mean_c, q1.global_mean_c
    );
    assert!((4.0..=9.0).contains(&dt), "full ΔT {dt}");
    assert!((4.0..=9.0).contains(&dq), "quick ΔT {dq}");
}

/// Land 1.5 km higher above the same sea: the ground's mean temperature hardly changes,
/// because the air stands on it.
#[test]
fn raised_continents_stay_about_as_warm() {
    let (w, base) = earth();
    let raised: Vec<f32> = w
        .elevation
        .iter()
        .map(|&z| if z >= 0.0 { z + 1500.0 } else { z })
        .collect();
    let quick = |z: &[f32]| quick_annual(&draft(), &w.mesh, z, 280.0).global_mean_c;
    let high = World::new(draft(), w.mesh.clone(), raised.clone());
    let full = simulate(&high, &Ctx::silent()).unwrap().global_mean_c;
    let (quick_low, quick_high) = (quick(&w.elevation), quick(&raised));
    eprintln!(
        "raised by 1.5 km: full {:.2} -> {full:.2}, quick {quick_low:.2} -> {quick_high:.2}",
        base.global_mean_c
    );
    assert!((full - base.global_mean_c).abs() < 3.0, "full {full}");
    assert!((quick_high - quick_low).abs() < 3.0, "quick {quick_high}");
    assert!((quick_high - full).abs() < 3.0);
}

/// The noise world with this share of its relief and no sea, its lowest ground at 0 m.
fn without_sea(relief: f32) -> World {
    let w = &earth().0;
    let lowest = w.elevation.iter().copied().fold(f32::MAX, f32::min);
    // Whole meters, so that raising the ground does not round them.
    let ground = w.elevation.iter().map(|&z| ((z - lowest) * relief).round());
    World::new(draft(), w.mesh.clone(), ground.collect())
}

/// Without a sea, heights only count from an arbitrary zero: every rule with a height in it
/// must count from the ground itself. The solver stops within 0.003 K.
#[test]
fn a_planet_without_a_sea_is_the_same_at_any_height() {
    let low = without_sea(0.2);
    let climate = |w: &World| simulate(w, &Ctx::silent()).unwrap();
    let quick = |w: &World| quick_annual(&w.config, &w.mesh, &w.elevation, 280.0).global_mean_c;
    let rain = |w: &World, c: &Climate| {
        band_mean(
            w,
            0.0,
            90.1,
            |_| true,
            |i| c.precip[i].iter().map(|&p| f64::from(p)).sum(),
        )
    };
    let base = climate(&low);
    for raise in [1500.0, 3000.0] {
        let ground = low.elevation.iter().map(|z| z + raise).collect();
        let high = World::new(draft(), low.mesh.clone(), ground);
        let raised = climate(&high);
        let warmer = raised.global_mean_c - base.global_mean_c;
        let wetter = rain(&high, &raised) - rain(&low, &base);
        let quick_warmer = quick(&high) - quick(&low);
        eprintln!("+{raise} m: {warmer:.4} K, {wetter:.3} mm, quick {quick_warmer:.4} K");
        assert!(warmer.abs() < 0.02, "{warmer} K at +{raise} m");
        assert!(wetter.abs() < 0.2, "{wetter} mm at +{raise} m");
        assert!(quick_warmer.abs() < 0.002, "quick {quick_warmer} K");
    }
}

/// Where ice sheets settle hangs on a few kelvin of summer warmth, so a height counted from
/// the wrong zero moves their edge.
#[test]
fn ice_sheets_cover_the_same_ground_at_any_height() {
    let low = without_sea(1.5);
    let ground = low.elevation.iter().map(|z| z + 1500.0).collect();
    let high = World::new(draft(), low.mesh.clone(), ground);
    let climate = |w: &World| simulate(w, &Ctx::silent()).unwrap();
    let (base, raised) = (climate(&low), climate(&high));
    let iced = |c: &Climate| c.ice_thickness.iter().filter(|&&h| h > 0.0).count();
    let cells = low.mesh.len();
    let warmer = raised.global_mean_c - base.global_mean_c;
    eprintln!(
        "ice on {} and {} of {cells} cells, {warmer:.4} K",
        iced(&base),
        iced(&raised)
    );
    assert!((cells / 20..cells * 19 / 20).contains(&iced(&base)));
    assert!(iced(&raised).abs_diff(iced(&base)) <= cells / 1000);
    assert!(warmer.abs() < 0.02, "{warmer} K");
}

#[test]
fn only_ground_above_the_air_columns_foot_has_plateau_warming() {
    let air = Radiative::new(&draft()).standing_at(2000.0);
    let level = 2000.0 - atmosphere::EARTH_COLUMN_FOOT_M;
    assert_eq!(plateau_warming(&air, 0.0), 0.0);
    assert_eq!(plateau_warming(&air, level - 1.0), 0.0);
    let warming = plateau_warming(&air, level + 1000.0);
    assert!((warming - 1000.0 * PLATEAU_WARMING).abs() < 1e-9);
}

#[test]
fn snow_height_is_where_free_air_is_as_cold_as_the_ground() {
    let air = Radiative::new(&draft()).standing_at(2000.0);
    let warming = plateau_warming(&air, 4000.0);
    assert!(warming > 1.0);
    let cooler_by = |z: f64| air.lapse_rate * z;
    let plateau = snow_height(&air, 4000.0, 5000.0);
    assert!((cooler_by(plateau) - cooler_by(5000.0) + warming).abs() < 1e-9);
    assert_eq!(snow_height(&air, 4000.0, 1000.0), 1000.0);
}

#[test]
fn ground_rises_out_of_the_winter_cold_between_500_and_3500_m_above_earths_sea() {
    let air = Radiative::new(&draft()).standing_at(2000.0);
    let share = |earth_height: f64| {
        above_winter_dome(
            &air,
            2000.0 - atmosphere::EARTH_COLUMN_FOOT_M + earth_height,
        )
    };
    assert_eq!(share(499.0), 0.0);
    assert!(share(501.0) > 0.0);
    assert!((share(2000.0) - 0.5 * WINTER_DOME_SHARE).abs() < 1e-9);
    assert!(share(3499.0) < WINTER_DOME_SHARE);
    assert_eq!(share(3501.0), WINTER_DOME_SHARE);
}

#[test]
fn a_cell_has_the_temperature_of_the_tile_that_covers_most_of_it() {
    let (land, ocean) = ([20.0; 12], [10.0; 12]);
    assert_eq!(main_tile(0.4, land, ocean), ocean);
    assert_eq!(main_tile(0.6, land, ocean), land);
}

#[test]
fn air_on_higher_ground_starts_with_the_same_radiation() {
    let air = Radiative::new(&draft());
    let (low, high) = (air.standing_at(1000.0), air.standing_at(1500.0));
    let tiles = ebm::Tiles {
        land: vec![-10.0],
        ocean: vec![5.0],
        deep: vec![4.0],
    };
    let start = radiating_alike(&tiles, &low, &high);
    let pairs = [
        (start.land[0], tiles.land[0]),
        (start.ocean[0], tiles.ocean[0]),
        (start.deep[0], tiles.deep[0]),
    ];
    for (new, old) in pairs {
        assert!(new > old);
        assert!((high.olr(new) - low.olr(old)).abs() < 1e-9);
    }
}

/// Ice does not warm the air like bare plateaus: between neighbors on an ice sheet only
/// height counts.
#[test]
fn ice_sheets_on_high_ground_cool_with_height_like_free_air() {
    let w = without_sea(1.5);
    let c = simulate(&w, &Ctx::silent()).unwrap();
    let iced = |i: usize| c.ice_thickness[i] > 0.0;
    let surface = |i: usize| {
        f64::from(w.elevation[i]) + icesheet::SURFACE_RISE * f64::from(c.ice_thickness[i])
    };
    let (mut covariance, mut variance) = (0.0, 0.0);
    for i in (0..w.mesh.len()).filter(|&i| iced(i)) {
        for &j in w.mesh.neighbors(i) {
            let j = j as usize;
            if iced(j) {
                let rise = surface(j) - surface(i);
                covariance += rise * f64::from(c.annual_temp(j) - c.annual_temp(i));
                variance += rise * rise;
            }
        }
    }
    let cooling = -1000.0 * covariance / variance;
    eprintln!("ice cools by {cooling:.2} K/km");
    assert!((6.2..6.8).contains(&cooling), "{cooling} K/km");
}

/// Ice sheets are ground to the air as well: a planet all under ice is as warm as its
/// energy balance makes it, however thick the ice.
#[test]
fn an_ice_planet_keeps_its_energy_balance() {
    let mut w = without_sea(0.2);
    w.config.planet.solar_constant = 1100.0;
    let c = simulate(&w, &Ctx::silent()).unwrap();
    assert!(c.ice_thickness.iter().all(|&h| h > 0.0));
    let absorbed = 1100.0 / 4.0 * (1.0 - 0.20 - 0.5 * ebm::ICE_ALBEDO);
    let expected = (absorbed - atmosphere::OLR_A) / atmosphere::OLR_B;
    eprintln!("ice planet {:.2}, balance {expected:.2}", c.global_mean_c);
    assert!((f64::from(c.global_mean_c) - expected).abs() < 4.0);
}

/// Both worlds need more than 8 years: the ice sheets cool them after the pass has started.
#[test]
fn the_second_pass_settles_on_a_small_ocean_and_on_a_frozen_planet() {
    let earth = &earth().0;
    let raised = earth.elevation.iter().map(|z| z + 2000.0).collect();
    let small_ocean = World::new(draft(), earth.mesh.clone(), raised);
    let mut frozen = without_sea(0.5);
    frozen.config.planet.solar_constant = 1250.0;
    for (name, w) in [("small ocean", small_ocean), ("frozen", frozen)] {
        let years = simulate(&w, &Ctx::silent()).unwrap().second_pass_years;
        eprintln!("{name}: second pass settled after {years} years");
        assert!(years < SECOND_PASS_MAX_YEARS, "{name}: {years} years");
    }
}

/// What evaporates in a year must rain out or stay in the air, on any planet.
#[test]
fn water_is_neither_made_nor_lost() {
    let base = &earth().0;
    let shifted = |rise: f32| {
        let ground = base.elevation.iter().map(|z| z + rise).collect();
        World::new(draft(), base.mesh.clone(), ground)
    };
    let changed = |change: &dyn Fn(&mut WorldConfig)| {
        let mut world = shifted(0.0);
        change(&mut world.config);
        world
    };
    let mut frozen = without_sea(0.5);
    frozen.config.planet.solar_constant = 1100.0;
    let worlds = [
        ("default", shifted(0.0)),
        ("all sea", shifted(-20_000.0)),
        ("small sea", shifted(2000.0)),
        ("no sea", without_sea(0.5)),
        ("frozen", frozen),
        (
            "weak gravity",
            changed(&|c| c.planet.gravity_override = Some(3.0)),
        ),
        (
            "slow turning",
            changed(&|c| c.planet.rotation_period_hours = 480.0),
        ),
        (
            "thin air",
            changed(&|c| c.atmosphere.surface_pressure_bar = 0.1),
        ),
    ];
    for (name, world) in &worlds {
        let climate = simulate(world, &Ctx::silent()).unwrap();
        let water = climate.water;
        let rain = band_mean(
            world,
            0.0,
            90.1,
            |_| true,
            |c| climate.precip[c].iter().map(|&p| f64::from(p)).sum(),
        );
        let evaporation = water.sea_evaporation + water.land_evaporation;
        let lost = evaporation - water.precipitation - water.vapor_gain;
        eprintln!("{name}: {lost:.2e} mm of {water:.1?}");
        assert!(climate.precip.iter().flatten().all(|p| p.is_finite()));
        assert!((rain - water.precipitation).abs() <= 1e-3 * rain, "{name}");
        assert!(lost.abs() <= 1e-3 * evaporation + 1e-6, "{name}: {lost} mm");
    }
}

#[test]
fn quick_annual_matches_and_is_fast() {
    let (w, cl) = earth();
    let t = Instant::now();
    let q = quick_annual(&draft(), &w.mesh, &w.elevation, 280.0);
    let el = t.elapsed();
    let eq = band_mean(w, 0.0, 10.0, |_| true, |c| f64::from(q.temp[c]));
    let pole = band_mean(w, 75.0, 90.1, |_| true, |c| f64::from(q.temp[c]));
    let p_eq = band_mean(
        w,
        0.0,
        8.0,
        |c| !w.is_land(c),
        |c| f64::from(q.precip_mm_yr[c]),
    );
    let p_sub = band_mean(
        w,
        20.0,
        30.0,
        |c| !w.is_land(c),
        |c| f64::from(q.precip_mm_yr[c]),
    );
    eprintln!(
        "quick_annual {el:.2?}: global {:.2} (full {:.2}), eq {eq:.1}, pole {pole:.1}, P eq {p_eq:.0} sub {p_sub:.0}",
        q.global_mean_c, cl.global_mean_c
    );
    assert!((q.global_mean_c - cl.global_mean_c).abs() < 3.0);
    assert!(p_sub < p_eq);
    assert!(el.as_millis() < 500, "{el:?}");
}

#[test]
fn ridge_in_westerlies_casts_rain_shadow() {
    // Ocean planet with one midlatitude continent and a north–south ridge at 0°E.
    let cfg = draft();
    let mesh = Arc::new(terrain::build_mesh(&cfg));
    let elev: Vec<f32> = mesh
        .points
        .iter()
        .map(|&p| {
            let (lat, lon) = math::to_lat_lon(p);
            if (30.0..60.0).contains(&lat) && (-25.0..25.0).contains(&lon) {
                let d = lon / 4.0;
                200.0 + 3500.0 * math::exp(-d * d) as f32
            } else {
                -3000.0
            }
        })
        .collect();
    let w = World::new(cfg, mesh, elev);
    let cl = simulate(&w, &Ctx::silent()).unwrap();
    let side = |lo: f64, hi: f64| {
        let (mut s, mut a) = (0.0, 0.0);
        for c in 0..w.mesh.len() {
            let (lat, lon) = math::to_lat_lon(w.mesh.points[c]);
            if (38.0..55.0).contains(&lat) && lon >= lo && lon < hi {
                s += f64::from(cl.annual_precip(c)) * w.mesh.area[c];
                a += w.mesh.area[c];
            }
        }
        s / a
    };
    let nan = |v: &[[f32; 12]]| v.iter().flatten().filter(|x| !x.is_finite()).count();
    eprintln!(
        "nan temp {} precip {} pressure {}",
        nan(&cl.temp),
        nan(&cl.precip),
        nan(&cl.pressure)
    );
    let windward = side(-6.0, -1.0);
    let leeward = side(1.0, 6.0);
    let far_lee = side(6.0, 20.0);
    eprintln!("ridge: windward {windward:.0} mm/yr, leeward {leeward:.0}, far lee {far_lee:.0}");
    assert!(
        windward > 1.3 * leeward,
        "windward {windward} leeward {leeward}"
    );
    assert!(far_lee > leeward, "shadow should weaken downstream");
}

#[test]
fn deterministic_across_runs() {
    let (w, a) = earth();
    let b = simulate(w, &Ctx::silent()).unwrap();
    let bits = |c: &Climate| {
        let mut v: Vec<u32> = Vec::new();
        v.extend(c.temp.iter().flatten().map(|x| x.to_bits()));
        v.extend(c.precip.iter().flatten().map(|x| x.to_bits()));
        v.extend(c.wind.iter().flatten().flatten().map(|x| x.to_bits()));
        v.extend(c.current.iter().flatten().map(|x| x.to_bits()));
        v.extend(
            c.jets
                .iter()
                .flatten()
                .flatten()
                .flatten()
                .map(|x| x.to_bits()),
        );
        v.push(c.global_mean_c.to_bits());
        v
    };
    assert!(bits(a) == bits(&b), "climate differs between runs");
}

#[test]
fn cancellation_is_honoured() {
    use std::sync::atomic::AtomicBool;
    let w = terrain::noise_world(&draft());
    let cancel = AtomicBool::new(true);
    let report = |_: &str, _: f64| {};
    let ctx = Ctx::new(&report, &cancel);
    assert!(simulate(&w, &ctx).is_err());
}

/// Perf budget at the Standard preset (SPEC §10): run with `--ignored`.
#[test]
#[ignore]
fn standard_preset_perf() {
    let w = terrain::noise_world(&WorldConfig::default());
    let t = Instant::now();
    let cl = simulate(&w, &Ctx::silent()).unwrap();
    let el = t.elapsed();
    eprintln!(
        "standard climate: {} cells in {el:.2?}, global {:.2}",
        w.mesh.len(),
        cl.global_mean_c
    );
    assert!(el.as_secs_f64() < 8.0);
}
