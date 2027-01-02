//! River vectorisation: one polyline per stream segment.

use super::NO_FLOW;
use crate::math::{self, Vec3};
use crate::render::Sampler;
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

/// A point of the sea in cell `c`, as the maps show it: its center, or else the nearest of
/// some points around it where the fine relief of the coast is under water.
pub(crate) fn sea_in(world: &World, c: usize) -> Vec3 {
    let center = world.mesh.points[c];
    let mut sampler = Sampler::new(world);
    let (east, north) = math::tangent_basis(center);
    let ring = |radius: u32| {
        (0..12).map(move |k| {
            let angle = f64::from(k) * math::PI / 6.0;
            let (x, y) = (math::cos(angle), math::sin(angle));
            let way = math::add(math::scale(east, x), math::scale(north, y));
            let reach = f64::from(radius) * 0.1 * world.mesh.spacing;
            math::normalize(math::add(center, math::scale(way, reach)))
        })
    };
    let mut points = std::iter::once(center).chain((1..=6).flat_map(ring));
    let wet = points.find(|&p| sampler.elevation(p) < 0.0);
    wet.unwrap_or(center)
}

/// The first point in the sea on the way from `land` to `sea`, as the maps show the coast.
pub(crate) fn coast_between(world: &World, land: Vec3, sea: Vec3) -> Vec3 {
    const STEPS: u32 = 64;
    let mut sampler = Sampler::new(world);
    let at = |f: f64| math::normalize(math::add(math::scale(land, 1.0 - f), math::scale(sea, f)));
    let mut wet = |f: f64| sampler.elevation(at(f)) < 0.0;
    let step = |k: u32| f64::from(k) / f64::from(STEPS);
    let Some(first) = (1..=STEPS).find(|&k| wet(step(k))) else {
        return mid(land, sea);
    };
    let (mut dry, mut shore) = (step(first - 1), step(first));
    for _ in 0..8 {
        let middle = 0.5 * (dry + shore);
        if wet(middle) {
            shore = middle;
        } else {
            dry = middle;
        }
    }
    at(shore)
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
            } else if world.elevation[r] < 0.0 {
                pts.push(coast_between(world, p[cur], sea_in(world, r)));
                break;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Quality, WorldConfig};

    /// A river to the sea ends at the coast that the maps show, not halfway to the next cell.
    #[test]
    fn rivers_end_at_the_coast() {
        let mut world = crate::terrain::noise_world(&WorldConfig {
            seed: "trunks".into(),
            quality: Quality::Draft,
            ..Default::default()
        });
        crate::hydro::simulate(&mut world, &crate::progress::Ctx::silent()).unwrap();
        let lines = river_polylines(&world, 100.0);
        let mut sampler = Sampler::new(&world);
        let mut wet = |p: Vec3| sampler.elevation(p) < 0.0;
        let (mut mouths, mut coasts) = (0, 0);
        for line in &lines {
            let at = |k: usize| math::from_lat_lon(line.points[k][0], line.points[k][1]);
            let (before, end) = (at(line.points.len() - 2), at(line.points.len() - 1));
            let cell = world.mesh.nearest(end, None) as usize;
            let by_sea = world.mesh.neighbors(cell).iter().map(|&c| c as usize);
            if !by_sea.chain([cell]).any(|c| world.elevation[c] < 0.0) {
                continue;
            }
            mouths += 1;
            let length = math::angle(before, end);
            let back = (200.0 / (world.radius_km() * 1000.0) / length).min(1.0);
            let inland = math::add(math::scale(end, 1.0 - back), math::scale(before, back));
            coasts += usize::from(wet(end) && !wet(math::normalize(inland)));
        }
        assert!(
            mouths > 50 && coasts * 10 > mouths * 7,
            "{coasts} of {mouths}"
        );
    }
}
