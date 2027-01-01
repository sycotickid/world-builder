//! Hydrology & erosion (SPEC §6.7).
//!
//! Pipeline ([`simulate`]):
//! 1. Climatic water balance per cell: monthly Thornthwaite PET, soil bucket with snow
//!    pack, runoff (`water`). Falls back to a synthetic latitude climate when the climate
//!    stage has not run.
//! 2. Landscape evolution (`erosion`): FastScape implicit stream power with runoff-weighted
//!    drainage area and tectonic uplift, hillslope diffusion, talus (thermal) erosion,
//!    glacial valley deepening/widening and fjords, and sediment transport with deposition
//!    (fans, floodplains, deltas).
//! 3. Depressions and lakes (`lakes`): Priority-Flood (Barnes 2014) on the final surface;
//!    each depression's water balance decides between an open lake (filled to the spill
//!    point) and a closed basin, where every low has its own water balance and holds an
//!    endorheic lake (level where inflow equals evaporation) or spills into the next low
//!    (`lows`).
//!    Outlet incision (`breach`): open lakes cut their outlet down to an equilibrium depth
//!    that only structure (glacial scour, rift grabens, subsidence) keeps large, and noise
//!    pits are breached; then the surface is routed again.
//!    Snow on ice sheets and never-thawing ground leaves at the ice margin (`ice`).
//! 4. Flow routing, discharge, Strahler order and basins (`flow`).
//!
//! [`river_polylines`] vectorises the river network for rendering and export.

mod breach;
mod erosion;
mod flood;
mod flow;
mod ice;
mod lakes;
mod lows;
mod rivers;
mod water;

#[cfg(test)]
mod tests;

pub use rivers::{RiverLine, river_polylines};
pub(crate) use rivers::{coast_between, sea_in};

use crate::progress::{Ctx, StageResult};
use crate::tectonics::surface::{level_for_volume, water_volume};
use crate::world::World;

pub const NO_FLOW: u32 = u32::MAX;

/// Depressions shallower than this (m) are routed through without a lake.
const MIN_LAKE_DEPTH: f64 = 5.0;

/// Most route → carve outlets → re-route rounds. Nested basins emerge after each cut, so
/// the rounds go on until nothing is left to cut; 65 worlds needed at most 8.
const MAX_BREACH_PASSES: usize = 20;

/// Depth (m) an overflowing lake wears into ground level with it on the way to its outlet.
const SILL_DEPTH: f64 = 0.01;

#[derive(Clone, Debug, Default)]
pub struct Hydrology {
    /// Downstream cell, or `NO_FLOW` for ocean / endorheic sinks.
    pub flow_to: Vec<u32>,
    /// Mean annual discharge m³/s.
    pub discharge: Vec<f32>,
    /// Strahler order of river cells (0 = not a river).
    pub order: Vec<u8>,
    /// Lake id per cell (0 = none).
    pub lake: Vec<u32>,
    /// Water surface elevation of lake cells (m); 0 for non-lake cells.
    pub lake_level: Vec<f32>,
    pub lakes: Vec<Lake>,
    /// Sediment thickness (m).
    pub sediment: Vec<f32>,
    /// Drainage basin id: the mouth cell (last land cell before the sea) or the endorheic
    /// sink cell. Ocean cells carry their own id.
    pub basin: Vec<u32>,
    /// Water each land cell gives to the rivers (mm/yr): the runoff of its water balance and
    /// the meltwater of ice that ends there.
    pub runoff_mm: Vec<f32>,
    /// The part of `runoff_mm` that is meltwater from an ice margin (mm/yr).
    pub melt_mm: Vec<f32>,
    /// Runoff (mm/yr) of each cell's own rain and snow as if no ice covered it. It shapes the
    /// detailed ground, whose valleys rivers cut before the ice came.
    pub ground_runoff_mm: Vec<f32>,
    /// Cells under an ice sheet or lasting snow, where water runs beneath the ice.
    pub under_ice: Vec<bool>,
}

impl Hydrology {
    /// Runoff (mm/yr) of the cell's own rain and snow.
    pub fn local_runoff_mm(&self, c: usize) -> f32 {
        self.runoff_mm[c] - self.melt_mm.get(c).copied().unwrap_or(0.0)
    }

    /// Runoff (mm/yr) of the cell as if no ice covered it.
    pub fn ground_runoff_mm(&self, c: usize) -> f32 {
        let ground = self.ground_runoff_mm.get(c).copied();
        ground.unwrap_or_else(|| self.local_runoff_mm(c))
    }

    pub fn is_under_ice(&self, c: usize) -> bool {
        self.under_ice.get(c).copied().unwrap_or(false)
    }
}

#[derive(Clone, Debug)]
pub struct Lake {
    /// 1-based id (matches `Hydrology::lake`).
    pub id: u32,
    /// Water surface elevation (m).
    pub level: f32,
    pub endorheic: bool,
    pub salt: bool,
    /// Cell the lake drains into (open lakes); `NO_FLOW` for endorheic lakes.
    pub outlet: u32,
    /// Water surface (km²). An endorheic lake covers only the part of its cells that its
    /// inflow can evaporate from, possibly less than one cell.
    pub area_km2: f64,
    /// Deepest cell of the lake bed (endorheic sink; good label anchor).
    pub center: u32,
    /// Maximum depth (m).
    pub depth_m: f32,
    /// Inflow from the catchment (m³/s).
    pub inflow_m3s: f32,
    /// Outflow through the outlet (m³/s); 0 for endorheic lakes.
    pub outflow_m3s: f32,
}

/// Runs erosion, lakes and flow routing. Modifies `world.elevation` and sets `world.hydro`.
pub fn simulate(world: &mut World, ctx: &Ctx) -> StageResult<()> {
    run(world, ctx, true)
}

/// The final hydrology pass after the climate re-pass (SPEC §6.7.6): water balance,
/// lakes, outlet breaching and flow routing on the already eroded surface, without a
/// second landscape-evolution run. Keeps the sediment of the previous pass.
pub fn route(world: &mut World, ctx: &Ctx) -> StageResult<()> {
    run(world, ctx, false)
}

/// Moves the zero of `elevation` to the sea level that holds the water of the surface
/// `before` erosion: sediment has taken room in the sea, and glaciers have made some.
fn settle_sea(elevation: &mut [f32], before: &[f32], area: &[f64]) {
    let water = water_volume(before, area, 0.0);
    if water <= 0.0 || water_volume(elevation, area, 0.0) == water {
        return;
    }
    let level = level_for_volume(elevation, area, water);
    elevation.iter_mut().for_each(|e| *e -= level);
}

fn run(world: &mut World, ctx: &Ctx, erode: bool) -> StageResult<()> {
    ctx.report("hydrology", 0.0);
    let mesh = world.mesh.clone();
    let radius_m = world.radius_km() * 1000.0;
    let nd = flow::neighbor_dists(&mesh, radius_m);
    let ref_elev = world.elevation.clone();
    let n = mesh.len();

    let sediment: Vec<f32> = if erode {
        let mut h: Vec<f64> = ref_elev.iter().map(|&e| f64::from(e)).collect();
        // Water balance on the initial surface drives erosion.
        let water0 = water::balance(world, &h, &ref_elev);
        ctx.check()?;
        ctx.report("hydrology", 0.05);
        let sediment = erosion::run(world, &mut h, &water0, &nd, ctx)?;
        ctx.check()?;
        world.elevation = h.iter().map(|&e| e as f32).collect();
        settle_sea(&mut world.elevation, &ref_elev, &mesh.area);
        world.elevation_changed();
        sediment.iter().map(|&s| s as f32).collect()
    } else {
        match world.hydro.take() {
            Some(prev) if prev.sediment.len() == n => prev.sediment,
            _ => vec![0.0; n],
        }
    };
    // Snap to the stored f32 surface so routing sees exactly what consumers see.
    let mut h: Vec<f64> = world.elevation.iter().map(|&e| f64::from(e)).collect();

    let mut water = water::balance(world, &h, &ref_elev);
    // Rivers cut the beds of today's ice sheets before the ice came.
    let ice = std::mem::replace(&mut water.ice, vec![None; n]);
    ctx.report("hydrology", 0.85);
    let mut routed = lakes::route_with(world, &h, &water, &nd, ctx)?;
    // Outlet incision is erosion too: none when erosion is switched off.
    let passes = if world.config.hydrology.erosion_strength > 0.0 {
        MAX_BREACH_PASSES
    } else {
        0
    };
    for _ in 0..passes {
        ctx.check()?;
        if breach::carve(world, &mut h, &water, &routed) == 0 {
            break;
        }
        routed = lakes::route_with(world, &h, &water, &nd, ctx)?;
    }
    if ice.iter().any(Option::is_some) {
        water.ice = ice;
        ice::drain(world, &h, &nd, &mut water);
        routed = lakes::route_with(world, &h, &water, &nd, ctx)?;
    }
    world.elevation = h.iter().map(|&e| e as f32).collect();
    world.elevation_changed();
    ctx.check()?;
    ctx.report("hydrology", 0.95);
    world.hydro = Some(finish(world, &h, water, routed, sediment));
    ctx.report("hydrology", 1.0);
    Ok(())
}

/// Water balance of a sculpted surface `h` whose climate is that of `world.elevation`, with
/// the snow on ice moved to the ice margin.
fn water_on_ground(world: &World, h: &[f64], nd: &[f64]) -> water::Water {
    let mut water = water::balance(world, h, &world.elevation);
    ice::drain(world, h, nd, &mut water);
    water
}

/// Lakes and rivers of the sculpted `surface` (m), whose deposits are too young for lake
/// outlets to have cut down to their equilibrium depth. Rivers of the `previous` hydrology
/// stay in their channels where these still run downhill. The climate is that of
/// `world.elevation`. The surface is not changed.
pub(crate) fn reroute(
    world: &World,
    surface: &[f32],
    previous: Hydrology,
    ctx: &Ctx,
) -> StageResult<Hydrology> {
    let nd = flow::neighbor_dists(&world.mesh, world.radius_km() * 1000.0);
    let h: Vec<f64> = surface.iter().map(|&e| f64::from(e)).collect();
    let water = water_on_ground(world, &h, &nd);
    let channels = Some(&previous.flow_to[..]);
    let routed = lakes::route_in_channels(world, &h, &water, &nd, channels, ctx)?;
    Ok(finish(world, &h, water, routed, previous.sediment))
}

/// Like [`reroute`], and wears the level sills of `surface` down under their lakes.
pub(crate) fn reroute_over_sills(
    world: &World,
    surface: &mut [f32],
    previous: Hydrology,
    ctx: &Ctx,
) -> StageResult<Hydrology> {
    let nd = flow::neighbor_dists(&world.mesh, world.radius_km() * 1000.0);
    let mut h: Vec<f64> = surface.iter().map(|&e| f64::from(e)).collect();
    let water = water_on_ground(world, &h, &nd);
    let channels = Some(&previous.flow_to[..]);
    let routed = route_wearing_sills(world, &mut h, &water, &nd, channels, ctx)?;
    for (stored, &worn) in surface.iter_mut().zip(&h) {
        *stored = worn as f32;
    }
    Ok(finish(world, &h, water, routed, previous.sediment))
}

/// Routes the surface `h` and wears its level sills until none is left. This ends because
/// every round lowers dry cells, and none below the bed of the lake it is level with.
fn route_wearing_sills(
    world: &World,
    h: &mut [f64],
    water: &water::Water,
    nd: &[f64],
    channels: Option<&[u32]>,
    ctx: &Ctx,
) -> StageResult<lakes::Routed> {
    loop {
        ctx.check()?;
        let routed = lakes::route_in_channels(world, h, water, nd, channels, ctx)?;
        if wear_level_sills(h, &routed) == 0 {
            return Ok(routed);
        }
    }
}

/// Lowers the dry cells exactly level with an open lake that its water crosses on the way
/// to the outlet, so that the lake covers them and takes in the rivers that end there.
/// Returns how many cells it lowered.
fn wear_level_sills(h: &mut [f64], routed: &lakes::Routed) -> usize {
    let mut sills = Vec::new();
    for (c, &id) in routed.lake.iter().enumerate() {
        let Some(lake) = routed.lakes.get((id as usize).wrapping_sub(1)) else {
            continue;
        };
        let level = f64::from(lake.level);
        let crossed = |&r: &u32| routed.lake[r as usize] == 0 && h[r as usize] == level;
        let mut path = Vec::new();
        let mut next = routed.flow_to[c];
        while next != lake.outlet && crossed(&next) {
            path.push(next as usize);
            next = routed.flow_to[next as usize];
        }
        if next == lake.outlet {
            sills.append(&mut path);
        }
    }
    sills.sort_unstable();
    sills.dedup();
    for &c in &sills {
        h[c] = f64::from((h[c] - SILL_DEPTH) as f32);
    }
    sills.len()
}

/// Discharge, stream order and basins of a routed surface.
fn finish(
    world: &World,
    h: &[f64],
    water: water::Water,
    routed: lakes::Routed,
    sediment: Vec<f32>,
) -> Hydrology {
    let up = flow::upstream_order(&routed.flow_to);
    let is_ocean = |c: usize| h[c] < 0.0;
    let discharge = flow::accumulate(
        &up,
        &routed.flow_to,
        &routed.local_m3s,
        &routed.exits,
        &is_ocean,
    );
    let threshold = world.config.hydrology.river_threshold_m3s as f32;
    let mut order = flow::strahler(&up, &routed.flow_to, &discharge, threshold, &is_ocean);
    for (c, o) in order.iter_mut().enumerate() {
        if routed.lake[c] != 0 || water.ice[c].is_some() {
            *o = 0;
        }
    }
    let melt_mm: Vec<f32> = (0..h.len())
        .map(|c| (water.melt_m3s[c] / water::mm_to_m3s(1.0, world.cell_area_km2(c))) as f32)
        .collect();
    let runoff_mm = water.runoff_mm.iter().zip(&melt_mm).map(|(a, b)| a + b);
    let basin = flow::basins(&up, &routed.flow_to, &is_ocean);
    Hydrology {
        flow_to: routed.flow_to,
        discharge,
        order,
        lake: routed.lake,
        lake_level: routed.lake_level,
        lakes: routed.lakes,
        sediment,
        basin,
        runoff_mm: runoff_mm.collect(),
        melt_mm,
        ground_runoff_mm: water.ground_runoff_mm,
        under_ice: water.ice.iter().map(Option::is_some).collect(),
    }
}
