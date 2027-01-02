//! Ground and vegetation colors of the satellite view.
//!
//! Vegetation thins out gradually with aridity, so the color between a desert and a
//! savanna follows the aridity index itself and no class boundary shows. Bare ground takes
//! its color from what the world holds there: the exposed rock, and the loose sand and
//! alluvium on top of it.
//!
//! The rock, sand and soil colors are the means of NASA's Blue Marble over the matching
//! ground on Earth: rock types of the lithology map of Hartmann & Moosdorf (2012,
//! doi:10.1029/2012GC004370), sand seas of Natural Earth, and observed aridity
//! (docs/SPEC.md §6.9).

use super::riparian;
use super::satellite::{mix, scale3, sm};
use super::{Life, fire_factor, id};
use crate::math::{self, Vec3};
use crate::noise;
use crate::tectonics::Geology;
use crate::tectonics::strata::Lith;
use crate::world::World;

type Rgb32 = [f32; 3];

/// Vegetation cover grows with the aridity index as `1 − exp(−k·AI)`. `k`, the soil and the
/// grass are fitted together to the darkening of Blue Marble with the observed aridity
/// index, over ground of the matching rock (cover 0.06 at AI 0.05, 0.26 at 0.25, 0.7 at 1).
const COVER_RATE: f32 = 1.2;

/// Brightest tenth of the sand seas with an aridity index below 0.05: dunes without gaps.
const SAND: Rgb32 = [209.0, 182.0, 138.0];
/// Simpson and Great Sandy deserts, with the darkening by their sparse plants taken out.
const RED_SAND: Rgb32 = [176.0, 118.0, 78.0];
/// Loose sediment outside the sand seas.
const ALLUVIUM: Rgb32 = [194.0, 165.0, 124.0];
/// Deserts with an annual mean of 5–18 °C.
const COLD_GRAVEL: Rgb32 = [152.0, 137.0, 110.0];
/// Soil under open vegetation, darkened by humus, iron and moisture. From an aridity index
/// of 0.3 on, Blue Marble shows the same dark soil over sand, sediment and shield.
const SOIL: Rgb32 = [90.0, 66.0, 41.0];
/// The same soil on old shields: the Yilgarn and the Great Sandy Desert (116, 75, 48 and
/// 131, 88, 56 at an aridity index of 0.2–0.26), taken on to full soil.
const RED_SOIL: Rgb32 = [108.0, 62.0, 36.0];
/// Aridity index at which soil starts to hide the color of the rock, and at which it hides
/// all of it. Blue Marble darkens evenly between them.
const SOIL_ARIDITY: [f32; 2] = [0.05, 0.52];
/// Dry grass and shrubs, and the canopies trees close into with rising humidity.
const GRASS: Rgb32 = [78.0, 77.0, 42.0];
const DRY_FOREST: Rgb32 = [58.0, 76.0, 36.0];
const RAINFOREST: Rgb32 = [22.0, 56.0, 24.0];
const BROADLEAF: Rgb32 = [50.0, 76.0, 37.0];
const CONIFER: Rgb32 = [31.0, 55.0, 37.0];

/// Mean thickness (m) of loose sand, and of alluvium, that hides half of the rock in a cell.
/// A few grains hide the rock below them, so what shows is where the cover has gaps: sand
/// sheets close at about a meter, river plains leave more rises free.
const SAND_HALF_M: f32 = 1.0;
const ALLUVIUM_HALF_M: f32 = 5.0;
/// Height difference (m) to the neighboring cells from which slopes start to shed loose
/// cover, and from which they keep none: 0.5 and 2 % over the 60 km between cells.
const LOOSE_COVER_RELIEF_M: [f32; 2] = [300.0, 1200.0];
/// Aridity index at which the moisture scale used between cells reaches one half.
const MOISTURE_HALF_ARIDITY: f32 = 0.5;

/// Share of the ground that plants hide from above at aridity index `aridity`.
pub(super) fn vegetation_cover(aridity: f32) -> f32 {
    1.0 - math::expf(-COVER_RATE * aridity.max(0.0))
}

/// Mean of `values` over the cells that stand for `cell`: the cell itself where it is
/// `usable`, or else its usable neighbors, or else theirs. Every cell has one value, so
/// colors stay continuous along shores and ice margins, whatever triangle a spot is in.
pub(super) fn stand_in<const N: usize>(
    world: &World,
    cell: usize,
    usable: impl Fn(usize) -> bool,
    values: impl Fn(usize) -> [f32; N],
) -> [f32; N] {
    if usable(cell) {
        return values(cell);
    }
    let mut sum = [0.0; N];
    let mut count = 0.0;
    let mut add = |other: u32| {
        if usable(other as usize) {
            for (total, value) in sum.iter_mut().zip(values(other as usize)) {
                *total += value;
            }
            count += 1.0;
        }
        count > 0.0
    };
    let neighbors = world.mesh.neighbors(cell);
    let mut found = false;
    for &near in neighbors {
        found |= add(near);
    }
    if !found {
        for &near in neighbors {
            for &far in world.mesh.neighbors(near as usize) {
                found |= add(far);
            }
        }
    }
    if found {
        sum.map(|total| total / count)
    } else {
        values(cell)
    }
}

/// Moisture, annual mean temperature, production, relief, iron-red weathering, the color of
/// the bare ground, and how far full weathering shifts that color.
pub(super) type OpenGround = [f32; 11];

/// Open ground of `cell`. Sea and ice have no soil, so the land next to them stands in.
///
/// The moisture scale `AI / (AI + ½)` is bounded: cold cells reach an aridity index of 5
/// and more without being lusher, and would turn the dry land beside them green.
pub(super) fn open_ground(world: &World, life: &Life, cell: usize) -> OpenGround {
    let has_soil = |c: usize| world.elevation[c] >= 0.0 && life.biome[c] != id::ICE;
    stand_in(world, cell, has_soil, |c| {
        let aridity = life.aridity[c].max(0.0);
        let iron = world.geology.as_ref().map_or(0.0, |g| iron_red(g, c));
        let plain = ground_of(world, c, 0.0);
        let red = ground_of(world, c, iron);
        [
            aridity / (aridity + MOISTURE_HALF_ARIDITY),
            life.annual_temp[c],
            life.npp[c],
            land_relief(world, c),
            iron,
            plain[0],
            plain[1],
            plain[2],
            red[0] - plain[0],
            red[1] - plain[1],
            red[2] - plain[2],
        ]
    })
}

/// What colors the land around one pixel: position, mesh triangle and noise.
pub(super) struct Spot<'a> {
    pub world: &'a World,
    pub position: Vec3,
    pub triangle: [u32; 3],
    /// Barycentric weights of `triangle`.
    pub weights: [f64; 3],
    /// Open ground of the corners of `triangle`.
    pub ground: &'a [OpenGround; 3],
    /// Regional noise (−1..1), for what the world does not model (iron in the parent rock).
    pub hue: f32,
    /// Noise (−1..1) over about 190, 90 and 27 km: patchy canopies, soils and local storms.
    pub patches: [f32; 3],
}

impl Spot<'_> {
    /// Color of ice-free land below the tree line, and its net primary production.
    pub fn color_and_npp(&self) -> (Rgb32, f32) {
        let mut mean: OpenGround = [0.0; 11];
        for (corner, &weight) in self.ground.iter().zip(&self.weights) {
            for (total, value) in mean.iter_mut().zip(corner) {
                *total += value * weight as f32;
            }
        }
        let [
            moisture,
            annual_temp,
            npp,
            relief,
            iron,
            plain @ ..,
            d_red,
            d_green,
            d_blue,
        ] = mean;
        // Weathering also depends on the iron in the parent rock.
        let weathered = sm(-0.5, 0.4, self.hue);
        let bare = [
            plain[0] + weathered * d_red,
            plain[1] + weathered * d_green,
            plain[2] + weathered * d_blue,
        ];
        let soil = mix(SOIL, RED_SOIL, iron * weathered);
        let aridity = MOISTURE_HALF_ARIDITY * moisture / (1.0 - moisture).max(0.05);
        let aridity = aridity * self.soil_moisture_patch();
        let at = |aridity: f32| {
            let ground = self.ground_color(bare, soil, aridity, annual_temp);
            let canopy = self.canopy(aridity, annual_temp);
            mix(ground, canopy, vegetation_cover(aridity))
        };
        let bank = riparian::river_bank(self, aridity, relief);
        let color = if bank > 0.0 {
            mix(at(aridity), at(riparian::WATERED_ARIDITY), bank)
        } else {
            at(aridity)
        };
        (color, npp)
    }

    pub(super) fn interpolate(&self, field: &[f32]) -> f32 {
        (0..3)
            .map(|k| f64::from(field[self.triangle[k] as usize]) * self.weights[k])
            .sum::<f64>() as f32
    }

    /// Noise (−1..1) of its own at the given wavelength.
    pub(super) fn noise(&self, seed: u64, wavelength_km: f64) -> f32 {
        let frequency = self.world.radius_km() / wavelength_km;
        noise::simplex3(seed, math::scale(self.position, frequency)) as f32
    }

    /// Relative soil moisture: soils and local storms vary within a cell.
    fn soil_moisture_patch(&self) -> f32 {
        1.0 - 0.14 * self.patches[0] + 0.16 * self.patches[1] + 0.1 * self.patches[2]
    }

    fn canopy(&self, aridity: f32, annual_temp: f32) -> Rgb32 {
        let fire = fire_factor(self.world.config.atmosphere.o2_fraction);
        let humidity = aridity / fire;
        let tropical = mix(DRY_FOREST, RAINFOREST, sm(0.8, 1.9, humidity));
        let temperate = mix(CONIFER, BROADLEAF, sm(0.0, 8.0, annual_temp));
        let temperate = mix(temperate, scale3(temperate, 0.75), sm(1.2, 2.6, humidity));
        let trees = mix(temperate, tropical, sm(13.0, 21.0, annual_temp));
        let trees = mix(trees, scale3(trees, 1.18), 0.5 + 0.5 * self.patches[0]);
        mix(GRASS, trees, sm(0.35, 1.15, humidity))
    }

    /// Ground between the plants: frost-shattered gravel takes over where the year is cold,
    /// and soil where it is moister.
    fn ground_color(&self, bare: Rgb32, soil: Rgb32, aridity: f32, annual_temp: f32) -> Rgb32 {
        let gravel = mix(bare, COLD_GRAVEL, 0.6 * sm(17.0, 5.0, annual_temp));
        let [thin, full] = SOIL_ARIDITY;
        mix(gravel, soil, (aridity - thin) / (full - thin))
    }
}

/// Bare ground of one cell: its rock, and the sand and alluvium that lie on it. The color
/// is linear in `redness`.
fn ground_of(world: &World, cell: usize, redness: f32) -> Rgb32 {
    let count = world.mesh.len();
    let geology = world.geology.as_ref();
    let strata = geology.filter(|g| g.lith_top.len() == count && g.lith_top_m.len() == count);
    let hydro = world.hydro.as_ref().filter(|h| h.sediment.len() == count);

    let (lithology, loose_sand_m) =
        strata.map_or((Lith::Sand, SAND_HALF_M), |g| {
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
    let [gentle, steep] = LOOSE_COVER_RELIEF_M;
    let kept = sm(steep, gentle, land_relief(world, cell));
    let loose = mix(mix(SAND, RED_SAND, redness), ALLUVIUM, alluvium_share);
    let loose_share = kept * (1.0 - (1.0 - sand_share) * (1.0 - alluvium_share));
    mix(rock, loose, loose_share)
}

/// Greatest height difference (m) to the neighboring cells, with the sea at zero.
fn land_relief(world: &World, cell: usize) -> f32 {
    let height = |c: usize| world.elevation[c].max(0.0);
    let steps = world.mesh.neighbors(cell).iter();
    steps
        .map(|&near| (height(near as usize) - height(cell)).abs())
        .fold(0.0, f32::max)
}

/// Iron-red weathering (0..1): it needs a surface that has lain open for a very long time,
/// as on old shields that lost little rock since (Red Centre of Australia).
fn iron_red(geology: &Geology, cell: usize) -> f32 {
    let age = geology.crust_age.get(cell).copied().unwrap_or(0.0);
    let lost = geology.exhumation_m.get(cell).copied().unwrap_or(0.0);
    sm(900.0, 2600.0, age) * sm(1500.0, 100.0, lost)
}

/// Exposed rock in a dry climate. The lithology map does not separate shale from sandstone,
/// so both lie close to the mean of its siliciclastic ground (179, 149, 110), shale darker.
/// Evaporite is the color of salt flats.
fn rock_color(lithology: Lith) -> Rgb32 {
    match lithology {
        Lith::Shale => [166.0, 142.0, 110.0],
        Lith::Sandstone => [184.0, 150.0, 108.0],
        Lith::Carbonate => [186.0, 159.0, 120.0],
        Lith::Evaporite => [214.0, 204.0, 180.0],
        Lith::Basalt => [131.0, 106.0, 75.0],
        Lith::Sand => SAND,
        Lith::Basement => [162.0, 137.0, 105.0],
    }
}
