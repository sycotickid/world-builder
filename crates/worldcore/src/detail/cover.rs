//! Which patches of a cascade level a large area needs, found in well under a second for the
//! whole planet: a map of where detail erosion can change the surface ([`DetailCover`]), and the
//! coarser patches a set of patches is solved from ([`plan_parents`]).
//!
//! The map only chooses patches; it never touches a height, so a patch is the same whatever
//! area asked for it.

use rayon::prelude::*;

use super::{
    Cascade, CubeGrid, DetailParams, GeoBox, PatchId, PatchSet, domain, parent_needs,
    parent_ring_ids,
};
use crate::math;
use crate::render::{Sampler, detail_gate_possible};
use crate::world::World;

/// Cell size (km) of the map: finer than the cores of the 62.5 m patches (20 km) and than the
/// mesh triangles whose relief decides the gate.
const MAP_KM: f64 = 12.5;
/// How far (km) the map reaches past a face's edges: beyond the widest half blend band (96 km
/// at 4 km), inside which a face's outermost patches still have weight.
const PAD_KM: f64 = 125.0;

/// Where detail erosion can change the surface, on a cube grid shared with the patches.
pub struct DetailCover {
    grid: CubeGrid,
    pad: usize,
    /// Cells per side of a face with its padding.
    side: usize,
    cells: Vec<OpenCell>,
}

/// A map cell in or beside a mesh triangle where the detail-erosion gate can open.
struct OpenCell {
    face: u8,
    x: u32,
    y: u32,
    lat: f32,
    lon: f32,
    /// The gate at the cell's center (0 on padding, which other faces own).
    weight: f32,
    /// Ground area (km²) of the cell.
    km2: f32,
}

impl DetailCover {
    pub fn new(world: &World) -> Self {
        let radius = world.radius_km();
        let grid = CubeGrid::new(radius, MAP_KM.min(radius / 50.0));
        let cell_km = grid.delta * radius;
        let pad = (PAD_KM / cell_km).ceil() as usize;
        let n = grid.n as usize;
        let side = n + 2 * pad;
        let relief = world.relief();
        let point = |face: u8, x: usize, y: usize| {
            let at = |v: usize| v as f64 - pad as f64 + 0.5;
            grid.point(face, at(x), at(y))
        };
        let candidates = candidates(world, &grid, pad, side);
        let cells = (0..6u8)
            .into_par_iter()
            .flat_map_iter(|face| {
                let candidate = &candidates[face as usize];
                let open: Vec<bool> = (0..side)
                    .into_par_iter()
                    .flat_map_iter(|y| {
                        let mut hint = None;
                        (0..side)
                            .map(|x| {
                                if !candidate[y * side + x] {
                                    return false;
                                }
                                let p = world.coast_warp(point(face, x, y));
                                let (t, _, c) = world.mesh.locate(p, hint);
                                hint = Some(c);
                                let top = |v: &[f32]| {
                                    t.iter()
                                        .map(|&i| v[i as usize])
                                        .fold(f32::NEG_INFINITY, f32::max)
                                };
                                detail_gate_possible(world, top(&world.elevation), top(relief))
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect();
                let near = |x: usize, y: usize| {
                    (y.saturating_sub(1)..=(y + 1).min(side - 1)).any(|v| {
                        (x.saturating_sub(1)..=(x + 1).min(side - 1)).any(|u| open[v * side + u])
                    })
                };
                (0..side)
                    .into_par_iter()
                    .flat_map_iter(|y| {
                        let mut sampler = Sampler::new(world);
                        (0..side)
                            .filter(|&x| near(x, y))
                            .map(|x| {
                                let p = point(face, x, y);
                                let (lat, lon) = math::to_lat_lon(p);
                                let own = |v: usize| (pad..pad + n).contains(&v);
                                let inside = own(x) && own(y);
                                OpenCell {
                                    face,
                                    x: x as u32,
                                    y: y as u32,
                                    lat: lat as f32,
                                    lon: lon as f32,
                                    weight: if inside && open[y * side + x] {
                                        sampler.detail_gate(p) as f32
                                    } else {
                                        0.0
                                    },
                                    km2: cell_area_km2(&grid, x, y, pad) as f32,
                                }
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        Self {
            grid,
            pad,
            side,
            cells,
        }
    }

    /// Approximate heap size in bytes.
    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(&self.cells[..])
    }

    /// Patches of a level with weight at any point of `bbox` where detail erosion can change
    /// the surface (sorted). May include a few whose support only comes within a map cell of
    /// such a point.
    pub fn patches_in(&self, prm: &DetailParams, bbox: &GeoBox) -> Vec<PatchId> {
        let wanted = self.counts(bbox);
        let grid = CubeGrid::new(self.grid.radius_km, prm.res_km);
        let per_side = grid.patches_per_side(prm.patch);
        let scale = grid.delta / self.grid.delta;
        let half = f64::from(prm.blend) * 0.5;
        let spans: Vec<(usize, usize)> = (0..per_side)
            .map(|k| {
                let (low, high) = support(&grid, prm, k, half);
                let cell = |v: f64| v * scale + self.pad as f64;
                (
                    (cell(low).floor().max(0.0) as usize).min(self.side - 1),
                    (cell(high).ceil().max(1.0) as usize).min(self.side),
                )
            })
            .collect();
        (0..6u8)
            .into_par_iter()
            .flat_map_iter(|face| {
                let wanted = &wanted[face as usize];
                let spans = &spans;
                (0..per_side).flat_map(move |pi| {
                    (0..per_side).filter_map(move |pj| {
                        let (x, y) = (spans[pi as usize], spans[pj as usize]);
                        (wanted.within(x, y) > 0).then_some(PatchId { face, pi, pj })
                    })
                })
            })
            .collect()
    }

    /// Per face, how many open cells reach into `bbox` left of and above each cell.
    fn counts(&self, bbox: &GeoBox) -> Vec<Sums> {
        let reach_km = self.grid.delta * self.grid.radius_km * 0.75;
        let grown = GrownBox::new(bbox, reach_km, self.grid.radius_km);
        let mut faces = vec![Sums::new(self.side); 6];
        for cell in &self.cells {
            if grown.contains(f64::from(cell.lat), f64::from(cell.lon)) {
                faces[cell.face as usize].mark(cell.x as usize, cell.y as usize);
            }
        }
        faces.par_iter_mut().for_each(Sums::accumulate);
        faces
    }

    /// Mean detail-erosion weight over the box, by ground area.
    pub fn mean_weight(&self, bbox: &GeoBox) -> f64 {
        let exact = GrownBox::new(bbox, 0.0, self.grid.radius_km);
        let weighted: f64 = self
            .cells
            .iter()
            .filter(|c| c.weight > 0.0 && exact.contains(f64::from(c.lat), f64::from(c.lon)))
            .map(|c| f64::from(c.weight) * f64::from(c.km2))
            .sum();
        (weighted / bbox.area_km2(self.grid.radius_km)).min(1.0)
    }
}

/// Per face, the cells close enough to a mesh triangle where the gate can open to lie in it
/// once the coast warp has moved them: the only ones worth locating on the mesh.
fn candidates(world: &World, grid: &CubeGrid, pad: usize, side: usize) -> Vec<Vec<bool>> {
    let relief = world.relief();
    let mesh = &world.mesh;
    let mut corner = vec![false; mesh.len()];
    for t in &mesh.triangles {
        let top = |v: &[f32]| {
            t.iter()
                .map(|&i| v[i as usize])
                .fold(f32::NEG_INFINITY, f32::max)
        };
        if detail_gate_possible(world, top(&world.elevation), top(relief)) {
            for &i in t {
                corner[i as usize] = true;
            }
        }
    }
    // An edge and a warp away from a corner, and half as much again where face cells are
    // smaller on the ground.
    let reach = 3.0 * mesh.spacing / grid.delta;
    (0..6u8)
        .into_par_iter()
        .map(|face| {
            let mut near = vec![false; side * side];
            for (c, _) in corner.iter().enumerate().filter(|(_, open)| **open) {
                let Some((x, y)) = grid.coords(face, mesh.points[c]) else {
                    continue;
                };
                let span = |v: f64| {
                    let v = v + pad as f64;
                    let low = (v - reach).floor().max(0.0) as usize;
                    let high = (v + reach).ceil().clamp(0.0, side as f64) as usize;
                    low..high
                };
                for row in span(y) {
                    let cells = span(x);
                    if cells.start < cells.end {
                        near[row * side + cells.start..row * side + cells.end].fill(true);
                    }
                }
            }
            near
        })
        .collect()
}

/// Extent of patch column (or row) `k`'s support in cells of its level: its core and half the
/// blend band, which past a face's edge is the band between faces.
fn support(grid: &CubeGrid, prm: &DetailParams, k: u32, half: f64) -> (f64, f64) {
    let size = f64::from(prm.patch);
    let last = k + 1 == grid.patches_per_side(prm.patch);
    (
        f64::from(k) * size - half,
        if last {
            f64::from(grid.n) + half
        } else {
            f64::from(k + 1) * size + half
        },
    )
}

fn cell_area_km2(grid: &CubeGrid, x: usize, y: usize, pad: usize) -> f64 {
    let tangent = |v: usize| math::tan((v as f64 - pad as f64 + 0.5) * grid.delta - math::PI / 4.0);
    let (a, b) = (tangent(x), tangent(y));
    let (a2, b2) = (1.0 + a * a, 1.0 + b * b);
    let d = a2 + b2 - 1.0;
    let side = grid.delta * grid.radius_km;
    side * side * a2 * b2 / (d * d.sqrt())
}

/// A box grown by a distance on the ground (longitudes modulo 360°).
struct GrownBox {
    lat: (f64, f64),
    west: f64,
    width: f64,
}

impl GrownBox {
    fn new(bbox: &GeoBox, by_km: f64, radius_km: f64) -> Self {
        let by = by_km / radius_km * 180.0 / math::PI;
        let lat = (bbox.lat_min - by, bbox.lat_max + by);
        let pole = lat.0.abs().max(lat.1.abs());
        let by_lon = if pole >= 89.0 && by > 0.0 {
            360.0
        } else {
            by / math::cos(pole.min(89.0).to_radians())
        };
        Self {
            lat,
            west: bbox.lon_min - by_lon,
            width: bbox.lon_max - bbox.lon_min + 2.0 * by_lon,
        }
    }

    fn contains(&self, lat: f64, lon: f64) -> bool {
        lat >= self.lat.0 && lat <= self.lat.1 && (lon - self.west).rem_euclid(360.0) <= self.width
    }
}

/// Summed-area table of marked cells.
#[derive(Clone)]
struct Sums {
    side: usize,
    sums: Vec<u32>,
}

impl Sums {
    fn new(side: usize) -> Self {
        Self {
            side,
            sums: vec![0; (side + 1) * (side + 1)],
        }
    }

    fn mark(&mut self, x: usize, y: usize) {
        self.sums[(y + 1) * (self.side + 1) + x + 1] = 1;
    }

    fn accumulate(&mut self) {
        let row = self.side + 1;
        for y in 1..row {
            let mut line = 0;
            for x in 1..row {
                line += self.sums[y * row + x];
                self.sums[y * row + x] = line + self.sums[(y - 1) * row + x];
            }
        }
    }

    /// Marked cells in `x.0..x.1` by `y.0..y.1`.
    fn within(&self, x: (usize, usize), y: (usize, usize)) -> u32 {
        let at = |x: usize, y: usize| self.sums[y * (self.side + 1) + x];
        at(x.1, y.1) + at(x.0, y.0) - at(x.0, y.1) - at(x.1, y.0)
    }
}

impl GeoBox {
    /// Ground area (km²).
    pub fn area_km2(&self, radius_km: f64) -> f64 {
        let height = math::sin(self.lat_max.to_radians()) - math::sin(self.lat_min.to_radians());
        radius_km * radius_km * (self.lon_max - self.lon_min).to_radians() * height
    }
}

/// Level-`level - 1` patches that solving the level-`level` patches `need` reads (sorted). The
/// same patches as the cascade's own planning, without sampling the domain of every patch that
/// stays clear of its face's edges.
pub fn plan_parents(
    world: &World,
    cascade: &Cascade,
    level: usize,
    need: &[PatchId],
) -> Vec<PatchId> {
    let prm = &cascade.levels[level];
    let parent = &cascade.levels[level - 1];
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    let coarse = CubeGrid::new(world.radius_km(), parent.res_km);
    let scale = grid.delta / coarse.delta;
    let half = f64::from(parent.blend) * 0.5;
    let per_side = coarse.patches_per_side(parent.patch);
    let size = f64::from(parent.patch);
    let span = |start: i64, cells: usize| -> Option<(u32, u32)> {
        let low = (start as f64 + 0.5) * scale;
        let high = ((start + cells as i64) as f64 - 0.5) * scale;
        if low <= half || high >= f64::from(coarse.n) - half {
            return None;
        }
        let first = ((low - half) / size).floor().max(0.0) as u32;
        let last = (((high + half) / size).ceil() as u32).saturating_sub(1);
        Some((first.min(per_side - 1), last.min(per_side - 1)))
    };
    let none = PatchSet::new();
    let mut up: Vec<PatchId> = need
        .par_iter()
        .flat_map_iter(|&id| {
            let (i0, j0, nx, ny) = domain(&grid, prm, id);
            let (Some(across), Some(down)) = (span(i0, nx), span(j0, ny)) else {
                return parent_needs(world, cascade, level, &[id], &none);
            };
            let mut ids = parent_ring_ids(world, prm, parent, id);
            for pj in down.0..=down.1 {
                for pi in across.0..=across.1 {
                    ids.push(PatchId {
                        face: id.face,
                        pi,
                        pj,
                    });
                }
            }
            ids
        })
        .collect();
    up.par_sort_unstable();
    up.dedup();
    up
}

/// Every patch per level (coarsest first) that solving `finest`, patches of `level`, takes.
pub fn plan_levels(
    world: &World,
    cascade: &Cascade,
    level: usize,
    finest: Vec<PatchId>,
) -> Vec<Vec<PatchId>> {
    let mut plan = vec![finest];
    for l in (1..=level).rev() {
        let up = plan_parents(world, cascade, l, &plan[plan.len() - 1]);
        plan.push(up);
    }
    plan.reverse();
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Quality, WorldConfig};
    use crate::detail::{patch_weights, patches_at};
    use crate::detail_view;
    use crate::math::Vec3;
    use crate::render::detail_gate_at;

    fn world() -> World {
        crate::terrain::noise_world(&WorldConfig {
            seed: "cover".into(),
            quality: Quality::High,
            ..Default::default()
        })
    }

    /// A wide level plateau: cells nowhere differ enough to open the gate, only height does.
    fn plateau() -> World {
        let config = WorldConfig {
            quality: Quality::Draft,
            ..Default::default()
        };
        let mesh = crate::terrain::build_mesh(&config);
        let top = math::from_lat_lon(10.0, 30.0);
        let heights: Vec<f32> = mesh
            .points
            .iter()
            .map(|&p| {
                let away = math::smoothstep(0.25, 1.2, math::angle(top, p));
                (3500.0 - 2900.0 * away) as f32
            })
            .collect();
        let geology = crate::terrain::noise_geology(&heights);
        let mut world = World::new(config, std::sync::Arc::new(mesh), heights);
        world.geology = Some(geology);
        assert!(world.relief().iter().all(|&relief| relief < 350.0));
        world
    }

    /// Scattered points of a box, denser than its patches.
    fn probes(bbox: &GeoBox, n: usize) -> Vec<Vec3> {
        (0..n)
            .map(|k| {
                let step = |ratio: f64| (k as f64 * ratio).fract();
                let (u, v) = (step(0.754_877_666_2), step(0.569_840_291));
                math::from_lat_lon(
                    bbox.lat_min + (bbox.lat_max - bbox.lat_min) * u,
                    bbox.lon_min + (bbox.lon_max - bbox.lon_min) * v,
                )
            })
            .collect()
    }

    #[test]
    fn every_point_detail_erosion_changes_has_its_patches() {
        assert_covered(&world(), 2000);
    }

    #[test]
    fn level_high_ground_has_its_patches() {
        assert_covered(&plateau(), 1000);
    }

    fn assert_covered(world: &World, least_open: usize) {
        let map = DetailCover::new(world);
        let cascade = detail_view::cascade();
        let boxes = [
            [-180.0, -90.0, 180.0, 90.0],
            [150.0, -30.0, 240.0, 40.0],
            [-40.0, 55.0, 110.0, 89.9],
            [10.0, -35.0, 70.0, 20.0],
            [20.0, 10.0, 65.0, 10.4],
        ];
        let mut open = 0;
        for bounds in boxes {
            let bbox = GeoBox::from_bounds(bounds);
            let points: Vec<Vec3> = probes(&bbox, 6000)
                .into_iter()
                .filter(|&p| detail_gate_at(world, p) > 0.0)
                .collect();
            open += points.len();
            for prm in &cascade.levels {
                let have = map.patches_in(prm, &bbox);
                assert!(have.is_sorted());
                for id in patches_at(world, prm, &points) {
                    assert!(
                        have.binary_search(&id).is_ok(),
                        "{bounds:?} at {} km lacks {id:?}",
                        prm.res_km
                    );
                }
            }
        }
        assert!(open > least_open, "{open} open probes");
    }

    /// Nearly every chosen patch has weight somewhere in the grown box: the map does not pad an
    /// area with patches it never uses.
    #[test]
    fn chosen_patches_lie_in_the_box() {
        let world = world();
        let map = DetailCover::new(&world);
        let prm = detail_view::cascade().levels[1];
        let bbox = GeoBox::from_bounds([10.0, -35.0, 70.0, 20.0]);
        let grown = GeoBox::from_bounds([9.5, -35.3, 70.5, 20.3]);
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let near: std::collections::BTreeSet<PatchId> = grown
            .cover_points(40.0, world.radius_km())
            .into_iter()
            .flat_map(|p| patch_weights(&grid, &prm, p).into_iter().map(|w| w.0))
            .collect();
        let chosen = map.patches_in(&prm, &bbox);
        assert!(!chosen.is_empty());
        assert!(chosen.iter().all(|id| near.contains(id)));
    }

    #[test]
    fn parents_match_the_cascades_own_plan() {
        let world = world();
        let cascade = detail_view::cascade();
        for level in 1..cascade.levels.len() {
            let grid = CubeGrid::new(world.radius_km(), cascade.levels[level].res_km);
            let side = grid.patches_per_side(cascade.levels[level].patch);
            let at = |k: u32| (k * 7919) % side;
            let mut ids: Vec<PatchId> = (0..40)
                .map(|k| PatchId {
                    face: (k % 6) as u8,
                    pi: at(k),
                    pj: at(3 * k + 1),
                })
                .collect();
            ids.sort_unstable();
            ids.dedup();
            for id in ids {
                let own = parent_needs(&world, &cascade, level, &[id], &PatchSet::new());
                assert_eq!(
                    plan_parents(&world, &cascade, level, &[id]),
                    own,
                    "level {level} {id:?}"
                );
            }
        }
    }

    #[test]
    fn mean_weight_matches_samples() {
        assert_mean_weight(
            &world(),
            &[[10.0, -35.0, 70.0, 20.0], [160.0, 20.0, 200.0, 70.0]],
        );
    }

    #[test]
    fn mean_weight_counts_level_high_ground() {
        let plateau = plateau();
        assert_mean_weight(
            &plateau,
            &[[10.0, -35.0, 70.0, 20.0], [25.0, -10.0, 90.0, 40.0]],
        );
        let top = GeoBox::from_bounds([25.0, 5.0, 35.0, 15.0]);
        assert!(DetailCover::new(&plateau).mean_weight(&top) > 0.99);
    }

    fn assert_mean_weight(world: &World, boxes: &[[f64; 4]]) {
        let map = DetailCover::new(world);
        for &bounds in boxes {
            let bbox = GeoBox::from_bounds(bounds);
            let (mut sum, mut weights) = (0.0, 0.0);
            for p in probes(&bbox, 20_000) {
                let parallel = math::cos(math::to_lat_lon(p).0.to_radians());
                sum += detail_gate_at(world, p) * parallel;
                weights += parallel;
            }
            let (map, sampled) = (map.mean_weight(&bbox), sum / weights);
            assert!((map - sampled).abs() < 0.01, "{map} against {sampled}");
        }
    }
}
