//! Settings at the ends of their allowed ranges (SPEC §5) give finite, planet-like worlds.

use worldcore::config::{Quality, WorldConfig};
use worldcore::history::History;
use worldcore::landforms::validate_hydro;
use worldcore::pipeline;
use worldcore::progress::Ctx;
use worldcore::sealevel;
use worldcore::tectonics::is_cont;
use worldcore::world::World;

const MYR: f64 = 60.0;
/// Highest and deepest (m) any planet here gets; Mars, at 0.38 g, has 21 km.
const MAX_RELIEF_M: f32 = 25_000.0;
/// Thickest sediment (m): it sinks under its own load, so filling a trench 15 to 20 km deep
/// takes about twice that.
const MAX_SEDIMENT_M: f32 = 40_000.0;

fn config(seed: &str, change: impl Fn(&mut WorldConfig)) -> WorldConfig {
    let mut config = WorldConfig {
        seed: seed.into(),
        quality: Quality::Draft,
        ..Default::default()
    };
    change(&mut config);
    config
}

fn history(config: &WorldConfig, myr: f64) -> History {
    let mut history = History::new(config);
    history.run(0, myr, &Ctx::silent()).unwrap();
    history
}

fn assert_bounded_relief(name: &str, config: &WorldConfig) {
    let history = history(config, MYR);
    let state = &history.branches[0].head;
    for (&surface, &sediment) in state.surf.iter().zip(&state.sed) {
        let height = surface - state.sea_level;
        assert!(height.abs() < MAX_RELIEF_M, "{name}: ground at {height} m");
        assert!(
            sediment < MAX_SEDIMENT_M,
            "{name}: {sediment} m of sediment"
        );
    }
}

#[test]
fn the_smallest_planet_keeps_its_relief_bounded() {
    for seed in ["juniper", "hazel"] {
        let small = config(seed, |c| c.planet.radius_earths = 0.3);
        assert_bounded_relief(seed, &small);
    }
}

#[test]
fn the_smallest_planet_takes_the_longest_steps() {
    let coarse = config("juniper", |c| {
        c.planet.radius_earths = 0.3;
        c.timeline.step_myr = 10.0;
    });
    assert_bounded_relief("10 Myr steps", &coarse);
}

fn finished(config: &WorldConfig, myr: f64) -> World {
    let mut world = history(config, myr).finish_terrain(0, myr, config);
    pipeline::finish(&mut world, &Ctx::silent()).unwrap();
    validate_hydro(&world).unwrap();
    world
}

/// Share of the planet under lakes, after checking that each lake is a real one.
fn lake_share(name: &str, world: &World) -> f64 {
    let hydro = world.hydro.as_ref().unwrap();
    assert!(hydro.discharge.iter().all(|q| q.is_finite()));
    let area = |c: usize| world.cell_area_km2(c);
    for lake in &hydro.lakes {
        assert!(
            lake.area_km2 > 0.0 && lake.inflow_m3s > 0.0,
            "{name}: {lake:?}"
        );
        assert!(lake.depth_m < 4_000.0, "{name}: {lake:?}");
    }
    let planet: f64 = (0..world.mesh.len()).map(area).sum();
    hydro.lakes.iter().map(|lake| lake.area_km2).sum::<f64>() / planet
}

/// [`lake_share`] of a planet without a sea, where all running water must end in the lakes.
fn lake_share_without_ocean(name: &str, world: &World) -> f64 {
    let hydro = world.hydro.as_ref().unwrap();
    let to_m3s = 1000.0 / 31_557_600.0;
    let runoff: f64 = (0..world.mesh.len())
        .map(|c| f64::from(hydro.runoff_mm[c]) * world.cell_area_km2(c) * to_m3s)
        .sum();
    let lost: f64 = hydro
        .lakes
        .iter()
        .map(|lake| f64::from(lake.inflow_m3s) - f64::from(lake.outflow_m3s))
        .sum();
    assert!(
        (lost - runoff).abs() <= 1e-3 * runoff.max(1.0),
        "{name}: {runoff} m³/s run off, lakes evaporate {lost}"
    );
    lake_share(name, world)
}

fn without_ocean(
    ocean_fraction: f64,
    myr: f64,
    solar_constant: f64,
    lake_evaporation: f64,
) -> World {
    let config = config("juniper", |c| {
        c.planet.ocean_fraction = ocean_fraction;
        c.planet.solar_constant = solar_constant;
        c.hydrology.lake_evaporation_factor = lake_evaporation;
    });
    let world = finished(&config, myr);
    assert_eq!(
        sealevel::ocean_fraction(&world.elevation, &world.mesh.area),
        0.0
    );
    world
}

/// All water is ice, which neither runs nor fills lakes, on young and on worn land.
#[test]
fn a_frozen_planet_without_an_ocean_is_not_flooded() {
    let dim = 0.8 * WorldConfig::default().planet.solar_constant;
    for myr in [MYR, 200.0] {
        let world = without_ocean(0.0, myr, dim, 1.0);
        let mean = world.climate.as_ref().unwrap().global_mean_c;
        assert!(mean < -20.0, "{mean} °C is not frozen");
        let share = lake_share_without_ocean("frozen", &world);
        assert!(share < 0.01, "{share} under lakes after {myr} Myr");
    }
}

/// The smallest ocean the setup panel offers spreads thinly over its sediment.
#[test]
fn the_smallest_ocean_stays_a_sea_and_does_not_flood_the_land() {
    let world = finished(
        &config("juniper", |c| c.planet.ocean_fraction = 0.05),
        200.0,
    );
    let sea = sealevel::ocean_fraction(&world.elevation, &world.mesh.area);
    assert!(sea > 0.1, "{sea} of the planet is sea");
    let share = lake_share("smallest ocean", &world);
    assert!(share < 0.02, "{share} under lakes");
}

/// Without an ocean at normal sunlight, on young and on worn land.
#[test]
fn a_planet_without_an_ocean_is_not_flooded_at_normal_sunlight() {
    let sunlight = WorldConfig::default().planet.solar_constant;
    for myr in [MYR, 200.0] {
        let world = without_ocean(0.0, myr, sunlight, 1.0);
        let share = lake_share_without_ocean("normal sunlight", &world);
        assert!(share < 0.02, "{share} under lakes after {myr} Myr");
    }
}

#[test]
fn a_warm_planet_without_an_ocean_has_many_small_lakes() {
    for solar_constant in [1600.0, 2600.0] {
        // With no evaporation from lakes, they still dry as fast as the soil around them.
        for (lake_evaporation, most) in [(1.0, 0.05), (0.0, 0.2)] {
            let name = format!("{solar_constant} W/m², evaporation × {lake_evaporation}");
            let world = without_ocean(0.0, MYR, solar_constant, lake_evaporation);
            let lakes = &world.hydro.as_ref().unwrap().lakes;
            assert!(lakes.len() > 100, "{name}: {} lakes", lakes.len());
            assert!(lakes.iter().any(|lake| lake.endorheic));
            let share = lake_share_without_ocean(&name, &world);
            assert!(share < most, "{name}: {share} under lakes");
        }
    }
}

/// The river below a lake of this world runs level with it for two cells, where it cut
/// through a moraine.
#[test]
fn a_lake_covers_a_level_way_to_its_outlet() {
    let config = config("hd2", |c| {
        c.planet.ocean_fraction = 0.0;
        c.planet.solar_constant = 1600.0;
    });
    lake_share_without_ocean("hd2", &finished(&config, MYR));
}

/// A small sea fills with sediment without growing heaps: sediment used to stand up to
/// 127 km high where the sea had no room for it.
#[test]
fn small_oceans_and_high_gravity_grow_no_sediment_heaps() {
    for (ocean_fraction, gravity) in [(0.2, None), (0.4, None), (0.3, Some(20.0))] {
        let config = config("juniper", |c| {
            c.planet.ocean_fraction = ocean_fraction;
            c.planet.gravity_override = gravity;
        });
        let mut history = History::new(&config);
        for myr in [40.0, 80.0, 120.0] {
            history.run(0, myr, &Ctx::silent()).unwrap();
            let state = &history.branches[0].head;
            let thickest = state.sed.iter().copied().fold(0.0, f32::max);
            let highest = state.surf.iter().copied().fold(f32::MIN, f32::max) - state.sea_level;
            let name = format!("ocean {ocean_fraction}, gravity {gravity:?}, {myr} Myr");
            assert!(thickest < 20_000.0, "{name}: {thickest} m of sediment");
            assert!(highest < 15_000.0, "{name}: ground at {highest} m");
        }
    }
}

/// Land high above a small sea wears thin under strong gravity. It stays land.
#[test]
fn continents_keep_their_area_when_erosion_thins_them() {
    for gravity in [20.0, 30.0] {
        let config = config("juniper", |c| {
            c.planet.ocean_fraction = 0.3;
            c.planet.gravity_override = Some(gravity);
        });
        let mut history = History::new(&config);
        history.run(0, 100.0, &Ctx::silent()).unwrap();
        let state = &history.branches[0].head;
        let area = &history.mesh.area;
        let continental: f64 = (0..area.len())
            .filter(|&c| is_cont(state.crust[c]))
            .map(|c| area[c])
            .sum();
        let share = continental / area.iter().sum::<f64>();
        assert!(share > 0.3, "{share} of the planet at {gravity} m/s²");
    }
}
