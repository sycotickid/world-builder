//! Moisture budget and precipitation (SPEC §6.6.5). The water vapor of the air column is
//! carried between the cells of the coarse climate grid without loss: what evaporates is
//! rained out somewhere. Rain, evaporation and soil water are worked out on the cells of the
//! world mesh, where the relief is.
//!
//! The state is the column water (mm) that a cell would have above the level at which Earth's
//! sea lies under its air; over high ground the column holds less by the vapor scale height. Each month is solved implicitly in a few
//! steps, with the rain linearized around the last guess.

use rayon::prelude::*;

use super::atmosphere::sat_vapour_hpa;
use super::ebm::sea_ice;
use super::geom::{Geo, Grid};
use super::vapor::{Faces, Flow, SaturatedColumn, Transport};
use crate::math::{self, Vec3, smoothstep};

const DAY: f64 = 86_400.0;
pub const DAYS_PER_MONTH: f64 = 365.25 / 12.0;
const STEPS_PER_MONTH: usize = 2;
const STEP_DAYS: f64 = DAYS_PER_MONTH / STEPS_PER_MONTH as f64;
/// Months run before January to forget the start.
const SPIN_UP_MONTHS: usize = 3;
/// The same without a sea, where nothing makes up for the water that runs off: the soil has to
/// dry until it holds its rain.
const SEALESS_SPIN_UP_MONTHS: usize = 72;
/// Rounds of the linearized rain per step, and the relative change at which they stop.
const MAX_ROUNDS: usize = 12;
const SETTLED: f64 = 1e-4;
const DRIEST_COLUMN_MM: f64 = 1e-9;

/// Height (m) over which vapor falls by a factor e on Earth (ITU-R P.836). Air under
/// stronger gravity cools faster upward, so its vapor lies lower.
const VAPOR_SCALE_HEIGHT_M: f64 = 2400.0;
const EARTH_GRAVITY: f64 = 9.81;
/// Share (as an exponent) of the blocked vapor that does not find a way around the relief.
const BLOCKING: f64 = 0.5;

/// Eddy diffusivity (m²/s) of the vapor within the tropics and outside them.
const TROPICAL_MIXING: f64 = 1.69e6;
const EDDY_MIXING: f64 = 2.82e6;
/// Edges of both regimes as shares of the width of the Hadley cell.
const TROPICS_END: f64 = 0.4;
const EDDIES_BEGIN: f64 = 1.07;
/// The air above the tropics is as warm along a whole parallel (no force balances a contrast
/// there): fully up to the first share of the width of the Hadley cell, not beyond the second.
const UNIFORM_AIR_TO: f64 = 0.67;
const UNIFORM_AIR_END: f64 = 1.17;
/// Warmth (K) by which the sea counts more where it convects.
const CONVECTING_SEA_K: f64 = 2.0;

/// Rain by the relative humidity `r` of the column: a turnover in `SHORTEST_TURNOVER` days at
/// saturation and `67·exp(−11.4·(r − 0.37))` times longer in dry air. The steepness is that
/// of Bretherton, Peters & Back (2004); the two others fit ITU-R P.836 water and P.837 rain.
const SHORTEST_TURNOVER_DAYS: f64 = 4.86;
const DRY_TURNOVER_DAYS: f64 = 67.0;
const RAIN_STEEPNESS: f64 = 11.4;
const DRY_HUMIDITY: f64 = 0.37;
/// Rate (per day) at which water beyond saturation falls.
const EXCESS_RATE: f64 = 5.0;
/// Share of the slope wind that lifts the whole column, and the rain left in its lee.
const LIFTED_SHARE: f64 = 0.4;
const LEE_RAIN: f64 = 0.1;
/// Wind (m/s) that brings new air to a slope. Rain cannot fall faster than the air over a
/// coarse cell is replaced, however strong the lift.
const RESUPPLY_WIND: f64 = 8.0;

/// Exchange coefficient of vapor at the sea surface (1.1e-3 in TOGA COARE, Fairall et al.
/// 1996; 1.2e-3 in Smith 1989).
const SEA_EXCHANGE: f64 = 1.17e-3;
const SALT_WATER: f64 = 0.98;
/// Saturation humidity of air 1 K colder than the sea, relative to the sea's.
const AIR_OVER_SEA: f64 = 0.937;
/// Relative humidity of the air at the sea in a dry column, and its rise to a saturated one
/// (ITU-R P.836, surface against column).
const DRY_COLUMN_SEA_AIR: f64 = 0.39;
const MOIST_COLUMN_SEA_AIR: f64 = 0.63;
/// Winds (m/s) that a monthly mean leaves out: gusts, and storms at storm-track factor 1.
const GUST_WIND: f64 = 2.2;
const STORM_WIND: f64 = 8.0;
const SEA_FREEZES_C: f64 = -1.8;
const VAPOR_GAS_CONSTANT: f64 = 461.5;

/// Soil water: the bucket of Manabe (1969), which holds 150 mm and evaporates freely above
/// three quarters. Rain runs off by the fourth power of its filling.
const SOIL_CAPACITY_MM: f64 = 150.0;
const FREE_EVAPORATION_FILLING: f64 = 0.75;

pub struct MoistureInput<'a> {
    /// The mesh the vapor is carried on, and the one it rains on.
    pub coarse: &'a Geo<'a>,
    pub fine: &'a Geo<'a>,
    pub grid: &'a Grid,
    pub radius_m: f64,
    pub omega: f64,
    pub gravity: f64,
    pub surface_pressure_bar: f64,
    pub air_density: f64,
    /// Lapse rate (K/m) of the air.
    pub lapse_rate: f64,
    pub hadley_deg: f64,
    /// Pressure gradient (Pa/m) and land share per coarse cell.
    pub pressure_gradient: &'a [[Vec3; 12]],
    pub coarse_land: &'a [f64],
    /// Smoothed height of the ground per fine cell (m, sea = 0).
    pub elevation: &'a [f64],
    /// Height above the sea (m) of the level from which the columns count.
    pub level: f64,
    pub land: &'a [f64],
    /// Air temperature (°C) at the surface and at sea level (the sea's own over the sea).
    pub surface_temperature: &'a [[f64; 12]],
    pub sea_level_temperature: &'a [[f64; 12]],
    /// Surface wind (m/s).
    pub wind: Winds<'a>,
    /// Storm-track factor per cell and month.
    pub storm: &'a [[f64; 12]],
}

/// A monthly wind field (m/s, east/north): f64 on the coarse grid, f32 storage on the
/// fine mesh (f64 would cost 192 B per cell per field, about 0.5 GB at Ultra).
#[derive(Clone, Copy)]
pub enum Winds<'a> {
    F64(&'a [[[f64; 2]; 12]]),
    F32(&'a [[[f32; 2]; 12]]),
}

impl Winds<'_> {
    #[inline]
    fn at(self, c: usize, m: usize) -> [f64; 2] {
        match self {
            Winds::F64(w) => w[c][m],
            Winds::F32(w) => [f64::from(w[c][m][0]), f64::from(w[c][m][1])],
        }
    }
}

pub struct MoistureOutput {
    /// mm per month.
    pub precip: Vec<[f64; 12]>,
    pub budget: Budget,
}

/// Global means of the year's water (mm).
#[derive(Clone, Copy, Debug, Default)]
pub struct Budget {
    pub precipitation: f64,
    pub sea_evaporation: f64,
    pub land_evaporation: f64,
    /// Vapor at the end of the year less that at its start.
    pub vapor_gain: f64,
    /// Mean column water.
    pub vapor: f64,
}

/// Areas (unit sphere) that tie the two meshes together. A coarse cell is as large as the
/// fine cells it owns, so that water counted on either mesh is the same.
struct Areas {
    fine: Vec<f64>,
    coarse: Vec<f64>,
}

impl Areas {
    fn new(input: &MoistureInput) -> Self {
        let fine = input.fine.mesh.area.clone();
        let mut coarse = vec![0.0; input.coarse.len()];
        for (&owner, area) in input.grid.fine_to_coarse.iter().zip(&fine) {
            coarse[owner as usize] += area;
        }
        for (area, own) in coarse.iter_mut().zip(&input.coarse.mesh.area) {
            if *area == 0.0 {
                *area = *own;
            }
        }
        Self { fine, coarse }
    }

    fn coarse_means<const N: usize>(
        &self,
        grid: &Grid,
        value: impl Fn(usize) -> [f64; N],
    ) -> Vec<[f64; N]> {
        let mut sums = vec![[0.0; N]; self.coarse.len()];
        for (cell, &owner) in grid.fine_to_coarse.iter().enumerate() {
            let values = value(cell);
            for k in 0..N {
                sums[owner as usize][k] += values[k] * self.fine[cell];
            }
        }
        for (sum, area) in sums.iter_mut().zip(&self.coarse) {
            for v in sum {
                *v /= area;
            }
        }
        sums
    }

    fn global_mean(&self, value: impl Fn(usize) -> f64) -> f64 {
        let (mut sum, mut area) = (0.0, 0.0);
        for (cell, a) in self.coarse.iter().enumerate() {
            sum += value(cell) * a;
            area += a;
        }
        sum / area
    }
}

/// What a month asks of a fine cell.
#[derive(Clone, Copy, Default)]
struct Month {
    /// Column water (mm) at saturation.
    saturated: f64,
    /// Rate (per day) of the rain that the slope wind lifts out of a saturated column.
    lift: f64,
    /// Evaporation of the sea into a dry column (mm/day) and its fall per mm of vapor.
    sea_evaporation: f64,
    sea_damping: f64,
    /// Evaporation of wet ground (mm/day).
    ground_evaporation: f64,
}

/// Rain rate (per day) and its slope, d(rate·r)/dr, where new air comes in `resupply` days.
#[inline]
fn rain_rate(humidity: f64, lift: f64, resupply: f64) -> (f64, f64) {
    let steep = RAIN_STEEPNESS * (humidity - DRY_HUMIDITY);
    let delay = DRY_TURNOVER_DAYS * math::exp(-steep.min(60.0));
    let base = 1.0 / (SHORTEST_TURNOVER_DAYS + humidity * delay);
    let base_slope = delay * (RAIN_STEEPNESS * humidity - 1.0) * base * base;
    let (mut rate, mut slope) = (base + lift * humidity, base_slope + lift);
    if rate < LEE_RAIN * base {
        (rate, slope) = (LEE_RAIN * base, LEE_RAIN * base_slope);
    }
    if humidity > 1.0 {
        rate += (humidity - 1.0) * EXCESS_RATE;
        slope += EXCESS_RATE;
    }
    let slope = (rate + humidity * slope).max(rate);
    let shortage = 1.0 + resupply * rate;
    (
        rate / shortage,
        (slope + resupply * rate * rate) / (shortage * shortage),
    )
}

/// Filling of the soil after one step and its evaporation (mm/day), from `rain` and the
/// evaporation of wet ground (mm/day).
#[inline]
fn soil_step(filling: f64, rain: f64, wet_evaporation: f64) -> (f64, f64) {
    let supply = rain * STEP_DAYS / SOIL_CAPACITY_MM;
    let demand = wet_evaporation * STEP_DAYS / SOIL_CAPACITY_MM;
    let mut x = filling;
    for _ in 0..20 {
        let cubed = x * x * x;
        let (share, share_slope) = if x < FREE_EVAPORATION_FILLING {
            (x / FREE_EVAPORATION_FILLING, 1.0 / FREE_EVAPORATION_FILLING)
        } else {
            (1.0, 0.0)
        };
        let error = x - filling - supply * (1.0 - cubed * x) + demand * share;
        let slope = 1.0 + 4.0 * supply * cubed + demand * share_slope;
        let next = (x - error / slope).clamp(0.0, 1.0);
        let change = (next - x).abs();
        x = next;
        if change < 1e-10 {
            break;
        }
    }
    (x, (x / FREE_EVAPORATION_FILLING).min(1.0) * wet_evaporation)
}

pub fn simulate(input: &MoistureInput) -> MoistureOutput {
    Solver::new(input).run()
}

struct Solver<'a> {
    input: &'a MoistureInput<'a>,
    areas: Areas,
    faces: Faces,
    passable: Vec<f64>,
    /// Water above each fine cell relative to that above the level.
    above_ground: Vec<f64>,
    scale_height: f64,
    resupply_days: f64,
    slope: Vec<[f64; 2]>,
    saturated: Vec<[f64; 12]>,
}

impl<'a> Solver<'a> {
    fn new(input: &'a MoistureInput<'a>) -> Self {
        let scale_height = VAPOR_SCALE_HEIGHT_M * EARTH_GRAVITY / input.gravity;
        let above_ground: Vec<f64> = input
            .elevation
            .iter()
            .map(|z| math::exp((input.level - z) / scale_height))
            .collect();
        let faces = Faces::new(input.coarse);
        let passable = (0..faces.len())
            .into_par_iter()
            .map(|face| {
                let share = faces.mean_along(face, |place| {
                    above_ground[input.fine.mesh.nearest(place, None) as usize]
                });
                math::pow(share, BLOCKING)
            })
            .collect();
        let slope = (0..input.fine.len())
            .into_par_iter()
            .map(|cell| {
                let g = input.fine.grad(input.elevation, cell);
                [g[0] / input.radius_m, g[1] / input.radius_m]
            })
            .collect();
        Self {
            areas: Areas::new(input),
            resupply_days: math::sqrt(4.0 * math::PI / input.coarse.len() as f64) * input.radius_m
                / (RESUPPLY_WIND * DAY),
            faces,
            passable,
            above_ground,
            scale_height,
            slope,
            saturated: saturated_columns(input),
            input,
        }
    }

    fn is_sea(&self, cell: usize) -> bool {
        self.input.land[cell] < 0.5
    }

    fn mixing(&self) -> Vec<f64> {
        let edges = [TROPICS_END, EDDIES_BEGIN].map(|share| share * self.input.hadley_deg);
        (0..self.faces.len())
            .map(|face| {
                let latitude = self.faces.latitude(face).to_degrees().abs();
                let outside = smoothstep(edges[0], edges[1], latitude);
                math::lerp(TROPICAL_MIXING, EDDY_MIXING, outside)
            })
            .collect()
    }

    fn month(&self, cell: usize, month: usize) -> Month {
        let input = self.input;
        let saturated = self.saturated[cell][month];
        let wind = input.wind.at(cell, month);
        let slope = self.slope[cell];
        let climb = (wind[0] * slope[0] + wind[1] * slope[1]).clamp(-0.4, 0.3);
        let mut out = Month {
            saturated,
            lift: LIFTED_SHARE * climb / self.scale_height * DAY,
            ..Month::default()
        };
        if self.is_sea(cell) {
            let water = input.sea_level_temperature[cell][month];
            let open = 1.0 - sea_ice(water);
            let warmth = water.max(SEA_FREEZES_C);
            let vapor_density =
                sat_vapour_hpa(warmth) * 100.0 / (VAPOR_GAS_CONSTANT * (warmth + 273.15));
            let storm = STORM_WIND * input.storm[cell][month].min(1.0);
            let speed = math::sqrt(
                wind[0] * wind[0] + wind[1] * wind[1] + GUST_WIND * GUST_WIND + storm * storm,
            );
            let exchange = SEA_EXCHANGE * speed * open * vapor_density * DAY;
            out.sea_evaporation = exchange * (SALT_WATER - DRY_COLUMN_SEA_AIR * AIR_OVER_SEA);
            out.sea_damping = exchange * MOIST_COLUMN_SEA_AIR * AIR_OVER_SEA / saturated;
        } else {
            let warmth = input.surface_temperature[cell][month].max(0.0);
            out.ground_evaporation = 0.25 + 0.17 * warmth;
        }
        out
    }

    fn run(&self) -> MoistureOutput {
        let input = self.input;
        let (cells, columns) = (input.fine.len(), input.coarse.len());
        let mixing = self.mixing();
        let flow = Flow {
            pressure_gradient: input.pressure_gradient,
            land: input.coarse_land,
            air_density: input.air_density,
            omega: input.omega,
            radius_m: input.radius_m,
        };
        let coarse_above: Vec<f64> = self
            .areas
            .coarse_means(input.grid, |cell| [self.above_ground[cell]])
            .into_iter()
            .map(|[share]| share)
            .collect();
        let mut vapor: Vec<f64> = self
            .areas
            .coarse_means(input.grid, |cell| [0.6 * self.saturated[cell][0]])
            .into_iter()
            .map(|[water]| water.max(DRIEST_COLUMN_MM))
            .collect();
        let mut soil = vec![0.5; cells];
        let mut state = vec![Cell::default(); cells];
        let mut precip = vec![[0.0; 12]; cells];
        let mut budget = Budget::default();
        let stored = |vapor: &[f64]| {
            self.areas
                .global_mean(|column| vapor[column] * coarse_above[column])
        };
        let mut first = 0.0;
        let spin_up = if (0..cells).any(|cell| self.is_sea(cell)) {
            SPIN_UP_MONTHS
        } else {
            SEALESS_SPIN_UP_MONTHS
        };
        for run in 0..spin_up + 12 {
            let month = (run + 12 - spin_up % 12) % 12;
            let counted = run >= spin_up;
            if run == spin_up {
                first = stored(&vapor);
            }
            let months: Vec<Month> = (0..cells)
                .into_par_iter()
                .map(|cell| self.month(cell, month))
                .collect();
            let sea = self.areas.coarse_means(input.grid, |cell| {
                [months[cell].sea_evaporation, months[cell].sea_damping]
            });
            let transport = Transport::new(
                input.coarse,
                &self.faces,
                &flow,
                month,
                &mixing,
                &self.passable,
            );
            for _ in 0..STEPS_PER_MONTH {
                let before = vapor.clone();
                let mut grown = vec![1.0; columns];
                let mut land = Vec::new();
                for _ in 0..MAX_ROUNDS {
                    let above = input.grid.to_fine(&vapor);
                    state.par_iter_mut().enumerate().for_each(|(cell, state)| {
                        *state = self.cell_step(cell, &months[cell], above[cell], soil[cell]);
                    });
                    land = self.areas.coarse_means(input.grid, |cell| {
                        let state = &state[cell];
                        [state.rain, state.rain_slope, state.ground_evaporation]
                    });
                    let loss: Vec<f64> = (0..columns)
                        .map(|c| coarse_above[c] / STEP_DAYS + land[c][1] / vapor[c] + sea[c][1])
                        .collect();
                    let gain: Vec<f64> = (0..columns)
                        .map(|c| {
                            coarse_above[c] * before[c] / STEP_DAYS + land[c][1] - land[c][0]
                                + sea[c][0]
                                + land[c][2]
                        })
                        .collect();
                    let next = transport.solve(&self.areas.coarse, &loss, &gain, &vapor);
                    let mut change = 0.0f64;
                    for c in 0..columns {
                        let water = next[c].max(DRIEST_COLUMN_MM);
                        grown[c] = water / vapor[c] - 1.0;
                        change = change.max(grown[c].abs());
                        vapor[c] = water;
                    }
                    if change < SETTLED {
                        break;
                    }
                }
                soil.par_iter_mut()
                    .zip(&state)
                    .for_each(|(soil, state)| *soil = state.soil);
                if counted {
                    precip.par_iter_mut().enumerate().for_each(|(cell, rain)| {
                        let owner = input.grid.fine_to_coarse[cell] as usize;
                        let state = &state[cell];
                        let fallen = state.rain + state.rain_slope * grown[owner];
                        rain[month] += fallen.max(0.0) * STEP_DAYS;
                    });
                    budget.sea_evaporation +=
                        STEP_DAYS * self.areas.global_mean(|c| sea[c][0] - sea[c][1] * vapor[c]);
                    budget.land_evaporation += STEP_DAYS * self.areas.global_mean(|c| land[c][2]);
                    budget.vapor += stored(&vapor) / (12 * STEPS_PER_MONTH) as f64;
                }
            }
        }
        budget.vapor_gain = stored(&vapor) - first;
        let annual = self
            .areas
            .coarse_means(input.grid, |cell| [precip[cell].iter().sum::<f64>()]);
        budget.precipitation = self.areas.global_mean(|c| annual[c][0]);
        MoistureOutput { precip, budget }
    }

    fn cell_step(&self, cell: usize, month: &Month, vapor: f64, soil: f64) -> Cell {
        let (rate, slope) = rain_rate(vapor / month.saturated, month.lift, self.resupply_days);
        let column = vapor * self.above_ground[cell];
        let rain = rate * column;
        let (soil, ground_evaporation) = if self.is_sea(cell) {
            (soil, 0.0)
        } else {
            soil_step(soil, rain, month.ground_evaporation)
        };
        Cell {
            rain,
            rain_slope: slope * column,
            soil,
            ground_evaporation,
        }
    }
}

/// A fine cell after one step: rain and evaporation in mm/day.
#[derive(Clone, Copy, Default)]
struct Cell {
    rain: f64,
    /// Change of the rain per relative change of the vapor.
    rain_slope: f64,
    soil: f64,
    ground_evaporation: f64,
}

/// Saturated column water (mm, above the level) per fine cell and month. Above the tropics the
/// temperature is that of the convecting sea along the parallel.
fn saturated_columns(input: &MoistureInput) -> Vec<[f64; 12]> {
    const BANDS: usize = 90;
    const SPREAD: i32 = 8;
    let column = SaturatedColumn::new(input.gravity, input.surface_pressure_bar, input.lapse_rate);
    let fine = input.fine;
    let band_of = |cell: usize| (fine.lat[cell].to_degrees() + 90.0) / 180.0 * BANDS as f64;
    let mut sums = vec![[[0.0; 2]; 12]; BANDS];
    for cell in 0..fine.len() {
        let temperature = &input.sea_level_temperature[cell];
        if input.land[cell] >= 0.5 || temperature.iter().any(|&t| t <= 0.0) {
            continue;
        }
        let band = (band_of(cell) as usize).min(BANDS - 1);
        for (sum, &t) in sums[band].iter_mut().zip(temperature) {
            let weight =
                fine.mesh.area[cell] * math::exp(((t - 30.0) / CONVECTING_SEA_K).clamp(-20.0, 5.0));
            sum[0] += weight * t;
            sum[1] += weight;
        }
    }
    let kernel: Vec<f64> = (-SPREAD..=SPREAD)
        .map(|k| math::exp(-0.5 * math::sq(f64::from(k) / 3.0)))
        .collect();
    let bands: Vec<[Option<f64>; 12]> = (0..BANDS as i32)
        .map(|band| {
            std::array::from_fn(|month| {
                let (mut warmth, mut weight) = (0.0, 0.0);
                for (k, share) in (-SPREAD..=SPREAD).zip(&kernel) {
                    if (0..BANDS as i32).contains(&(band + k)) {
                        let sum = sums[(band + k) as usize][month];
                        warmth += share * sum[0];
                        weight += share * sum[1];
                    }
                }
                (weight > 0.0).then(|| warmth / weight)
            })
        })
        .collect();
    let edges = [UNIFORM_AIR_TO, UNIFORM_AIR_END].map(|share| share * input.hadley_deg);
    (0..fine.len())
        .into_par_iter()
        .map(|cell| {
            let latitude = fine.lat[cell].to_degrees().abs();
            let uniform = ((edges[1] - latitude) / (edges[1] - edges[0])).clamp(0.0, 1.0);
            let x = (band_of(cell) - 0.5).clamp(0.0, (BANDS - 1) as f64);
            let low = (x as usize).min(BANDS - 2);
            std::array::from_fn(|month| {
                let own = input.sea_level_temperature[cell][month];
                let air = match (bands[low][month], bands[low + 1][month]) {
                    (Some(a), Some(b)) => math::lerp(a, b, x - low as f64),
                    (Some(a), None) | (None, Some(a)) => a,
                    (None, None) => own,
                };
                let cooler = input.lapse_rate * input.level;
                column.water(math::lerp(own, air, uniform) - cooler)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn humid_columns_rain_faster() {
        let rates: Vec<f64> = (1..130)
            .map(|r| rain_rate(f64::from(r) / 100.0, 0.0, 0.3).0 * f64::from(r))
            .collect();
        assert!(rates.windows(2).all(|pair| pair[1] > pair[0]));
        let days = |r: f64| 1.0 / rain_rate(r, 0.0, 0.0).0;
        assert!((4.8..5.2).contains(&days(1.0)), "{}", days(1.0));
        assert!(days(0.4) > 20.0);
    }

    #[test]
    fn rain_slopes_match_their_differences() {
        for lift in [-3.0, 0.0, 2.0] {
            for humidity in [0.3, 0.6, 0.9, 1.2] {
                let rain = |r: f64| rain_rate(r, lift, 0.3).0 * r;
                let slope = (rain(humidity + 1e-6) - rain(humidity - 1e-6)) / 2e-6;
                let given = rain_rate(humidity, lift, 0.3).1;
                assert!(
                    (given - slope).abs() < 1e-3 * slope.abs().max(1.0) || given > slope,
                    "lift {lift}, humidity {humidity}: {given}, {slope}"
                );
            }
        }
    }

    #[test]
    fn soil_keeps_its_water() {
        for (filling, rain, wet) in [(0.5, 0.0, 5.0), (0.9, 30.0, 4.0), (0.0, 2.0, 6.0)] {
            let (after, evaporation) = soil_step(filling, rain, wet);
            let runoff = rain * after * after * after * after;
            let gain = (after - filling) * SOIL_CAPACITY_MM;
            assert!((0.0..=1.0).contains(&after) && evaporation <= wet);
            assert!(
                (gain - (rain - runoff - evaporation) * STEP_DAYS).abs() < 1e-6,
                "{filling}, {rain}, {wet}"
            );
        }
    }
}
