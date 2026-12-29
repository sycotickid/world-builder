//! River vectorisation: one polyline per stream segment.

use super::NO_FLOW;
use crate::math::{self, Vec3};
use crate::world::World;

#[derive(Clone, Debug, PartialEq)]
pub struct RiverLine {
    /// `[lat, lon]` in degrees. Longitudes are unwrapped along the line (they may leave
    /// ±180 so the line stays continuous across the antimeridian).
    pub points: Vec<[f64; 2]>,
    pub order: u8,
    /// Discharge at the downstream end of the segment (m³/s).
    pub discharge: f32,
}

fn mid(a: Vec3, b: Vec3) -> Vec3 {
    math::normalize(math::add(a, b))
}

/// Chaikin corner cutting on the sphere, keeping both endpoints.
fn chaikin(pts: &[Vec3], iterations: usize) -> Vec<Vec3> {
    let mut cur = pts.to_vec();
    for _ in 0..iterations {
        if cur.len() < 3 {
            break;
        }
        let mut next = Vec::with_capacity(cur.len() * 2);
        next.push(cur[0]);
        for k in 0..cur.len() - 1 {
            let (a, b) = (cur[k], cur[k + 1]);
            if k > 0 {
                next.push(math::normalize(math::add(
                    math::scale(a, 0.75),
                    math::scale(b, 0.25),
                )));
            }
            if k + 2 < cur.len() {
                next.push(math::normalize(math::add(
                    math::scale(a, 0.25),
                    math::scale(b, 0.75),
                )));
            }
        }
        next.push(cur[cur.len() - 1]);
        cur = next;
    }
    cur
}

fn to_lat_lon_unwrapped(pts: &[Vec3]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(pts.len());
    for &p in pts {
        let (lat, mut lon) = math::to_lat_lon(p);
        if let Some(prev) = out.last() {
            lon += 360.0 * ((prev[1] - lon) / 360.0).round();
        }
        out.push([lat, lon]);
    }
    out
}

/// Traces rivers with discharge ≥ `min_discharge_m3s` from sources to mouths or
/// confluences. Segments split at confluences and where the Strahler order changes; each
/// ends exactly at the confluence cell, the coast (midpoint towards the sea) or a lake
/// shore. Segments leaving a lake start at its shore. Chaikin-smoothed (2 iterations).
/// Returns nothing if hydrology has not run.
pub fn river_polylines(world: &World, min_discharge_m3s: f32) -> Vec<RiverLine> {
    let Some(hy) = world.hydro.as_ref() else {
        return Vec::new();
    };
    let mesh = &world.mesh;
    let n = mesh.len();
    let is_river = |c: usize| {
        world.elevation[c] >= 0.0
            && hy.lake[c] == 0
            && !hy.is_under_ice(c)
            && hy.discharge[c] >= min_discharge_m3s
    };
    let mut ndon = vec![0u32; n];
    let mut donor = vec![NO_FLOW; n];
    let mut lake_donor = vec![NO_FLOW; n];
    for c in 0..n {
        let r = hy.flow_to[c];
        if r == NO_FLOW {
            continue;
        }
        let r = r as usize;
        if is_river(c) && is_river(r) {
            ndon[r] += 1;
            donor[r] = c as u32;
        } else if hy.lake[c] != 0 && hy.lake[r] == 0 {
            let cur = lake_donor[r];
            if cur == NO_FLOW || hy.discharge[c] > hy.discharge[cur as usize] {
                lake_donor[r] = c as u32;
            }
        }
    }
    let is_head =
        |c: usize| is_river(c) && (ndon[c] != 1 || hy.order[donor[c] as usize] != hy.order[c]);
    let p = &mesh.points;
    let mut lines = Vec::new();
    for c in 0..n {
        if !is_head(c) {
            continue;
        }
        let mut pts: Vec<Vec3> = Vec::new();
        if ndon[c] == 0 && lake_donor[c] != NO_FLOW {
            pts.push(mid(p[lake_donor[c] as usize], p[c]));
        }
        pts.push(p[c]);
        let mut cur = c;
        loop {
            let r = hy.flow_to[cur];
            if r == NO_FLOW {
                break;
            }
            let r = r as usize;
            if is_river(r) {
                pts.push(p[r]);
                if is_head(r) {
                    break;
                }
                cur = r;
            } else {
                pts.push(mid(p[cur], p[r]));
                break;
            }
        }
        if pts.len() < 2 {
            continue;
        }
        let smooth = chaikin(&pts, 2);
        lines.push(RiverLine {
            points: to_lat_lon_unwrapped(&smooth),
            order: hy.order[c],
            discharge: hy.discharge[cur],
        });
    }
    lines
}
