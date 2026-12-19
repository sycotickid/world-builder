//! Vectorisation (SPEC §6.11): isolines on the Delaunay mesh (marching triangles) and on
//! rasters (marching squares), filled band polygons, Chaikin smoothing and Douglas–Peucker
//! simplification.
//!
//! Conventions:
//! - Mesh outputs are `[lat, lon]` in degrees. Rasters outputs are `[x, y]` in pixel space,
//!   where sample `(i, j)` sits at the pixel centre `(i + 0.5, j + 0.5)`.
//! - Isolines are oriented with the region `field >= level` on the **left** (seen from
//!   outside the sphere with north up, or in a y-up plane). Islands are therefore
//!   counter-clockwise, matching GeoJSON (RFC 7946) exterior rings. In y-down pixel space
//!   the region above the level lies on the left of the line as drawn with y flipped, i.e.
//!   maxima are circled clockwise on screen.
//! - A closed [`Polyline`] does not repeat its first point.
//! - Non-finite field values count as below every level.
//!
//! Output order is a pure function of the mesh and field (triangle order), so vector
//! exports are deterministic.

use crate::math::{self, Vec3};
use crate::mesh::SphereMesh;

#[derive(Clone, Debug, PartialEq)]
pub struct Polyline {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
}

/// A closed polygon ring in `[lat, lon]` degrees, longitudes within `[-180, 180]`.
/// Exterior rings are counter-clockwise in the (lon, lat) plane, holes clockwise.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    pub points: Vec<[f64; 2]>,
}

impl Ring {
    /// Signed shoelace area in the (lon, lat) plane, square degrees (positive = CCW).
    pub fn signed_area(&self) -> f64 {
        signed_area_ll(&self.points)
    }
}

// ---------------------------------------------------------------------------------------
// Segment joining shared by both marching algorithms.

/// Joins oriented segments `(start_key, end_key)` into chains. Returns key sequences and
/// a closed flag. Each key may start at most one segment and end at most one segment.
fn join(segs: &[(u64, u64)]) -> Vec<(Vec<u64>, bool)> {
    let mut by_start: Vec<(u64, u32)> = segs
        .iter()
        .enumerate()
        .map(|(i, s)| (s.0, i as u32))
        .collect();
    by_start.sort_unstable();
    let mut ends: Vec<u64> = segs.iter().map(|s| s.1).collect();
    ends.sort_unstable();
    let find = |k: u64| -> Option<usize> {
        by_start
            .binary_search_by(|e| e.0.cmp(&k))
            .ok()
            .map(|i| by_start[i].1 as usize)
    };
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    // Open chains first: segments whose start is nobody's end.
    for i in 0..segs.len() {
        if used[i] || ends.binary_search(&segs[i].0).is_ok() {
            continue;
        }
        let mut keys = vec![segs[i].0];
        let mut cur = i;
        loop {
            used[cur] = true;
            keys.push(segs[cur].1);
            match find(segs[cur].1) {
                Some(n) if !used[n] => cur = n,
                _ => break,
            }
        }
        out.push((keys, false));
    }
    for i in 0..segs.len() {
        if used[i] {
            continue;
        }
        let mut keys = Vec::new();
        let mut cur = i;
        let mut closed = false;
        loop {
            used[cur] = true;
            keys.push(segs[cur].0);
            match find(segs[cur].1) {
                Some(n) if n == i => {
                    closed = true;
                    break;
                }
                Some(n) if !used[n] => cur = n,
                _ => {
                    keys.push(segs[cur].1);
                    break;
                }
            }
        }
        out.push((keys, closed));
    }
    out
}

#[inline]
fn above(v: f32, level: f32) -> bool {
    v >= level // NaN → false
}

// ---------------------------------------------------------------------------------------
// Marching triangles on the sphere mesh.

#[inline]
fn edge_key(u: u32, v: u32) -> u64 {
    let (a, b) = if u < v { (u, v) } else { (v, u) };
    (u64::from(a) << 32) | u64::from(b)
}

fn edge_point(mesh: &SphereMesh, field: &[f32], level: f32, key: u64) -> Vec3 {
    let (a, b) = ((key >> 32) as usize, (key & 0xffff_ffff) as usize);
    let (fa, fb) = (field[a], field[b]);
    let mut t = f64::from(level - fa) / f64::from(fb - fa);
    if !t.is_finite() {
        t = 0.5;
    }
    let t = t.clamp(0.0, 1.0);
    let (pa, pb) = (mesh.points[a], mesh.points[b]);
    math::normalize([
        math::lerp(pa[0], pb[0], t),
        math::lerp(pa[1], pb[1], t),
        math::lerp(pa[2], pb[2], t),
    ])
}

/// Oriented isoline rings on the unit sphere (region `>= level` on the left).
pub fn isoline_rings_3d(mesh: &SphereMesh, field: &[f32], level: f32) -> Vec<(Vec<Vec3>, bool)> {
    assert_eq!(field.len(), mesh.len(), "field length must match the mesh");
    let mut segs = Vec::new();
    for t in &mesh.triangles {
        let a = [
            above(field[t[0] as usize], level),
            above(field[t[1] as usize], level),
            above(field[t[2] as usize], level),
        ];
        if a[0] == a[1] && a[1] == a[2] {
            continue;
        }
        let (mut s, mut e) = (0, 0);
        for k in 0..3 {
            let k1 = (k + 1) % 3;
            if a[k] && !a[k1] {
                s = edge_key(t[k], t[k1]);
            } else if !a[k] && a[k1] {
                e = edge_key(t[k], t[k1]);
            }
        }
        segs.push((s, e));
    }
    join(&segs)
        .into_iter()
        .map(|(keys, closed)| {
            let mut pts: Vec<Vec3> = Vec::with_capacity(keys.len());
            for k in keys {
                let p = edge_point(mesh, field, level, k);
                if pts.last() != Some(&p) {
                    pts.push(p);
                }
            }
            if closed && pts.len() > 1 && pts[0] == pts[pts.len() - 1] {
                pts.pop();
            }
            (pts, closed)
        })
        .filter(|(p, _)| p.len() >= 2)
        .collect()
}

#[inline]
fn lat_lon(p: Vec3) -> [f64; 2] {
    // Canonicalise the seam: y == 0 with x < 0 is +180.
    let y = if p[1] == 0.0 { 0.0 } else { p[1] };
    let (lat, lon) = math::to_lat_lon([p[0], y, p[2]]);
    [lat, lon]
}

/// Converts a 3D chain to lat/lon polylines, splitting where it crosses the antimeridian
/// (each piece ends/starts exactly at lon ±180).
pub fn split_antimeridian(pts: &[Vec3], closed: bool) -> Vec<Polyline> {
    let n = pts.len();
    if n == 0 {
        return Vec::new();
    }
    let edges = if closed { n } else { n - 1 };
    let mut pieces: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut cur: Vec<[f64; 2]> = vec![lat_lon(pts[0])];
    let mut crossed = false;
    for i in 0..edges {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (sa, sb) = (a[1] >= 0.0, b[1] >= 0.0);
        if sa != sb {
            let t = a[1] / (a[1] - b[1]);
            let q = math::normalize([math::lerp(a[0], b[0], t), 0.0, math::lerp(a[2], b[2], t)]);
            if q[0] < 0.0 {
                let lat = math::asin(q[2].clamp(-1.0, 1.0)).to_degrees();
                let (lon_end, lon_start) = if sa { (180.0, -180.0) } else { (-180.0, 180.0) };
                push_dedup(&mut cur, [lat, lon_end]);
                pieces.push(std::mem::take(&mut cur));
                cur.push([lat, lon_start]);
                crossed = true;
            }
        }
        if i + 1 < n {
            push_dedup(&mut cur, lat_lon(b));
        }
    }
    if closed && crossed {
        // The last piece continues into the first one.
        let first = std::mem::take(&mut pieces[0]);
        let mut joined = cur;
        for p in first {
            push_dedup(&mut joined, p);
        }
        pieces[0] = joined;
    } else {
        pieces.push(cur);
    }
    let closed_out = closed && !crossed;
    pieces
        .into_iter()
        .filter(|p| p.len() >= 2)
        .map(|points| Polyline {
            points,
            closed: closed_out,
        })
        .collect()
}

fn push_dedup(v: &mut Vec<[f64; 2]>, p: [f64; 2]) {
    if v.last() != Some(&p) {
        v.push(p);
    }
}

/// Isolines of a per-cell `field` at `level` as `[lat, lon]` polylines, split at the
/// antimeridian. Lines that do not cross ±180° are closed rings.
pub fn isolines(mesh: &SphereMesh, field: &[f32], level: f32) -> Vec<Polyline> {
    isoline_rings_3d(mesh, field, level)
        .iter()
        .flat_map(|(p, c)| split_antimeridian(p, *c))
        .collect()
}

/// Isolines at several levels, returned as `(level, lines)`.
pub fn contours(mesh: &SphereMesh, field: &[f32], levels: &[f32]) -> Vec<(f32, Vec<Polyline>)> {
    levels
        .iter()
        .map(|&l| (l, isolines(mesh, field, l)))
        .collect()
}

// ---------------------------------------------------------------------------------------
// Filled bands.

fn signed_area_ll(p: &[[f64; 2]]) -> f64 {
    let n = p.len();
    let mut s = 0.0;
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        s += a[1] * b[0] - b[1] * a[0];
    }
    s * 0.5
}

/// Position of a seam point along the CCW perimeter of the (lon, lat) rectangle:
/// bottom edge [0, 360), right edge [360, 540), top edge [540, 900), left edge [900, 1080).
fn perimeter_s(p: [f64; 2]) -> f64 {
    if p[1] >= 180.0 {
        360.0 + (p[0] + 90.0)
    } else {
        900.0 + (90.0 - p[0])
    }
}

const CORNERS: [(f64, [f64; 2]); 4] = [
    (0.0, [-90.0, -180.0]),
    (360.0, [-90.0, 180.0]),
    (540.0, [90.0, 180.0]),
    (900.0, [90.0, -180.0]),
];

/// Assembles seam-split oriented lines (region on the left) into closed rings of the
/// (lon, lat) rectangle, routing open pieces along the rectangle border counter-clockwise.
fn assemble(lines: Vec<Polyline>) -> Vec<Ring> {
    let mut rings = Vec::new();
    let mut pieces: Vec<Vec<[f64; 2]>> = Vec::new();
    for l in lines {
        if l.closed {
            if l.points.len() >= 3 {
                rings.push(Ring { points: l.points });
            }
        } else {
            let (a, b) = (l.points[0], l.points[l.points.len() - 1]);
            if a[1].abs() == 180.0 && b[1].abs() == 180.0 {
                pieces.push(l.points);
            }
        }
    }
    let mut starts: Vec<(f64, usize)> = pieces
        .iter()
        .enumerate()
        .map(|(i, p)| (perimeter_s(p[0]), i))
        .collect();
    starts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut used = vec![false; pieces.len()];
    for i in 0..pieces.len() {
        if used[i] {
            continue;
        }
        let mut ring: Vec<[f64; 2]> = Vec::new();
        let mut cur = i;
        loop {
            used[cur] = true;
            for &p in &pieces[cur] {
                push_dedup(&mut ring, p);
            }
            let se = perimeter_s(pieces[cur][pieces[cur].len() - 1]);
            let (sn, next) = starts
                .iter()
                .find(|(s, _)| *s >= se)
                .map(|&(s, n)| (s, n))
                .unwrap_or((starts[0].0 + 1080.0, starts[0].1));
            for k in 0..8 {
                let (cs, cp) = CORNERS[k % 4];
                let cs = cs + if k >= 4 { 1080.0 } else { 0.0 };
                if cs > se && cs < sn {
                    push_dedup(&mut ring, cp);
                }
            }
            if next == i || used[next] {
                break;
            }
            cur = next;
        }
        while ring.len() > 1 && ring[0] == ring[ring.len() - 1] {
            ring.pop();
        }
        if ring.len() >= 3 {
            rings.push(Ring { points: ring });
        }
    }
    rings
}

/// Winding number of point (lat, lon) with respect to a set of rings.
fn winding(rings: &[Ring], lat: f64, lon: f64) -> i32 {
    let mut w = 0;
    for r in rings {
        let n = r.points.len();
        for i in 0..n {
            let (a, b) = (r.points[i], r.points[(i + 1) % n]);
            // Ray toward +lon.
            if a[0] <= lat {
                if b[0] > lat && is_left(a, b, lat, lon) > 0.0 {
                    w += 1;
                }
            } else if b[0] <= lat && is_left(a, b, lat, lon) < 0.0 {
                w -= 1;
            }
        }
    }
    w
}

#[inline]
fn is_left(a: [f64; 2], b: [f64; 2], lat: f64, lon: f64) -> f64 {
    (b[1] - a[1]) * (lat - a[0]) - (lon - a[1]) * (b[0] - a[0])
}

fn world_ring(ccw: bool) -> Ring {
    let mut p = vec![
        [-90.0, -180.0],
        [-90.0, 180.0],
        [90.0, 180.0],
        [90.0, -180.0],
    ];
    if !ccw {
        p.reverse();
    }
    Ring { points: p }
}

/// Polygon rings in the equirectangular (lon, lat) plane, within ±180° / ±90°, bounding
/// the region `lo <= field < hi` (either bound may be infinite). Exterior rings are
/// counter-clockwise and holes clockwise, so the set fills correctly with the nonzero
/// rule; use [`group_rings`] to assemble GeoJSON-style polygons. Rings crossing the
/// antimeridian or encircling a pole are routed along the map border.
pub fn band_polygons(mesh: &SphereMesh, field: &[f32], lo: f32, hi: f32) -> Vec<Ring> {
    let mut lines = Vec::new();
    for (pts, closed) in isoline_rings_3d(mesh, field, lo) {
        lines.extend(split_antimeridian(&pts, closed));
    }
    for (mut pts, closed) in isoline_rings_3d(mesh, field, hi) {
        pts.reverse();
        lines.extend(split_antimeridian(&pts, closed));
    }
    let mut rings = assemble(lines);
    // Fix the global winding offset (e.g. a band containing the whole sphere minus lakes
    // has no exterior ring of its own) using a reference cell far from both levels.
    let in_band = |v: f32| above(v, lo) && !above(v, hi);
    let dist = |v: f32, l: f32| {
        if l.is_finite() {
            (v - l).abs()
        } else {
            f32::MAX
        }
    };
    let mut best: Option<(f32, usize)> = None;
    for (c, &v) in field.iter().enumerate() {
        let [lat, lon] = lat_lon(mesh.points[c]);
        if !v.is_finite() || lon.abs() > 179.0 || lat.abs() > 89.0 {
            continue;
        }
        let d = dist(v, lo).min(dist(v, hi));
        if best.is_none_or(|(bd, _)| d > bd) {
            best = Some((d, c));
        }
    }
    if let Some((_, c)) = best {
        let [lat, lon] = lat_lon(mesh.points[c]);
        let expect = i32::from(in_band(field[c]));
        let got = winding(&rings, lat, lon);
        match expect - got {
            1 => rings.push(world_ring(true)),
            -1 => rings.push(world_ring(false)),
            _ => {}
        }
    }
    rings
}

fn point_in_ring(r: &Ring, lat: f64, lon: f64) -> bool {
    winding(std::slice::from_ref(r), lat, lon) != 0
}

/// Groups rings into polygons `[exterior, holes…]`: each clockwise hole is assigned to the
/// smallest counter-clockwise exterior containing it. Holes without an exterior are dropped.
pub fn group_rings(rings: &[Ring]) -> Vec<Vec<Ring>> {
    // Areas and bounding boxes once per ring; a bbox test rejects most exterior candidates
    // before the winding test (audit M9).
    let areas: Vec<f64> = rings.iter().map(Ring::signed_area).collect();
    let bbox: Vec<[f64; 4]> = rings
        .iter()
        .map(|r| {
            r.points.iter().fold(
                [
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                ],
                |b, p| {
                    [
                        b[0].min(p[0]),
                        b[1].max(p[0]),
                        b[2].min(p[1]),
                        b[3].max(p[1]),
                    ]
                },
            )
        })
        .collect();
    let mut outers: Vec<(usize, f64)> = areas
        .iter()
        .enumerate()
        .filter_map(|(i, &a)| (a > 0.0).then_some((i, a)))
        .collect();
    outers.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let mut polys: Vec<Vec<Ring>> = Vec::new();
    let mut slot = vec![usize::MAX; rings.len()];
    for &(i, _) in &outers {
        slot[i] = polys.len();
        polys.push(vec![rings[i].clone()]);
    }
    for (i, r) in rings.iter().enumerate() {
        if areas[i] >= 0.0 {
            continue;
        }
        // Probe the midpoint of the hole's first non-degenerate edge, nudged inward.
        let (a, b) = (r.points[0], r.points[1]);
        let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        // CW ring: interior is on the right of the edge direction.
        let (dl, dn) = (b[0] - a[0], b[1] - a[1]);
        let len = (dl * dl + dn * dn).sqrt().max(1e-12);
        let eps = 1e-7;
        let probe = [mid[0] - dn / len * eps, mid[1] + dl / len * eps];
        if let Some(&(o, _)) = outers.iter().find(|(o, _)| {
            let b = bbox[*o];
            probe[0] >= b[0]
                && probe[0] <= b[1]
                && probe[1] >= b[2]
                && probe[1] <= b[3]
                && point_in_ring(&rings[*o], probe[0], probe[1])
        }) {
            polys[slot[o]].push(rings[i].clone());
        }
    }
    polys
}

// ---------------------------------------------------------------------------------------
// Smoothing and simplification.

/// Chaikin corner cutting, `iterations` rounds. Open lines keep their end points (so
/// antimeridian splits stay on ±180); closed lines stay closed.
pub fn chaikin(line: &Polyline, iterations: u32) -> Polyline {
    let mut pts = line.points.clone();
    for _ in 0..iterations {
        let n = pts.len();
        if n < 3 {
            break;
        }
        let mut out = Vec::with_capacity(n * 2);
        let cut = |a: [f64; 2], b: [f64; 2], out: &mut Vec<[f64; 2]>| {
            out.push([0.75 * a[0] + 0.25 * b[0], 0.75 * a[1] + 0.25 * b[1]]);
            out.push([0.25 * a[0] + 0.75 * b[0], 0.25 * a[1] + 0.75 * b[1]]);
        };
        if line.closed {
            for i in 0..n {
                cut(pts[i], pts[(i + 1) % n], &mut out);
            }
        } else {
            out.push(pts[0]);
            for i in 0..n - 1 {
                cut(pts[i], pts[i + 1], &mut out);
            }
            // Replace the first/last cut points adjoining the fixed ends.
            out.remove(1);
            out.pop();
            out.push(pts[n - 1]);
        }
        pts = out;
    }
    Polyline {
        points: pts,
        closed: line.closed,
    }
}

fn seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (qx, qy) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
    (qx * qx + qy * qy).sqrt()
}

/// Douglas–Peucker over `pts[lo..=hi]`, marking kept indices.
fn dp(pts: &[[f64; 2]], lo: usize, hi: usize, tol: f64, keep: &mut [bool]) {
    let mut stack = vec![(lo, hi)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (mut far, mut fd) = (a, -1.0);
        for i in a + 1..b {
            let d = seg_dist(pts[i], pts[a], pts[b % pts.len()]);
            if d > fd {
                fd = d;
                far = i;
            }
        }
        if fd > tol {
            keep[far] = true;
            stack.push((far, b));
            stack.push((a, far));
        }
    }
}

/// Douglas–Peucker simplification with `tolerance` in the polyline's units (degrees for
/// mesh isolines, pixels for raster isolines). Closed lines stay closed and keep ≥ 3 points.
pub fn simplify(line: &Polyline, tolerance: f64) -> Polyline {
    let pts = &line.points;
    let n = pts.len();
    if n < 3 || tolerance <= 0.0 {
        return line.clone();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    if line.closed {
        // Split at the vertex farthest from the first one.
        let far = (1..n)
            .max_by(|&i, &j| {
                let di = seg_dist(pts[i], pts[0], pts[0]);
                let dj = seg_dist(pts[j], pts[0], pts[0]);
                di.total_cmp(&dj).then(j.cmp(&i))
            })
            .unwrap_or(1);
        keep[far] = true;
        // Treat index n as the first point again.
        let mut ext = pts.clone();
        ext.push(pts[0]);
        let mut keep_ext = keep.clone();
        keep_ext.push(true);
        dp(&ext, 0, far, tolerance, &mut keep_ext);
        dp(&ext, far, n, tolerance, &mut keep_ext);
        keep.copy_from_slice(&keep_ext[..n]);
        let mut out: Vec<[f64; 2]> = (0..n).filter(|&i| keep[i]).map(|i| pts[i]).collect();
        if out.len() < 3 {
            out = vec![pts[0], pts[n / 3], pts[2 * n / 3]];
        }
        Polyline {
            points: out,
            closed: true,
        }
    } else {
        keep[n - 1] = true;
        dp(pts, 0, n - 1, tolerance, &mut keep);
        Polyline {
            points: (0..n).filter(|&i| keep[i]).map(|i| pts[i]).collect(),
            closed: false,
        }
    }
}

// ---------------------------------------------------------------------------------------
// Marching squares on rasters.

/// Isolines of a row-major raster (`width × height`) at `level`, in pixel coordinates.
///
/// Saddles are resolved by the average of the four corner samples (centre above → the
/// above-level corners connect). With `close_border`, the raster is padded with a virtual
/// below-level frame lying on the image edge, so every line is a closed ring and
/// `{v >= level}` regions can be filled with the nonzero rule. Without it, lines that
/// reach the border are open.
pub fn raster_isolines(
    data: &[f32],
    width: usize,
    height: usize,
    level: f32,
    close_border: bool,
) -> Vec<Polyline> {
    assert_eq!(data.len(), width * height, "raster size mismatch");
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let (w, h) = (width as i64, height as i64);
    let (lo, hi_x, hi_y) = if close_border {
        (-1i64, w, h)
    } else {
        (0, w - 1, h - 1)
    };
    let stride = (w + 2) as u64;
    // Corner value: None = virtual border sample.
    let get = |i: i64, j: i64| -> Option<f32> {
        if i < 0 || j < 0 || i >= w || j >= h {
            None
        } else {
            Some(data[(j * w + i) as usize])
        }
    };
    let pos = |i: i64, j: i64| -> [f64; 2] {
        let x = (i as f64 + 0.5).clamp(0.0, w as f64);
        let y = (j as f64 + 0.5).clamp(0.0, h as f64);
        [x, y]
    };
    let is_above = |v: Option<f32>| v.is_some_and(|v| above(v, level));
    // Edge keys: horizontal edge from (i,j) to (i+1,j) and vertical edge (i,j)-(i,j+1).
    let hkey = |i: i64, j: i64| ((j + 1) as u64 * stride + (i + 1) as u64) << 1;
    let vkey = |i: i64, j: i64| (((j + 1) as u64 * stride + (i + 1) as u64) << 1) | 1;

    let mut segs: Vec<(u64, u64)> = Vec::new();
    for j in lo..hi_y {
        for i in lo..hi_x {
            let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let v = c.map(|(x, y)| get(x, y));
            let a = v.map(is_above);
            if a[0] == a[1] && a[1] == a[2] && a[2] == a[3] {
                continue;
            }
            let keys = [hkey(i, j), vkey(i + 1, j), hkey(i, j + 1), vkey(i, j)];
            let ab: Vec<usize> = (0..4).filter(|&k| a[k] && !a[(k + 1) % 4]).collect();
            if ab.len() == 1 {
                let s = ab[0];
                let e = (0..4).find(|&k| !a[k] && a[(k + 1) % 4]).unwrap_or(s);
                segs.push((keys[s], keys[e]));
            } else {
                // Saddle: two start edges k and k+2.
                let finite = v.iter().all(|x| x.is_some_and(f32::is_finite));
                let centre_above = finite
                    && above(
                        (v[0].unwrap_or(0.0)
                            + v[1].unwrap_or(0.0)
                            + v[2].unwrap_or(0.0)
                            + v[3].unwrap_or(0.0))
                            * 0.25,
                        level,
                    );
                for &s in &ab {
                    let e = if centre_above {
                        (s + 1) % 4
                    } else {
                        (s + 3) % 4
                    };
                    segs.push((keys[s], keys[e]));
                }
            }
        }
    }
    let point = |key: u64| -> [f64; 2] {
        let base = key >> 1;
        let (i, j) = ((base % stride) as i64 - 1, (base / stride) as i64 - 1);
        let (i2, j2) = if key & 1 == 0 { (i + 1, j) } else { (i, j + 1) };
        let (pa, pb) = (pos(i, j), pos(i2, j2));
        let t = match (get(i, j), get(i2, j2)) {
            (None, _) => 0.0,
            (_, None) => 1.0,
            (Some(fa), Some(fb)) => {
                let t = f64::from(level - fa) / f64::from(fb - fa);
                if t.is_finite() {
                    t.clamp(0.0, 1.0)
                } else {
                    0.5
                }
            }
        };
        [math::lerp(pa[0], pb[0], t), math::lerp(pa[1], pb[1], t)]
    };
    join(&segs)
        .into_iter()
        .filter_map(|(keys, closed)| {
            let mut pts: Vec<[f64; 2]> = Vec::with_capacity(keys.len());
            for k in keys {
                push_dedup(&mut pts, point(k));
            }
            if closed && pts.len() > 1 && pts[0] == pts[pts.len() - 1] {
                pts.pop();
            }
            (pts.len() >= 2).then_some(Polyline {
                points: pts,
                closed,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::SphereMesh;
    use crate::rng::Key;

    fn mesh() -> SphereMesh {
        SphereMesh::build(4000, Key::from_seed("vector"), 0.5, 1)
    }

    #[test]
    fn equator_ring_from_z_field() {
        let m = mesh();
        let field: Vec<f32> = m.points.iter().map(|p| p[2] as f32).collect();
        let rings3d = isoline_rings_3d(&m, &field, 0.0);
        assert_eq!(rings3d.len(), 1);
        assert!(rings3d[0].1, "ring closed");
        for p in &rings3d[0].0 {
            assert!(p[2].abs() < 0.05, "near equator: {p:?}");
        }
        // Split at the antimeridian: exactly one open piece, from +180 → … → -180 or reverse.
        let lines = isolines(&m, &field, 0.0);
        assert_eq!(lines.len(), 1);
        let l = &lines[0];
        assert!(!l.closed);
        let (a, b) = (l.points[0][1], l.points[l.points.len() - 1][1]);
        assert_eq!(a.abs(), 180.0);
        assert_eq!(b.abs(), 180.0);
        assert_ne!(a, b);
        // North (above) on the left → walking east: starts at -180.
        assert_eq!(a, -180.0);
        for w in l.points.windows(2) {
            assert!((w[1][1] - w[0][1]).abs() < 30.0, "no jumps");
        }
    }

    #[test]
    fn island_ring_is_closed_and_ccw() {
        let m = mesh();
        let c = math::from_lat_lon(20.0, 40.0);
        let field: Vec<f32> = m
            .points
            .iter()
            .map(|&p| (math::dot(p, c) - 0.9) as f32)
            .collect();
        let lines = isolines(&m, &field, 0.0);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].closed);
        assert!(
            signed_area_ll(&lines[0].points) > 0.0,
            "CCW around the island"
        );
        // Seam-crossing cap is split into two open pieces.
        let c = math::from_lat_lon(-10.0, 179.0);
        let field: Vec<f32> = m
            .points
            .iter()
            .map(|&p| (math::dot(p, c) - 0.9) as f32)
            .collect();
        let lines = isolines(&m, &field, 0.0);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| !l.closed));
    }

    #[test]
    fn band_polygons_cover_band_area() {
        let m = mesh();
        let field: Vec<f32> = m.points.iter().map(|p| p[2] as f32).collect();
        // Band 0 <= z < 0.5: between the equator and 30° N. Area in degrees² ≈ 360 * 30.
        let rings = band_polygons(&m, &field, 0.0, 0.5);
        let area: f64 = rings.iter().map(Ring::signed_area).sum();
        assert!((area - 360.0 * 30.0).abs() < 360.0 * 2.0, "area {area}");
        // A cap band: z >= 0.5 → north of 30° N, area 360 * 60.
        let rings = band_polygons(&m, &field, 0.5, 2.0);
        let area: f64 = rings.iter().map(Ring::signed_area).sum();
        assert!((area - 360.0 * 60.0).abs() < 360.0 * 2.0, "area {area}");
        // Everything except a hole.
        let c = math::from_lat_lon(0.0, 0.0);
        let f2: Vec<f32> = m
            .points
            .iter()
            .map(|&p| (0.9 - math::dot(p, c)) as f32)
            .collect();
        let rings = band_polygons(&m, &f2, 0.0, 10.0);
        let polys = group_rings(&rings);
        assert_eq!(polys.len(), 1);
        assert_eq!(polys[0].len(), 2, "world exterior + one hole");
    }

    #[test]
    fn chaikin_and_simplify_preserve_closedness() {
        let ring = Polyline {
            points: (0..64)
                .map(|i| {
                    let a = f64::from(i) / 64.0 * math::TAU;
                    [math::sin(a) * 10.0, math::cos(a) * 10.0]
                })
                .collect(),
            closed: true,
        };
        let s = chaikin(&ring, 2);
        assert!(s.closed);
        assert_eq!(s.points.len(), 256);
        let d = simplify(&s, 0.5);
        assert!(d.closed && d.points.len() >= 3 && d.points.len() < 40);
        let open = Polyline {
            points: vec![[0.0, -180.0], [1.0, 0.0], [0.0, 180.0]],
            closed: false,
        };
        let s = chaikin(&open, 3);
        assert_eq!(s.points[0], [0.0, -180.0]);
        assert_eq!(*s.points.last().unwrap(), [0.0, 180.0]);
        let straight = Polyline {
            points: (0..10).map(|i| [f64::from(i), 0.0]).collect(),
            closed: false,
        };
        assert_eq!(simplify(&straight, 0.01).points.len(), 2);
    }

    #[test]
    fn marching_squares_closure_and_saddles() {
        let (w, h) = (64, 48);
        let data: Vec<f32> = (0..w * h)
            .map(|k| {
                let (x, y) = ((k % w) as f64 - 31.5, (k / w) as f64 - 23.5);
                (100.0 - math::sqrt(x * x + y * y) * 5.0) as f32
            })
            .collect();
        let lines = raster_isolines(&data, w, h, 0.0, false);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].closed);
        // Radius 20 circle centred at (32, 24) in pixel space.
        for p in &lines[0].points {
            let r = math::hypot(p[0] - 32.0, p[1] - 24.0);
            assert!((r - 20.0).abs() < 0.2, "r {r}");
        }
        // Lines touching the border are open without padding and closed with it.
        let ramp: Vec<f32> = (0..w * h).map(|k| (k % w) as f32).collect();
        let open = raster_isolines(&ramp, w, h, 10.2, false);
        assert_eq!(open.len(), 1);
        assert!(!open[0].closed);
        let closed = raster_isolines(&ramp, w, h, 10.2, true);
        assert_eq!(closed.len(), 1);
        assert!(closed[0].closed);
        // Saddle: checkerboard 2×2 — centre average decides connectivity.
        let sad = [1.0f32, 0.0, 0.0, 1.0];
        let up = raster_isolines(&sad, 2, 2, 0.4, true);
        assert_eq!(up.len(), 1, "centre 0.5 >= 0.4 joins the maxima");
        let down = raster_isolines(&sad, 2, 2, 0.6, true);
        assert_eq!(down.len(), 2, "centre 0.5 < 0.6 separates them");
    }

    #[test]
    fn deterministic() {
        let m = mesh();
        let field: Vec<f32> = m
            .points
            .iter()
            .map(|p| (math::sin(p[0] * 7.0) * math::cos(p[1] * 5.0) + p[2]) as f32)
            .collect();
        assert_eq!(isolines(&m, &field, 0.1), isolines(&m, &field, 0.1));
    }
}
