//! Regions and cultures (SPEC §6.10 High+): cost-distance growth from major cities over
//! settled land, with ridges and wide rivers acting as borders; cultures per region (High)
//! or from the band culture tree (Extreme); naming of settlements, regions, peoples and
//! migrations with the culture languages.

use std::collections::BTreeMap;

use crate::graph;
use crate::math;
use crate::rng::Key;
use crate::world::World;

use super::bands::BandOutcome;
use super::capacity::Env;
use super::coarse::Coarse;
use super::names::{self, Language};
use super::spread::SimRecord;
use super::{Culture, Naming, People, Region};

/// Density (people/km²) above which land belongs to a region.
pub const SETTLED: f32 = 0.05;

/// Cost of stepping `a → b` for border growth: distance, climbing, ridges and wide rivers.
pub fn border_cost(world: &World, env: &Env, a: usize, b: usize) -> f64 {
    let d = world.mesh.dist(a, b) * env.radius_km;
    let relief = f64::from(world.relief()[b]);
    let climb = f64::from((world.elevation[b] - world.elevation[a]).max(0.0));
    let w = &env.water;
    let along = w.flow_to[a] == b as u32 || w.flow_to[b] == a as u32;
    let river = if w.river[b] && !along && w.discharge[b] > 800.0 {
        250.0
    } else {
        0.0
    };
    d * (1.0 + relief / 400.0) + climb * 0.3 + river
}

/// Grows region labels from `(cell, id)` capitals over cells settled in `density`.
pub fn grow(
    world: &World,
    env: &Env,
    capitals: &[(usize, u32)],
    density: impl Fn(usize) -> f32,
) -> Vec<u16> {
    let lab = graph::grow_regions(
        &world.mesh,
        capitals,
        |_, a, b| border_cost(world, env, a, b),
        |_, c| world.is_land(c) && density(c) >= SETTLED,
    );
    lab.into_iter()
        .map(|l| if l == u32::MAX { u16::MAX } else { l as u16 })
        .collect()
}

pub fn assign(
    world: &World,
    env: &Env,
    rec: &SimRecord,
    key: Key,
    coarse: &Coarse,
    bands: Option<&BandOutcome>,
    people: &mut People,
) {
    let mesh = &*world.mesh;
    let n = mesh.len();
    let scale = env.radius_km / 6371.0;
    // Capitals: the largest living settlements, spaced apart, plus one per settled landmass.
    let mut living: Vec<usize> = (0..people.settlements.len())
        .filter(|&i| !people.settlements[i].ruin)
        .collect();
    living.sort_by(|&a, &b| {
        let (sa, sb) = (&people.settlements[a], &people.settlements[b]);
        sb.population.total_cmp(&sa.population).then(a.cmp(&b))
    });
    let want = (living.len() / 12).clamp(4, 60);
    let min_sep = 600.0 * scale / env.radius_km;
    let mut capitals: Vec<usize> = Vec::new();
    for &i in &living {
        if capitals.len() >= want {
            break;
        }
        let c = people.settlements[i].cell as usize;
        if capitals
            .iter()
            .all(|&j| mesh.dist(c, people.settlements[j].cell as usize) >= min_sep)
        {
            capitals.push(i);
        }
    }
    let mut has_cap: BTreeMap<u32, bool> = BTreeMap::new();
    for &i in &capitals {
        has_cap.insert(env.landmass[people.settlements[i].cell as usize], true);
    }
    for &i in &living {
        let lm = env.landmass[people.settlements[i].cell as usize];
        if capitals.len() < 250 && !has_cap.contains_key(&lm) {
            has_cap.insert(lm, true);
            capitals.push(i);
        }
    }
    let seeds: Vec<(usize, u32)> = capitals
        .iter()
        .enumerate()
        .map(|(r, &i)| (people.settlements[i].cell as usize, r as u32))
        .collect();
    let region = grow(world, env, &seeds, |c| rec.density[c]);

    // Cultures.
    let mut naming = Naming::default();
    let mut cultures: Vec<Culture> = Vec::new();
    let cell_culture: Vec<u16>;
    let region_culture: Vec<u16>;
    match bands {
        Some(b) => {
            // Languages per root culture; drift chains along the tree.
            let mut lang_of_root: BTreeMap<u16, u32> = BTreeMap::new();
            for c in &b.cultures {
                if c.parent.is_none() {
                    lang_of_root.insert(c.id, naming.languages.len() as u32);
                    naming.languages.push(Language::new(key, u32::from(c.id)));
                }
            }
            for c in &b.cultures {
                naming.culture_lang.push(lang_of_root[&c.root]);
                let mut chain = Vec::new();
                let mut path = vec![c.id];
                let mut cur = c.parent;
                while let Some(p) = cur {
                    path.push(p);
                    cur = b.cultures[p as usize].parent;
                }
                for &p in path.iter().rev() {
                    chain.extend(b.cultures[p as usize].changes.iter().copied());
                }
                naming.culture_changes.push(chain);
            }
            cell_culture = (0..n)
                .map(|c| {
                    if rec.density[c] >= SETTLED {
                        b.unit_culture[coarse.of_fine[c] as usize]
                    } else {
                        u16::MAX
                    }
                })
                .collect();
            let mut votes: BTreeMap<(u16, u16), f64> = BTreeMap::new();
            for c in 0..n {
                if region[c] != u16::MAX && cell_culture[c] != u16::MAX {
                    *votes.entry((region[c], cell_culture[c])).or_default() +=
                        f64::from(rec.density[c] * env.area_km2[c]);
                }
            }
            let mut rc = vec![u16::MAX; capitals.len()];
            let mut best = vec![0.0f64; capitals.len()];
            for (&(r, c), &v) in &votes {
                if v > best[r as usize] {
                    best[r as usize] = v;
                    rc[r as usize] = c;
                }
            }
            region_culture = rc;
            for c in &b.cultures {
                cultures.push(Culture {
                    id: c.id,
                    name: String::new(),
                    parent: c.parent,
                    root: c.root,
                    depth: c.depth,
                    founded_kyr_bp: c.founded as f32 / 1000.0,
                    origin: {
                        let (la, lo) = math::to_lat_lon(coarse.mesh.points[c.origin_unit as usize]);
                        [la as f32, lo as f32]
                    },
                    extinct_kyr_bp: c.extinct.map(|t| t as f32 / 1000.0),
                    absorbed_into: c.absorbed_into,
                    changes: c.changes.clone(),
                    population: b.culture_pop[c.id as usize],
                });
            }
        }
        None => {
            // One culture per region, each with its own language.
            for (r, &i) in capitals.iter().enumerate() {
                naming.languages.push(Language::new(key, r as u32));
                naming.culture_lang.push(r as u32);
                naming.culture_changes.push(Vec::new());
                let s = &people.settlements[i];
                cultures.push(Culture {
                    id: r as u16,
                    name: String::new(),
                    parent: None,
                    root: r as u16,
                    depth: 0,
                    founded_kyr_bp: s.founded_kyr_bp,
                    origin: [s.lat, s.lon],
                    extinct_kyr_bp: None,
                    absorbed_into: None,
                    changes: Vec::new(),
                    population: 0.0,
                });
            }
            if naming.languages.is_empty() {
                naming.languages.push(Language::new(key, 0));
                naming.culture_lang.push(0);
                naming.culture_changes.push(Vec::new());
            }
            cell_culture = region.clone();
            region_culture = (0..capitals.len() as u16).collect();
        }
    }
    // Full-coverage culture map for feature naming.
    let seeds: Vec<(usize, u32)> = (0..n)
        .filter(|&c| cell_culture[c] != u16::MAX)
        .map(|c| (c, u32::from(cell_culture[c])))
        .collect();
    naming.cover = if seeds.is_empty() {
        vec![0; n]
    } else {
        graph::grow_regions(mesh, &seeds, |_, a, b| mesh.dist(a, b), |_, _| true)
            .into_iter()
            .map(|l| if l == u32::MAX { 0 } else { l as u16 })
            .collect()
    };

    // Names: peoples, settlements, regions, migrations.
    for c in &mut cultures {
        let stem = naming.stem(c.id, 0xC0_0000 + u64::from(c.id));
        let folk = naming
            .language(c.id)
            .map_or_else(|| stem.clone(), |l| l.folk(&stem));
        c.name = names::capitalize(&folk);
    }
    for s in &mut people.settlements {
        let c = s.cell as usize;
        s.region = region[c];
        s.culture = if cell_culture[c] != u16::MAX {
            cell_culture[c]
        } else {
            naming.cover[c]
        };
        s.name = names::capitalize(&naming.stem(s.culture, u64::from(s.cell)));
    }
    let mut regions = Vec::new();
    for (r, &i) in capitals.iter().enumerate() {
        let s = &people.settlements[i];
        let culture = if region_culture[r] != u16::MAX {
            region_culture[r]
        } else {
            s.culture
        };
        let stem = naming.stem(culture, 0xA0_0000 + u64::from(s.cell));
        let land = naming
            .language(culture)
            .map_or_else(|| stem.clone(), |l| l.land(&stem));
        regions.push(Region {
            id: r as u16,
            name: names::capitalize(&land),
            capital: s.id,
            culture,
            cells: 0,
            area_km2: 0.0,
            population: 0.0,
            centroid: [s.lat, s.lon],
        });
    }
    let mut cen = vec![[0.0f64; 3]; regions.len()];
    for c in 0..n {
        let r = region[c];
        if r == u16::MAX {
            continue;
        }
        let g = &mut regions[r as usize];
        g.cells += 1;
        g.area_km2 += f64::from(env.area_km2[c]);
        let p = f64::from(rec.density[c] * env.area_km2[c]);
        g.population += p;
        cen[r as usize] = math::add(cen[r as usize], math::scale(mesh.points[c], p.max(1e-9)));
    }
    for (g, c) in regions.iter_mut().zip(&cen) {
        if math::len(*c) > 0.0 {
            let (la, lo) = math::to_lat_lon(math::normalize(*c));
            g.centroid = [la as f32, lo as f32];
        }
    }
    if bands.is_none() {
        for c in &mut cultures {
            c.population = regions[c.id as usize].population;
        }
    }
    if let Some(b) = bands {
        let mut migs = b.migrations.clone();
        for m in &mut migs {
            let folk = cultures
                .get(m.culture as usize)
                .map_or("Wanderers", |c| c.name.as_str())
                .to_string();
            let word = if m.sea_crossing {
                "Crossing"
            } else {
                ["Migration", "Long Walk", "Wandering", "Exodus"]
                    [(key.unit(u64::from(m.id), 0x316, 0) * 4.0) as usize]
            };
            m.name = format!("The {folk} {word}");
        }
        people.migrations = migs;
    }
    people.region = region;
    people.culture = cell_culture;
    people.regions = regions;
    people.cultures = cultures;
    people.naming = naming;
}
