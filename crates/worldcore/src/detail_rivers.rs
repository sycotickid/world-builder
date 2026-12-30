//! River lines that follow the detail-eroded valleys (SPEC §7.4, map tiles only).
//!
//! At zooms where map tiles show detail-erosion relief (`crate::detail_view`), the coarse
//! river network (`hydro::river_polylines`, one vertex per ~50 km mesh cell) no longer sits in
//! the carved valleys. This module extracts, per XYZ tile, the channel network of the solved
//! detail patches and stitches it to the coarse network:
//!
//! - **Where detail relief is shown in full** (the "detail zone": the detail-erosion gate
//!   [`crate::render::detail_gate`] at least ½, land, neither lake nor ice) rivers are the
//!   cells of the level's global cube grid whose blended drainage area is at least a zoom-
//!   scaled threshold. Each channel cell flows to the neighbour with the largest drainage area
//!   above its own (area grows strictly downstream, so this never cycles and follows the
//!   valley floors the solver carved; it also tolerates small pits left by smoothing and patch
//!   blending, unlike steepest descent on the blended surface).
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
//! continue exactly across tile edges (the renderer clips each tile). A tile with any missing
//! patch draws the coarse network instead and reports the missing patches, so a tile is
//! either fully detailed or fully coarse.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::detail::trunks::{NONE, Trunks};
use crate::detail::{CubeGrid, DetailParams, PatchId, PatchSet, patches_at, try_sample_area};
use crate::math::{self, Vec3};
use crate::render::detail_gate;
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

/// Whether detail relief is shown in full at `p` (see the module docs).
fn in_zone(world: &World, p: Vec3, hint: &mut Option<u32>) -> bool {
    let (t, w, c) = world.mesh.locate(world.coast_warp(p), *hint);
    *hint = Some(c);
    if let Some(h) = world.hydro.as_ref()
        && (h.lake.get(c as usize).is_some_and(|&l| l != 0) || h.is_under_ice(c as usize))
    {
        return false;
    }
    let interp = |f: &[f32]| -> f64 { (0..3).map(|k| f64::from(f[t[k] as usize]) * w[k]).sum() };
    let base = interp(&world.elevation) as f32;
    detail_gate(base, base, interp(world.relief())) >= 0.5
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

    /// Blended drainage area (0 outside the zone or where a patch is missing).
    fn area(&mut self, c: Cell) -> f32 {
        if let Some(&a) = self.area.get(&c) {
            return a;
        }
        let a = if self.zone(c) {
            let p = self.point(c);
            match try_sample_area(self.world, self.prm, self.set, p) {
                Some((_, a)) => a,
                None => {
                    for id in patches_at(self.world, self.prm, &[p]) {
                        if !self.set.contains_key(&id) {
                            self.missing.entry(id).or_insert(p);
                        }
                    }
                    0.0
                }
            }
        } else {
            0.0
        };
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

    /// Downstream cell: the zone neighbour with the largest area above `c`'s own.
    fn recv(&mut self, c: Cell) -> Option<Cell> {
        if let Some(&r) = self.recv.get(&c) {
            return r;
        }
        let a0 = self.area(c);
        let mut best: Option<(f32, Cell)> = None;
        for nb in self.neighbours(c) {
            let a = self.area(nb);
            if a > a0 && best.is_none_or(|(ba, bc)| a > ba || (a == ba && nb < bc)) {
                best = Some((a, nb));
            }
        }
        let r = best.map(|b| b.1);
        self.recv.insert(c, r);
        r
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
        let r = self.recv(c).map_or(p, |r| self.point(r));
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
/// detail zone. Returns the features and the patches that were missing (when any is missing,
/// the features are the plain coarse network of the tile).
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
    let near: Vec<u32> = coarse
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| math::angle(l.centre, cap_c) <= l.radius + cap_r + match_r + 0.01)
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
        build_owners(t, &grid, cap_c, cap_r, prm.res_km * 1000.0)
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
                Some(r) => {
                    if f.owned(r) {
                        // Joins a trunk: end on its drawn channel.
                        pts.push(f.snap(r));
                        break;
                    }
                    pts.push(f.vertex(r));
                    let gr = f.group(r);
                    if !in_tile.contains(&r) || gr.0 != g.0 || gr.1 != g.1 || head.contains(&r) {
                        break;
                    }
                    cur = r;
                }
                None => {
                    // Local outlet: the zone ends (or a lake / the sea). The trunk itself
                    // (not a tributary that merely matched it) joins its coarse polyline.
                    if let Some(li) = g.1
                        && f64::from(f.group(cur).2)
                            >= CONNECT_SHARE * f64::from(coarse.lines[li as usize].discharge)
                        && let Some(q) = f.connector(li, f.point(cur))
                    {
                        pts.push(q);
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
    if !f.missing.is_empty() {
        // A cell just outside the tile needed a patch that is not solved yet.
        let missing = std::mem::take(&mut f.missing);
        return fallback(missing);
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
    (out, BTreeMap::new())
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

/// Cells (canonical) whose centres lie in the tile, sorted.
fn tile_cells(grid: &CubeGrid, b: &Bounds) -> Vec<Cell> {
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
