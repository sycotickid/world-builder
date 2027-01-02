//! Green banks of large rivers in dry land, along the course of the trunk rivers of the
//! detail maps (`detail::trunks`): in every cell a curve from the middle of the edge to its
//! donor, past the cell center, to the middle of the edge to its receiver.

use super::landscape::Spot;
use super::satellite::sm;
use crate::hydro::Hydrology;
use crate::math::{self, Vec3};

/// Discharge (m³/s) below which a bank shows no belt, and above which it is lush all along.
/// Smaller rivers than this are drawn along the valleys of the solved detail instead
/// (`trunks::TRUNK_AREA_M2` is about 635 m³/s). The Tigris carries 1000, the Nile 2800.
const BELT_DISCHARGE: [f32; 2] = [500.0, 2000.0];
/// Half width of the belt in channel widths: the Nile's green valley in Upper Egypt is
/// 8–10 km wide, at a channel width of 380 m by the width rule of the trunk rivers.
const HALF_WIDTH_IN_CHANNELS: f64 = 12.0;
/// Narrowest and widest places of the belt, in mean widths. The narrowest still holds the
/// meanders.
const WIDTH_RANGE: [f32; 2] = [0.8, 2.4];
/// Least and greatest relief (m to the neighboring cells) between which the valley narrows.
const VALLEY_RELIEF_M: [f32; 2] = [150.0, 800.0];
/// Aridity index above which a river bank no longer stands out from its surroundings, and
/// the index its plants live by where the river waters them fully.
const MAX_ARIDITY: f32 = 0.6;
pub(super) const WATERED_ARIDITY: f32 = 0.95;
/// Wavelength (km) of the fields and groves along the edge of the belt.
const EDGE_KM: f64 = 7.0;
const EDGE_SEED: u64 = 0x1A4D_5CA9_E000_0045;

/// How much (0..1) the nearest large river waters a spot whose climate has the aridity index
/// `aridity` and the land has the relief `relief` (m).
pub(super) fn river_bank(spot: &Spot, aridity: f32, relief: f32) -> f32 {
    if aridity >= MAX_ARIDITY {
        return 0.0;
    }
    let mesh = &spot.world.mesh;
    let count = mesh.len();
    let Some(hydro) = spot
        .world
        .hydro
        .as_ref()
        .filter(|h| h.flow_to.len() == count && h.discharge.len() == count)
    else {
        return 0.0;
    };
    let mut wettest = 0.0f32;
    for cell in spot.triangle.map(|v| v as usize) {
        let down = hydro.flow_to[cell] as usize;
        if hydro.discharge[cell] <= BELT_DISCHARGE[0] || down >= count || hydro.lake[cell] != 0 {
            continue;
        }
        let (center, end) = (
            mesh.points[cell],
            middle(mesh.points[cell], mesh.points[down]),
        );
        let main = main_donor(hydro, mesh.neighbors(cell), cell);
        for &donor in mesh.neighbors(cell) {
            let flows_in = hydro.flow_to[donor as usize] as usize == cell;
            let large = hydro.discharge[donor as usize] > BELT_DISCHARGE[0];
            if flows_in && (large || Some(donor) == main) {
                let course = Course {
                    points: [middle(mesh.points[donor as usize], center), center, end],
                    discharge: [hydro.discharge[donor as usize], hydro.discharge[cell]],
                };
                wettest = wettest.max(course.bank(spot, relief));
            }
        }
        let mut straight = |from: Vec3, to: Vec3| {
            let course = Course {
                points: [from, middle(from, to), to],
                discharge: [hydro.discharge[cell]; 2],
            };
            wettest = wettest.max(course.bank(spot, relief));
        };
        if main.is_none() {
            straight(center, end);
        }
        // The shore can lie beyond the middle of the edge, and the banks reach the sea.
        if spot.world.elevation[down] < 0.0 {
            straight(end, mesh.points[down]);
        }
    }
    wettest * sm(MAX_ARIDITY, 0.3, aridity)
}

fn main_donor(hydro: &Hydrology, neighbors: &[u32], cell: usize) -> Option<u32> {
    let discharge = |donor: u32| hydro.discharge[donor as usize];
    neighbors
        .iter()
        .copied()
        .filter(|&donor| hydro.flow_to[donor as usize] as usize == cell)
        .max_by(|&a, &b| discharge(a).total_cmp(&discharge(b)).then(b.cmp(&a)))
}

fn middle(a: Vec3, b: Vec3) -> Vec3 {
    math::scale(math::add(a, b), 0.5)
}

/// A reach of a river: a quadratic Bézier curve, and the discharge at its two ends.
struct Course {
    points: [Vec3; 3],
    discharge: [f32; 2],
}

impl Course {
    /// How much (0..1) this reach waters `spot`.
    fn bank(&self, spot: &Spot, relief: f32) -> f32 {
        let (along, distance) = self.nearest(spot.position);
        let distance_km = distance * spot.world.radius_km();
        let [upstream, downstream] = self.discharge;
        let discharge = upstream + (downstream - upstream) * along as f32;
        let channel_km = crate::detail::trunks::WIDTH_COEF * math::sqrt(f64::from(discharge)) / 1e3;
        let mean_km = HALF_WIDTH_IN_CHANNELS * channel_km;
        let [narrowest, widest] = WIDTH_RANGE;
        if distance_km >= mean_km * f64::from(widest) {
            return 0.0;
        }
        let [open, gorge] = VALLEY_RELIEF_M;
        let valley = 1.0 - 0.7 * sm(open, gorge, relief);
        let fields = spot.noise(EDGE_SEED, EDGE_KM);
        let flood_plain = self.bank_side(spot.position, along) * spot.patches[2];
        let ragged = 1.0 + 0.7 * spot.patches[1] + 1.2 * flood_plain + 0.4 * fields;
        let half_width_km = mean_km * f64::from(valley * ragged.clamp(narrowest, widest));
        let lush = sm(BELT_DISCHARGE[0], BELT_DISCHARGE[1], discharge);
        lush * valley * sm(1.0, 0.6, (distance_km / half_width_km) as f32)
    }

    /// −1 or 1: the bank `position` lies on. The river swings between the two edges of its
    /// plain, so the plain is wide on one bank where it is narrow on the other.
    fn bank_side(&self, position: Vec3, along: f64) -> f32 {
        let across = math::cross(position, self.tangent(along));
        if math::dot(across, math::sub(position, self.at(along))) < 0.0 {
            -1.0
        } else {
            1.0
        }
    }

    fn tangent(&self, t: f64) -> Vec3 {
        let [a, b, c] = self.points;
        math::add(
            math::scale(math::sub(b, a), 2.0 * (1.0 - t)),
            math::scale(math::sub(c, b), 2.0 * t),
        )
    }

    fn at(&self, t: f64) -> Vec3 {
        let [a, b, c] = self.points;
        let u = 1.0 - t;
        math::add(
            math::scale(a, u * u),
            math::add(math::scale(b, 2.0 * u * t), math::scale(c, t * t)),
        )
    }

    /// Curve parameter and distance (radians, for points close together) of the point
    /// nearest to `position`: the best of a few samples, then Gauss-Newton steps.
    fn nearest(&self, position: Vec3) -> (f64, f64) {
        const SAMPLES: u32 = 6;
        let offset = |t: f64| math::sub(position, self.at(t));
        let squared = |t: f64| math::dot(offset(t), offset(t));
        let mut nearest = 0.0;
        let mut least = squared(nearest);
        for k in 1..=SAMPLES {
            let t = f64::from(k) / f64::from(SAMPLES);
            let here = squared(t);
            if here < least {
                (nearest, least) = (t, here);
            }
        }
        for _ in 0..3 {
            let tangent = self.tangent(nearest);
            let step = math::dot(offset(nearest), tangent) / math::dot(tangent, tangent).max(1e-18);
            nearest = (nearest + step).clamp(0.0, 1.0);
        }
        (nearest, math::sqrt(squared(nearest)))
    }
}
