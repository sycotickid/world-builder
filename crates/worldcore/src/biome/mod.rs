//! Biomes, Köppen–Geiger, soils, NPP (SPEC §6.9).
//!
//! Inputs, all optional except elevation: `climate` (else a latitude-based fallback),
//! `epoch` (aridity with vegetation feedback, ice, floodplains, loess, former ice for till),
//! `hydro` (lakes, sediment), `geology` (volcanic arcs, hotspots). Run after the recent
//! epoch so its outputs feed the classification.

pub mod climate_input;
pub mod koppen;
mod landscape;
mod riparian;
mod satellite;

use rayon::prelude::*;

use crate::math;
use crate::palette::Rgb;
use crate::progress::{Ctx, StageResult};
use crate::world::World;

pub use climate_input::{
    ClimateStats, climate_for, fallback_climate, pet_thornthwaite, pet_thornthwaite_f64,
    stats as climate_stats,
};
pub use koppen::{KOPPEN_COUNT, KOPPEN_OCEAN, koppen_code, koppen_color};
pub use satellite::{
    DETAIL_SHADE_STEP, NearbyLand, is_playa, light_dir, satellite_color, satellite_color_with,
    wants_detail_shading,
};

#[derive(Clone, Debug, Default)]
pub struct Life {
    pub biome: Vec<u8>,
    /// Köppen class id (`koppen_code`), `KOPPEN_OCEAN` for ocean cells.
    pub koppen: Vec<u8>,
    /// Miami-model NPP, g dry matter/m²/yr.
    pub npp: Vec<f32>,
    /// 0–1 soil fertility index.
    pub soil: Vec<f32>,
    /// Elevation (m) of the permanent snow line at the cell (warmest month at 0 °C).
    pub snowline_m: Vec<f32>,
    /// Aridity index (P/PET) that the classification used.
    pub aridity: Vec<f32>,
    /// Annual mean temperature (°C).
    pub annual_temp: Vec<f32>,
}

/// Biome ids.
pub mod id {
    pub const OCEAN: u8 = 0;
    pub const LAKE: u8 = 1;
    pub const ICE: u8 = 2;
    pub const TUNDRA: u8 = 3;
    pub const ALPINE: u8 = 4;
    pub const BOREAL_FOREST: u8 = 5;
    pub const TEMPERATE_CONIFER: u8 = 6;
    pub const TEMPERATE_BROADLEAF: u8 = 7;
    pub const TEMPERATE_RAINFOREST: u8 = 8;
    pub const TEMPERATE_GRASSLAND: u8 = 9;
    pub const MEDITERRANEAN: u8 = 10;
    pub const COLD_DESERT: u8 = 11;
    pub const XERIC_SHRUBLAND: u8 = 12;
    pub const HOT_DESERT: u8 = 13;
    pub const TROPICAL_SAVANNA: u8 = 14;
    pub const TROPICAL_DRY_FOREST: u8 = 15;
    pub const TROPICAL_RAINFOREST: u8 = 16;
    pub const WETLAND: u8 = 17;
    pub const MANGROVE: u8 = 18;
    pub const COUNT: usize = 19;
}

const NAMES: [&str; id::COUNT] = [
    "Ocean",
    "Lake",
    "Ice sheet / glacier",
    "Tundra",
    "Alpine",
    "Boreal forest",
    "Temperate conifer forest",
    "Temperate broadleaf forest",
    "Temperate rainforest",
    "Temperate grassland / steppe",
    "Mediterranean woodland",
    "Cold desert",
    "Xeric shrubland",
    "Hot desert",
    "Tropical savanna",
    "Tropical dry forest",
    "Tropical rainforest",
    "Wetland",
    "Mangrove",
];

/// Map colours (distinct, natural-leaning).
const MAP_COLORS: [Rgb; id::COUNT] = [
    [36, 72, 128],
    [70, 130, 190],
    [240, 244, 250],
    [170, 178, 150],
    [150, 138, 128],
    [46, 98, 84],
    [36, 122, 74],
    [96, 164, 70],
    [24, 132, 112],
    [206, 204, 112],
    [176, 150, 60],
    [204, 192, 160],
    [218, 168, 106],
    [244, 214, 146],
    [194, 182, 72],
    [140, 176, 52],
    [18, 104, 38],
    [84, 156, 164],
    [62, 120, 96],
];

/// The class that covers most of a point between three cells, by barycentric `weights`. Its
/// outlines are the lines halfway between cell centers that the vector export draws. The
/// maps, the inspector and the splat export all name the class with this rule.
pub fn prevailing_class(triangle: [u32; 3], weights: [f64; 3], classes: &[u8]) -> u8 {
    let class = triangle.map(|v| classes[v as usize]);
    if class[0] == class[1] && class[0] == class[2] {
        return class[0];
    }
    let share = |k: usize| -> f64 {
        (0..3)
            .filter(|&j| class[j] == class[k])
            .map(|j| weights[j])
            .sum()
    };
    let shares = [share(0), share(1), share(2)];
    let mut best = 0;
    for k in 1..3 {
        if shares[k] > shares[best] {
            best = k;
        }
    }
    class[best]
}

pub fn biome_name(b: u8) -> &'static str {
    NAMES.get(b as usize).copied().unwrap_or("?")
}

pub fn biome_color(b: u8) -> Rgb {
    MAP_COLORS
        .get(b as usize)
        .copied()
        .unwrap_or([128, 128, 128])
}

/// Miami model (Lieth 1975): NPP in g/m²/yr from annual mean T (°C) and annual P (mm).
pub fn miami_npp(t_ann: f32, p_ann: f32) -> f32 {
    let t = f64::from(t_ann);
    let p = f64::from(p_ann.max(0.0));
    let npp_t = 3000.0 / (1.0 + math::exp(1.315 - 0.119 * t));
    let npp_p = 3000.0 * (1.0 - math::exp(-0.000664 * p));
    npp_t.min(npp_p) as f32
}

/// Fire-frequency multiplier from O₂: 1 at 21 %, higher O₂ burns more (forest → savanna),
/// lower O₂ burns less.
pub fn fire_factor(o2: f64) -> f32 {
    (1.0 + 1.2 * (o2 - 0.21) / 0.1).clamp(0.5, 3.0) as f32
}

/// Inputs to the Whittaker-style classifier for one land cell.
#[derive(Clone, Copy, Debug)]
pub struct BiomeInputs {
    pub stats: ClimateStats,
    /// Aridity index to use (epoch final state if available).
    pub ai: f32,
    pub elevation: f32,
    pub ice: f32,
    pub fire: f32,
    pub lake: bool,
    pub wet_lowland: bool,
    pub coastal: bool,
}

/// Whittaker-style biome from annual temperature, moisture and seasonality, with alpine,
/// ice, wetland, mangrove and fire modifiers.
pub fn whittaker(i: &BiomeInputs) -> u8 {
    use id::*;
    let s = &i.stats;
    if i.lake {
        return LAKE;
    }
    if i.ice >= 0.5 || s.t_max < 0.0 {
        return ICE;
    }
    if s.t_max < 10.0 {
        // Cold because of altitude rather than latitude → alpine.
        let t_max_sl = s.t_max + climate_input::LAPSE * i.elevation.max(0.0);
        return if i.elevation > 1500.0 && t_max_sl >= 10.0 {
            ALPINE
        } else {
            TUNDRA
        };
    }
    let tropical = s.t_min >= 16.0;
    let ai = i.ai;
    // Forest-vs-open decisions see a drier landscape when fire is frequent.
    let ai_f = ai / i.fire;
    let fire_months = ((i.fire - 1.0) * 3.0).round() as i32;

    if i.coastal && tropical && i.elevation < 40.0 && ai >= 0.5 {
        return MANGROVE;
    }
    if i.wet_lowland && ai >= 0.6 {
        return WETLAND;
    }
    if ai < 0.2 {
        return if s.t_ann >= 18.0 {
            HOT_DESERT
        } else {
            COLD_DESERT
        };
    }
    if ai < 0.5 {
        return if tropical || s.t_ann >= 18.0 {
            XERIC_SHRUBLAND
        } else {
            TEMPERATE_GRASSLAND
        };
    }
    if tropical {
        let dry = i32::from(s.dry_months) + fire_months;
        return if ai_f >= 1.3 && dry <= 2 {
            TROPICAL_RAINFOREST
        } else if ai_f >= 0.9 && dry <= 6 {
            TROPICAL_DRY_FOREST
        } else {
            TROPICAL_SAVANNA
        };
    }
    if s.t_min > -3.0 {
        if s.summer_dry {
            return MEDITERRANEAN;
        }
        if ai_f < 0.8 {
            return if s.t_ann >= 20.0 {
                TROPICAL_SAVANNA
            } else {
                TEMPERATE_GRASSLAND
            };
        }
        if s.p_ann >= 2000.0 && ai_f >= 2.0 && s.t_max < 24.0 {
            return TEMPERATE_RAINFOREST;
        }
        return if s.t_ann < 6.0 {
            TEMPERATE_CONIFER
        } else {
            TEMPERATE_BROADLEAF
        };
    }
    // Continental (cold winters).
    if ai_f < 0.7 {
        return TEMPERATE_GRASSLAND;
    }
    if s.warm_months <= 3 || s.t_max < 17.0 {
        BOREAL_FOREST
    } else if s.t_ann < 3.0 && ai_f >= 1.2 {
        TEMPERATE_CONIFER
    } else {
        TEMPERATE_BROADLEAF
    }
}

/// Soil fertility contributions for one cell.
#[derive(Clone, Copy, Debug, Default)]
pub struct SoilInputs {
    pub sediment_m: f32,
    pub floodplain: bool,
    pub volcanic_km: f32,
    pub loess: f32,
    pub glacial_till: bool,
    pub permafrost: bool,
}

/// 0–1 fertility: a climate/biome base plus alluvial, volcanic, loess and till sources,
/// minus tropical leaching; deserts and ice are poor.
pub fn soil_fertility(biome: u8, s: &ClimateStats, ai: f32, src: &SoilInputs) -> f32 {
    use id::*;
    if matches!(biome, OCEAN | LAKE | ICE) {
        return 0.0;
    }
    let sm = |a: f64, b: f64, x: f32| math::smoothstep(a, b, f64::from(x)) as f32;
    let mut f = 0.45;
    // Leaching in hot, very wet climates (oxisols), and generally in very wet ones.
    f -= 0.35 * sm(1500.0, 3500.0, s.p_ann) * sm(15.0, 24.0, s.t_ann);
    f -= 0.1 * sm(2500.0, 5000.0, s.p_ann);
    // Aridity: thin, saline desert soils.
    f -= 0.35 * (1.0 - sm(0.08, 0.5, ai));
    // Cold: slow weathering, podzols, gelisols.
    f -= 0.25 * (1.0 - sm(-8.0, 4.0, s.t_ann));
    if src.permafrost {
        f -= 0.08;
    }
    f += match biome {
        TEMPERATE_GRASSLAND => 0.15, // mollisols
        TEMPERATE_BROADLEAF => 0.06,
        TROPICAL_SAVANNA | TROPICAL_DRY_FOREST => 0.03,
        BOREAL_FOREST => -0.08,
        ALPINE => -0.1,
        WETLAND => 0.05,
        _ => 0.0,
    };
    // Sources.
    f += 0.35 * sm(0.5, 30.0, src.sediment_m);
    if src.floodplain {
        f += 0.15;
    }
    if src.volcanic_km.is_finite() {
        f += 0.35 * math::expf(-src.volcanic_km / 250.0);
    }
    f += 0.3 * src.loess.clamp(0.0, 1.0);
    if src.glacial_till {
        f += 0.08;
    }
    f.clamp(0.0, 1.0)
}

/// Runs the biome stage.
pub fn classify(world: &World, ctx: &Ctx) -> StageResult<Life> {
    ctx.report("biomes", 0.0);
    ctx.check()?;
    let mesh = &world.mesh;
    let n = mesh.len();
    let clim = climate_for(world);
    ctx.check()?;
    ctx.report("biomes", 0.25);
    let tilt = world.config.planet.axial_tilt_deg;
    let fire = fire_factor(world.config.atmosphere.o2_fraction);
    let epoch = world.epoch.as_ref().filter(|e| e.aridity.len() == n);
    let hydro = world.hydro.as_ref().filter(|h| h.lake.len() == n);
    let geology = world.geology.as_ref().filter(|g| g.crust.len() == n);
    let relief = world.relief();
    let r_km = world.radius_km();

    // Distance to volcanic sources (arcs and hotspots).
    let volcanic_km: Option<Vec<f32>> = geology.and_then(|g| {
        let mut src: Vec<usize> = (0..n)
            .filter(|&c| g.crust[c] == crate::tectonics::CrustType::VolcanicArc as u8)
            .collect();
        src.extend(g.hotspots.iter().map(|&h| mesh.nearest(h, None) as usize));
        if src.is_empty() {
            return None;
        }
        let d = crate::graph::distance_field(mesh, src, |_| true, 800.0 / r_km);
        Some(
            d.into_iter()
                .map(|x| (f64::from(x) * r_km) as f32)
                .collect(),
        )
    });
    ctx.check()?;
    ctx.report("biomes", 0.4);

    type Row = (u8, u8, f32, f32, f32, f32, f32);
    let rows: Vec<Row> = (0..n)
        .into_par_iter()
        .map(|c| {
            let elev = world.elevation[c];
            if elev < 0.0 {
                return (id::OCEAN, KOPPEN_OCEAN, 0.0, 0.0, f32::MAX, 0.0, 0.0);
            }
            let (t, p) = (&clim.temp[c], &clim.precip[c]);
            let lat = climate_input::lat_deg(mesh.points[c]);
            let st = climate_input::stats(t, p, lat, tilt);
            let k = koppen::classify(t, p, lat >= 0.0);
            let ai = epoch.map_or(st.ai, |e| e.aridity[c]);
            let ice = epoch.map_or(0.0, |e| e.ice[c]);
            let floodplain = epoch.is_some_and(|e| e.floodplain[c] == 1);
            let wet_lowland = match epoch {
                Some(_) => floodplain,
                None => relief[c] < 35.0 && elev < 250.0 && st.ai > 1.2,
            };
            let coastal = mesh
                .neighbors(c)
                .iter()
                .any(|&nb| world.elevation[nb as usize] < 0.0);
            let lake = hydro.is_some_and(|h| h.lake[c] != 0 && !is_playa(world, h, h.lake[c]));
            let inputs = BiomeInputs {
                stats: st,
                ai,
                elevation: elev,
                ice,
                fire,
                lake,
                wet_lowland,
                coastal,
            };
            let b = whittaker(&inputs);
            let npp = if matches!(b, id::LAKE | id::ICE) {
                0.0
            } else {
                miami_npp(st.t_ann, st.p_ann) * (1.0 - ice.clamp(0.0, 1.0))
            };
            let src = SoilInputs {
                sediment_m: hydro.map_or(0.0, |h| h.sediment[c]),
                floodplain,
                volcanic_km: volcanic_km.as_ref().map_or(f32::INFINITY, |v| v[c]),
                loess: epoch.map_or(0.0, |e| e.loess.get(c).copied().unwrap_or(0.0)),
                glacial_till: epoch.is_some_and(|e| {
                    e.paleo.get(c).copied().unwrap_or(0) & crate::epoch::paleo::FORMER_ICE != 0
                }),
                permafrost: epoch.is_some_and(|e| e.permafrost[c] != 0),
            };
            let soil = soil_fertility(b, &st, ai, &src);
            let snowline = elev + st.t_max / climate_input::LAPSE;
            (b, k, npp, soil, snowline, ai, st.t_ann)
        })
        .collect();
    ctx.report("biomes", 0.9);
    ctx.check()?;

    let mut life = Life {
        biome: Vec::with_capacity(n),
        koppen: Vec::with_capacity(n),
        npp: Vec::with_capacity(n),
        soil: Vec::with_capacity(n),
        snowline_m: Vec::with_capacity(n),
        aridity: Vec::with_capacity(n),
        annual_temp: Vec::with_capacity(n),
    };
    for (b, k, npp, soil, sl, aridity, annual_temp) in rows {
        life.biome.push(b);
        life.koppen.push(k);
        life.npp.push(npp);
        life.soil.push(soil);
        life.snowline_m.push(sl);
        life.aridity.push(aridity);
        life.annual_temp.push(annual_temp);
    }
    ctx.report("biomes", 1.0);
    Ok(life)
}

#[cfg(test)]
mod landscape_tests;
#[cfg(test)]
mod tests;
