//! Column water vapor (SPEC §6.6.5): how much a column can hold, and its conservative
//! transport between the cells of the coarse climate grid.

use super::atmosphere::sat_vapour_hpa;
use super::circulation;
use super::geom::Geo;
use crate::math::{self, Vec3};

const DAY: f64 = 86_400.0;
const FREEZING_K: f64 = 273.15;
const DRY_GAS_CONSTANT: f64 = 287.0;
const VAPOR_GAS_CONSTANT: f64 = 461.5;
const HEAT_CAPACITY: f64 = 1004.0;
const LATENT_HEAT: f64 = 2.5e6;
/// Relative humidity of the air that rises from the surface layer.
const PARCEL_HUMIDITY: f64 = 0.8;
/// Temperature (K) at which the stratosphere stops the cooling of rising air.
const COLDEST_K: f64 = 195.0;
const COLDEST_SURFACE_C: i32 = -80;
const HOTTEST_SURFACE_C: i32 = 60;
const LAYERS: usize = 200;
/// Layers below the tropopause, which holds the last of the vapor.
const MOIST_LAYERS: usize = 170;

/// Water (mm) of a saturated column by the temperature (°C) at its foot.
pub struct SaturatedColumn {
    by_degree: Vec<f64>,
}

impl SaturatedColumn {
    /// `lapse_rate` (K/m) is the steepest that the air above the clouds gets.
    pub fn new(gravity: f64, surface_pressure_bar: f64, lapse_rate: f64) -> Self {
        let pressure = surface_pressure_bar.clamp(1e-3, 200.0) * 1e5;
        Self {
            by_degree: (COLDEST_SURFACE_C..=HOTTEST_SURFACE_C)
                .map(|degree| column_water(f64::from(degree), gravity, pressure, lapse_rate))
                .collect(),
        }
    }

    #[inline]
    pub fn water(&self, temperature_c: f64) -> f64 {
        let last = self.by_degree.len() - 1;
        let x = (temperature_c - f64::from(COLDEST_SURFACE_C)).clamp(0.0, last as f64);
        let k = (x as usize).min(last - 1);
        math::lerp(self.by_degree[k], self.by_degree[k + 1], x - k as f64)
    }
}

/// Follows air from the surface up: dry-adiabatic to the cloud base, moist-adiabatic above.
fn column_water(surface_c: f64, gravity: f64, surface_pressure: f64, lapse_rate: f64) -> f64 {
    let specific_humidity = |temperature: f64, pressure: f64| {
        let vapor = (sat_vapour_hpa(temperature - FREEZING_K) * 100.0).min(0.5 * pressure);
        0.622 * vapor / (pressure - 0.378 * vapor)
    };
    let mut temperature = surface_c + FREEZING_K;
    let parcel = PARCEL_HUMIDITY * specific_humidity(temperature, surface_pressure);
    let step = surface_pressure / LAYERS as f64;
    let mut in_cloud = false;
    let mut water = 0.0;
    for layer in 0..MOIST_LAYERS {
        let pressure = surface_pressure - layer as f64 * step;
        let humidity = specific_humidity(temperature, pressure);
        water += humidity * step / gravity;
        in_cloud = in_cloud || humidity <= parcel;
        let lapse = if in_cloud {
            let condensing = LATENT_HEAT * humidity / temperature;
            let moist = gravity * (1.0 + condensing / DRY_GAS_CONSTANT)
                / (HEAT_CAPACITY + condensing * LATENT_HEAT / (VAPOR_GAS_CONSTANT * temperature));
            moist.min(lapse_rate)
        } else {
            gravity / HEAT_CAPACITY
        };
        let thickness =
            DRY_GAS_CONSTANT * temperature * (1.0 + 0.61 * humidity) / (pressure * gravity) * step;
        temperature = (temperature - lapse * thickness).max(COLDEST_K);
    }
    water
}

/// The faces between coarse cells, each stored once and seen from both of its cells.
pub struct Faces {
    cells: Vec<[u32; 2]>,
    middle: Vec<Vec3>,
    /// Unit vector from the first cell to the second.
    normal: Vec<Vec3>,
    /// Length of the face and distance between the cell centers (radians).
    length: Vec<f64>,
    distance: Vec<f64>,
    /// Face of each CSR slot of the mesh.
    of_slot: Vec<u32>,
}

impl Faces {
    pub fn new(geo: &Geo) -> Self {
        let mesh = geo.mesh;
        let mut faces = Self {
            cells: Vec::new(),
            middle: Vec::new(),
            normal: Vec::new(),
            length: Vec::new(),
            distance: Vec::new(),
            of_slot: vec![0; mesh.nbr.len()],
        };
        for cell in 0..geo.len() {
            for slot in geo.slots(cell) {
                let other = mesh.nbr[slot] as usize;
                if other < cell {
                    let back = geo
                        .slots(other)
                        .find(|&s| mesh.nbr[s] as usize == cell)
                        .expect("neighbors see each other");
                    faces.of_slot[slot] = faces.of_slot[back];
                    continue;
                }
                faces.of_slot[slot] = faces.cells.len() as u32;
                let (a, b) = (mesh.points[cell], mesh.points[other]);
                let middle = math::normalize(math::add(a, b));
                let across = math::sub(b, a);
                let across = math::sub(across, math::scale(middle, math::dot(middle, across)));
                faces.cells.push([cell as u32, other as u32]);
                faces.middle.push(middle);
                faces.normal.push(math::normalize(across));
                faces.length.push(geo.edge[slot]);
                faces.distance.push(mesh.dist(cell, other).max(1e-9));
            }
        }
        faces
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn latitude(&self, face: usize) -> f64 {
        math::asin(self.middle[face][2].clamp(-1.0, 1.0))
    }

    /// Mean of `f` over points spread along the face.
    pub fn mean_along(&self, face: usize, f: impl Fn(Vec3) -> f64) -> f64 {
        const PLACES: [f64; 5] = [-0.4, -0.2, 0.0, 0.2, 0.4];
        let along = math::cross(self.middle[face], self.normal[face]);
        let value = |place: f64| {
            let offset = math::scale(along, place * self.length[face]);
            f(math::normalize(math::add(self.middle[face], offset)))
        };
        PLACES.into_iter().map(value).sum::<f64>() / PLACES.len() as f64
    }

    fn mean_of_cells(&self, face: usize, f: impl Fn(usize) -> f64) -> f64 {
        let [a, b] = self.cells[face];
        0.5 * (f(a as usize) + f(b as usize))
    }
}

/// The air that carries the vapor in one month.
pub struct Flow<'a> {
    /// Pressure gradient (Pa/m) per coarse cell and month.
    pub pressure_gradient: &'a [[Vec3; 12]],
    pub land: &'a [f64],
    pub air_density: f64,
    pub omega: f64,
    pub radius_m: f64,
}

impl Flow<'_> {
    /// Speed of the vapor across a face (m/s), positive from its first cell to its second.
    fn across(&self, faces: &Faces, face: usize, month: usize) -> f64 {
        let part =
            |k: usize| faces.mean_of_cells(face, |cell| self.pressure_gradient[cell][month][k]);
        let wind = circulation::vapor_wind(
            [part(0), part(1), part(2)],
            faces.middle[face],
            faces.mean_of_cells(face, |cell| self.land[cell]),
            self.air_density,
            self.omega,
        );
        math::dot(wind, faces.normal[face])
    }
}

/// Transport of one month: what leaves the cells through each face, per mm of sea-level
/// column water in the cell it leaves (1/day, before division by the cell's area).
pub struct Transport<'a> {
    geo: &'a Geo<'a>,
    faces: &'a Faces,
    /// From the first cell of the face to the second, and back.
    rate: Vec<[f64; 2]>,
}

impl<'a> Transport<'a> {
    /// `mixing` is the eddy diffusivity (m²/s) and `passable` the share of the column that
    /// clears the relief, per face.
    pub fn new(
        geo: &'a Geo<'a>,
        faces: &'a Faces,
        flow: &Flow,
        month: usize,
        mixing: &[f64],
        passable: &[f64],
    ) -> Self {
        let rate = (0..faces.len())
            .map(|face| {
                let carried = flow.across(faces, face, month) * faces.length[face] * flow.radius_m;
                let mixed = mixing[face] * faces.length[face] / faces.distance[face];
                // Upwind advection already mixes by half of what it carries.
                let mixed = (mixed - 0.5 * carried.abs()).max(0.0);
                let scale = DAY * passable[face] / (flow.radius_m * flow.radius_m);
                [
                    (carried.max(0.0) + mixed) * scale,
                    ((-carried).max(0.0) + mixed) * scale,
                ]
            })
            .collect();
        Self { geo, faces, rate }
    }

    /// Solves `(storage + loss)·x + outflow(x) = gain` per unit area. What leaves one cell
    /// enters its neighbor, so the sum over all cells holds whatever the rates are.
    pub fn solve(&self, area: &[f64], loss: &[f64], gain: &[f64], start: &[f64]) -> Vec<f64> {
        let mesh = self.geo.mesh;
        let n = area.len();
        let mut diagonal: Vec<f64> = (0..n).map(|c| loss[c] * area[c]).collect();
        let mut incoming = vec![0.0; mesh.nbr.len()];
        for cell in 0..n {
            for slot in self.geo.slots(cell) {
                let face = self.faces.of_slot[slot] as usize;
                let side = usize::from(self.faces.cells[face][0] as usize != cell);
                diagonal[cell] += self.rate[face][side];
                incoming[slot] = self.rate[face][1 - side];
            }
        }
        let gain: Vec<f64> = (0..n).map(|c| gain[c] * area[c]).collect();
        let apply = |x: &[f64], out: &mut [f64]| {
            for cell in 0..n {
                let arriving: f64 = self
                    .geo
                    .slots(cell)
                    .map(|slot| incoming[slot] * x[mesh.nbr[slot] as usize])
                    .sum();
                out[cell] = diagonal[cell] * x[cell] - arriving;
            }
        };
        stabilized_gradients(&apply, &diagonal, &gain, start)
    }
}

const SOLVER_TOLERANCE: f64 = 1e-9;
const SOLVER_STEPS: usize = 400;

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// BiCGSTAB (van der Vorst 1992) with the diagonal as preconditioner.
fn stabilized_gradients(
    apply: &dyn Fn(&[f64], &mut [f64]),
    diagonal: &[f64],
    right: &[f64],
    start: &[f64],
) -> Vec<f64> {
    let n = right.len();
    let goal = SOLVER_TOLERANCE * SOLVER_TOLERANCE * dot(right, right);
    let mut x = start.to_vec();
    let mut residual = vec![0.0; n];
    apply(&x, &mut residual);
    for c in 0..n {
        residual[c] = right[c] - residual[c];
    }
    let mut shadow = residual.clone();
    let mut direction = residual.clone();
    let mut rho = dot(&shadow, &residual);
    let (mut scaled, mut image, mut second) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    for _ in 0..SOLVER_STEPS {
        if dot(&residual, &residual) <= goal {
            break;
        }
        for c in 0..n {
            scaled[c] = direction[c] / diagonal[c];
        }
        apply(&scaled, &mut image);
        let along = dot(&shadow, &image);
        if rho == 0.0 || along == 0.0 {
            shadow.copy_from_slice(&residual);
            direction.copy_from_slice(&residual);
            rho = dot(&shadow, &residual);
            continue;
        }
        let alpha = rho / along;
        for c in 0..n {
            x[c] += alpha * scaled[c];
            residual[c] -= alpha * image[c];
        }
        for c in 0..n {
            scaled[c] = residual[c] / diagonal[c];
        }
        apply(&scaled, &mut second);
        let size = dot(&second, &second);
        let omega = if size > 0.0 {
            dot(&second, &residual) / size
        } else {
            0.0
        };
        for c in 0..n {
            x[c] += omega * scaled[c];
            residual[c] -= omega * second[c];
        }
        let next = dot(&shadow, &residual);
        let beta = if omega == 0.0 {
            0.0
        } else {
            next / rho * (alpha / omega)
        };
        for c in 0..n {
            direction[c] = residual[c] + beta * (direction[c] - omega * image[c]);
        }
        rho = next;
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn earth_column() -> SaturatedColumn {
        SaturatedColumn::new(9.81, 1.0, 0.0065)
    }

    #[test]
    fn warm_columns_hold_as_much_water_as_soundings_say() {
        let column = earth_column();
        let (tropics, freezing) = (column.water(28.0), column.water(0.0));
        assert!((65.0..85.0).contains(&tropics), "{tropics} mm at 28 C");
        assert!((8.0..15.0).contains(&freezing), "{freezing} mm at 0 C");
    }

    #[test]
    fn saturated_columns_are_finite_and_grow_with_warmth() {
        for (gravity, bar) in [(1.0, 1e-3), (3.0, 0.5), (9.81, 1.0), (30.0, 200.0)] {
            let column = SaturatedColumn::new(gravity, bar, 0.665 * gravity / HEAT_CAPACITY);
            let water: Vec<f64> = (-90..70).map(|t| column.water(f64::from(t))).collect();
            assert!(water.iter().all(|w| w.is_finite() && *w > 0.0));
            let boils = bar < 0.3;
            assert!(boils || water.windows(2).all(|pair| pair[1] >= pair[0]));
        }
    }
}
