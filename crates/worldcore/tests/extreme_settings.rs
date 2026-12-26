//! Settings at the ends of their allowed ranges (SPEC §5) give finite, planet-like worlds.

use worldcore::config::{Quality, WorldConfig};
use worldcore::history::History;
use worldcore::landforms::validate_hydro;
use worldcore::pipeline;
use worldcore::progress::Ctx;
use worldcore::sealevel;

const MYR: f64 = 60.0;
/// Highest and thickest (m) any planet here gets; Mars, at 0.38 g, has 21 km.
const MAX_RELIEF_M: f32 = 25_000.0;

fn config(seed: &str, change: impl Fn(&mut WorldConfig)) -> WorldConfig {
    let mut config = WorldConfig {
        seed: seed.into(),
        quality: Quality::Draft,
        ..Default::default()
    };
    change(&mut config);
    config
}

fn history(config: &WorldConfig) -> History {
    let mut history = History::new(config);
    history.run(0, MYR, &Ctx::silent()).unwrap();
    history
}

fn assert_bounded_relief(name: &str, config: &WorldConfig) {
    let history = history(config);
    let state = &history.branches[0].head;
    for (&surface, &sediment) in state.surf.iter().zip(&state.sed) {
        let height = surface - state.sea_level;
        assert!(height.abs() < MAX_RELIEF_M, "{name}: ground at {height} m");
        assert!(sediment < MAX_RELIEF_M, "{name}: {sediment} m of sediment");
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

#[test]
fn a_planet_without_an_ocean_drains_to_closed_lakes() {
    let dry = config("juniper", |c| c.planet.ocean_fraction = 0.0);
    let mut world = history(&dry).finish_terrain(0, MYR, &dry);
    pipeline::finish(&mut world, &Ctx::silent()).unwrap();
    assert_eq!(
        sealevel::ocean_fraction(&world.elevation, &world.mesh.area),
        0.0
    );
    validate_hydro(&world).unwrap();
    let hydro = world.hydro.as_ref().unwrap();
    assert!(hydro.lakes.iter().any(|lake| lake.endorheic));
    assert!(hydro.discharge.iter().all(|q| q.is_finite()));
}
