//! Ground and vegetation colors of the satellite view.
//!
//! Vegetation thins out gradually with aridity, so the color between a desert and a
//! savanna follows the aridity index itself and no class boundary shows. Bare ground takes
//! its color from what the world holds there: the exposed rock, loose sand and alluvium on
//! top of it, relief, and the wind that carries the sand.

use super::satellite::{mix, scale3, sm};
use super::{Life, fire_factor};
use crate::math::{self, Vec3};
use crate::noise;
use crate::tectonics::Geology;
use crate::tectonics::strata::Lith;
use crate::world::World;

type Rgb32 = [f32; 3];

const LAND_SEED: u64 = 0x1A4D_5CA9_E000_0044;

/// Vegetation cover grows with the aridity index as `1 − exp(−k·AI)`. `k` is fitted to the
/// darkening of NASA's Blue Marble with the observed aridity index (cover 0.1 at AI 0.05,
/// 0.4 at 0.23, 0.7 at 0.55, 0.9 at 1).
const COVER_RATE: f32 = 2.2;

const SAND: Rgb32 = [222.0, 196.0, 148.0];
const RED_SAND: Rgb32 = [192.0, 142.0, 100.0];
const ALLUVIUM: Rgb32 = [206.0, 186.0, 150.0];
const COLD_GRAVEL: Rgb32 = [160.0, 150.0, 132.0];
/// Soil under open vegetation: darker than desert ground, from humus and moisture.
const SOIL: Rgb32 = [142.0, 114.0, 78.0];
/// Dry grass and shrubs, and the canopies trees close into with rising humidity.
const GRASS: Rgb32 = [92.0, 98.0, 54.0];
const DRY_FOREST: Rgb32 = [66.0, 88.0, 42.0];
const RAINFOREST: Rgb32 = [22.0, 56.0, 24.0];
const BROADLEAF: Rgb32 = [56.0, 86.0, 41.0];
const CONIFER: Rgb32 = [31.0, 55.0, 37.0];

/// Loose sand (m) that hides half of the rock below it, and the same for alluvium.
const SAND_HALF_M: f32 = 12.0;
const ALLUVIUM_HALF_M: f32 = 25.0;
/// Scales (km) of the patchiness of soil moisture: local storms and soil texture.
const SOIL_PATCH_KM: [f64; 2] = [150.0, 45.0];
/// Width (km) of wind-laid sand streaks and the half length over which they are traced.
const STREAK_WIDTH_KM: f64 = 55.0;
const STREAK_HALF_LENGTH_KM: f64 = 105.0;
const STREAK_SAMPLES: i32 = 6;
/// Half width of the green belt along a river, in mean cell spacings.
const RIPARIAN_HALF_WIDTH: f64 = 0.11;
/// Aridity index above which a river bank no longer stands out from its surroundings.
const RIPARIAN_MAX_ARIDITY: f32 = 0.6;

/// Share of the ground that plants hide from above at aridity index `aridity`.
pub(super) fn vegetation_cover(aridity: f32) -> f32 {
    1.0 - math::expf(-COVER_RATE * aridity.max(0.0))
}

/// What colors the land around one pixel: position, mesh triangle and sub-cell height.
pub(super) struct Spot<'a> {
    pub world: &'a World,
    pub life: &'a Life,
    pub position: Vec3,
    pub triangle: [u32; 3],
    /// Barycentric weights of `triangle`.
    pub weights: [f64; 3],
    /// Height (m) of the detailed surface above the surface between the cell centers.
    pub local_height: f32,
    /// Regional noise (−1..1), for what the world does not model (iron in the parent rock).
    pub hue: f32,
    /// Local noise (−1..1): patchy canopies and sand.
    pub local_tone: f32,
}

/// Bare ground of one cell: the rock, what lies loose on it, and how much of it.
struct Ground {
    rock: Rgb32,
    loose: Rgb32,
    loose_share: f32,
}

impl Spot<'_> {
    /// Color of ice-free land below the tree line.
    pub fn color(&self) -> Rgb32 {
        let annual_temp = self.interpolate(&self.life.annual_temp);
        let aridity = self.interpolate(&self.life.aridity) * self.soil_moisture_patch();
        let ground = self.ground(aridity, annual_temp);
        let canopy = self.canopy(aridity, annual_temp);
        let mut cover = vegetation_cover(aridity);
        if aridity < RIPARIAN_MAX_ARIDITY {
            let bank = self.river_bank() * sm(RIPARIAN_MAX_ARIDITY, 0.3, aridity);
            cover += (0.75 - cover).max(0.0) * bank;
        }
        mix(ground, canopy, cover)
    }

    fn interpolate(&self, field: &[f32]) -> f32 {
        (0..3)
            .map(|k| f64::from(field[self.triangle[k] as usize]) * self.weights[k])
            .sum::<f64>() as f32
    }

    fn scaled_noise(&self, channel: u64, position: Vec3, wavelength_km: f64) -> f32 {
        let frequency = self.world.radius_km() / wavelength_km;
        noise::simplex3(LAND_SEED ^ channel, math::scale(position, frequency)) as f32
    }

    /// Relative soil moisture: hollows collect water and heights shed it, and soils and
    /// local storms vary within a cell.
    fn soil_moisture_patch(&self) -> f32 {
        let hollow = (-self.local_height / 150.0).clamp(-1.0, 1.0);
        let soil = 0.22 * self.scaled_noise(1, self.position, SOIL_PATCH_KM[0])
            + 0.18 * self.scaled_noise(2, self.position, SOIL_PATCH_KM[1]);
        math::expf(soil + 0.3 * hollow)
    }

    fn canopy(&self, aridity: f32, annual_temp: f32) -> Rgb32 {
        let fire = fire_factor(self.world.config.atmosphere.o2_fraction);
        let humidity = aridity / fire;
        let tropical = mix(DRY_FOREST, RAINFOREST, sm(0.8, 1.9, humidity));
        let temperate = mix(CONIFER, BROADLEAF, sm(0.0, 8.0, annual_temp));
        let temperate = mix(temperate, scale3(temperate, 0.75), sm(1.2, 2.6, humidity));
        let trees = mix(temperate, tropical, sm(13.0, 21.0, annual_temp));
        let trees = mix(trees, scale3(trees, 1.18), 0.5 + 0.5 * self.local_tone);
        mix(GRASS, trees, sm(0.35, 1.15, humidity))
    }

    fn ground(&self, aridity: f32, annual_temp: f32) -> Rgb32 {
        // Little sand moves between plants.
        let streak = if aridity < 0.5 {
            self.sand_streak() * sm(0.5, 0.25, aridity) * (0.6 + 0.4 * self.local_tone)
        } else {
            0.0
        };
        let hollow = (-self.local_height / 120.0).clamp(-1.0, 1.0);
        let mut color = [0.0; 3];
        for k in 0..3 {
            let cell = self.ground_of(self.triangle[k] as usize);
            // Wind piles loose sand up in some places and sweeps it from others; a full
            // cover and bare rock stay what they are.
            let movable = 4.0 * cell.loose_share * (1.0 - cell.loose_share);
            let share = cell.loose_share + movable * (0.25 * streak + 0.3 * hollow);
            let loose = scale3(cell.loose, 1.0 + 0.05 * streak);
            let mixed = mix(cell.rock, loose, share);
            for (sum, value) in color.iter_mut().zip(mixed) {
                *sum += value * self.weights[k] as f32;
            }
        }
        // Frost-shattered gravel takes over where the year is cold.
        color = mix(color, COLD_GRAVEL, 0.6 * sm(17.0, 5.0, annual_temp));
        mix(color, SOIL, 0.7 * sm(0.1, 0.6, aridity))
    }

    fn ground_of(&self, cell: usize) -> Ground {
        let count = self.world.mesh.len();
        let geology = self.world.geology.as_ref();
        let strata = geology.filter(|g| g.lith_top.len() == count && g.lith_top_m.len() == count);
        let hydro = self
            .world
            .hydro
            .as_ref()
            .filter(|h| h.sediment.len() == count);
        let flat = sm(450.0, 80.0, self.world.relief()[cell]);

        let redness = geology.map_or(0.0, |g| iron_red(g, cell)) * sm(-0.5, 0.4, self.hue);
        let sand = mix(SAND, RED_SAND, redness);
        let (lithology, loose_sand_m) = strata.map_or((Lith::Sand, SAND_HALF_M), |g| {
            match Lith::from_u8(g.lith_top[cell]) {
                Lith::Sand => (Lith::Basement, g.lith_top_m[cell]),
                rock => (rock, 0.0),
            }
        });
        let mut rock = mix(rock_color(lithology), RED_SAND, 0.35 * redness);
        if let Some(g) = geology.filter(|g| g.volcanic_m.len() == count) {
            let fresh = sm(60.0, 5.0, g.eruption_age_myr[cell]);
            let dark = sm(20.0, 250.0, g.volcanic_m[cell]) * (1.0 - g.volcanic_silicic[cell]);
            rock = mix(rock, rock_color(Lith::Basalt), dark * (0.3 + 0.6 * fresh));
        }

        let sand_share = loose_sand_m / (loose_sand_m + SAND_HALF_M);
        let alluvium_m = hydro.map_or(0.0, |h| h.sediment[cell].max(0.0));
        let alluvium_share = alluvium_m / (alluvium_m + ALLUVIUM_HALF_M);
        Ground {
            rock,
            loose: mix(sand, ALLUVIUM, alluvium_share),
            loose_share: flat * (1.0 - (1.0 - sand_share) * (1.0 - alluvium_share)),
        }
    }

    /// Streaks (−1..1) along the direction in which the wind moves sand, whose transport
    /// grows with the cube of the wind speed: noise averaged along the sand's path.
    fn sand_streak(&self) -> f32 {
        let count = self.world.mesh.len();
        let Some(climate) = self
            .world
            .climate
            .as_ref()
            .filter(|c| c.wind.len() == count)
        else {
            return 0.0;
        };
        let (mut drift_east, mut drift_north) = (0.0, 0.0);
        for k in 0..3 {
            for [east, north] in climate.wind[self.triangle[k] as usize] {
                let (east, north) = (f64::from(east), f64::from(north));
                let weight = self.weights[k] * (east * east + north * north);
                drift_east += weight * east;
                drift_north += weight * north;
            }
        }
        let strength = math::sqrt(drift_east * drift_east + drift_north * drift_north);
        if strength < 1e-6 {
            return 0.0;
        }
        let (east, north) = math::tangent_basis(self.position);
        let along = math::add(
            math::scale(east, drift_east / strength),
            math::scale(north, drift_north / strength),
        );
        let step = STREAK_HALF_LENGTH_KM / f64::from(STREAK_SAMPLES) / self.world.radius_km();
        let sum: f32 = (-STREAK_SAMPLES..=STREAK_SAMPLES)
            .map(|k| {
                let at = math::add(self.position, math::scale(along, f64::from(k) * step));
                self.scaled_noise(3, at, STREAK_WIDTH_KM)
            })
            .sum();
        // Neighboring samples are related, so their mean spreads less than one of them.
        (sum / 5.0).clamp(-1.0, 1.0)
    }

    /// How much (0..1) the nearest large river waters this spot.
    fn river_bank(&self) -> f32 {
        let mesh = &self.world.mesh;
        let count = mesh.len();
        let Some(hydro) = self
            .world
            .hydro
            .as_ref()
            .filter(|h| h.flow_to.len() == count)
        else {
            return 0.0;
        };
        let half_width = RIPARIAN_HALF_WIDTH * mesh.spacing;
        let mut best = 0.0f32;
        let mut reach = |from: usize, to: usize| {
            let strength = sm(30.0, 1200.0, hydro.discharge[from]);
            if strength > best {
                let distance = segment_distance(self.position, mesh.points[from], mesh.points[to]);
                let near = sm(1.0, 0.2, (distance / half_width) as f32);
                best = best.max(strength * near);
            }
        };
        for cell in self.triangle {
            let cell = cell as usize;
            let down = hydro.flow_to[cell] as usize;
            if down < count {
                reach(cell, down);
            }
            for &up in mesh.neighbors(cell) {
                if hydro.flow_to[up as usize] as usize == cell {
                    reach(up as usize, cell);
                }
            }
        }
        best
    }
}

/// Iron-red weathering (0..1): it needs a surface that has lain open for a very long time,
/// as on old shields that lost little rock since (Red Centre of Australia).
fn iron_red(geology: &Geology, cell: usize) -> f32 {
    let age = geology.crust_age.get(cell).copied().unwrap_or(0.0);
    let lost = geology.exhumation_m.get(cell).copied().unwrap_or(0.0);
    sm(900.0, 2600.0, age) * sm(1500.0, 100.0, lost)
}

/// Exposed rock in a dry climate.
fn rock_color(lithology: Lith) -> Rgb32 {
    match lithology {
        Lith::Shale => [158.0, 138.0, 112.0],
        Lith::Sandstone => [186.0, 140.0, 98.0],
        Lith::Carbonate => [196.0, 180.0, 150.0],
        Lith::Evaporite => [214.0, 204.0, 180.0],
        Lith::Basalt => [98.0, 88.0, 80.0],
        Lith::Sand => SAND,
        Lith::Basement => [148.0, 116.0, 88.0],
    }
}

/// Distance (radians, for points close together) from `p` to the line from `a` to `b`.
fn segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let (along, offset) = (math::sub(b, a), math::sub(p, a));
    let t = (math::dot(offset, along) / math::dot(along, along).max(1e-18)).clamp(0.0, 1.0);
    math::len(math::sub(offset, math::scale(along, t)))
}
