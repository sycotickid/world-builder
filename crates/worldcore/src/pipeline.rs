//! Phase F orchestration (SPEC §6.1, §9): runs the post-history stages on a finished
//! terrain world in dependency order, and supports re-running from any stage.

use serde::{Deserialize, Serialize};

use crate::progress::{Ctx, StageResult};
use crate::world::World;

/// Phase F stages in execution order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Terrain,
    Climate,
    Hydrology,
    Epoch,
    Biomes,
    Population,
}

impl Stage {
    pub const ALL: [Stage; 6] = [
        Stage::Terrain,
        Stage::Climate,
        Stage::Hydrology,
        Stage::Epoch,
        Stage::Biomes,
        Stage::Population,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Stage::Terrain => "terrain",
            Stage::Climate => "climate",
            Stage::Hydrology => "hydrology",
            Stage::Epoch => "epoch",
            Stage::Biomes => "biomes",
            Stage::Population => "population",
        }
    }
}

/// Stages whose results are present on `world`.
pub fn present(world: &World) -> Vec<&'static str> {
    let mut v = vec!["terrain"];
    if world.climate.is_some() {
        v.push("climate");
    }
    if world.hydro.is_some() {
        v.push("hydrology");
    }
    if world.epoch.is_some() {
        v.push("epoch");
    }
    if world.life.is_some() {
        v.push("biomes");
    }
    if world.people.is_some() {
        v.push("population");
    }
    v
}

/// Clears results of `from` and every later stage (so they are recomputed).
pub fn clear_from(world: &mut World, from: Stage) {
    if from <= Stage::Climate {
        world.climate = None;
    }
    if from <= Stage::Hydrology {
        world.hydro = None;
    }
    if from <= Stage::Epoch {
        world.epoch = None;
    }
    if from <= Stage::Biomes {
        world.life = None;
    }
    if from <= Stage::Population {
        world.people = None;
    }
}

/// Runs every stage from `from` (inclusive) to the end. `Terrain` is produced by
/// `History::finish_terrain` and is treated as already done.
pub fn run_from(world: &mut World, from: Stage, ctx: &Ctx) -> StageResult<()> {
    clear_from(world, from);
    if from <= Stage::Climate {
        run_climate(world, ctx)?;
    }
    if from <= Stage::Hydrology {
        crate::hydro::simulate(world, ctx)?;
        // SPEC §6.7.6: one climate re-pass on the eroded terrain, then final routing.
        if world.climate.is_some() {
            run_climate(world, ctx)?;
            crate::hydro::simulate(world, ctx)?;
        }
    }
    if from <= Stage::Epoch {
        world.epoch = Some(crate::epoch::simulate(world, ctx)?);
    }
    if from <= Stage::Biomes {
        world.life = Some(crate::biome::classify(world, ctx)?);
    }
    if from <= Stage::Population {
        run_population(world, ctx)?;
    }
    ctx.report("done", 1.0);
    Ok(())
}

/// The full pipeline on a terrain world.
pub fn finish(world: &mut World, ctx: &Ctx) -> StageResult<()> {
    run_from(world, Stage::Climate, ctx)
}

fn run_climate(_world: &mut World, _ctx: &Ctx) -> StageResult<()> {
    // Wired when the climate stage (M4) lands.
    Ok(())
}

fn run_population(_world: &mut World, _ctx: &Ctx) -> StageResult<()> {
    // Wired when the population stage (M10) lands.
    Ok(())
}
