//! Plate and continent initialisation from user seeds (SPEC §6.2 "Initialization").

use crate::config::{ContinentSeed, WorldConfig};
use crate::graph;
use crate::math::{self, Vec3};
use crate::mesh::SphereMesh;
use crate::noise;
use crate::rng::Key;

use super::sim::SimState;
use super::{CONT_THICKNESS, CrustType, OCEAN_THICKNESS, PlateState, cm_per_yr_to_rad_per_myr};

/// Procedural continent seeds when the user placed none: 3–7 continents of varied size.
pub fn auto_seeds(key: Key) -> Vec<ContinentSeed> {
    let mut rng = key.derive("auto-seeds").rng();
    let n = 3 + rng.below(5);
    let mut seeds: Vec<ContinentSeed> = Vec::new();
    while seeds.len() < n {
        // Best of 24 candidates: farthest from existing seeds (spread continents out).
        let mut p = rng.unit_vector();
        let mut best = -1.0;
        for _ in 0..24 {
            let q = rng.unit_vector();
            let d = seeds
                .iter()
                .map(|s| math::angle(math::from_lat_lon(s.lat, s.lon), q))
                .fold(math::PI, f64::min);
            if d > best {
                best = d;
                p = q;
            }
        }
        let (lat, lon) = math::to_lat_lon(p);
        seeds.push(ContinentSeed {
            lat,
            lon,
            size: rng.range(0.4, 1.6),
            craton_age_myr: rng.range(1000.0, 3000.0),
            drift: None,
        });
    }
    seeds
}

/// Builds the initial simulation state on `mesh`.
pub fn initial_state(config: &WorldConfig, mesh: &SphereMesh, key: Key) -> SimState {
    let tc = &config.tectonics;
    let radius = config.planet.radius_km();
    let seeds = if tc.continental_seeds.is_empty() {
        auto_seeds(key)
    } else {
        tc.continental_seeds.clone()
    };
    let n = mesh.len();
    let noise_seed = key.derive("init-noise").0;
    let total_area: f64 = mesh.area.iter().sum();

    // --- Continents: competitive noisy flood fill with per-continent area budgets.
    let seed_cells: Vec<usize> = seeds
        .iter()
        .map(|s| mesh.nearest(math::from_lat_lon(s.lat, s.lon), None) as usize)
        .collect();
    let size_sum: f64 = seeds
        .iter()
        .map(|s| s.size.max(0.05))
        .sum::<f64>()
        .max(1e-9);
    let budget: Vec<f64> = seeds
        .iter()
        .map(|s| {
            s.size.max(0.05) / size_sum
                * tc.continental_crust_fraction.clamp(0.02, 0.9)
                * total_area
        })
        .collect();
    let mut used = vec![0.0; seeds.len()];
    let mut claimed = vec![u32::MAX; n];
    let cont_seeds: Vec<(usize, u32)> = seed_cells
        .iter()
        .enumerate()
        .map(|(i, &c)| (c, i as u32))
        .collect();
    let noisy = |c: usize, f: f64, s: u64| {
        let p = math::scale(mesh.points[c], f);
        noise::fbm(s, noise::warp(s ^ 0x77, p, 0.6, 2), 4, 2.0, 0.5)
    };
    let continent = graph::grow_regions(
        mesh,
        &cont_seeds,
        |_, a, b| mesh.dist(a, b) * (1.0 + 1.6 * (0.5 + 0.5 * noisy(b, 2.5, noise_seed)).powi(2)),
        |l, c| {
            let li = l as usize;
            if used[li] >= budget[li] {
                return false;
            }
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if claimed[nb] != u32::MAX && claimed[nb] != l {
                    return false;
                }
                for &nb2 in mesh.neighbors(nb) {
                    let v = claimed[nb2 as usize];
                    if v != u32::MAX && v != l {
                        return false;
                    }
                }
            }
            claimed[c] = l;
            let l = li;
            used[l] += mesh.area[c];
            true
        },
    );

    // --- Plates: continental seeds + Poisson-distributed oceanic seeds.
    let mut rng = key.derive("plates").rng();
    let area_scale = (config.planet.radius_earths.clamp(0.3, 2.0)).powi(2);
    let n_ocean = tc.oceanic_plate_count.map_or_else(
        || {
            ((12.0 * area_scale).round() as usize)
                .saturating_sub(seeds.len())
                .max(3)
        },
        |v| v as usize,
    );
    let mut plate_seeds: Vec<(usize, u32)> = seed_cells
        .iter()
        .enumerate()
        .map(|(i, &c)| (c, i as u32))
        .collect();
    let min_sep = (4.0 * math::PI / (seeds.len() + n_ocean) as f64).sqrt() * 0.7;
    let mut tries = 0;
    while plate_seeds.len() < seeds.len() + n_ocean && tries < 20_000 {
        tries += 1;
        let c = rng.below(n);
        if continent[c] != u32::MAX {
            continue;
        }
        if plate_seeds.iter().any(|&(s, _)| mesh.dist(s, c) < min_sep) {
            continue;
        }
        plate_seeds.push((c, plate_seeds.len() as u32));
    }
    let n_plates = plate_seeds.len();
    // Continental plates claim their own continent cheaply, so each continent sits inside
    // one plate with passive oceanic margins around it.
    let plate = graph::grow_regions(
        mesh,
        &plate_seeds,
        |l, a, b| {
            let own = continent[b] == l;
            let other_cont = continent[b] != u32::MAX && !own;
            let base =
                mesh.dist(a, b) * (1.0 + 0.8 * (0.5 + 0.5 * noisy(b, 1.8, noise_seed ^ 0x9)));
            if own {
                base * 0.15
            } else if other_cont {
                base * 8.0
            } else {
                base
            }
        },
        |_, _| true,
    );

    // --- Kinematics.
    let mut plates = Vec::with_capacity(n_plates);
    for (i, &(cell, _)) in plate_seeds.iter().enumerate() {
        let is_cont = i < seeds.len();
        let drift = if is_cont {
            seeds[i].drift.as_ref()
        } else {
            None
        };
        let w = if let Some(d) = drift {
            // w = p × v reproduces velocity v at seed point p.
            let p = mesh.points[cell];
            let (east, north) = math::tangent_basis(p);
            let b = d.bearing_deg.to_radians();
            let dir = math::add(
                math::scale(north, math::cos(b)),
                math::scale(east, math::sin(b)),
            );
            let speed = cm_per_yr_to_rad_per_myr(d.cm_per_yr.clamp(0.0, 30.0), radius);
            math::scale(math::cross(p, dir), speed)
        } else {
            let pole = rng.unit_vector();
            let cm = if is_cont {
                rng.range(1.5, 4.5)
            } else {
                rng.range(3.0, 8.0)
            } * tc.mantle_heat.clamp(0.1, 4.0);
            math::scale(pole, cm_per_yr_to_rad_per_myr(cm, radius))
        };
        plates.push(PlateState {
            w,
            alive: true,
            born_myr: 0.0,
        });
    }

    // --- Crust.
    let age_seed = key.derive("ocean-age").0;
    let mut crust = vec![CrustType::Oceanic as u8; n];
    let mut thick = vec![OCEAN_THICKNESS; n];
    let mut age = vec![0f32; n];
    // Distance from each continent's seed, to form old thick cratons at the core.
    for c in 0..n {
        let p = mesh.points[c];
        if continent[c] != u32::MAX {
            let l = continent[c] as usize;
            let d = mesh.dist(c, seed_cells[l]) / (budget[l] / math::PI).sqrt().max(1e-6);
            let craton = d < 0.45;
            crust[c] = if craton {
                CrustType::Craton
            } else {
                CrustType::Continental
            } as u8;
            thick[c] = CONT_THICKNESS
                + (1.2 * noise::fbm(noise_seed ^ 0x33, math::scale(p, 4.0), 3, 2.0, 0.5)) as f32;
            age[c] = seeds[l].craton_age_myr as f32 * if craton { 1.0 } else { 0.5 };
        } else {
            let v = 0.5 + 0.5 * noise::fbm(age_seed, math::scale(p, 2.0), 3, 2.0, 0.5);
            age[c] = (10.0 + 150.0 * v) as f32;
        }
    }

    // --- Hotspots (fixed in the mantle frame).
    let mut hrng = key.derive("hotspots").rng();
    let hotspots: Vec<Vec3> = (0..tc.hotspot_count.min(64))
        .map(|_| hrng.unit_vector())
        .collect();

    let mut st = SimState {
        step: 0,
        time_myr: 0.0,
        plate: plate
            .into_iter()
            .map(|p| p.min(u32::from(u16::MAX - 1)) as u16)
            .collect(),
        crust,
        age,
        thick,
        uplift: vec![0.0; n],
        boundary: vec![0; n],
        plates,
        hotspots,
        co2_ppm: config.atmosphere.co2_ppm,
        contact: Default::default(),
        events: Vec::new(),
        reference: Default::default(),
        rot: Vec::new(),
        src: Vec::new(),
        since_resample: 0,
        target_plates: n_plates as u32,
    };
    st.resample();
    st
}
