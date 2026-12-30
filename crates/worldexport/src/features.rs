//! Vector features extracted from a world: coastlines, contours, rivers, lakes, biome
//! boundaries and filled elevation bands (all `[lat, lon]` degrees, antimeridian-split).

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use worldcore::math::{self, Vec3};
use worldcore::vector::{self, Polyline, Ring};
use worldcore::world::World;

/// Line post-processing applied to extracted features.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LineStyle {
    /// Chaikin iterations.
    pub smooth: u32,
    /// Douglas–Peucker tolerance in degrees (0 = off).
    pub simplify_deg: f64,
}

impl Default for LineStyle {
    fn default() -> Self {
        Self {
            smooth: 2,
            simplify_deg: 0.02,
        }
    }
}

impl LineStyle {
    pub fn apply(&self, lines: Vec<Polyline>) -> Vec<Polyline> {
        lines
            .into_par_iter()
            .map(|l| {
                let l = if self.smooth > 0 {
                    vector::chaikin(&l, self.smooth)
                } else {
                    l
                };
                if self.simplify_deg > 0.0 {
                    vector::simplify(&l, self.simplify_deg)
                } else {
                    l
                }
            })
            .collect()
    }
}

/// A text label placed on the map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Label {
    pub lat: f64,
    pub lon: f64,
    pub text: String,
    /// Free-form class used for styling: `continent`, `ocean`, `sea`, `mountain`, `river`,
    /// `lake`, `settlement`, `region`, …
    #[serde(default)]
    pub kind: String,
}

pub fn coastlines(world: &World, style: &LineStyle) -> Vec<Polyline> {
    style.apply(vector::isolines(&world.mesh, &world.elevation, 0.0))
}

/// Contour levels every `step` metres covering the world's elevation range (0 excluded,
/// since that is the coastline). `land_only` drops bathymetric levels.
pub fn contour_levels(world: &World, step: f32, land_only: bool) -> Vec<f32> {
    let (lo, hi) = world
        .elevation
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &e| (a.min(e), b.max(e)));
    let step = step.max(1.0);
    let mut levels = Vec::new();
    let mut k = (lo / step).ceil() as i64;
    while (k as f32) * step <= hi {
        let l = k as f32 * step;
        if l != 0.0 && (!land_only || l > 0.0) {
            levels.push(l);
        }
        k += 1;
    }
    levels
}

pub fn contours(
    world: &World,
    step: f32,
    land_only: bool,
    style: &LineStyle,
) -> Vec<(f32, Vec<Polyline>)> {
    // One marching-triangles pass per level, levels in parallel (order kept).
    contour_levels(world, step, land_only)
        .into_par_iter()
        .map(|l| {
            (
                l,
                style.apply(vector::isolines(&world.mesh, &world.elevation, l)),
            )
        })
        .collect()
}

/// Lake shorelines (from `hydro.lake`), if hydrology is present.
pub fn lakes(world: &World, style: &LineStyle) -> Vec<Polyline> {
    let Some(h) = &world.hydro else {
        return Vec::new();
    };
    if h.lake.len() != world.mesh.len() {
        return Vec::new();
    }
    let ind: Vec<f32> = h
        .lake
        .iter()
        .map(|&l| if l != 0 { 1.0 } else { 0.0 })
        .collect();
    style.apply(vector::isolines(&world.mesh, &ind, 0.5))
}

/// River polylines with their maximum Strahler order, traced through river cells
/// (`hydro.order > 0`, order ≥ `min_order`). Each cell drains to the ice-free neighbour
/// with the largest discharge exceeding its own, or into an adjacent ocean / lake cell. Where
/// its water flows under ice, the line ends at the edge.
pub fn rivers(world: &World, min_order: u8, style: &LineStyle) -> Vec<(u8, Polyline)> {
    let Some(h) = &world.hydro else {
        return Vec::new();
    };
    let mesh = &world.mesh;
    let n = mesh.len();
    if h.order.len() != n || h.discharge.len() != n {
        return Vec::new();
    }
    let is_river = |c: usize| h.order[c] >= min_order.max(1);
    let is_water = |c: usize| world.elevation[c] < 0.0 || h.lake.get(c).is_some_and(|&l| l != 0);
    let down: Vec<u32> = (0..n)
        .map(|c| {
            if !is_river(c) {
                return u32::MAX;
            }
            let mut best: Option<(f32, u32)> = None;
            let mut water: Option<u32> = None;
            let iced = |&nb: &u32| h.is_under_ice(nb as usize);
            if let Some(entered) = h.flow_to.get(c).copied().filter(iced) {
                return entered;
            }
            for &nb in mesh.neighbors(c).iter().filter(|nb| !iced(nb)) {
                let q = h.discharge[nb as usize];
                if q > h.discharge[c] && best.is_none_or(|(bq, bn)| q > bq || (q == bq && nb < bn))
                {
                    best = Some((q, nb));
                }
                if water.is_none() && is_water(nb as usize) && !is_water(c) {
                    water = Some(nb);
                }
            }
            best.map(|b| b.1).or(water).unwrap_or(u32::MAX)
        })
        .collect();
    let mut indeg = vec![0u32; n];
    for &d in &down {
        if d != u32::MAX {
            indeg[d as usize] += 1;
        }
    }
    let mut visited = vec![false; n];
    let mut out = Vec::new();
    // Sources first (in cell order), then any leftover cycles' entry points.
    let starts: Vec<usize> = (0..n)
        .filter(|&c| is_river(c) && indeg[c] == 0)
        .chain((0..n).filter(|&c| is_river(c)))
        .collect();
    for s in starts {
        if visited[s] {
            continue;
        }
        let mut chain: Vec<Vec3> = Vec::new();
        let mut order = 0u8;
        let mut c = s;
        loop {
            chain.push(mesh.points[c]);
            if visited[c] {
                break; // joined an already traced river (confluence)
            }
            visited[c] = true;
            order = order.max(h.order[c]);
            let d = down[c];
            if d == u32::MAX {
                break;
            }
            c = d as usize;
            if h.is_under_ice(c) {
                chain.push(math::normalize(math::add(
                    chain[chain.len() - 1],
                    mesh.points[c],
                )));
                break;
            }
            if !is_river(c) {
                chain.push(mesh.points[c]);
                break;
            }
        }
        if chain.len() >= 2 {
            for l in style.apply(vector::split_antimeridian(&chain, false)) {
                out.push((order, l));
            }
        }
    }
    out
}

/// Boundaries of each biome id present in `life.biome` (`(biome, lines)` sorted by id).
pub fn biome_boundaries(world: &World, style: &LineStyle) -> Vec<(u8, Vec<Polyline>)> {
    let Some(life) = &world.life else {
        return Vec::new();
    };
    if life.biome.len() != world.mesh.len() {
        return Vec::new();
    }
    let mut ids: Vec<u8> = life.biome.clone();
    ids.sort_unstable();
    ids.dedup();
    ids.into_par_iter()
        .map(|b| {
            let ind: Vec<f32> = life
                .biome
                .iter()
                .map(|&x| if x == b { 1.0 } else { 0.0 })
                .collect();
            (b, style.apply(vector::isolines(&world.mesh, &ind, 0.5)))
        })
        .collect()
}

/// Filled elevation bands between consecutive `breaks` (plus open-ended first/last
/// bands): `(lo, hi, polygons)` where each polygon is `[exterior, holes…]`.
pub fn elevation_bands(world: &World, breaks: &[f32]) -> Vec<(f32, f32, Vec<Vec<Ring>>)> {
    let mut b: Vec<f32> = breaks.to_vec();
    b.sort_by(f32::total_cmp);
    b.dedup();
    let mut edges = vec![f32::NEG_INFINITY];
    edges.extend(b);
    edges.push(f32::INFINITY);
    edges
        .windows(2)
        .map(|w| {
            let rings = vector::band_polygons(&world.mesh, &world.elevation, w[0], w[1]);
            (w[0], w[1], vector::group_rings(&rings))
        })
        .filter(|(_, _, p)| !p.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldcore::config::{Quality, WorldConfig};
    use worldcore::hydro::{Hydrology, NO_FLOW};

    #[test]
    fn a_river_ends_at_the_edge_of_the_ice() {
        let mut world = worldcore::terrain::noise_world(&WorldConfig {
            quality: Quality::Draft,
            ..Default::default()
        });
        let n = world.mesh.len();
        let land = |c: usize| world.is_land(c);
        let near = |c: usize| world.mesh.neighbors(c).iter().map(|&j| j as usize);
        let river = (0..n).find(|&c| land(c) && near(c).all(land)).unwrap();
        let iced = near(river).next().unwrap();
        let beside = near(river).nth(1).unwrap();
        let mut hydro = Hydrology {
            flow_to: vec![NO_FLOW; n],
            discharge: vec![0.0; n],
            order: vec![0; n],
            lake: vec![0; n],
            under_ice: vec![false; n],
            ..Default::default()
        };
        hydro.order[river] = 2;
        hydro.flow_to[river] = iced as u32;
        hydro.discharge[beside] = 550.0;
        (hydro.discharge[river], hydro.discharge[iced]) = (500.0, 600.0);
        let length = |world: &World| {
            let style = LineStyle {
                simplify_deg: 0.0,
                smooth: 0,
            };
            let lines = rivers(world, 1, &style);
            assert_eq!(lines.len(), 1);
            let points = &lines[0].1.points;
            let ends = [0, points.len() - 1].map(|k| {
                let [lat, lon] = points[k];
                math::from_lat_lon(lat, lon)
            });
            math::angle(ends[0], ends[1])
        };
        world.hydro = Some(hydro);
        let whole = length(&world);
        let hydro = world.hydro.as_mut().unwrap();
        hydro.under_ice[iced] = true;
        hydro.discharge[iced] = hydro.discharge[river];
        assert!((length(&world) - 0.5 * whole).abs() < 1e-3 * whole);
        world.hydro.as_mut().unwrap().flow_to[river] = beside as u32;
        let around = world.mesh.dist(river, beside);
        assert!((length(&world) - around).abs() < 1e-3 * around);
    }
}
