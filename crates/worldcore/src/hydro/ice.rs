//! Water on ice sheets and on ground that never thaws.
//!
//! Snow that never melts turns to ice, and the ice flows down its own surface to the
//! margin, spreading over all the slopes below it. The climate stage gives the sheets at
//! equilibrium, where each year's loss equals the year's snow, so all runoff of iced ground
//! (precipitation after evaporation) leaves at its margin: as meltwater on the first ice-free land, or as icebergs
//! where the ice reaches the sea. Ground without a sheet where no month thaws keeps its snow
//! the same way, as firn that creeps downhill.
//!
//! Ice also fills the lows of its bed up to their spill level, so no lake lies on it. The
//! ice-free part of such a low can still hold a lake (`lakes`), and a river that meets the
//! ice runs on beneath it. Lakes that ice dams above the spill level of the ground, lakes
//! under the ice and melt ponds on it are left out.

use super::flood::priority_flood;
use super::water::{Water, mm_to_m3s};
use crate::world::World;

/// Least drop per cell (m) of the ice surface across its own hollows.
const EPS: f64 = 1e-4;
/// Height (m) that ice falls to at a coast, where it floats: just below the lowest land.
const SEA: f64 = -EPS;

/// Moves the runoff of ice-covered cells to the ice margin (`Water::melt_m3s`), so it no longer
/// counts as rain on a lake there. Returns the ice that reaches the sea instead (m³/s of
/// water). Without a sea, ice with no ice-free land below it stays there and sublimates.
pub(super) fn drain(world: &World, h: &[f64], nd: &[f64], water: &mut Water) -> f64 {
    let mesh = &*world.mesh;
    let n = mesh.len();
    if water.ice.iter().all(Option::is_none) {
        return 0.0;
    }
    let top: Vec<f64> = (0..n).map(|c| surface(h, water, c)).collect();
    let flood = priority_flood(mesh, &top, EPS);
    let mut carried = vec![0.0f64; n];
    let mut calved = 0.0;
    for &c in flood.order.iter().rev() {
        let c = c as usize;
        if water.ice[c].is_none() {
            continue;
        }
        let runoff = f64::from(std::mem::take(&mut water.runoff_mm[c]));
        water.precip_mm[c] -= runoff as f32;
        let load = carried[c] + mm_to_m3s(runoff, world.cell_area_km2(c));
        let off = mesh.off[c] as usize;
        let slopes: Vec<(usize, f64)> = mesh
            .neighbors(c)
            .iter()
            .zip(&nd[off..])
            .map(|(&j, &distance)| (j as usize, distance))
            .map(|(j, distance)| (j, (flood.filled[c] - flood.filled[j].max(SEA)) / distance))
            .filter(|&(_, slope)| slope > 0.0)
            .collect();
        let total: f64 = slopes.iter().map(|&(_, slope)| slope).sum();
        for (to, slope) in slopes {
            let share = load * slope / total;
            if h[to] < 0.0 {
                calved += share;
            } else if water.ice[to].is_some() {
                carried[to] += share;
            } else {
                water.melt_m3s[to] += share;
            }
        }
    }
    calved
}

/// The ice surface (m) where there is ice, and the ground elsewhere.
pub(super) fn surface(h: &[f64], water: &Water, c: usize) -> f64 {
    h[c] + water.ice[c].map_or(0.0, f64::from)
}
