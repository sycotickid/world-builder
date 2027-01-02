//! Per-cell inspector data (SPEC §7.4): everything known about the cell under the cursor.

use serde::Serialize;

use crate::biome::{KOPPEN_OCEAN, biome_name, koppen_code, prevailing_class};
use crate::math;
use crate::tectonics::{Boundary, CrustType};
use crate::world::World;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wind {
    pub speed: f32,
    pub bearing_deg: f32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LakeInfo {
    pub id: u32,
    pub name: Option<String>,
    pub salt: bool,
    pub endorheic: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settlement {
    pub name: String,
    pub distance_km: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandformInfo {
    pub kind: &'static str,
    /// Generated name (also for features without a map label).
    pub name: String,
    /// Whether the feature carries a map label (`landforms.maxLabelled`).
    pub labelled: bool,
    pub relief_m: f32,
    pub length_km: f64,
}

/// Volcanic rocks at a cell, from the history's magmatism (`tectonics::volcanism`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VolcanicInfo {
    /// "basalt", "andesite" or "rhyolite and tuff".
    pub rock: &'static str,
    /// Volcanic pile thickness (m).
    pub thickness_m: f32,
    /// "arc", "plume", "rift" or "flood basalt".
    pub source: &'static str,
    /// Time since the last eruption (Myr); `None` if active within the last step.
    pub last_eruption_myr: Option<f32>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellInfo {
    pub cell: u32,
    pub lat: f64,
    pub lon: f64,
    pub elevation: f32,
    pub plate: Option<u16>,
    pub crust: Option<&'static str>,
    pub crust_age_myr: Option<f32>,
    pub boundary: Option<&'static str>,
    pub volcanic: Option<VolcanicInfo>,
    pub temperature: Option<[f32; 12]>,
    pub precipitation: Option<[f32; 12]>,
    pub wind_annual: Option<Wind>,
    pub discharge_m3s: Option<f32>,
    pub river_order: Option<u8>,
    pub lake: Option<LakeInfo>,
    pub biome: Option<&'static str>,
    pub koppen: Option<&'static str>,
    pub npp_gc_m2: Option<f32>,
    pub soil: Option<f32>,
    pub aridity: Option<f32>,
    pub population_per_km2: Option<f32>,
    pub region: Option<String>,
    pub landform: Option<LandformInfo>,
    pub nearest_settlement: Option<Settlement>,
}

fn volcanic_info(g: &crate::tectonics::Geology, c: usize) -> Option<VolcanicInfo> {
    use crate::tectonics::volcanism::Source;
    if !g.has_volcanism(g.crust.len()) {
        return None;
    }
    let rock = match g.volcanic_rock(c) {
        1 => "basalt",
        2 => "andesite",
        3 => "rhyolite and tuff",
        _ => return None,
    };
    let since = g.eruption_age_myr[c];
    Some(VolcanicInfo {
        rock,
        thickness_m: g.volcanic_m[c],
        source: match Source::from_u8(g.volcanic_source[c]) {
            Source::Arc => "arc",
            Source::Hotspot => "plume",
            Source::Rift => "rift",
            Source::FloodBasalt => "flood basalt",
            Source::None => "unknown",
        },
        // Flank spill-over never erupted itself: no older than its crust.
        last_eruption_myr: (since > 0.0).then_some(since.min(g.crust_age[c].max(0.0))),
    })
}

fn crust_name(c: u8) -> &'static str {
    match CrustType::from_u8(c) {
        CrustType::Oceanic => "oceanic",
        CrustType::Continental => "continental",
        CrustType::Orogen => "orogen",
        CrustType::VolcanicArc => "volcanic arc",
        CrustType::Rift => "rift",
        CrustType::Craton => "craton",
    }
}

fn boundary_name(b: u8) -> &'static str {
    match b {
        x if x == Boundary::Convergent as u8 => "convergent",
        x if x == Boundary::Divergent as u8 => "divergent",
        x if x == Boundary::Transform as u8 => "transform",
        x if x == Boundary::Subduction as u8 => "subduction (trench)",
        _ => "none",
    }
}

/// Inspects the cell nearest to (`lat`, `lon`) degrees. Biome and Köppen class are those the
/// maps show at the point itself, which near a border can be a neighbor's.
pub fn inspect(world: &World, lat: f64, lon: f64) -> CellInfo {
    let p = math::from_lat_lon(lat, lon);
    let (triangle, weights, c) = world.mesh.locate(p, None);
    let c = c as usize;
    let (clat, clon) = math::to_lat_lon(world.mesh.points[c]);
    let g = world.geology.as_ref();
    let cl = world
        .climate
        .as_ref()
        .filter(|x| x.temp.len() == world.mesh.len());
    let h = world
        .hydro
        .as_ref()
        .filter(|x| x.discharge.len() == world.mesh.len());
    let life = world
        .life
        .as_ref()
        .filter(|x| x.biome.len() == world.mesh.len());
    let land = world.is_land(c);
    let wind_annual = cl.filter(|x| x.wind.len() == world.mesh.len()).map(|x| {
        let (mut u, mut v) = (0.0f32, 0.0f32);
        for m in &x.wind[c] {
            u += m[0] / 12.0;
            v += m[1] / 12.0;
        }
        Wind {
            speed: (u * u + v * v).sqrt(),
            bearing_deg: (math::atan2(f64::from(u), f64::from(v))
                .to_degrees()
                .rem_euclid(360.0)) as f32,
        }
    });
    let lake = h.and_then(|h| {
        let id = h.lake[c];
        (id != 0).then(|| {
            let l = h.lakes.iter().find(|l| l.id == id);
            LakeInfo {
                id,
                name: None,
                salt: l.is_some_and(|l| l.salt),
                endorheic: l.is_some_and(|l| l.endorheic),
            }
        })
    });
    CellInfo {
        cell: c as u32,
        lat: clat,
        lon: clon,
        elevation: world.elevation[c],
        plate: g.map(|g| g.plate[c]),
        crust: g.map(|g| crust_name(g.crust[c])),
        crust_age_myr: g.map(|g| g.crust_age[c]),
        boundary: g.map(|g| boundary_name(g.boundary[c])),
        volcanic: g.and_then(|g| volcanic_info(g, c)),
        temperature: cl.map(|x| x.temp[c]),
        precipitation: cl.map(|x| x.precip[c]),
        wind_annual,
        discharge_m3s: h.filter(|_| land).map(|h| h.discharge[c]),
        river_order: h.filter(|_| land).map(|h| h.order[c]),
        lake,
        biome: life
            .map(|l| prevailing_class(triangle, weights, &l.biome))
            .map(biome_name),
        koppen: life
            .map(|l| prevailing_class(triangle, weights, &l.koppen))
            .filter(|&class| class != KOPPEN_OCEAN)
            .map(koppen_code),
        npp_gc_m2: life.filter(|_| land).map(|l| l.npp[c]),
        soil: life.filter(|_| land).map(|l| l.soil[c]),
        aridity: world
            .epoch
            .as_ref()
            .filter(|e| e.aridity.len() == world.mesh.len())
            .map(|e| e.aridity[c]),
        population_per_km2: world
            .people
            .as_ref()
            .filter(|p| p.density.len() == world.mesh.len())
            .map(|p| p.density[c]),
        region: world.people.as_ref().and_then(|p| {
            let id = *p.region.get(c)?;
            p.regions
                .iter()
                .find(|r| r.id == id)
                .map(|r| r.name.clone())
        }),
        landform: world
            .landforms
            .as_ref()
            .and_then(|l| l.at(c))
            .map(|l| LandformInfo {
                kind: l.kind.label(),
                name: crate::labels::landform_name(world, l),
                labelled: l.label_rank.is_some(),
                relief_m: l.relief_m,
                length_km: l.length_km,
            }),
        nearest_settlement: world.people.as_ref().and_then(|p| {
            let here = world.mesh.points[c];
            p.settlements
                .iter()
                .filter(|s| !s.ruin)
                .map(|s| {
                    let q = math::from_lat_lon(f64::from(s.lat), f64::from(s.lon));
                    (math::angle(here, q) * world.radius_km(), s)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(d, s)| Settlement {
                    name: s.name.clone(),
                    distance_km: d,
                })
        }),
    }
}
