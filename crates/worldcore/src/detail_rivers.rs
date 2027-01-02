//! River lines that follow the detail-eroded valleys (SPEC §7.4, map tiles only).
//!
//! At zooms where map tiles show detail-erosion relief (`crate::detail_view`), the coarse
//! river network (`hydro::river_polylines`, one vertex per ~50 km mesh cell) no longer sits in
//! the carved valleys. This module extracts, per XYZ tile, the channel network of the solved
//! detail patches and stitches it to the coarse network:
//!
//! - **Where detail relief is shown in full** (the "detail zone": the detail-erosion gate
//!   [`crate::render::detail_gate`] at least ½, land, neither lake nor ice) rivers are the
//!   cells of the level's global cube grid whose drainage area is at least a zoom-scaled
//!   threshold. A cell's area and receiver are those of the patch with the cell in its core, so
//!   channels run as the solver carved them. Where a channel leaves the core of its patch
//!   beside the channel of the next one, it goes on in its own patch until the two meet.
//! - **Elsewhere** the coarse polylines are drawn, clipped to the outside of the zone.
//! - **Identity.** A channel cell within ~0.6 mesh spacings of a coarse river whose discharge it
//!   carries a reasonable share of (≥ 25 %, from runoff-weighted drainage area) inherits that
//!   river's Strahler order and id, so trunk rivers keep their width class and labels. Other
//!   channels get an order from a per-world discharge → order table built from the coarse
//!   network. Where a matched trunk (≥ 50 % of the discharge) leaves the zone, a connector runs
//!   to the nearest point of its coarse polyline.
//!
//! Determinism and seams: everything about a cell (area, zone, receiver, order, vertex) is a
//! pure function of the world, the level and the global cell, never of the tile or of which
//! patches were solved first. A tile draws every segment that starts or ends in it, so lines
//! continue exactly across tile edges (the renderer clips each tile). Until all patches under a
//! tile are solved it draws the coarse network and reports the missing patches. Once they are,
//! it draws the detail, and then reports the patches beside it that lines still come in from.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::detail::trunks::{NONE, Trunks};
use crate::detail::{CubeGrid, DetailParams, PatchId, PatchSet, lake_level, solver};
use crate::math::{self, Vec3};
use crate::render::{Sampler, detail_gate};
use crate::tile::{self, TileGrid};
use crate::world::World;

/// m³/s per km² of runoff-weighted drainage area. The solver weights area by
/// `(runoff_mm + 50) / 400`, so one weighted km² carries ≈ 400 mm/yr.
const Q_PER_KM2: f64 = crate::detail::trunks::Q_PER_KM2;
/// Matching radius to the coarse network, in mesh spacings.
const MATCH_SPACINGS: f64 = 0.6;
/// A channel must carry this share of a coarse river's discharge to take its identity.
const MATCH_SHARE: f64 = 0.25;
/// Share of the coarse discharge above which a channel leaving the zone is that river's trunk
/// and is joined to its polyline.
const CONNECT_SHARE: f64 = 0.5;
/// Least share of its drainage area with which a channel goes on in the next patch.
const MET_SHARE: f32 = 0.3;
/// Longest trunk-to-coarse connector, in mesh spacings.
const CONNECT_SPACINGS: f64 = 0.35;

/// One coarse river polyline (a run of one Strahler order).
#[derive(Clone, Debug)]
pub struct CoarseLine {
    pub pts: Vec<Vec3>,
    pub order: u8,
    /// Discharge at the downstream end (m³/s).
    pub discharge: f32,
    centre: Vec3,
    /// Angular radius of the line's bounding cap.
    radius: f64,
}

/// The coarse river network of a world, indexed for tile queries (build once per world).
#[derive(Clone, Debug)]
pub struct CoarseRivers {
    pub lines: Vec<CoarseLine>,
    /// Lower-quartile discharge of coarse river cells of order `k + 1`.
    order_q: Vec<f32>,
    /// Rivers-first trunks (drawn with their meandering planform at detail zooms), the
    /// coarse line each trunk piece follows, and the pieces of each line.
    trunks: Option<Arc<Trunks>>,
    piece_line: Vec<u32>,
    line_pieces: Vec<Vec<u32>>,
}

impl CoarseRivers {
    /// Coarse network plus the world's rivers-first trunks (`detail::Coarse::trunks`): at
    /// detail zooms trunk rivers are drawn along their planform, exactly in the carved
    /// valleys, and their coarse polylines are hidden.
    pub fn with_trunks(world: &World, trunks: Arc<Trunks>) -> Self {
        let mut s = Self::new(world);
        let spacing = world.mesh.spacing;
        let r2 = (0.35 * spacing) * (0.35 * spacing);
        let mut node_line = vec![NONE; trunks.nodes.len()];
        if let Some(hy) = world.hydro.as_ref() {
            for (ni, nd) in trunks.nodes.iter().enumerate() {
                let c = nd.cell as usize;
                let p = world.mesh.points[c];
                let qc = f64::from(hy.discharge[c]).max(1e-3);
                let mut best: Option<(f64, u32)> = None;
                for (li, l) in s.lines.iter().enumerate() {
                    let q = f64::from(l.discharge);
                    if q < 0.5 * qc || math::angle(l.centre, p) > l.radius + 0.4 * spacing {
                        continue;
                    }
                    let near = l.pts.windows(2).any(|w| seg_dist2(p, w[0], w[1]).0 <= r2);
                    if !near {
                        continue;
                    }
                    let score = math::ln(q / qc).abs();
                    if best.is_none_or(|(b, _)| score < b) {
                        best = Some((score, li as u32));
                    }
                }
                if let Some((_, li)) = best {
                    node_line[ni] = li;
                }
            }
        }
        s.piece_line = trunks
            .pieces
            .iter()
            .map(|p| node_line[p.n1 as usize])
            .collect();
        s.line_pieces = vec![Vec::new(); s.lines.len()];
        for (pi, &li) in s.piece_line.iter().enumerate() {
            if li != NONE {
                s.line_pieces[li as usize].push(pi as u32);
            }
        }
        s.trunks = Some(trunks);
        s
    }

    pub fn new(world: &World) -> Self {
        let thr = world.config.hydrology.river_threshold_m3s as f32;
        let lines = crate::hydro::river_polylines(world, thr)
            .into_iter()
            .filter(|l| l.points.len() >= 2)
            .map(|l| {
                let pts: Vec<Vec3> = l
                    .points
                    .iter()
                    .map(|p| math::from_lat_lon(p[0], p[1]))
                    .collect();
                let centre = math::normalize(pts.iter().fold([0.0; 3], |a, &p| math::add(a, p)));
                let radius = pts
                    .iter()
                    .map(|&p| math::angle(p, centre))
                    .fold(0.0, f64::max);
                CoarseLine {
                    pts,
                    order: l.order,
                    discharge: l.discharge,
                    centre,
                    radius,
                }
            })
            .collect();
        let mut order_q = Vec::new();
        if let Some(h) = world.hydro.as_ref() {
            let max = h.order.iter().copied().max().unwrap_or(0);
            for k in 1..=max {
                let mut q: Vec<f32> = (0..h.order.len())
                    .filter(|&c| h.order[c] == k && world.elevation[c] >= 0.0)
                    .map(|c| h.discharge[c])
                    .collect();
                if q.is_empty() {
                    break;
                }
                q.sort_by(f32::total_cmp);
                let v = q[q.len() / 4];
                let prev = order_q.last().copied().unwrap_or(0.0);
                order_q.push(v.max(prev));
            }
        }
        Self {
            lines,
            order_q,
            trunks: None,
            piece_line: Vec::new(),
            line_pieces: Vec::new(),
        }
    }

    /// Whether point `p` of coarse line `li` is drawn by a trunk instead (within half a mesh
    /// spacing of a trunk piece that follows this line).
    fn trunk_covers(&self, li: u32, p: Vec3, r: f64) -> bool {
        let (Some(t), Some(ps)) = (self.trunks.as_ref(), self.line_pieces.get(li as usize)) else {
            return false;
        };
        ps.iter().any(|&pi| {
            let pc = &t.pieces[pi as usize];
            if math::angle(pc.centre, p) > pc.radius + r {
                return false;
            }
            let mut prev = t.axis(pi as usize, 0.0);
            (1..=8).any(|k| {
                let q = t.axis(pi as usize, f64::from(k) / 8.0);
                let hit = seg_dist2(p, prev, q).0 <= r * r;
                prev = q;
                hit
            })
        })
    }

    /// Strahler-like order for a discharge (≥ 1).
    fn order_for(&self, q: f64) -> u8 {
        let mut o = 1u8;
        for (k, &qk) in self.order_q.iter().enumerate() {
            if q >= f64::from(qk) {
                o = k as u8 + 1;
            }
        }
        o
    }
}

/// A river line of a tile, in `[lon, lat]` degrees (longitudes within ±180° of the tile's
/// centre, so lines crossing the antimeridian stay continuous).
#[derive(Clone, Debug, PartialEq)]
pub struct RiverFeature {
    pub lonlat: Vec<[f64; 2]>,
    pub order: u8,
    /// Traced on the detail grid (false: coarse network).
    pub detail: bool,
    /// Index of the coarse line this river follows (`CoarseRivers::lines`), if any.
    pub river: Option<u32>,
    /// m³/s (estimated from drainage area for detail lines).
    pub discharge: f32,
}

/// Drainage-area threshold (km², runoff-weighted) for drawing a channel at zoom `z`:
/// halves per zoom level, never below a few cells of `res_km`.
pub fn min_area_km2(z: u8, res_km: f64) -> f64 {
    let base = 2400.0 / f64::from(1u32 << z.saturating_sub(6).min(20));
    base.max(6.0 * res_km * res_km)
}

type Cell = (u8, u32, u32);

/// Tile bounds in degrees.
#[derive(Clone, Copy)]
struct Bounds {
    lon0: f64,
    lon1: f64,
    lat_s: f64,
    lat_n: f64,
    lon_c: f64,
}

impl Bounds {
    fn new(grid: TileGrid, z: u8, x: u32, y: u32) -> Self {
        let lon0 = tile::tile_x_to_lon(f64::from(x), z);
        let lon1 = tile::tile_x_to_lon(f64::from(x + 1), z);
        Self {
            lon0,
            lon1,
            lat_n: grid.row_lat(f64::from(y), z),
            lat_s: grid.row_lat(f64::from(y + 1), z),
            lon_c: 0.5 * (lon0 + lon1),
        }
    }

    fn lonlat(&self, p: Vec3) -> [f64; 2] {
        let (lat, mut lon) = math::to_lat_lon(p);
        lon += 360.0 * ((self.lon_c - lon) / 360.0).round();
        [lon, lat]
    }

    /// Half-open containment (a cell centre belongs to exactly one tile).
    fn contains(&self, p: Vec3) -> bool {
        let [lon, lat] = self.lonlat(p);
        lon >= self.lon0 && lon < self.lon1 && lat >= self.lat_s && lat < self.lat_n
    }

    /// Containment with a margin (fraction of the tile size).
    fn contains_loose(&self, ll: [f64; 2], m: f64) -> bool {
        let (dx, dy) = ((self.lon1 - self.lon0) * m, (self.lat_n - self.lat_s) * m);
        ll[0] >= self.lon0 - dx
            && ll[0] <= self.lon1 + dx
            && ll[1] >= self.lat_s - dy
            && ll[1] <= self.lat_n + dy
    }

    /// Centre and angular radius of a cap covering the tile.
    fn cap(&self) -> (Vec3, f64) {
        let c = math::from_lat_lon(0.5 * (self.lat_s + self.lat_n), self.lon_c);
        let r = [
            (self.lat_s, self.lon0),
            (self.lat_s, self.lon1),
            (self.lat_n, self.lon0),
            (self.lat_n, self.lon1),
            (self.lat_s, self.lon_c),
            (self.lat_n, self.lon_c),
        ]
        .iter()
        .map(|&(a, o)| math::angle(c, math::from_lat_lon(a, o)))
        .fold(0.0, f64::max);
        (c, r)
    }
}

/// Whether the detail has a lake at `p`.
fn in_lake(world: &World, p: Vec3, hint: Option<u32>) -> bool {
    let (t, w, _) = world.mesh.locate(p, hint);
    let hydro = world.hydro.as_ref();
    hydro.is_some_and(|h| lake_level(h, t, w).is_some())
}

/// Whether detail relief is shown in full at `p` (see the module docs).
fn in_zone(world: &World, p: Vec3, hint: &mut Option<u32>) -> bool {
    let (t, w, c) = world.mesh.locate(world.coast_warp(p), *hint);
    *hint = Some(c);
    if let Some(h) = world.hydro.as_ref()
        && (h.is_under_ice(c as usize) || in_lake(world, p, *hint))
    {
        return false;
    }
    let interp = |f: &[f32]| -> f64 { (0..3).map(|k| f64::from(f[t[k] as usize]) * w[k]).sum() };
    let base = interp(&world.elevation) as f32;
    detail_gate(world, base, base, interp(world.relief())) >= 0.5
}

/// Squared chord distance from `p` to segment `ab` (unit vectors; ≈ angle² when short),
/// and the closest point.
fn seg_dist2(p: Vec3, a: Vec3, b: Vec3) -> (f64, Vec3) {
    let ab = math::sub(b, a);
    let l2 = math::dot(ab, ab);
    let t = if l2 > 0.0 {
        (math::dot(math::sub(p, a), ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = math::add(a, math::scale(ab, t));
    let d = math::sub(p, q);
    (math::dot(d, d), q)
}

/// Lazily evaluated per-cell fields of one tile request.
struct Field<'a> {
    world: &'a World,
    grid: CubeGrid,
    prm: &'a DetailParams,
    set: &'a PatchSet,
    coarse: &'a CoarseRivers,
    /// Coarse segments near the tile: (line, a, b).
    segs: Vec<(u32, Vec3, Vec3)>,
    amin: f64,
    match_r: f64,
    connect_r: f64,
    hint: Option<u32>,
    zone: HashMap<Cell, bool>,
    area: HashMap<Cell, f32>,
    recv: HashMap<Cell, Option<Cell>>,
    donors: HashMap<Cell, Vec<Cell>>,
    group: HashMap<Cell, (u8, Option<u32>, f32)>,
    missing: BTreeMap<PatchId, Vec3>,
    /// Trunk axis sample nearest to each cell within ~2 cells: (piece, arc fraction, distance).
    owners: HashMap<Cell, (u32, f64, f64)>,
    /// Render pixel size (m) for the trunk planform.
    px_m: f64,
}

impl Field<'_> {
    fn point(&self, c: Cell) -> Vec3 {
        self.grid
            .point(c.0, f64::from(c.1) + 0.5, f64::from(c.2) + 0.5)
    }

    /// Canonical cell of `(face, i, j)`, which may lie past the face's edge.
    fn canon(&self, f: u8, i: i64, j: i64) -> Cell {
        let n = i64::from(self.grid.n);
        if (0..n).contains(&i) && (0..n).contains(&j) {
            return (f, i as u32, j as u32);
        }
        self.grid
            .cell_of(self.grid.point(f, i as f64 + 0.5, j as f64 + 0.5))
    }

    fn neighbours(&self, c: Cell) -> [Cell; 8] {
        let (f, i, j) = (c.0, i64::from(c.1), i64::from(c.2));
        [
            self.canon(f, i + 1, j),
            self.canon(f, i - 1, j),
            self.canon(f, i, j + 1),
            self.canon(f, i, j - 1),
            self.canon(f, i + 1, j + 1),
            self.canon(f, i - 1, j + 1),
            self.canon(f, i + 1, j - 1),
            self.canon(f, i - 1, j - 1),
        ]
    }

    fn zone(&mut self, c: Cell) -> bool {
        if let Some(&z) = self.zone.get(&c) {
            return z;
        }
        let p = self.point(c);
        let z = in_zone(self.world, p, &mut self.hint);
        self.zone.insert(c, z);
        z
    }

    /// Whether `c` lies in the sea or in a lake, and not under ice.
    fn open_water(&self, c: Cell) -> bool {
        let p = self.point(c);
        let cell = self.world.mesh.nearest(self.world.coast_warp(p), self.hint) as usize;
        let hydro = self.world.hydro.as_ref();
        let iced = hydro.is_some_and(|h| h.is_under_ice(cell));
        let lake = in_lake(self.world, p, self.hint);
        !iced && (lake || Sampler::new(self.world).elevation(p) < 0.0)
    }

    /// The patch with cell `c` in its core. Its channels are the ones drawn there: a blend of
    /// two patches would fade a channel where the other patch has it some cells away.
    fn owner(&self, c: Cell) -> PatchId {
        let side = self.prm.patch;
        let last = self.grid.patches_per_side(side) - 1;
        PatchId {
            face: c.0,
            pi: (c.1 / side).min(last),
            pj: (c.2 / side).min(last),
        }
    }

    /// Drainage area (km²) of cell `(i, j)` of the face of patch `id`, and the cell its water
    /// goes to in that patch. `None` outside the patch and while it is not solved.
    fn in_patch(&mut self, id: PatchId, (i, j): (i64, i64)) -> Option<(f32, Option<(i64, i64)>)> {
        let Some(patch) = self.set.get(&id) else {
            let p = self.grid.point(id.face, i as f64 + 0.5, j as f64 + 0.5);
            self.missing.entry(id).or_insert(p);
            return None;
        };
        let (x, y) = (i - patch.i0, j - patch.j0);
        if x < 0 || y < 0 || x >= patch.nx as i64 || y >= patch.ny as i64 {
            return None;
        }
        let k = y as usize * patch.nx + x as usize;
        let offset = solver::OFFS.get(usize::from(patch.dir[k]));
        let next = offset.map(|&(ox, oy)| (i + ox as i64, j + oy as i64));
        Some((patch.areas.water(k), next))
    }

    /// Drainage area (km²); 0 outside the zone.
    fn area(&mut self, c: Cell) -> f32 {
        if let Some(&a) = self.area.get(&c) {
            return a;
        }
        let inside = self.zone(c);
        let at = (i64::from(c.1), i64::from(c.2));
        let solved = inside.then(|| self.in_patch(self.owner(c), at)).flatten();
        let a = solved.map_or(0.0, |(area, _)| area);
        self.area.insert(c, a);
        a
    }

    fn channel(&mut self, c: Cell) -> bool {
        f64::from(self.area(c)) >= self.amin && !self.owned(c)
    }

    /// A detail channel cell that is a trunk's own channel (drawn by the trunk planform).
    fn owned(&mut self, c: Cell) -> bool {
        let Some(&(pi, s, _)) = self.owners.get(&c) else {
            return false;
        };
        let Some(t) = self.coarse.trunks.as_ref() else {
            return false;
        };
        let ta = t.params(pi as usize, s).area * 1e-6;
        f64::from(self.area(c)) >= 0.3 * ta
    }

    /// Where a tributary reaching trunk-owned cell `c` joins the drawn trunk.
    fn snap(&self, c: Cell) -> Vec3 {
        let (pi, s, _) = self.owners[&c];
        let t = self.coarse.trunks.as_ref().expect("trunks");
        t.planform(pi as usize, t.psi_at(pi as usize, s), self.px_m)
    }

    /// The cell that the water of `c` goes to (`None` at an end and outside the zone).
    fn recv(&mut self, c: Cell) -> Option<Cell> {
        if let Some(&r) = self.recv.get(&c) {
            return r;
        }
        let inside = self.zone(c);
        let at = (i64::from(c.1), i64::from(c.2));
        let solved = inside.then(|| self.in_patch(self.owner(c), at)).flatten();
        let next = solved.and_then(|(_, next)| next);
        let r = next.map(|(i, j)| self.canon(c.0, i, j));
        self.recv.insert(c, r);
        r
    }

    /// Where the channel of `c` leaves the core of its patch beside the channel that the next
    /// patch has for it: the way on until it meets a channel drawn there. It follows the patch of
    /// `c` where that patch still shapes the ground, and then the water of the next patch.
    fn crossing(&mut self, c: Cell) -> Option<Vec<(Cell, Vec3)>> {
        let next = self.recv(c).filter(|_| self.channel(c))?;
        let home = self.owner(c);
        if self.owner(next) == home || !self.zone(next) || self.channel(next) || self.owned(next) {
            return None;
        }
        let mut way = vec![(c, self.vertex(c))];
        let mut at = (i64::from(c.1), i64::from(c.2));
        for step in 0..way_cells(self.prm) {
            let on = if step < self.prm.blend / 2 {
                let on = self.in_patch(home, at).and_then(|(_, on)| on);
                at = on.unwrap_or(at);
                on.map(|(i, j)| self.canon(home.face, i, j))
            } else {
                self.recv(way[way.len() - 1].0)
            };
            let Some(cell) = on else {
                break;
            };
            if let Some(met) = self.met(cell, home, self.area[&c]) {
                let on_channel = if self.owned(met) {
                    self.snap(met)
                } else {
                    self.vertex(met)
                };
                way.push((met, on_channel));
                break;
            }
            if !self.zone(cell) && !self.open_water(cell) {
                break;
            }
            way.push((cell, self.point(cell)));
            if !self.zone(cell) {
                break;
            }
        }
        for k in 1..way.len() - 1 {
            let beside = math::add(self.point(way[k - 1].0), self.point(way[k + 1].0));
            let here = math::scale(self.point(way[k].0), 2.0);
            way[k].1 = math::normalize(math::add(here, beside));
        }
        Some(way)
    }

    /// The channel at `c`, or else the largest one beside it of another patch than `home`, if it
    /// carries a fair share of `area`.
    fn met(&mut self, c: Cell, home: PatchId, area: f32) -> Option<Cell> {
        if self.channel(c) || self.owned(c) {
            return Some(c);
        }
        let mut best: Option<(f32, Cell)> = None;
        for beside in self.neighbours(c) {
            if self.owner(beside) == home || !(self.channel(beside) || self.owned(beside)) {
                continue;
            }
            let a = self.area(beside);
            let larger = best.is_none_or(|(b, cell)| a > b || (a == b && beside < cell));
            if a >= MET_SHARE * area && larger {
                best = Some((a, beside));
            }
        }
        best.map(|(_, cell)| cell)
    }

    /// Channel cells flowing into `c`, largest area first.
    fn donors(&mut self, c: Cell) -> Vec<Cell> {
        if let Some(d) = self.donors.get(&c) {
            return d.clone();
        }
        let mut d: Vec<(f32, Cell)> = Vec::new();
        for nb in self.neighbours(c) {
            if self.channel(nb) && self.recv(nb) == Some(c) && !d.iter().any(|x| x.1 == nb) {
                d.push((self.area(nb), nb));
            }
        }
        d.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let d: Vec<Cell> = d.into_iter().map(|x| x.1).collect();
        self.donors.insert(c, d.clone());
        d
    }

    /// (order, coarse line, discharge m³/s) of a channel cell.
    fn group(&mut self, c: Cell) -> (u8, Option<u32>, f32) {
        if let Some(&g) = self.group.get(&c) {
            return g;
        }
        let q = f64::from(self.area(c)) * Q_PER_KM2;
        let p = self.point(c);
        let r2 = self.match_r * self.match_r;
        let mut best: Option<(u8, f64, u32)> = None;
        for &(li, a, b) in &self.segs {
            let line = &self.coarse.lines[li as usize];
            if q < MATCH_SHARE * f64::from(line.discharge) {
                continue;
            }
            let (d2, _) = seg_dist2(p, a, b);
            if d2 > r2 {
                continue;
            }
            let better = match best {
                None => true,
                Some((o, bd, bl)) => {
                    line.order > o || (line.order == o && (d2 < bd || (d2 == bd && li < bl)))
                }
            };
            if better {
                best = Some((line.order, d2, li));
            }
        }
        let g = match best {
            Some((o, _, li)) => (o, Some(li), q as f32),
            None => (self.coarse.order_for(q), None, q as f32),
        };
        self.group.insert(c, g);
        g
    }

    /// Line vertex of a channel cell: its centre pulled towards its receiver and main donor
    /// (a per-cell smoothing, identical in every tile).
    fn vertex(&mut self, c: Cell) -> Vec3 {
        let p = self.point(c);
        let on = self.recv(c).filter(|&r| self.zone(r));
        let r = on.map_or(p, |r| self.point(r));
        let d = self.donors(c).first().map_or(p, |&d| self.point(d));
        math::normalize(math::add(
            math::scale(p, 0.5),
            math::add(math::scale(r, 0.25), math::scale(d, 0.25)),
        ))
    }

    /// Nearest point of coarse line `li` to `p`, if within the connector radius.
    fn connector(&self, li: u32, p: Vec3) -> Option<Vec3> {
        let r2 = self.connect_r * self.connect_r;
        self.segs
            .iter()
            .filter(|s| s.0 == li)
            .map(|&(_, a, b)| seg_dist2(p, a, b))
            .filter(|s| s.0 <= r2)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|s| math::normalize(s.1))
    }
}

/// River lines of XYZ tile `(z, x, y)`.
///
/// With `detail = Some((level params, solved patches, channel area km²))` the detail network
/// (channels: blended drainage area ≥ the threshold, see [`min_area_km2`]) is traced inside the
/// detail zone. Returns the features and the patches that were missing. When one of them lies
/// under the tile, the features are its plain coarse network; otherwise only the parts of lines
/// that come from the missing patches beside the tile are left out.
pub fn tile_rivers(
    world: &World,
    detail: Option<(&DetailParams, &PatchSet, f64)>,
    coarse: &CoarseRivers,
    z: u8,
    x: u32,
    y: u32,
) -> (Vec<RiverFeature>, BTreeMap<PatchId, Vec3>) {
    grid_tile_rivers(world, detail, coarse, TileGrid::Globe, z, x, y)
}

/// [`tile_rivers`] for a tile of any grid.
pub fn grid_tile_rivers(
    world: &World,
    detail: Option<(&DetailParams, &PatchSet, f64)>,
    coarse: &CoarseRivers,
    tiles: TileGrid,
    z: u8,
    x: u32,
    y: u32,
) -> (Vec<RiverFeature>, BTreeMap<PatchId, Vec3>) {
    if !tiles.row_in_world(y, z) {
        return (Vec::new(), BTreeMap::new());
    }
    let b = Bounds::new(tiles, z, x, y);
    let (cap_c, cap_r) = b.cap();
    let spacing = world.mesh.spacing;
    let match_r = MATCH_SPACINGS * spacing;
    let way = detail.map_or(0.0, |(prm, ..)| {
        f64::from(way_cells(prm)) * prm.res_km / world.radius_km()
    });
    let near: Vec<u32> = coarse
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| math::angle(l.centre, cap_c) <= l.radius + cap_r + match_r + way + 0.01)
        .map(|(i, _)| i as u32)
        .collect();
    let Some((prm, set, amin)) = detail else {
        return (
            coarse_features(coarse, &near, &b, None, None),
            BTreeMap::new(),
        );
    };
    let grid = CubeGrid::new(world.radius_km(), prm.res_km);
    // Trunks: drawn along their planform whatever the patches (it does not depend on them).
    let px_m = vector_pixel_m(world.radius_km(), z);
    let trunk_feats = trunk_features(coarse, &b, px_m);
    let fallback = |missing: BTreeMap<PatchId, Vec3>| {
        let mut v = trunk_feats.clone();
        v.extend(coarse_features(
            coarse,
            &near,
            &b,
            None,
            Some(0.5 * spacing),
        ));
        (v, missing)
    };
    let owners = coarse.trunks.as_ref().map_or_else(HashMap::new, |t| {
        let way = f64::from(way_cells(prm)) * grid.delta;
        build_owners(t, &grid, cap_c, cap_r + way, prm.res_km * 1000.0)
    });
    let segs: Vec<(u32, Vec3, Vec3)> = near
        .iter()
        .flat_map(|&li| {
            let pts = &coarse.lines[li as usize].pts;
            pts.windows(2).map(move |w| (li, w[0], w[1]))
        })
        .collect();
    let mut f = Field {
        world,
        grid,
        prm,
        set,
        coarse,
        segs,
        amin,
        match_r,
        connect_r: CONNECT_SPACINGS * spacing,
        hint: None,
        zone: HashMap::new(),
        area: HashMap::new(),
        recv: HashMap::new(),
        donors: HashMap::new(),
        group: HashMap::new(),
        missing: BTreeMap::new(),
        owners,
        px_m,
    };
    let cells = tile_cells(&grid, &b);
    // Channel cells of the tile.
    let mut chan: Vec<Cell> = Vec::new();
    for &c in &cells {
        if f.channel(c) {
            chan.push(c);
        }
    }
    let any_zone = cells
        .iter()
        .any(|c| f.zone.get(c).copied().unwrap_or(false));
    if !f.missing.is_empty() {
        let missing = std::mem::take(&mut f.missing);
        return fallback(missing);
    }
    let in_tile: HashSet<Cell> = chan.iter().copied().collect();
    let mut out = Vec::new();
    // Segments entering the tile from outside, and heads (cells with != 1 same-group donor
    // in the tile).
    let mut head: HashSet<Cell> = HashSet::new();
    for &c in &chan {
        let g = f.group(c);
        let mut same = 0;
        for d in f.donors(c) {
            if in_tile.contains(&d) {
                if f.group(d).0 == g.0 && f.group(d).1 == g.1 {
                    same += 1;
                }
            } else {
                let gd = f.group(d);
                let (vd, vc) = (f.vertex(d), f.vertex(c));
                out.push(feature(&b, &[vd, vc], gd, true));
            }
        }
        if same != 1 {
            head.insert(c);
        }
    }
    for &c in &chan {
        if !head.contains(&c) {
            continue;
        }
        let g = f.group(c);
        let mut pts = vec![f.vertex(c)];
        let mut cur = c;
        loop {
            match f.recv(cur) {
                Some(r) if f.owned(r) => {
                    // Joins a trunk: end on its drawn channel.
                    pts.push(f.snap(r));
                    break;
                }
                Some(r) if f.channel(r) => {
                    pts.push(f.vertex(r));
                    let gr = f.group(r);
                    if !in_tile.contains(&r) || gr.0 != g.0 || gr.1 != g.1 || head.contains(&r) {
                        break;
                    }
                    cur = r;
                }
                // Goes on in the next patch (see below).
                Some(r) if f.zone(r) => break,
                outlet => {
                    // Local outlet: the zone ends (or a lake / the sea). The trunk itself
                    // (not a tributary that merely matched it) joins its coarse polyline.
                    if let Some(li) = g.1
                        && f64::from(f.group(cur).2)
                            >= CONNECT_SHARE * f64::from(coarse.lines[li as usize].discharge)
                        && let Some(q) = f.connector(li, f.point(cur))
                    {
                        pts.push(q);
                    } else if let Some(r) = outlet.filter(|&r| f.open_water(r)) {
                        pts.push(f.point(r));
                    }
                    break;
                }
            }
        }
        if pts.len() >= 2 {
            let gl = f.group(cur);
            out.push(feature(&b, &pts, (g.0, g.1, gl.2.max(g.2)), true));
        }
    }
    for c in border_cells(&f.grid, prm, &b) {
        let Some(way) = f.crossing(c) else {
            continue;
        };
        let group = f.group(c);
        let here = |k: usize| in_tile_cell(&b, &f.grid, way[k].0);
        let mut run: Vec<Vec3> = Vec::new();
        for k in 1..way.len() {
            if here(k - 1) || here(k) {
                if run.is_empty() {
                    run.push(way[k - 1].1);
                }
                run.push(way[k].1);
            } else if !run.is_empty() {
                out.push(feature(&b, &run, group, true));
                run.clear();
            }
        }
        if !run.is_empty() {
            out.push(feature(&b, &run, group, true));
        }
    }
    // Coarse network outside the zone.
    let mut hint = None;
    let mut zone_at = |p: Vec3| in_zone(world, p, &mut hint);
    let mask: Option<&mut dyn FnMut(Vec3) -> bool> =
        if any_zone { Some(&mut zone_at) } else { None };
    out.extend(trunk_feats);
    out.extend(coarse_features(
        coarse,
        &near,
        &b,
        mask,
        Some(0.5 * spacing),
    ));
    (out, f.missing)
}

/// Ground size (m) of one pixel of a 512-px vector tile at zoom `z` (equator).
pub fn vector_pixel_m(radius_km: f64, z: u8) -> f64 {
    2.0 * math::PI * radius_km * 1000.0 / (512.0 * f64::from(1u32 << z.min(30)))
}

/// Trunk rivers of a tile along their planform (main channel and braid threads), clipped
/// to the tile with a margin. Vertices are fixed per piece and zoom, so lines continue
/// exactly across tiles.
fn trunk_features(coarse: &CoarseRivers, b: &Bounds, px_m: f64) -> Vec<RiverFeature> {
    let Some(t) = coarse.trunks.as_ref() else {
        return Vec::new();
    };
    let (cc, cr) = b.cap();
    let mut out = Vec::new();
    for pi in t.near(cc, cr, 0.0) {
        let pi = pi as usize;
        let nd = &t.nodes[t.pieces[pi].n1 as usize];
        let li = coarse.piece_line.get(pi).copied().unwrap_or(NONE);
        let order = if li != NONE {
            coarse.lines[li as usize].order
        } else {
            coarse.order_for(nd.q)
        };
        let river = (li != NONE).then_some(li);
        let (main, braids) = t.polylines(pi, px_m);
        let mut emit = |pts: &[Vec3], order: u8| {
            let mut run: Vec<Vec3> = Vec::new();
            for &p in pts {
                if b.contains_loose(b.lonlat(p), 0.08) {
                    run.push(p);
                } else {
                    if run.len() >= 2 {
                        out.push(feature(b, &run, (order, river, nd.q as f32), true));
                    }
                    run.clear();
                }
            }
            if run.len() >= 2 {
                out.push(feature(b, &run, (order, river, nd.q as f32), true));
            }
        };
        emit(&main, order);
        for br in &braids {
            emit(br, order.saturating_sub(1).max(1));
        }
    }
    out
}

/// Canonical cell of `(face, i, j)`, which may lie past the face's edge.
fn canon(grid: &CubeGrid, f: u8, i: i64, j: i64) -> Cell {
    let n = i64::from(grid.n);
    if (0..n).contains(&i) && (0..n).contains(&j) {
        return (f, i as u32, j as u32);
    }
    grid.cell_of(grid.point(f, i as f64 + 0.5, j as f64 + 0.5))
}

/// For every grid cell within 2 cells of a trunk axis near the tile: the nearest axis sample
/// `(piece, arc fraction, distance m)`. Samples are fixed per piece and level, so the owner of
/// a cell does not depend on the tile.
fn build_owners(
    t: &Trunks,
    grid: &CubeGrid,
    cap_c: Vec3,
    cap_r: f64,
    res_m: f64,
) -> HashMap<Cell, (u32, f64, f64)> {
    let r_m = t.radius_m();
    let reach = 2.0 * res_m;
    let margin = 3.0 * res_m / r_m;
    let mut own: HashMap<Cell, (u32, f64, f64)> = HashMap::new();
    for pi in t.near(cap_c, cap_r, margin) {
        let p = &t.pieces[pi as usize];
        let steps = ((p.len_m / (0.5 * res_m)).ceil() as usize).max(2);
        for k in 0..=steps {
            let s = k as f64 / steps as f64;
            let q = t.axis(pi as usize, s);
            if math::angle(q, cap_c) > cap_r + margin {
                continue;
            }
            let (f, i, j) = grid.cell_of(q);
            for dj in -2..=2i64 {
                for di in -2..=2i64 {
                    let c = canon(grid, f, i64::from(i) + di, i64::from(j) + dj);
                    let pc = grid.point(c.0, f64::from(c.1) + 0.5, f64::from(c.2) + 0.5);
                    let d = math::angle(pc, q) * r_m;
                    if d > reach {
                        continue;
                    }
                    let better = own
                        .get(&c)
                        .is_none_or(|&(bp, bs, bd)| (d, pi, s) < (bd, bp, bs));
                    if better {
                        own.insert(c, (pi, s, d));
                    }
                }
            }
        }
    }
    own
}

fn feature(b: &Bounds, pts: &[Vec3], g: (u8, Option<u32>, f32), detail: bool) -> RiverFeature {
    let mut ll: Vec<[f64; 2]> = Vec::with_capacity(pts.len());
    for &p in pts {
        let mut v = b.lonlat(p);
        if let Some(prev) = ll.last() {
            v[0] += 360.0 * ((prev[0] - v[0]) / 360.0).round();
        }
        ll.push(v);
    }
    RiverFeature {
        lonlat: ll,
        order: g.0,
        detail,
        river: g.1,
        discharge: g.2,
    }
}

fn in_tile_cell(b: &Bounds, grid: &CubeGrid, c: Cell) -> bool {
    b.contains(grid.point(c.0, f64::from(c.1) + 0.5, f64::from(c.2) + 0.5))
}

/// Most cells a line goes on over from one patch into the next (see `Field::crossing`): half of
/// them where the two are blended, on one side of their border.
fn way_cells(prm: &DetailParams) -> u32 {
    prm.blend
}

/// Cells at the edge of their patch's core from which a channel can go on into the tile.
fn border_cells(grid: &CubeGrid, prm: &DetailParams, b: &Bounds) -> Vec<Cell> {
    let reach = (f64::from(way_cells(prm)) * grid.delta).to_degrees();
    let lat_far = b.lat_s.abs().max(b.lat_n.abs()).min(89.0);
    let lon_reach = reach / math::cos(lat_far.to_radians());
    let around = Bounds {
        lon0: b.lon0 - lon_reach,
        lon1: b.lon1 + lon_reach,
        lat_s: b.lat_s - reach,
        lat_n: b.lat_n + reach,
        lon_c: b.lon_c,
    };
    let edge = |k: u32| {
        k.is_multiple_of(prm.patch) || (k + 1).is_multiple_of(prm.patch) || k + 1 == grid.n
    };
    cells_where(grid, &around, |i, j| edge(i) || edge(j))
}

/// Cells (canonical) whose centres lie in the tile, sorted.
fn tile_cells(grid: &CubeGrid, b: &Bounds) -> Vec<Cell> {
    cells_where(grid, b, |_, _| true)
}

/// Cells `(i, j)` that `wanted` picks, with their centers in the bounds.
fn cells_where(grid: &CubeGrid, b: &Bounds, wanted: impl Fn(u32, u32) -> bool) -> Vec<Cell> {
    let k = 9;
    let mut pts = Vec::with_capacity(k * k);
    for j in 0..k {
        let lat = b.lat_s + (b.lat_n - b.lat_s) * j as f64 / (k - 1) as f64;
        for i in 0..k {
            let lon = b.lon0 + (b.lon1 - b.lon0) * i as f64 / (k - 1) as f64;
            pts.push(math::from_lat_lon(lat, lon));
        }
    }
    let n = i64::from(grid.n);
    let mut out = Vec::new();
    for f in 0..6u8 {
        let cs: Vec<(f64, f64)> = pts.iter().filter_map(|&p| grid.coords(f, p)).collect();
        if cs.is_empty() {
            continue;
        }
        let x0 = cs.iter().map(|c| c.0).fold(f64::INFINITY, f64::min);
        let x1 = cs.iter().map(|c| c.0).fold(f64::NEG_INFINITY, f64::max);
        let y0 = cs.iter().map(|c| c.1).fold(f64::INFINITY, f64::min);
        let y1 = cs.iter().map(|c| c.1).fold(f64::NEG_INFINITY, f64::max);
        let (i0, i1) = (
            (x0.floor() as i64 - 1).max(0),
            (x1.ceil() as i64 + 1).min(n),
        );
        let (j0, j1) = (
            (y0.floor() as i64 - 1).max(0),
            (y1.ceil() as i64 + 1).min(n),
        );
        for j in j0..j1 {
            for i in i0..i1 {
                if !wanted(i as u32, j as u32) {
                    continue;
                }
                let p = grid.point(f, i as f64 + 0.5, j as f64 + 0.5);
                if b.contains(p) {
                    out.push((f, i as u32, j as u32));
                }
            }
        }
    }
    out.sort_unstable();
    out
}

/// Coarse polylines near the tile, densified and clipped to the tile (with a margin). With a
/// `zone` mask, only the parts outside the detail zone are kept.
fn coarse_features(
    coarse: &CoarseRivers,
    near: &[u32],
    b: &Bounds,
    mut zone: Option<&mut dyn FnMut(Vec3) -> bool>,
    hide_trunks: Option<f64>,
) -> Vec<RiverFeature> {
    // Densify to ~1/48 of the tile so the zone mask and the clip are smooth.
    let (_, cap_r) = b.cap();
    let step = (2.0 * cap_r / 48.0).max(1e-6);
    let mut out = Vec::new();
    for &li in near {
        let line = &coarse.lines[li as usize];
        let mut dense: Vec<Vec3> = Vec::new();
        for w in line.pts.windows(2) {
            let n = (math::angle(w[0], w[1]) / step).ceil().max(1.0) as usize;
            for s in 0..n {
                let t = s as f64 / n as f64;
                dense.push(math::normalize(math::add(
                    math::scale(w[0], 1.0 - t),
                    math::scale(w[1], t),
                )));
            }
        }
        if let Some(&last) = line.pts.last() {
            dense.push(last);
        }
        let mut run: Vec<Vec3> = Vec::new();
        let flush = |run: &mut Vec<Vec3>, out: &mut Vec<RiverFeature>| {
            if run.len() >= 2 {
                out.push(feature(
                    b,
                    run,
                    (line.order, Some(li), line.discharge),
                    false,
                ));
            }
            run.clear();
        };
        for &p in &dense {
            let keep = b.contains_loose(b.lonlat(p), 0.08)
                && !zone.as_mut().is_some_and(|z| (*z)(p))
                && !hide_trunks.is_some_and(|r| coarse.trunk_covers(li, p, r));
            if keep {
                run.push(p);
            } else {
                flush(&mut run, &mut out);
            }
        }
        flush(&mut run, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_threshold_halves_per_zoom() {
        assert_eq!(min_area_km2(6, 4.0), 2400.0);
        assert_eq!(min_area_km2(7, 4.0), 1200.0);
        assert_eq!(min_area_km2(16, 1.0), 6.0);
    }

    #[test]
    fn rivers_follow_the_eroded_surface_on_level_high_ground() {
        for (height, eroded) in [(3500.0, true), (600.0, false)] {
            let config = crate::config::WorldConfig {
                quality: crate::config::Quality::Draft,
                ..Default::default()
            };
            let mesh = crate::terrain::build_mesh(&config);
            let heights = vec![height; mesh.len()];
            let world = World::new(config, std::sync::Arc::new(mesh), heights);
            let place = world.mesh.points[1000];
            assert_eq!(in_zone(&world, place, &mut None), eroded, "at {height} m");
        }
    }

    /// River tiles depend only on the solved patches, not on the order they were solved in,
    /// and lines are continuous across tile edges.
    #[test]
    fn tiles_independent_of_request_order() {
        use crate::config::{Quality, WorldConfig};
        use crate::detail::{Cascade, CascadeCache, GeoBox, ensure_cascade};
        let cfg = WorldConfig {
            seed: "detail".into(),
            quality: Quality::Draft,
            ..Default::default()
        };
        let world = crate::terrain::noise_world(&cfg);
        let mut cascade = Cascade::with_top(40.0, 160.0);
        for (k, l) in cascade.levels.iter_mut().enumerate() {
            (l.patch, l.margin, l.blend) = if k == 0 { (24, 8, 6) } else { (32, 10, 8) };
            l.solver.iterations = 8;
        }
        let prm = *cascade.finest();
        let coarse = CoarseRivers::new(&world);
        let tiles = [(5u8, 19u32, 13u32), (5, 20, 13)];
        let pts = |bx: GeoBox| -> Vec<Vec3> {
            let (w, h) = bx.raster(40.0, world.radius_km());
            (0..w * h).map(|i| bx.pixel(w, h, i % w, i / w)).collect()
        };
        let run = |first: GeoBox| {
            let mut cache = CascadeCache::default();
            ensure_cascade(&world, &cascade, 1, &pts(first), &mut cache);
            tiles
                .iter()
                .map(|&(z, x, y)| {
                    loop {
                        let (f, miss) = tile_rivers(
                            &world,
                            Some((&prm, &cache.sets[1], 1e4)),
                            &coarse,
                            z,
                            x,
                            y,
                        );
                        if miss.is_empty() {
                            break f;
                        }
                        let mp: Vec<Vec3> = miss.values().copied().collect();
                        ensure_cascade(&world, &cascade, 1, &mp, &mut cache);
                    }
                })
                .collect::<Vec<_>>()
        };
        let a = run(GeoBox {
            lat_min: 15.0,
            lat_max: 35.0,
            lon_min: 30.0,
            lon_max: 50.0,
        });
        let b = run(GeoBox {
            lat_min: 25.0,
            lat_max: 45.0,
            lon_min: 45.0,
            lon_max: 65.0,
        });
        assert_eq!(a, b);
        let detail: Vec<&RiverFeature> = a.iter().flatten().filter(|f| f.detail).collect();
        assert!(!detail.is_empty(), "no detail rivers traced");
        // Continuity: a line of the left tile ending past its east edge continues from the
        // same point in the right tile.
        let east = tile::tile_x_to_lon(20.0, 5);
        let crossing: Vec<[f64; 2]> = a[0]
            .iter()
            .filter(|f| f.detail)
            .filter_map(|f| f.lonlat.last().copied())
            .filter(|p| p[0] >= east)
            .collect();
        for p in crossing {
            assert!(
                a[1].iter().any(|f| f.lonlat.iter().any(|q| q == &p)),
                "line end {p:?} not continued in the next tile"
            );
        }
    }

    /// Where the cores of patches meet, each channel goes on into the next patch: lines end at
    /// other lines, at the water, or where the rivers of the detail end.
    #[test]
    fn channels_go_on_across_patches() {
        use crate::config::{Quality, WorldConfig};
        use crate::detail::{Cascade, CascadeCache, ensure_cascade};
        let world = crate::terrain::noise_world(&WorldConfig {
            seed: "detail".into(),
            quality: Quality::Draft,
            ..Default::default()
        });
        let mut cascade = Cascade::with_top(20.0, 80.0);
        for (k, l) in cascade.levels.iter_mut().enumerate() {
            (l.patch, l.margin, l.blend) = if k == 0 { (24, 8, 6) } else { (32, 24, 32) };
            l.solver.iterations = 8;
        }
        let prm = *cascade.finest();
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let coarse = CoarseRivers::new(&world);
        let mut cache = CascadeCache::default();
        let (mut joined, mut lost) = (0, Vec::new());
        for (x, y) in (11..15).flat_map(|y| (0..32).map(move |x| (x, y))) {
            let bounds = Bounds::new(TileGrid::Globe, 5, x, y);
            let features = loop {
                let empty = PatchSet::new();
                let set = cache.sets.get(1).unwrap_or(&empty);
                let detail = Some((&prm, set, 1e4));
                let (features, missing) = tile_rivers(&world, detail, &coarse, 5, x, y);
                if missing.is_empty() {
                    break features;
                }
                let points: Vec<Vec3> = missing.values().copied().collect();
                ensure_cascade(&world, &cascade, 1, &points, &mut cache);
            };
            let lines: Vec<_> = features.iter().filter(|f| f.detail).collect();
            for (k, line) in lines.iter().enumerate() {
                let end = line.lonlat[line.lonlat.len() - 1];
                let p = math::from_lat_lon(end[1], end[0]);
                if !bounds.contains(p) {
                    continue;
                }
                let others = lines.iter().enumerate().filter(|&(other, _)| other != k);
                if others
                    .into_iter()
                    .any(|(_, other)| other.lonlat.contains(&end))
                {
                    joined += 1;
                    continue;
                }
                let (face, i, j) = grid.cell_of(p);
                let id = PatchId {
                    face,
                    pi: i / prm.patch,
                    pj: j / prm.patch,
                };
                let patch = &cache.sets[1][&id];
                let at = |x: u32, x0: i64| (i64::from(x) - x0) as usize;
                let k = at(j, patch.j0) * patch.nx + at(i, patch.i0);
                let next = solver::OFFS.get(usize::from(patch.dir[k])).map(|&(x, y)| {
                    let (x, y) = (i64::from(i) + x as i64, j as i64 + y as i64);
                    grid.point(face, x as f64 + 0.5, y as f64 + 0.5)
                });
                if next.is_some_and(|next| in_zone(&world, next, &mut None)) {
                    lost.push(end);
                }
            }
        }
        assert!(joined > 500, "{joined}");
        assert!(
            lost.len() * 100 <= joined,
            "{} of {joined}: {lost:?}",
            lost.len()
        );
    }

    /// A noise world with the given cascade, its solved patches, and the river tiles drawn from
    /// them.
    struct Drawn {
        world: World,
        cascade: crate::detail::Cascade,
        cache: crate::detail::CascadeCache,
        coarse: CoarseRivers,
    }

    impl Drawn {
        fn new() -> Self {
            use crate::config::{Quality, WorldConfig};
            let world = crate::terrain::noise_world(&WorldConfig {
                seed: "detail".into(),
                quality: Quality::Draft,
                ..Default::default()
            });
            let mut cascade = crate::detail::Cascade::with_top(20.0, 80.0);
            for (k, l) in cascade.levels.iter_mut().enumerate() {
                (l.patch, l.margin, l.blend) = if k == 0 { (24, 8, 6) } else { (32, 24, 32) };
                l.solver.iterations = 8;
            }
            let coarse = CoarseRivers::new(&world);
            let cache = crate::detail::CascadeCache::default();
            Self {
                world,
                cascade,
                cache,
                coarse,
            }
        }

        fn once(&self, z: u8, x: u32, y: u32) -> (Vec<RiverFeature>, BTreeMap<PatchId, Vec3>) {
            let empty = PatchSet::new();
            let set = self.cache.sets.get(1).unwrap_or(&empty);
            let detail = Some((self.cascade.finest(), set, 1e4));
            tile_rivers(&self.world, detail, &self.coarse, z, x, y)
        }

        fn solve(&mut self, missing: &BTreeMap<PatchId, Vec3>) {
            let points: Vec<Vec3> = missing.values().copied().collect();
            let cache = &mut self.cache;
            crate::detail::ensure_cascade(&self.world, &self.cascade, 1, &points, cache);
        }

        fn tile(&mut self, z: u8, x: u32, y: u32) -> Vec<RiverFeature> {
            loop {
                let (features, missing) = self.once(z, x, y);
                if missing.is_empty() {
                    return features;
                }
                self.solve(&missing);
            }
        }
    }

    /// The parts of the detail lines of a tile, each from one vertex to the next.
    fn parts(features: &[RiverFeature]) -> Vec<[[f64; 2]; 2]> {
        let lines = features.iter().filter(|f| f.detail);
        lines
            .flat_map(|f| f.lonlat.windows(2).map(|w| [w[0], w[1]]))
            .collect()
    }

    /// Two tiles side by side both draw each part of a line that crosses their shared edge, as
    /// does the tile of the next zoom out that holds them.
    #[test]
    fn tiles_agree_on_their_shared_edges() {
        let mut drawn = Drawn::new();
        let key = |p: [f64; 2]| p.map(|v| (v * 1e7).round() as i64);
        let mut crossing = 0;
        for (x, y) in (5..8).flat_map(|y| (0..16).map(move |x| (x, y))) {
            let parent = parts(&drawn.tile(4, x, y));
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, y) = (2 * x + dx, 2 * y + dy);
                let bounds = Bounds::new(TileGrid::Globe, 5, x, y);
                let inner = f64::to_degrees(20.0 / drawn.world.radius_km());
                let inside = |p: [f64; 2]| {
                    let wide = inner / math::cos(p[1].to_radians());
                    let lon = (bounds.lon0 + wide..bounds.lon1 - wide).contains(&p[0]);
                    lon && (bounds.lat_s + inner..bounds.lat_n - inner).contains(&p[1])
                };
                let own = parts(&drawn.tile(5, x, y));
                let own: HashSet<_> = own.iter().map(|part| part.map(key)).collect();
                for part in &parent {
                    let ends = part.map(inside);
                    if ends[0] || ends[1] {
                        crossing += usize::from(ends[0] != ends[1]);
                        assert!(own.contains(&part.map(key)), "{part:?} in 5/{x}/{y}");
                    }
                }
            }
        }
        assert!(crossing > 50, "{crossing}");
    }

    /// A tile draws its rivers once the patches under it are solved, and does not wait for those
    /// beside it.
    #[test]
    fn tiles_show_their_rivers_before_the_patches_beside_them() {
        let mut drawn = Drawn::new();
        let (mut tiles, mut early) = (0, 0);
        for x in 0..32 {
            let mut before = None;
            let whole = loop {
                let (features, missing) = drawn.once(5, x, 12);
                if missing.is_empty() {
                    break parts(&features);
                }
                if features.iter().any(|f| f.detail) {
                    before = Some(parts(&features));
                }
                drawn.solve(&missing);
            };
            if let Some(before) = before {
                tiles += 1;
                early += usize::from(before.len() * 2 > whole.len());
            }
        }
        assert!(tiles > 3 && early == tiles, "{early} of {tiles}");
    }

    /// Cells of a face that the detail lines pass, with `iced` mesh cells under ice, for a river
    /// of patch `(2, 3)` that reaches its border at cell (95, 110). Its own patch takes it on
    /// diagonally for eight cells and then south for good. The next patch takes water north near
    /// the border, and east to a large river behind. A brook of that patch lies beside the way.
    fn river_over_a_border(iced: Option<(u32, u32)>) -> (World, HashSet<(u32, u32)>) {
        use crate::config::{Quality, WorldConfig};
        use crate::detail::{Areas, Cascade, Patch};
        let mut world = crate::terrain::noise_world(&WorldConfig {
            seed: "border".into(),
            quality: Quality::Draft,
            ..Default::default()
        });
        for (c, e) in world.elevation.iter_mut().enumerate() {
            *e = 2000.0 + 3000.0 * crate::rng::to_unit(crate::rng::mix64(c as u64)) as f32;
        }
        world.elevation_changed();
        let mut prm = *Cascade::with_top(40.0, 40.0).finest();
        (prm.patch, prm.margin, prm.blend) = (32, 16, 16);
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        let point = |(i, j): (u32, u32)| grid.point(0, f64::from(i) + 0.5, f64::from(j) + 0.5);
        let cells = world.mesh.len();
        let mut hydro = crate::hydro::Hydrology {
            lake: vec![0; cells],
            under_ice: vec![false; cells],
            ..Default::default()
        };
        if let Some(c) = iced {
            hydro.under_ice[world.mesh.nearest(world.coast_warp(point(c)), None) as usize] = true;
        }
        let way = |east: isize, south: isize| {
            solver::OFFS
                .iter()
                .position(|&o| o == (east, south))
                .unwrap() as u8
        };
        let cell = |id: PatchId, i: i64, j: i64| match (id.pi, id.pj) {
            (2, 3) if i < 95 && j == 110 => (100.0, way(1, 0)),
            (2, 3) if (95..103).contains(&i) && j == i + 15 => (100.0, way(1, 1)),
            (2, 3) => (0.0, way(0, 1)),
            (3, 3) if i == 108 && j == 125 => (200.0, solver::NO_DIR),
            (3, 3) if i == 108 && (112..125).contains(&j) => (200.0, way(0, 1)),
            (3, 3) if (i, j) == (100, 114) => (12.0, solver::NO_DIR),
            (3, 3) if i >= 103 => (0.0, way(1, 0)),
            (3, 3) => (0.0, way(0, -1)),
            _ => (0.0, solver::NO_DIR),
        };
        let side = grid.patches_per_side(prm.patch);
        let ids = (0..6).flat_map(|face| {
            (0..side).flat_map(move |pj| (0..side).map(move |pi| PatchId { face, pi, pj }))
        });
        let patch = |id: PatchId| {
            let (i0, j0) = (i64::from(id.pi) * 32 - 16, i64::from(id.pj) * 32 - 16);
            let (nx, ny) = (96, 96);
            let solved = (0..ny as i64).flat_map(|y| (0..nx as i64).map(move |x| (x, y)));
            let solved = solved.map(|(x, y)| {
                if id.face == 0 {
                    cell(id, i0 + x, j0 + y)
                } else {
                    (0.0, solver::NO_DIR)
                }
            });
            let (areas, dir) = solved.unzip();
            Patch {
                id,
                i0,
                j0,
                nx,
                ny,
                height: vec![1000.0; nx * ny],
                areas: Areas::new(areas, None),
                dir,
                stats: Default::default(),
            }
        };
        let set: PatchSet = ids.map(|id| (id, Arc::new(patch(id)))).collect();
        let row = 110.5 - 0.3 * world.mesh.spacing / grid.delta;
        let pts = vec![grid.point(0, 84.5, row), grid.point(0, 95.5, row)];
        let centre = math::normalize(math::add(pts[0], pts[1]));
        let coarse = CoarseRivers {
            lines: vec![CoarseLine {
                radius: math::angle(pts[0], centre),
                pts,
                order: 1,
                discharge: (100.0 * Q_PER_KM2) as f32,
                centre,
            }],
            order_q: vec![0.0],
            trunks: None,
            piece_line: Vec::new(),
            line_pieces: Vec::new(),
        };
        world.hydro = Some(hydro);
        let mut passed = HashSet::new();
        for (x, y) in (0..16).flat_map(|y| (0..16).map(move |x| (x, y))) {
            let detail = Some((&prm, &set, 10.0));
            let (features, missing) = tile_rivers(&world, detail, &coarse, 4, x, y);
            assert!(missing.is_empty());
            let lines = features.iter().filter(|f| f.detail);
            passed.extend(lines.flat_map(|f| &f.lonlat).map(|p| {
                let (face, i, j) = grid.cell_of(math::from_lat_lon(p[1], p[0]));
                assert_eq!(face, 0);
                (i, j)
            }));
        }
        (world, passed)
    }

    /// Over a border a river follows its own patch first and then the next one, past a brook, to
    /// a river of its size. It has no other line from the border.
    #[test]
    fn rivers_cross_borders_to_a_river_of_their_size() {
        let (_, passed) = river_over_a_border(None);
        let row = (64..=95).map(|i| (i, 110));
        let own = (96..=103).map(|i| (i, i + 15));
        let next = (104..=106).map(|i| (i, 118));
        let large = (112..=125).map(|j| (108, j));
        let expected: HashSet<_> = row.chain(own).chain(next).chain(large).collect();
        let mut wrong: Vec<_> = passed.symmetric_difference(&expected).collect();
        wrong.sort_unstable();
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    /// The way over a border ends where the ice begins.
    #[test]
    fn rivers_cross_borders_up_to_the_ice_only() {
        let (world, passed) = river_over_a_border(Some((102, 117)));
        let grid = CubeGrid::new(world.radius_km(), 40.0);
        let hydro = world.hydro.as_ref().unwrap();
        assert!(passed.contains(&(96, 111)));
        for (i, j) in passed {
            let p = grid.point(0, f64::from(i) + 0.5, f64::from(j) + 0.5);
            let c = world.mesh.nearest(world.coast_warp(p), None) as usize;
            assert!(!hydro.is_under_ice(c), "cell {i}, {j}");
        }
    }

    /// Near ice a patch keeps its areas in two bytes a cell, where neighbors along a large river
    /// often share one value. Its lines are the same as from the full areas.
    #[test]
    fn packed_areas_draw_the_same_lines() {
        use crate::config::{Quality, WorldConfig};
        use crate::detail::{Areas, Cascade, CascadeCache, Patch, ensure_cascade};
        let mut world = crate::terrain::noise_world(&WorldConfig {
            seed: "detail".into(),
            quality: Quality::Draft,
            ..Default::default()
        });
        crate::hydro::simulate(&mut world, &crate::progress::Ctx::silent()).unwrap();
        let mut cascade = Cascade::with_top(2.0, 8.0);
        for (k, l) in cascade.levels.iter_mut().enumerate() {
            (l.patch, l.margin, l.blend) = if k == 0 { (48, 16, 12) } else { (64, 32, 32) };
            (l.solver.iterations, l.rivers_first) = (8, false);
        }
        let prm = *cascade.finest();
        let mut coarse = CoarseRivers::new(&world);
        coarse.trunks = None;
        let mut cache = CascadeCache::default();
        let cell = prm.res_km / world.radius_km();
        let hydro = world.hydro.as_ref().unwrap();
        let inland = |&c: &usize| {
            let high = in_zone(&world, world.mesh.points[c], &mut None);
            world.is_land(c) && hydro.lake[c] == 0 && high
        };
        let mut rivers: Vec<usize> = (0..world.mesh.len()).filter(inland).collect();
        rivers.sort_by(|&a, &b| hydro.discharge[b].total_cmp(&hydro.discharge[a]));
        let tiles: Vec<(u32, u32)> = rivers[..3]
            .iter()
            .map(|&c| {
                let (lat, lon) = math::to_lat_lon(world.mesh.points[c]);
                let y = math::ln(math::tan((45.0 + lat / 2.0).to_radians())) / math::PI;
                let place = |share: f64| (256.0 * share) as u32;
                (place((lon + 180.0) / 360.0), place((1.0 - y) / 2.0))
            })
            .collect();
        let mut drawn = |packed: bool| {
            let (mut lines, mut points, mut straight) = (0, 0, 0);
            for &(x, y) in &tiles {
                let features = loop {
                    let empty = PatchSet::new();
                    let solved = cache.sets.get(1).unwrap_or(&empty);
                    let pack = |patch: &Patch| {
                        let areas: Vec<f32> = (0..patch.height.len())
                            .map(|k| patch.areas.water(k))
                            .collect();
                        let areas = Areas::new(areas.clone(), packed.then_some(areas));
                        Arc::new(Patch {
                            areas,
                            ..patch.clone()
                        })
                    };
                    let set: PatchSet = solved.iter().map(|(&id, p)| (id, pack(p))).collect();
                    let detail = Some((&prm, &set, 500.0));
                    let (features, missing) = tile_rivers(&world, detail, &coarse, 8, x, y);
                    if missing.is_empty() {
                        break features;
                    }
                    let places: Vec<Vec3> = missing.values().copied().collect();
                    ensure_cascade(&world, &cascade, 1, &places, &mut cache);
                };
                for line in features.iter().filter(|line| line.detail) {
                    lines += 1;
                    points += line.lonlat.len();
                    let at = |p: &[f64; 2]| math::from_lat_lon(p[1], p[0]);
                    let far = |w: &&[[f64; 2]]| math::angle(at(&w[0]), at(&w[1])) > 4.0 * cell;
                    straight += line.lonlat.windows(2).filter(far).count();
                }
            }
            (lines, points, straight)
        };
        let (full, packed) = (drawn(false), drawn(true));
        assert!(full.0 > 20 && full.1 > 200, "{full:?}");
        assert_eq!(full, packed);
    }

    /// The zone of the detail's rivers ends at the shore that the detail gives a lake, halfway to
    /// the next cells, and not at the edge of the lake's cells.
    #[test]
    fn rivers_end_at_the_shore_of_the_detail() {
        use crate::config::{Quality, WorldConfig};
        let mut world = crate::terrain::noise_world(&WorldConfig {
            seed: "trunks".into(),
            quality: Quality::Draft,
            ..Default::default()
        });
        crate::hydro::simulate(&mut world, &crate::progress::Ctx::silent()).unwrap();
        for (c, e) in world.elevation.iter_mut().enumerate() {
            *e = 2000.0 + 3000.0 * crate::rng::to_unit(crate::rng::mix64(c as u64)) as f32;
        }
        world.elevation_changed();
        let hydro = world.hydro.as_ref().unwrap();
        let (mut wet, mut dry) = (0, 0);
        for lake in (0..world.mesh.len()).filter(|&c| hydro.lake[c] != 0) {
            for &beside in world.mesh.neighbors(lake) {
                let (a, b) = (world.mesh.points[lake], world.mesh.points[beside as usize]);
                for f in [0.1, 0.3, 0.4, 0.6, 0.7] {
                    let p = math::add(math::scale(a, 1.0 - f), math::scale(b, f));
                    let p = math::normalize(p);
                    let (t, w, _) = world.mesh.locate(p, None);
                    let shares = (0..3).filter(|&k| hydro.lake[t[k] as usize] != 0);
                    let share: f64 = shares.map(|k| w[k]).sum();
                    assert_eq!(in_lake(&world, p, None), share > 0.5);
                    if share > 0.5 {
                        wet += 1;
                        assert!(!in_zone(&world, p, &mut None));
                    } else {
                        dry += usize::from(in_zone(&world, p, &mut None));
                    }
                }
            }
        }
        assert!(wet > 100 && dry > 100, "{wet} in lakes, {dry} beside them");
    }

    /// Channels stop where the ice begins and start again behind it.
    #[test]
    fn no_channel_is_drawn_on_ice() {
        use crate::config::{Quality, WorldConfig};
        use crate::detail::{Cascade, CascadeCache, ensure_cascade};
        use std::collections::BTreeSet;
        let mut world = crate::terrain::noise_world(&WorldConfig {
            seed: "detail".into(),
            quality: Quality::Draft,
            ..Default::default()
        });
        crate::hydro::simulate(&mut world, &crate::progress::Ctx::silent()).unwrap();
        let mut cascade = Cascade::with_top(40.0, 160.0);
        for (k, l) in cascade.levels.iter_mut().enumerate() {
            (l.patch, l.margin, l.blend) = if k == 0 { (24, 8, 6) } else { (32, 10, 8) };
            l.solver.iterations = 8;
        }
        let prm = *cascade.finest();
        let start = [math::from_lat_lon(25.0, 39.0)];
        let near = 0.3 * world.mesh.spacing;
        let drawn = |world: &World| -> Vec<usize> {
            let coarse = CoarseRivers::new(world);
            let mut cache = CascadeCache::default();
            ensure_cascade(world, &cascade, 1, &start, &mut cache);
            loop {
                let detail = Some((&prm, &cache.sets[1], 2e3));
                let (features, missing) = tile_rivers(world, detail, &coarse, 5, 19, 13);
                if missing.is_empty() {
                    let channels = features.iter().filter(|f| f.detail);
                    let vertices = channels.flat_map(|f| f.lonlat.iter());
                    break vertices
                        .map(|p| world.coast_warp(math::from_lat_lon(p[1], p[0])))
                        .map(|p| (p, world.mesh.nearest(p, None) as usize))
                        .filter(|&(p, c)| math::angle(p, world.mesh.points[c]) < near)
                        .map(|(_, c)| c)
                        .collect();
                }
                let points: Vec<Vec3> = missing.values().copied().collect();
                ensure_cascade(world, &cascade, 1, &points, &mut cache);
            }
        };
        let cells: BTreeSet<usize> = drawn(&world).into_iter().collect();
        assert!(cells.len() > 10);
        for iced in cells {
            let hydro = world.hydro.as_mut().unwrap();
            hydro.under_ice = (0..hydro.lake.len()).map(|c| c == iced).collect();
            let frozen = drawn(&world);
            assert!(!frozen.is_empty() && !frozen.contains(&iced), "cell {iced}");
        }
    }

    #[test]
    fn cells_partition_tiles() {
        // Every cell centre of a region falls in exactly one of four sibling tiles.
        let grid = CubeGrid::new(6371.0, 40.0);
        let parent = tile_cells(&grid, &Bounds::new(TileGrid::Globe, 3, 4, 2));
        let mut kids: Vec<Cell> = Vec::new();
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            kids.extend(tile_cells(
                &grid,
                &Bounds::new(TileGrid::Globe, 4, 8 + dx, 4 + dy),
            ));
        }
        kids.sort_unstable();
        assert!(!parent.is_empty());
        assert_eq!(parent, kids);
    }
}
