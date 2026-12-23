//! Lowland detail at the region level (62.5 m): a valley network with soil-mantled
//! hillslopes and floodplains on low-relief land, built on the plain sampler's surface
//! (`docs/design/lowland-detail.md`).
//!
//! A patch's lowland field is a pure function of `(world, PatchId)`: the plain surface is
//! sampled on the patch's cells; routing on it (perturbed by a 3D noise that stands for the
//! irregular initial surface channels start on) gives a drainage network; the world's drawn
//! rivers are laid down first as channel paths; heights are the channel floor plus the
//! parabolic creep profile up to the divide, flat floodplains of the flood-prone width along
//! drawn rivers, and the added relief is made zero-mean at 1.5 km against the plain surface.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::solver::{NO_DIR, OFFS};
use super::{CubeGrid, DetailParams, Patch, PatchId, SolveStats, domain, trunks};
use crate::detail_rivers::CoarseRivers;
use crate::math::{self, Vec3};
use crate::noise;
use crate::render::{DetailInputs, Sampler};
use crate::rng::Key;
use crate::world::World;

/// Lowland model constants (sources in the design doc).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LowlandModel {
    /// The 1 km relief the valleys bring the surface to, per metre of the plain surface's
    /// local relief in a `relief_window_m` window (T3's scaling of relief with window size),
    /// the two windows (m), and the valley relief clamp (m).
    pub relief_frac: f64,
    pub relief_window_m: f64,
    pub relief_fine_m: f64,
    pub relief_min_m: f64,
    pub relief_max_m: f64,
    /// Coarse relief (m) below which land is flat and gets no valley relief, and above which
    /// it gets the full relief.
    pub flat_m: (f64, f64),
    /// Drainage density (km⁻¹) of wet climates and its extra at the semi-arid peak, the
    /// runoff of the peak (mm/yr) and the width of the peak in ln(runoff)².
    pub dd_base: f64,
    pub dd_peak: f64,
    pub dd_peak_runoff: f64,
    pub dd_width: f64,
    /// Channel-head area per squared hillslope length (calibrated to the drainage density).
    pub head_area: f64,
    /// Valley depth as a factor of the valley relief: at a channel head, its growth per ln
    /// unit of the channel's drainage area over the channel-head area (larger streams cut
    /// deeper valleys), and its largest value.
    pub deepen_min: f64,
    pub deepen: f64,
    pub deepen_max: f64,
    /// Depth (m) up to which a closed depression fills; deeper ones keep their floor.
    pub pit_fill_m: f64,
    /// Passes of sub-network soil creep on the finished surface.
    pub creep_passes: usize,
    /// Runoff (mm/yr) over which the creep rate rises from `creep_dry` (a share of the humid
    /// rate) to the humid rate.
    pub creep_runoff: (f64, f64),
    pub creep_dry: f64,
    /// Reach (m) over which a channel's floor is graded: rises shorter than this are cut
    /// through and dips filled.
    pub grade_reach_m: f64,
    /// Flow distance (m) upstream over which drainage area is counted for channel heads
    /// and valley depth.
    pub area_reach_m: f64,
    /// Depth, in valley reliefs, up to which hollows of the routing surface are filled so
    /// flow crosses them; deeper basins of the plain surface drain internally.
    pub route_fill: f64,
    /// Lateral slope of floodplains.
    pub flood_slope: f64,
    /// Gaussian σ (m) of the zero-mean constraint.
    pub constraint_m: f64,
    /// Valley depth cap as a share of the local plain height (land stays land).
    pub depth_cap: f64,
    /// Amplitude of the routing perturbation per metre of valley relief, and its wavelength
    /// in hillslope lengths.
    pub seed_amp: f64,
    pub seed_wavelength: f64,
}

impl Default for LowlandModel {
    fn default() -> Self {
        Self {
            relief_frac: 0.36,
            relief_window_m: 4800.0,
            relief_fine_m: 1000.0,
            relief_min_m: 2.0,
            relief_max_m: 15.0,
            flat_m: (20.0, 80.0),
            dd_base: 0.6,
            dd_peak: 0.6,
            dd_peak_runoff: 80.0,
            dd_width: 1.5,
            head_area: 1.3,
            deepen_min: 0.4,
            deepen: 0.5,
            deepen_max: 1.9,
            pit_fill_m: 2.0,
            creep_passes: 1,
            creep_runoff: (20.0, 100.0),
            creep_dry: 0.25,
            grade_reach_m: 1500.0,
            area_reach_m: 3000.0,
            route_fill: 1.0,
            flood_slope: 5e-4,
            constraint_m: 1500.0,
            depth_cap: 0.8,
            seed_amp: 0.5,
            seed_wavelength: 4.0,
        }
    }
}

impl LowlandModel {
    /// Drainage density (km⁻¹) for a runoff (mm/yr): highest in semi-arid climates.
    pub fn drainage_density(&self, runoff_mm: f64) -> f64 {
        let x = math::ln(runoff_mm.max(1.0) / self.dd_peak_runoff);
        self.dd_base + self.dd_peak * math::exp(-x * x / self.dd_width)
    }

    /// Valley relief (m) where the plain surface has `local_relief` (m) of relief in a
    /// `relief_window_m` window and `fine_relief` (m) in a `relief_fine_m` one, and the
    /// coarse relief is `coarse_relief` (m): the 1 km relief Earth's relief scaling gives the
    /// local relief, less what the plain surface already has (independent reliefs add in
    /// quadrature).
    ///
    /// Truly flat land gets none: the relief fades out below `flat_m` of coarse relief.
    pub fn valley_relief(&self, local_relief: f64, fine_relief: f64, coarse_relief: f64) -> f64 {
        let target = self.relief_frac * local_relief;
        let r = math::sqrt((target * target - fine_relief * fine_relief).max(0.0))
            .clamp(self.relief_min_m, self.relief_max_m);
        r * self.weight(coarse_relief)
    }

    /// Soil-creep rate where runoff is `runoff_mm`, as a share of the humid rate: creep
    /// slows with thinner soil and sparser vegetation in dry land (`creep_dry` of the humid
    /// rate below `creep_runoff.0`).
    pub fn creep_rate(&self, runoff_mm: f64) -> f64 {
        let wet = math::smoothstep(self.creep_runoff.0, self.creep_runoff.1, runoff_mm);
        self.creep_dry + (1.0 - self.creep_dry) * wet
    }

    /// How much lowland relief land with `coarse_relief` (m) gets, 0 (flat) to 1.
    pub fn weight(&self, coarse_relief: f64) -> f64 {
        math::smoothstep(self.flat_m.0, self.flat_m.1, coarse_relief)
    }

    /// How much lowland relief the plain surface gets at `p` (0 on water and flat land):
    /// region planning and export reports use it with the detail-erosion gate.
    pub fn weight_at(&self, sampler: &mut Sampler<'_>, p: Vec3) -> f64 {
        self.weight_of(&sampler.detail_inputs(p))
    }

    /// [`LowlandModel::weight_at`] from a point's detail inputs.
    pub fn weight_of(&self, inputs: &DetailInputs) -> f64 {
        if inputs.elevation <= 0.0 {
            return 0.0;
        }
        self.weight(inputs.relief) * (1.0 - math::smoothstep(0.1, 0.3, inputs.lake_weight))
    }

    /// The share of the surface at a point that is the lowland layer's: its weight times
    /// what the detail-erosion gate leaves.
    pub fn share_of(&self, inputs: &DetailInputs) -> f64 {
        (1.0 - inputs.gate) * self.weight_of(inputs)
    }
}

/// Cell classes.
const LAND: u8 = 0;
const SEA: u8 = 1;
const LAKE: u8 = 2;
const RIM: u8 = 3;

/// Inputs sampled on a patch's cells.
struct Cells {
    plain: Vec<f32>,
    kind: Vec<u8>,
    lake_w: Vec<f32>,
    relief: Vec<f32>,
    runoff: Vec<f32>,
    weight: Vec<f32>,
}

fn sample_cells(
    world: &World,
    grid: &CubeGrid,
    face: u8,
    i0: i64,
    j0: i64,
    nx: usize,
    ny: usize,
) -> Cells {
    let n = nx * ny;
    let mut c = Cells {
        plain: Vec::with_capacity(n),
        kind: Vec::with_capacity(n),
        lake_w: Vec::with_capacity(n),
        relief: Vec::with_capacity(n),
        runoff: Vec::with_capacity(n),
        weight: Vec::with_capacity(n),
    };
    let mut sampler = Sampler::new(world);
    let relief = world.relief();
    let hy = world
        .hydro
        .as_ref()
        .filter(|h| h.lake.len() == world.mesh.len());
    let mut hint = None;
    for y in 0..ny {
        for x in 0..nx {
            let p = grid.point(
                face,
                (i0 + x as i64) as f64 + 0.5,
                (j0 + y as i64) as f64 + 0.5,
            );
            let e = sampler.elevation(p);
            let (t, w, cc) = world.mesh.locate(p, hint);
            hint = Some(cc);
            let bary =
                |f: &dyn Fn(usize) -> f64| (0..3).map(|k| f(t[k] as usize) * w[k]).sum::<f64>();
            let lake_w = hy.map_or(0.0, |h| bary(&|i| f64::from(u8::from(h.lake[i] != 0))));
            let runoff = hy.map_or(400.0, |h| bary(&|i| f64::from(h.runoff_mm[i])));
            let rim = x == 0 || y == 0 || x == nx - 1 || y == ny - 1;
            c.kind.push(if e <= 0.0 {
                SEA
            } else if lake_w > 0.3 {
                LAKE
            } else if rim {
                RIM
            } else {
                LAND
            });
            c.plain.push(e);
            c.lake_w.push(lake_w as f32);
            c.relief.push(bary(&|i| f64::from(relief[i])) as f32);
            c.runoff.push(runoff as f32);
            c.weight.push(super::runoff_weight(runoff) as f32);
        }
    }
    c
}

/// A drawn river laid down on the patch: path cells in downstream order, the river's
/// runoff-weighted area (km²) and floodplain half-width (m) at each.
struct Path {
    cells: Vec<usize>,
    area: Vec<f64>,
    flood: Vec<f64>,
}

/// Flood-prone half-width (m) of a river of discharge `q` (m³/s): the trunks' floodplain of a
/// lowland meandering river (meander belt of `λ = 11 W`, sinuosity ≈ 1.4, widened 2.5×).
pub fn flood_half_width(q: f64) -> f64 {
    let w = trunks::WIDTH_COEF * math::sqrt(q.max(0.0));
    let belt = trunks::belt_half(trunks::LAMBDA_PER_W * w, 1.1) + 0.5 * w;
    belt * 2.5 + w
}

#[allow(clippy::too_many_arguments)]
fn rasterize_paths(
    world: &World,
    rivers: &CoarseRivers,
    grid: &CubeGrid,
    face: u8,
    i0: i64,
    j0: i64,
    nx: usize,
    ny: usize,
    centre: Vec3,
    radius: f64,
) -> Vec<Path> {
    let step = 0.25 * grid_step(grid);
    let spacing = world.mesh.spacing;
    let cell_of = |p: Vec3| -> Option<usize> {
        let (x, y) = grid.coords(face, p)?;
        let (lx, ly) = (x.floor() as i64 - i0, y.floor() as i64 - j0);
        (lx >= 0 && ly >= 0 && lx < nx as i64 && ly < ny as i64)
            .then(|| ly as usize * nx + lx as usize)
    };
    let mut out = Vec::new();
    let mut push_run = |pts: &[(Vec3, f64, f64)]| {
        let mut path = Path {
            cells: Vec::new(),
            area: Vec::new(),
            flood: Vec::new(),
        };
        for &(p, area, flood) in pts {
            match cell_of(p) {
                Some(c) if path.cells.last() != Some(&c) => {
                    path.cells.push(c);
                    path.area.push(area);
                    path.flood.push(flood);
                }
                Some(_) => {}
                None => {
                    if path.cells.len() >= 2 {
                        out.push(std::mem::replace(
                            &mut path,
                            Path {
                                cells: Vec::new(),
                                area: Vec::new(),
                                flood: Vec::new(),
                            },
                        ));
                    } else {
                        path = Path {
                            cells: Vec::new(),
                            area: Vec::new(),
                            flood: Vec::new(),
                        };
                    }
                }
            }
        }
        if path.cells.len() >= 2 {
            out.push(path);
        }
    };
    let q_km2 = trunks::Q_PER_KM2;
    for (li, line) in rivers.lines.iter().enumerate() {
        if math::angle(line.centre(), centre) > line.radius() + radius {
            continue;
        }
        let q = f64::from(line.discharge);
        let (area, flood) = (q / q_km2, flood_half_width(q));
        let mut dense = Vec::new();
        for w in line.pts.windows(2) {
            let k = (math::angle(w[0], w[1]) / step).ceil().max(1.0) as usize;
            for s in 0..k {
                let t = s as f64 / k as f64;
                let p =
                    math::normalize(math::add(math::scale(w[0], 1.0 - t), math::scale(w[1], t)));
                if !rivers.trunk_covers(li as u32, p, 0.5 * spacing) {
                    dense.push((p, area, flood));
                } else if !dense.is_empty() {
                    push_run(&dense);
                    dense.clear();
                }
            }
        }
        if let Some(&last) = line.pts.last() {
            dense.push((last, area, flood));
        }
        push_run(&dense);
    }
    if let Some(t) = rivers.trunks() {
        for (pi, piece) in t.pieces.iter().enumerate() {
            if math::angle(piece.centre, centre) > piece.radius + radius {
                continue;
            }
            let (a, b) = (&t.nodes[piece.n0 as usize], &t.nodes[piece.n1 as usize]);
            // The drawn channel: the meandering planform (3× the axis length covers its
            // sinuosity at the sampling step).
            let k = (3.0 * piece.len_m / 1000.0 / world.radius_km() / step)
                .ceil()
                .max(2.0) as usize;
            let pts: Vec<(Vec3, f64, f64)> = (0..=k)
                .map(|s| {
                    let f = s as f64 / k as f64;
                    let area = (a.area + (b.area - a.area) * f) * 1e-6;
                    let flood = a.flood + (b.flood - a.flood) * f;
                    (
                        t.planform(pi, piece.psi0 + piece.dpsi * f, 10.0),
                        area,
                        flood,
                    )
                })
                .collect();
            push_run(&pts);
        }
    }
    out
}

/// Angular size of one grid cell at a face centre.
fn grid_step(grid: &CubeGrid) -> f64 {
    let a = grid.point(0, f64::from(grid.n) * 0.5, f64::from(grid.n) * 0.5);
    let b = grid.point(0, f64::from(grid.n) * 0.5 + 1.0, f64::from(grid.n) * 0.5);
    math::angle(a, b)
}

/// Gaussian-like blur (three box passes) of `v` weighted by `m`, radius `r` cells.
fn blur_masked(v: &[f64], m: &[f64], nx: usize, ny: usize, r: usize) -> Vec<f64> {
    let mut a = v.iter().zip(m).map(|(x, w)| x * w).collect::<Vec<_>>();
    let mut b = m.to_vec();
    for _ in 0..3 {
        a = box_blur(&a, nx, ny, r);
        b = box_blur(&b, nx, ny, r);
    }
    a.iter()
        .zip(&b)
        .map(|(x, w)| if *w > 1e-9 { x / w } else { 0.0 })
        .collect()
}

/// Max − min of `v` over the `(2r + 1)²` square around each cell (clipped at the edges).
fn sliding_range(v: &[f64], nx: usize, ny: usize, r: usize) -> Vec<f64> {
    let lo = sliding_extreme(v, nx, ny, r, |a, b| a <= b);
    let hi = sliding_extreme(v, nx, ny, r, |a, b| a >= b);
    hi.iter().zip(&lo).map(|(h, l)| h - l).collect()
}

/// Running extreme (the one `keep(a, b)` prefers) over a square window: rows, then columns,
/// each with a monotonic queue.
fn sliding_extreme(
    v: &[f64],
    nx: usize,
    ny: usize,
    r: usize,
    keep: impl Fn(f64, f64) -> bool + Copy,
) -> Vec<f64> {
    let line = |get: &dyn Fn(usize) -> f64, len: usize, out: &mut dyn FnMut(usize, f64)| {
        let mut q: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
        for i in 0..len + r {
            if i < len {
                while q.back().is_some_and(|&b| keep(get(i), get(b))) {
                    q.pop_back();
                }
                q.push_back(i);
            }
            if i >= r {
                let centre = i - r;
                while q.front().is_some_and(|&f| f + r < centre) {
                    q.pop_front();
                }
                out(centre, get(*q.front().expect("window holds a cell")));
            }
        }
    };
    let mut rows = vec![0.0; nx * ny];
    for y in 0..ny {
        line(&|i| v[y * nx + i], nx, &mut |i, e| rows[y * nx + i] = e);
    }
    let mut out = vec![0.0; nx * ny];
    for x in 0..nx {
        line(&|i| rows[i * nx + x], ny, &mut |i, e| out[i * nx + x] = e);
    }
    out
}

fn box_blur(v: &[f64], nx: usize, ny: usize, r: usize) -> Vec<f64> {
    let mut tmp = vec![0.0; v.len()];
    for y in 0..ny {
        let row = &v[y * nx..(y + 1) * nx];
        let mut pre = vec![0.0; nx + 1];
        for x in 0..nx {
            pre[x + 1] = pre[x] + row[x];
        }
        for x in 0..nx {
            let (lo, hi) = (x.saturating_sub(r), (x + r + 1).min(nx));
            tmp[y * nx + x] = (pre[hi] - pre[lo]) / (2 * r + 1) as f64;
        }
    }
    let mut out = vec![0.0; v.len()];
    let mut pre = vec![0.0; ny + 1];
    for x in 0..nx {
        for y in 0..ny {
            pre[y + 1] = pre[y] + tmp[y * nx + x];
        }
        for y in 0..ny {
            let (lo, hi) = (y.saturating_sub(r), (y + r + 1).min(ny));
            out[y * nx + x] = (pre[hi] - pre[lo]) / (2 * r + 1) as f64;
        }
    }
    out
}

/// Total order on f64 for the priority flood.
#[derive(Clone, Copy, PartialEq)]
struct Ord64(f64);
impl Eq for Ord64 {}
impl PartialOrd for Ord64 {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Ord64 {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&o.0)
    }
}

/// A patch's lowland field and which of its cells are floodplain or channel.
pub struct Lowland {
    pub patch: Patch,
    pub floodplain: Vec<bool>,
    pub channel: Vec<bool>,
}

/// The lowland field of a region-level patch as a [`Patch`] (height, runoff-weighted area
/// with drawn rivers' areas on their paths, receiver directions), or `None` when `stop`
/// returns true (polled between stages).
pub fn lowland_patch(
    world: &World,
    rivers: &CoarseRivers,
    grid: &CubeGrid,
    prm: &DetailParams,
    model: &LowlandModel,
    id: PatchId,
    stop: &dyn Fn() -> bool,
) -> Option<Lowland> {
    let (i0, j0, nx, ny) = domain(grid, prm, id);
    let n = nx * ny;
    let cells = sample_cells(world, grid, id.face, i0, j0, nx, ny);
    if stop() {
        return None;
    }
    let (cx, cy) = (i0 as f64 + nx as f64 * 0.5, j0 as f64 + ny as f64 * 0.5);
    let r_m = grid.radius_km * 1000.0;
    let pc = grid.point(id.face, cx, cy);
    let dx = math::angle(pc, grid.point(id.face, cx + 1.0, cy)) * r_m;
    let dy = math::angle(pc, grid.point(id.face, cx, cy + 1.0)) * r_m;
    let dist: [f64; 8] =
        OFFS.map(|(ox, oy)| math::sqrt((ox as f64 * dx).powi(2) + (oy as f64 * dy).powi(2)));
    let plain: Vec<f64> = cells.plain.iter().map(|&v| f64::from(v)).collect();
    let window = ((model.relief_window_m / dx.min(dy)) * 0.5)
        .round()
        .max(1.0) as usize;
    let lifted: Vec<f64> = plain.iter().map(|&v| v.max(0.0)).collect();
    let local = box_blur(
        &sliding_range(&lifted, nx, ny, window),
        nx,
        ny,
        (window / 4).max(1),
    );
    let fine_window = ((model.relief_fine_m / dx.min(dy)) * 0.5).round().max(1.0) as usize;
    let fine = box_blur(
        &sliding_range(&lifted, nx, ny, fine_window),
        nx,
        ny,
        window / 4 + 1,
    );
    let relief: Vec<f64> = (0..n)
        .map(|c| model.valley_relief(local[c], fine[c], f64::from(cells.relief[c])))
        .collect();
    let nb = |c: usize, k: usize| -> Option<usize> {
        let (x, y) = ((c % nx) as isize + OFFS[k].0, (c / nx) as isize + OFFS[k].1);
        (x >= 0 && y >= 0 && x < nx as isize && y < ny as isize)
            .then(|| y as usize * nx + x as usize)
    };

    // Drawn rivers first: fixed channel paths with their areas and floodplains.
    let radius = math::angle(pc, grid.point(id.face, i0 as f64, j0 as f64)) + world.mesh.spacing;
    let paths = rasterize_paths(world, rivers, grid, id.face, i0, j0, nx, ny, pc, radius);
    let mut path_next = vec![u32::MAX; n];
    let mut path_area = vec![0.0f64; n];
    let mut path_flood = vec![0.0f64; n];
    let mut on_path = vec![false; n];
    for p in &paths {
        for (k, &c) in p.cells.iter().enumerate() {
            if cells.kind[c] != LAND {
                continue;
            }
            if p.area[k] < path_area[c] {
                continue;
            }
            on_path[c] = true;
            path_area[c] = p.area[k];
            path_flood[c] = p.flood[k];
            path_next[c] = p.cells.get(k + 1).map_or(u32::MAX, |&d| d as u32);
        }
    }

    // Routing surface: the plain surface, perturbed (standing for the initial surface
    // channels start on), with drawn rivers sunk below their surroundings.
    let seed = Key(super::detail_seed(world)).derive("lowland-seed").0;
    let mut z = vec![0.0f64; n];
    for c in 0..n {
        let lh_km = 0.5 / model.drainage_density(f64::from(cells.runoff[c]));
        let p = grid.point(
            id.face,
            (i0 + (c % nx) as i64) as f64 + 0.5,
            (j0 + (c / nx) as i64) as f64 + 0.5,
        );
        let f = grid.radius_km / (model.seed_wavelength * lh_km);
        let nz = noise::fbm(seed, math::scale(p, f), 3, 2.0, 0.5);
        z[c] = plain[c] + model.seed_amp * relief[c] * nz;
        if on_path[c] {
            z[c] -= 2.0 * relief[c];
        }
    }

    // Priority flood from the base levels (sea, lakes, the rim and rivers leaving the patch).
    let mut zf = z.clone();
    let mut done = vec![false; n];
    let mut heap = BinaryHeap::new();
    for c in 0..n {
        let base = cells.kind[c] != LAND || (on_path[c] && path_next[c] == u32::MAX);
        if base {
            done[c] = true;
            heap.push(Reverse((Ord64(zf[c]), c)));
        }
    }
    while let Some(Reverse((Ord64(h), c))) = heap.pop() {
        for k in 0..8 {
            if let Some(d) = nb(c, k)
                && !done[d]
            {
                done[d] = true;
                zf[d] = zf[d].max((h + 1e-4).min(z[d] + model.route_fill * relief[d]));
                heap.push(Reverse((Ord64(zf[d]), d)));
            }
        }
    }
    if stop() {
        return None;
    }

    // Receivers: drawn rivers follow their paths; other land cells one of their downhill
    // neighbours, picked with probability ∝ slope² by a hash of the global cell (multiple-flow
    // routing reduced to one receiver: no preferred grid directions, same in every patch).
    let pick = Key(seed).derive("lowland-route");
    let mut recv = vec![u32::MAX; n];
    let mut dir = vec![NO_DIR; n];
    for c in 0..n {
        if cells.kind[c] != LAND {
            continue;
        }
        if on_path[c] {
            let next = path_next[c];
            if next != u32::MAX {
                recv[c] = next;
                dir[c] = (0..8)
                    .find(|&k| nb(c, k) == Some(next as usize))
                    .map_or(NO_DIR, |k| k as u8);
                if dir[c] == NO_DIR {
                    recv[c] = u32::MAX;
                }
            }
            continue;
        }
        let mut w = [0.0f64; 8];
        let mut total = 0.0;
        for k in 0..8 {
            if let Some(d) = nb(c, k) {
                let s = (zf[c] - zf[d]) / dist[k];
                if s > 0.0 {
                    w[k] = s * s;
                    total += w[k];
                }
            }
        }
        if total > 0.0 {
            let (gx, gy) = (i0 + (c % nx) as i64, j0 + (c / nx) as i64);
            let u = (pick.hash(u64::from(id.face), gx as u64, gy as u64) >> 11) as f64
                / (1u64 << 53) as f64;
            let mut acc = 0.0;
            let mut chosen = NO_DIR;
            for k in 0..8 {
                if w[k] > 0.0 {
                    acc += w[k] / total;
                    chosen = k as u8;
                    if u < acc {
                        break;
                    }
                }
            }
            dir[c] = chosen;
            recv[c] = nb(c, chosen as usize).expect("neighbour") as u32;
        }
    }

    // Topological order (sources first) and drainage area.
    let mut indeg = vec![0u32; n];
    for &r in &recv {
        if r != u32::MAX {
            indeg[r as usize] += 1;
        }
    }
    let mut order: Vec<usize> = (0..n).filter(|&c| indeg[c] == 0).collect();
    let mut head = 0;
    while head < order.len() {
        let c = order[head];
        head += 1;
        let r = recv[c];
        if r != u32::MAX {
            indeg[r as usize] -= 1;
            if indeg[r as usize] == 0 {
                order.push(r as usize);
            }
        }
    }
    let cell_m2 = dx * dy;
    let mut area = vec![0.0f64; n];
    let mut weighted = vec![0.0f64; n];
    for &c in &order {
        area[c] += cell_m2;
        weighted[c] += cell_m2 * f64::from(cells.weight[c]);
        if on_path[c] {
            weighted[c] = weighted[c].max(path_area[c] * 1e6);
        }
        let r = recv[c];
        if r != u32::MAX {
            area[r as usize] += area[c];
            weighted[r as usize] += weighted[c];
        }
    }

    // Drainage area counted over a bounded flow distance upstream (`area_reach_m`): enough
    // to place channel heads and grow valleys, and the same in every patch that holds the
    // cell's surroundings, so neighbouring patches lay the same network.
    let mut near_area = vec![0.0f64; n];
    for c in 0..n {
        let (mut at, mut along) = (c, 0.0);
        near_area[c] += cell_m2;
        while recv[at] != u32::MAX {
            along += dist[dir[at] as usize];
            if along > model.area_reach_m {
                break;
            }
            at = recv[at] as usize;
            near_area[at] += cell_m2;
        }
    }
    let area = near_area;

    // Channels: drawn rivers, and cells above the channel-head area of the climate.
    let a_head: Vec<f64> = cells
        .runoff
        .iter()
        .map(|&r| {
            let lh = 500.0 / model.drainage_density(f64::from(r));
            model.head_area * lh * lh
        })
        .collect();
    let channel: Vec<bool> = (0..n)
        .map(|c| cells.kind[c] == LAND && (on_path[c] || area[c] >= a_head[c]))
        .collect();

    // Floodplains: within the flood-prone half-width of a drawn river (nearest path cell).
    let mut fp_dist = vec![f64::INFINITY; n];
    let mut fp_src = vec![u32::MAX; n];
    let mut heap = BinaryHeap::new();
    for c in 0..n {
        if on_path[c] {
            fp_dist[c] = 0.0;
            fp_src[c] = c as u32;
            heap.push(Reverse((Ord64(0.0), c)));
        }
    }
    while let Some(Reverse((Ord64(d0), c))) = heap.pop() {
        if d0 > fp_dist[c] {
            continue;
        }
        let src = fp_src[c] as usize;
        for k in 0..8 {
            if let Some(d) = nb(c, k) {
                let nd = d0 + dist[k];
                if cells.kind[d] == LAND && nd < fp_dist[d] && nd <= path_flood[src] {
                    fp_dist[d] = nd;
                    fp_src[d] = src as u32;
                    heap.push(Reverse((Ord64(nd), d)));
                }
            }
        }
    }
    if stop() {
        return None;
    }

    // Valley depth: the valley relief, deeper for larger channels, capped so land stays
    // land.
    let lp_r = ((model.constraint_m / dx.min(dy)) / 1.7).round().max(1.0) as usize;
    let land_w: Vec<f64> = (0..n)
        .map(|c| f64::from(u8::from(plain[c] > 0.0)))
        .collect();
    let plain_lp = blur_masked(&plain, &land_w, nx, ny, lp_r);
    let depth = |c: usize, foot_c: usize| -> f64 {
        let drains = area[foot_c].max(path_area[foot_c] * 1e6);
        let a = (drains / a_head[foot_c]).max(1.0);
        let r = relief[c] * (model.deepen_min + model.deepen * math::ln(a)).min(model.deepen_max);
        r.min(model.depth_cap * plain_lp[c].max(0.0))
    };
    // Graded channel floors: a river keeps its course and cuts through rises of the plain
    // surface and fills its dips over the reach a knickpoint or a pool spans
    // (`grade_reach_m`), so it runs downhill at that scale. Longer swells of the plain surface
    // stay as gentle reversals (a reach bound keeps patches independent). The drawn rivers are
    // graded first and their floodplains laid from them; the other channels are then graded
    // to those, and tributary mouths meet the valley floor at its level.
    let mut h = plain.clone();
    let land = |c: usize| cells.kind[c] == LAND;
    let reach = model.grade_reach_m;
    let grade =
        |h: &mut Vec<f64>, member: &dyn Fn(usize) -> bool, fixed: &dyn Fn(usize) -> bool| {
            let downstream = |c: usize| {
                let r = recv[c];
                (r != u32::MAX && (member(r as usize) || fixed(r as usize))).then_some(r as usize)
            };
            let walk = |c: usize, visit: &mut dyn FnMut(usize, f64)| {
                let (mut at, mut along) = (c, 0.0);
                while let Some(r) = downstream(at) {
                    along += dist[dir[at] as usize];
                    if along > reach {
                        break;
                    }
                    visit(r, along);
                    if !member(r) {
                        break;
                    }
                    at = r;
                }
            };
            let mut cut = h.clone();
            for c in 0..n {
                if member(c) {
                    cut[c] = plain[c] - 0.6 * depth(c, c);
                }
            }
            let nominal = cut.clone();
            for c in 0..n {
                if member(c) {
                    walk(c, &mut |r, along| {
                        if member(r) {
                            cut[r] = cut[r].min(nominal[c] - 1e-5 * along);
                        }
                    });
                }
            }
            for c in 0..n {
                if member(c) {
                    let mut floor = cut[c];
                    walk(c, &mut |r, along| floor = floor.max(cut[r] + 1e-5 * along));
                    h[c] = floor;
                }
            }
        };
    grade(&mut h, &|c| land(c) && on_path[c], &|_| false);
    // Floodplains: the flood-prone strip along a drawn river, where its floor is within a
    // valley depth of the land; where the river has cut deeper (through a rise of the plain
    // surface) its valley is a narrow one with hillslope sides instead.
    for c in 0..n {
        if fp_src[c] != u32::MAX && !on_path[c] {
            let s = fp_src[c] as usize;
            let level = h[s] + model.flood_slope * fp_dist[c];
            if plain[c] - level > depth(c, s) {
                fp_src[c] = u32::MAX;
            } else {
                h[c] = level.min(plain[c]);
            }
        }
    }
    let flood = |c: usize| fp_src[c] != u32::MAX;
    let valley_floor = |c: usize| on_path[c] || flood(c);
    grade(
        &mut h,
        &|c| land(c) && channel[c] && !valley_floor(c),
        &valley_floor,
    );
    // Hillslopes: distance to the nearest foot (channel or floodplain), the distance at the
    // divide above it, and the parabolic creep profile between them.
    let foot = |c: usize| channel[c] || flood(c);
    let mut x = vec![f64::INFINITY; n];
    let mut src = vec![u32::MAX; n];
    let mut heap = BinaryHeap::new();
    for c in 0..n {
        if cells.kind[c] == LAND && foot(c) {
            x[c] = 0.0;
            src[c] = c as u32;
            heap.push(Reverse((Ord64(0.0), c)));
        }
    }
    while let Some(Reverse((Ord64(d0), c))) = heap.pop() {
        if d0 > x[c] {
            continue;
        }
        for k in 0..8 {
            if let Some(d) = nb(c, k) {
                let nd = d0 + dist[k];
                if cells.kind[d] == LAND && nd < x[d] {
                    x[d] = nd;
                    src[d] = src[c];
                    heap.push(Reverse((Ord64(nd), d)));
                }
            }
        }
    }
    let mut by_x: Vec<usize> = (0..n).filter(|&c| x[c].is_finite()).collect();
    by_x.sort_by(|&a, &b| x[b].total_cmp(&x[a]).then(a.cmp(&b)));
    let mut divide = vec![0.0f64; n];
    for &c in &by_x {
        let mut best = (x[c], x[c]);
        for k in 0..8 {
            if let Some(d) = nb(c, k)
                && x[d].is_finite()
                && x[d] > best.0
            {
                best = (x[d], divide[d]);
            }
        }
        divide[c] = best.1;
    }
    for c in 0..n {
        if cells.kind[c] != LAND || foot(c) || src[c] == u32::MAX {
            continue;
        }
        let f = src[c] as usize;
        let lh = 500.0 / model.drainage_density(f64::from(cells.runoff[c]));
        let l = divide[c].max(x[c]).max(0.25 * lh);
        let xi = (x[c] / l).min(1.0);
        let phi = 1.0 - (1.0 - xi) * (1.0 - xi);
        h[c] = plain[c] + (h[f] - plain[f]) + depth(c, f) * phi;
    }
    if stop() {
        return None;
    }

    // Zero-mean at the constraint scale against the plain surface, on land outside
    // floodplains (floodplains are the valley floor; the uplands keep the plain's mean).
    let diff: Vec<f64> = (0..n).map(|c| h[c] - plain[c]).collect();
    let free: Vec<f64> = (0..n)
        .map(|c| f64::from(u8::from(cells.kind[c] == LAND && !flood(c))))
        .collect();
    let bias = blur_masked(&diff, &free, nx, ny, lp_r);
    for c in 0..n {
        if cells.kind[c] == LAND && !flood(c) {
            h[c] -= bias[c];
        }
    }
    // Soil creep below the network's resolution: explicit linear diffusion on land
    // (`D·dt` up to 0.2 cell² per pass), so small valleys are rounded instead of one-cell
    // notches; creep is slower in dry land, where soil is thin and vegetation sparse.
    let creep: Vec<f64> = cells
        .runoff
        .iter()
        .map(|&r| 0.2 * model.creep_rate(f64::from(r)))
        .collect();
    for _ in 0..model.creep_passes {
        let prev = h.clone();
        for c in 0..n {
            if cells.kind[c] != LAND {
                continue;
            }
            let lap = prev[c - 1] + prev[c + 1] + prev[c - nx] + prev[c + nx] - 4.0 * prev[c];
            h[c] = prev[c] + creep[c] * lap;
        }
    }
    // Drainage: shallow pits (the carving's and the plain's small hollows) fill to a 10⁻⁵
    // gradient; a depression deeper than `pit_fill_m` is a closed basin of the coarse
    // surface (a playa, pothole or kettle) and keeps its floor.
    let mut spill = h.clone();
    let mut done = vec![false; n];
    let mut heap = BinaryHeap::new();
    for c in 0..n {
        if cells.kind[c] != LAND || (on_path[c] && path_next[c] == u32::MAX) {
            done[c] = true;
            heap.push(Reverse((Ord64(spill[c]), c)));
        }
    }
    while let Some(Reverse((Ord64(v), c))) = heap.pop() {
        for k in 0..8 {
            if let Some(d) = nb(c, k)
                && !done[d]
            {
                done[d] = true;
                spill[d] = spill[d].max(v + 1e-5 * dist[k]);
                heap.push(Reverse((Ord64(spill[d]), d)));
            }
        }
    }
    let wet: Vec<bool> = (0..n).map(|c| spill[c] > h[c] + 1e-9).collect();
    let mut basin = vec![u32::MAX; n];
    let mut stack = Vec::new();
    for c0 in 0..n {
        if !wet[c0] || basin[c0] != u32::MAX {
            continue;
        }
        basin[c0] = c0 as u32;
        stack.push(c0);
        let mut members = Vec::new();
        let mut deepest = 0.0f64;
        while let Some(c) = stack.pop() {
            members.push(c);
            deepest = deepest.max(spill[c] - h[c]);
            for k in 0..8 {
                if let Some(d) = nb(c, k)
                    && wet[d]
                    && basin[d] == u32::MAX
                {
                    basin[d] = c0 as u32;
                    stack.push(d);
                }
            }
        }
        if deepest <= model.pit_fill_m {
            for c in members {
                h[c] = spill[c];
            }
        }
    }
    if stop() {
        return None;
    }
    // Guards: sea, lakes and the rim keep the plain surface; shores fade; land stays land.
    let mut out = vec![0.0f32; n];
    for c in 0..n {
        let v = match cells.kind[c] {
            LAND => {
                let fade = 1.0 - math::smoothstep(0.1, 0.3, f64::from(cells.lake_w[c]));
                let v = plain[c] + fade * (h[c] - plain[c]);
                v.max(plain[c].min(0.5))
            }
            _ => plain[c],
        };
        out[c] = v as f32;
    }
    let floodplain = (0..n).map(flood).collect();
    let patch = Patch {
        id,
        i0,
        j0,
        nx,
        ny,
        height: out,
        area_km2: weighted.iter().map(|&a| (a * 1e-6) as f32).collect(),
        dir,
        stats: SolveStats::default(),
    };
    Some(Lowland {
        patch,
        floodplain,
        channel,
    })
}
