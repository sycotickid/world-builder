//! Automatic map labels (SPEC §7.3): continents, islands, oceans and seas, mountain
//! ranges, rivers, lakes, deserts and regions. Names come from the population naming
//! languages when people exist, otherwise from a neutral syllable generator.

use rayon::prelude::*;
use serde::Serialize;

use crate::biome::id as biome;
use crate::graph;
use crate::math;
use crate::population::FeatureKind;
use crate::rng::Key;
use crate::tectonics::CrustType;
use crate::world::World;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLabel {
    pub lat: f64,
    pub lon: f64,
    pub text: String,
    /// continent | island | ocean | sea | range | river | lake | desert | region
    pub kind: &'static str,
    /// Larger = more important (used for collision priority and min zoom).
    pub rank: f32,
    /// Zoom tier for landform labels (1 = most notable, shown first; up to 4), 0 for
    /// other kinds. Keeps a world with many named landforms readable when zoomed out.
    pub tier: u8,
}

/// Display name of a landform ("<stem> Canyon", "<stem> Fjord" …), labelled or not.
pub fn landform_name(world: &World, l: &crate::landforms::Landform) -> String {
    let kind: String = l
        .kind
        .label()
        .split(' ')
        .map(|w| {
            // Title case, but keep conjunctions lower case ("Mesas and Buttes").
            if matches!(w, "and" | "of" | "the") {
                return w.to_string();
            }
            let mut ch = w.chars();
            ch.next()
                .map(|f| f.to_ascii_uppercase().to_string() + ch.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ");
    let c = l.name_hint_cell as usize;
    format!("{} {kind}", name(world, FeatureKind::Settlement, c))
}

/// Landform label tier from its label order (0-based): the 15 most notable show at every
/// zoom, then up to 30, 75 and the rest as the map zooms in.
fn landform_tier(order: usize) -> u8 {
    match order {
        0..15 => 1,
        15..30 => 2,
        30..75 => 3,
        _ => 4,
    }
}

const SYL: [&str; 24] = [
    "ar", "en", "ol", "ka", "ri", "tho", "mel", "us", "ver", "an", "dor", "ia", "sel", "um", "bra",
    "est", "lo", "nar", "ith", "zan", "ga", "mor", "el", "ny",
];

fn plain_name(seed: u64, kind: FeatureKind, cell: usize) -> String {
    let mut r = Key(seed).child(kind.code() << 32 | cell as u64).rng();
    let n = 2 + r.below(2);
    let mut s: String = (0..n).map(|_| SYL[r.below(SYL.len())]).collect();
    if let Some(f) = s.get_mut(0..1) {
        f.make_ascii_uppercase();
    }
    match kind {
        FeatureKind::River => format!("{s} River"),
        FeatureKind::Range => format!("{s} Mountains"),
        FeatureKind::Sea => format!("{s} Sea"),
        FeatureKind::Ocean => format!("{s} Ocean"),
        FeatureKind::Island => format!("{s} Island"),
        FeatureKind::Lake => format!("Lake {s}"),
        FeatureKind::Desert => format!("{s} Desert"),
        FeatureKind::Bay => format!("{s} Bay"),
        _ => s,
    }
}

fn name(world: &World, kind: FeatureKind, cell: usize) -> String {
    match &world.people {
        Some(p)
            if p.density.len() == world.mesh.len() && p.settlements.len() + p.regions.len() > 0 =>
        {
            p.name_feature(kind, cell)
        }
        _ => plain_name(
            Key::from_seed(&world.config.seed).derive("labels").0,
            kind,
            cell,
        ),
    }
}

/// Area-weighted centroid snapped to the member cell nearest to it.
fn anchor(world: &World, cells: &[u32]) -> usize {
    let mut s = [0.0; 3];
    for &c in cells {
        s = math::add(
            s,
            math::scale(world.mesh.points[c as usize], world.mesh.area[c as usize]),
        );
    }
    let centre = math::normalize(s);
    *cells
        .iter()
        .max_by(|&&a, &&b| {
            math::dot(world.mesh.points[a as usize], centre)
                .total_cmp(&math::dot(world.mesh.points[b as usize], centre))
        })
        .expect("non-empty") as usize
}

fn label(world: &World, cell: usize, text: String, kind: &'static str, rank: f32) -> AutoLabel {
    let (lat, lon) = math::to_lat_lon(world.mesh.points[cell]);
    AutoLabel {
        lat,
        lon,
        text,
        kind,
        rank,
        tier: 0,
    }
}

fn area_km2(world: &World, cells: &[u32]) -> f64 {
    cells.iter().map(|&c| world.cell_area_km2(c as usize)).sum()
}

pub fn auto_labels(world: &World) -> Vec<AutoLabel> {
    let mesh = &world.mesh;
    let n = mesh.len();
    let mut out = Vec::new();

    // Landmasses.
    let (_, lands) = graph::components(mesh, |c| world.is_land(c));
    for cells in &lands {
        let a = area_km2(world, cells);
        if a < 20_000.0 {
            continue;
        }
        let c = anchor(world, cells);
        if a > 3.0e6 {
            out.push(label(
                world,
                c,
                name(world, FeatureKind::Continent, c),
                "continent",
                (a / 1e5) as f32,
            ));
        } else {
            out.push(label(
                world,
                c,
                name(world, FeatureKind::Island, c),
                "island",
                (a / 1e5) as f32,
            ));
        }
    }

    // Oceans and seas: greedy maxima of distance to land, well separated.
    let dist = graph::distance_field(
        mesh,
        (0..n).filter(|&c| world.is_land(c)),
        |c| !world.is_land(c),
        f64::INFINITY,
    );
    let radius = world.radius_km();
    let mut cand: Vec<usize> = (0..n)
        .filter(|&c| !world.is_land(c) && dist[c].is_finite())
        .collect();
    // (distance, cell) keys are unique: the parallel sort gives the same order.
    cand.par_sort_unstable_by(|&a, &b| dist[b].total_cmp(&dist[a]).then(a.cmp(&b)));
    let mut picked: Vec<usize> = Vec::new();
    for c in cand {
        let d_km = f64::from(dist[c]) * radius;
        if d_km < 250.0 || picked.len() >= 14 {
            break;
        }
        let sep = if d_km > 1200.0 { 4500.0 } else { 1800.0 };
        if picked.iter().any(|&p| mesh.dist(p, c) * radius < sep) {
            continue;
        }
        picked.push(c);
        let (kind, k) = if d_km > 1200.0 {
            ("ocean", FeatureKind::Ocean)
        } else {
            ("sea", FeatureKind::Sea)
        };
        out.push(label(
            world,
            c,
            name(world, k, c),
            kind,
            (d_km / 100.0) as f32,
        ));
    }

    // Mountain ranges: connected high orogenic terrain.
    if let Some(g) = &world.geology {
        let (_, ranges) = graph::components(mesh, |c| {
            world.elevation[c] > 1200.0
                && matches!(
                    CrustType::from_u8(g.crust[c]),
                    CrustType::Orogen | CrustType::VolcanicArc
                )
        });
        let mut ranges: Vec<&Vec<u32>> = ranges
            .iter()
            .filter(|r| area_km2(world, r) > 40_000.0)
            .collect();
        ranges.sort_by_key(|r| std::cmp::Reverse(r.len()));
        for r in ranges.into_iter().take(16) {
            let c = anchor(world, r);
            out.push(label(
                world,
                c,
                name(world, FeatureKind::Range, c),
                "range",
                (area_km2(world, r) / 2e4) as f32,
            ));
        }
    }

    // Rivers: the longest high-order segment of each large basin.
    if let Some(h) = world.hydro.as_ref().filter(|h| h.basin.len() == n) {
        let lines = crate::hydro::river_polylines(world, 1000.0);
        let mut best: std::collections::BTreeMap<u32, (f32, usize, f32)> = Default::default();
        for l in &lines {
            if l.order < 3 || l.points.len() < 4 {
                continue;
            }
            let mid = l.points[l.points.len() / 2];
            let c = mesh.nearest(math::from_lat_lon(mid[0], mid[1]), None) as usize;
            let basin = h.basin[c];
            let score = l.discharge * l.points.len() as f32;
            let e = best.entry(basin).or_insert((0.0, c, l.discharge));
            if score > e.0 {
                *e = (score, c, l.discharge);
            }
        }
        let mut v: Vec<(u32, (f32, usize, f32))> = best.into_iter().collect();
        v.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
        for (basin, (_, c, q)) in v.into_iter().take(30) {
            out.push(label(
                world,
                c,
                name(world, FeatureKind::River, basin as usize),
                "river",
                q / 2000.0,
            ));
        }
        // Lakes.
        let mut lakes: Vec<_> = h.lakes.iter().filter(|l| l.area_km2 > 2_000.0).collect();
        lakes.sort_by(|a, b| b.area_km2.total_cmp(&a.area_km2));
        for l in lakes.into_iter().take(25) {
            let c = l.center as usize;
            out.push(label(
                world,
                c,
                name(world, FeatureKind::Lake, c),
                "lake",
                (l.area_km2 / 5e3) as f32,
            ));
        }
    }

    // Deserts.
    if let Some(life) = world.life.as_ref().filter(|l| l.biome.len() == n) {
        let (_, deserts) = graph::components(mesh, |c| {
            matches!(life.biome[c], biome::HOT_DESERT | biome::COLD_DESERT)
        });
        let mut d: Vec<&Vec<u32>> = deserts
            .iter()
            .filter(|r| area_km2(world, r) > 300_000.0)
            .collect();
        d.sort_by_key(|r| std::cmp::Reverse(r.len()));
        for r in d.into_iter().take(10) {
            let c = anchor(world, r);
            out.push(label(
                world,
                c,
                name(world, FeatureKind::Desert, c),
                "desert",
                (area_km2(world, r) / 1e5) as f32,
            ));
        }
    }

    // Notable landforms: only the `landforms.maxLabelled` most notable carry a label;
    // "<stem> Canyon", "<stem> Fjord" …
    if let Some(lf) = &world.landforms {
        for l in lf.labelled() {
            let order = l.label_rank.unwrap_or(u32::MAX) as usize;
            out.push(AutoLabel {
                lat: l.lat,
                lon: l.lon,
                text: landform_name(world, l),
                kind: "landform",
                rank: (l.length_km / 100.0) as f32,
                tier: landform_tier(order),
            });
        }
    }

    // Political / cultural regions.
    if let Some(p) = &world.people {
        // Group cells by region once; anchor each label on its own land (a centroid of a
        // curved or coastal region can fall in the sea).
        let mut members: std::collections::BTreeMap<u16, Vec<u32>> = Default::default();
        if p.region.len() == n {
            for (c, &rid) in p.region.iter().enumerate() {
                if world.is_land(c) {
                    members.entry(rid).or_default().push(c as u32);
                }
            }
        }
        for r in &p.regions {
            let (lat, lon) = match members.get(&r.id) {
                Some(cells) if !cells.is_empty() => {
                    math::to_lat_lon(world.mesh.points[anchor(world, cells)])
                }
                _ => (f64::from(r.centroid[0]), f64::from(r.centroid[1])),
            };
            out.push(AutoLabel {
                lat,
                lon,
                text: r.name.clone(),
                kind: "region",
                rank: (r.population / 1e5) as f32,
                tier: 0,
            });
        }
    }
    out
}
