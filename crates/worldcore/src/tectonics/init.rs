//! Plate and continent initialisation from user seeds (SPEC §6.2 "Initialization").
//!
//! Continents are compact, coherent masses: each is the sub-level set of a smooth shape
//! field (one to three warped elliptical lobes plus mild coastline noise), filled in order
//! of the field up to the continent's area budget, then cleaned of stray shards and holes.
//! Procedural layouts vary between seeds: an assembled supercontinent, a hemisphere-
//! dominant cluster, or widely dispersed continents.

use crate::config::{ContinentSeed, WorldConfig};
use crate::graph;
use crate::math::{self, Vec3};
use crate::mesh::SphereMesh;
use crate::noise;
use crate::rng::Key;

use super::sim::{SimState, coast_hops, margin_target};
use super::{CrustType, OCEAN_THICKNESS, PlateState, cm_per_yr_to_rad_per_myr};

/// Procedural continent seeds when the user placed none. The layout is one of:
/// an assembled supercontinent (seeds packed in a small cap), a hemisphere-dominant
/// cluster, or dispersed continents; sizes are heavy-tailed (one or two big masses).
pub fn auto_seeds(key: Key) -> Vec<ContinentSeed> {
    let mut rng = key.derive("auto-seeds").rng();
    let mode = rng.next_f64();
    let (n, cap) = if mode < 0.3 {
        (3 + rng.below(4), rng.range(0.4, 0.65))
    } else if mode < 0.62 {
        (3 + rng.below(4), rng.range(0.9, 1.3))
    } else {
        (3 + rng.below(5), math::PI)
    };
    let center = rng.unit_vector();
    let (e, nn) = math::tangent_basis(center);
    let cos_cap = math::cos(cap);
    let mut pts: Vec<Vec3> = Vec::new();
    while pts.len() < n {
        // Best of 24 candidates inside the cap: farthest from existing seeds.
        let mut p = center;
        let mut best = -1.0;
        for _ in 0..24 {
            let z = rng.range(cos_cap, 1.0);
            let t = rng.range(0.0, math::TAU);
            let r = math::sqrt((1.0 - z * z).max(0.0));
            let q = math::normalize(math::add(
                math::scale(center, z),
                math::add(
                    math::scale(e, r * math::cos(t)),
                    math::scale(nn, r * math::sin(t)),
                ),
            ));
            let d = pts
                .iter()
                .map(|&s| math::angle(s, q))
                .fold(math::PI, f64::min);
            if d > best {
                best = d;
                p = q;
            }
        }
        pts.push(p);
    }
    let mut sizes: Vec<f64> = (0..n).map(|_| rng.range(0.3, 1.0)).collect();
    let big = rng.below(n);
    sizes[big] *= rng.range(1.6, 3.2);
    if n >= 5 && rng.next_f64() < 0.5 {
        sizes[(big + 1) % n] *= rng.range(1.3, 2.0);
    }
    pts.iter()
        .zip(sizes)
        .map(|(&p, size)| {
            let (lat, lon) = math::to_lat_lon(p);
            ContinentSeed {
                lat,
                lon,
                size,
                craton_age_myr: rng.range(1000.0, 3000.0),
                drift: None,
            }
        })
        .collect()
}

/// One elliptical lobe of a continent's shape field.
struct Lobe {
    c: Vec3,
    u: Vec3,
    v: Vec3,
    /// Semi-axis factors (area-preserving: `su · sv = 1`).
    su: f64,
    sv: f64,
    scale: f64,
}

impl Lobe {
    fn new(c: Vec3, theta: f64, aspect: f64, scale: f64) -> Self {
        let (e, n) = math::tangent_basis(c);
        let u = math::add(
            math::scale(e, math::cos(theta)),
            math::scale(n, math::sin(theta)),
        );
        let v = math::cross(c, u);
        let a = math::sqrt(aspect);
        Self {
            c,
            u,
            v,
            su: a,
            sv: 1.0 / a,
            scale,
        }
    }

    /// Normalised elliptical distance of `q` from the lobe centre (1 ≈ lobe edge).
    fn dist(&self, q: Vec3) -> f64 {
        let d = math::dot(q, self.c);
        if d <= 0.0 {
            return 10.0;
        }
        let x = math::dot(q, self.u);
        let y = math::dot(q, self.v);
        let s = math::sqrt(x * x + y * y);
        if s < 1e-12 {
            return 0.0;
        }
        let ang = math::acos(d.clamp(-1.0, 1.0));
        let (x, y) = (x / s * ang / self.su, y / s * ang / self.sv);
        math::sqrt(x * x + y * y) / self.scale
    }
}

/// Oldest ocean floor at the start (Myr), as on Earth today (Müller et al. 2008).
const OLDEST_START_FLOOR_MYR: f64 = 180.0;

/// Turns the smooth noise held in the ocean cells of `age` into seafloor ages in steady
/// state: ranked into Parsons' (1982) triangular age–area distribution, so the starting
/// basins neither shoal nor deepen as the history begins and the conserved water volume
/// matches the requested ocean.
fn steady_state_floor(mesh: &SphereMesh, continent: &[u32], age: &mut [f32]) {
    let mut ocean: Vec<(f32, usize)> = (0..mesh.len())
        .filter(|&c| continent[c] == u32::MAX)
        .map(|c| (age[c], c))
        .collect();
    ocean.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let total: f64 = ocean.iter().map(|&(_, c)| mesh.area[c]).sum();
    let mut below = 0.0;
    for &(_, c) in &ocean {
        let share = (below + 0.5 * mesh.area[c]) / total;
        below += mesh.area[c];
        age[c] = (OLDEST_START_FLOOR_MYR * (1.0 - math::sqrt(1.0 - share))) as f32;
    }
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

    // --- Continents: smooth shape fields filled in order up to per-continent budgets.
    let seed_pts: Vec<Vec3> = seeds
        .iter()
        .map(|s| math::from_lat_lon(s.lat, s.lon))
        .collect();
    let seed_cells: Vec<usize> = seed_pts
        .iter()
        .map(|&p| mesh.nearest(p, None) as usize)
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
    let mut srng = key.derive("continent-shapes").rng();
    let lobes: Vec<Vec<Lobe>> = seed_pts
        .iter()
        .zip(&budget)
        .map(|(&c, &b)| {
            let r = math::sqrt(b / math::PI);
            let mut v = vec![Lobe::new(
                c,
                srng.range(0.0, math::TAU),
                srng.range(1.0, 2.4),
                r,
            )];
            for _ in 0..srng.below(3) {
                let (e, nn) = math::tangent_basis(c);
                let a = srng.range(0.0, math::TAU);
                let axis = math::add(math::scale(e, math::cos(a)), math::scale(nn, math::sin(a)));
                let lc = math::rotate(c, axis, srng.range(0.45, 0.85) * r);
                v.push(Lobe::new(
                    lc,
                    srng.range(0.0, math::TAU),
                    srng.range(1.0, 2.0),
                    r * srng.range(0.45, 0.75),
                ));
            }
            v
        })
        .collect();
    // Low-frequency warp bends the lobes; mild mid-frequency noise adds bays and capes.
    let ws = noise_seed ^ 0x77;
    let mut cand: Vec<(f64, u32, u32)> = Vec::new();
    for (c, &p) in mesh.points.iter().enumerate() {
        let q = math::normalize(math::scale(
            noise::warp(ws, math::scale(p, 1.4), 0.5, 2),
            1.0 / 1.4,
        ));
        let coast = 0.12 * noise::fbm(noise_seed ^ 0x5, math::scale(p, 4.0), 3, 2.0, 0.5);
        for (i, ls) in lobes.iter().enumerate() {
            let s = ls.iter().map(|l| l.dist(q)).fold(f64::INFINITY, f64::min) + coast;
            if s < 3.0 {
                cand.push((s, i as u32, c as u32));
            }
        }
    }
    cand.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)).then(a.1.cmp(&b.1)));
    let mut used = vec![0.0; seeds.len()];
    let mut thr = vec![0.0f64; seeds.len()];
    let mut continent = vec![u32::MAX; n];
    let mut score = vec![f64::INFINITY; n];
    for &(s, i, c) in &cand {
        let (i, c) = (i as usize, c as usize);
        if continent[c] != u32::MAX || used[i] >= budget[i] {
            continue;
        }
        continent[c] = i as u32;
        score[c] = s;
        used[i] += mesh.area[c];
        thr[i] = s;
    }
    // Every seed cell belongs to its own continent.
    for (i, &c) in seed_cells.iter().enumerate() {
        if continent[c] == u32::MAX {
            continent[c] = i as u32;
            score[c] = 0.0;
        }
    }
    // Keep each continent's main body (the piece holding its seed, or the largest).
    let (comp_id, comps) = graph::components(mesh, |c| continent[c] != u32::MAX);
    let mut keep_comp = vec![false; comps.len()];
    for (k, comp) in comps.iter().enumerate() {
        let l = continent[comp[0] as usize];
        let holds_seed = comp
            .iter()
            .any(|&c| seed_cells.get(continent[c as usize] as usize) == Some(&(c as usize)));
        let mono = comp.iter().all(|&c| continent[c as usize] == l);
        keep_comp[k] = holds_seed || comp.len() >= 150 || !mono;
    }
    for c in 0..n {
        if continent[c] != u32::MAX && !keep_comp[comp_id[c] as usize] {
            continent[c] = u32::MAX;
        }
    }
    // Fill small enclosed holes (lakes in the crust map) with the surrounding continent.
    let (_, holes) = graph::components(mesh, |c| continent[c] == u32::MAX);
    for hole in holes {
        if hole.len() > 40 {
            continue;
        }
        let mut owner = u32::MAX;
        for &c in &hole {
            for &nb in mesh.neighbors(c as usize) {
                let l = continent[nb as usize];
                if l != u32::MAX && (owner == u32::MAX || l < owner) {
                    owner = l;
                }
            }
        }
        if owner != u32::MAX {
            for &c in &hole {
                continent[c as usize] = owner;
                score[c as usize] = thr[owner as usize];
            }
        }
    }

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
    let noisy = |c: usize, f: f64, s: u64| {
        let p = math::scale(mesh.points[c], f);
        noise::fbm(s, noise::warp(s ^ 0x77, p, 0.6, 2), 4, 2.0, 0.5)
    };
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

    // --- Kinematics: the initial mantle drive (user drift, or a random pole).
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
            rift_prior_myr: None,
            drive: w,
            boost: [0.0; 3],
        });
    }

    // --- Crust: cratons at the cores, passive-margin thickness profile toward coasts.
    let age_seed = key.derive("ocean-age").0;
    let mut crust = vec![CrustType::Oceanic as u8; n];
    let mut age = vec![0f32; n];
    for c in 0..n {
        let p = mesh.points[c];
        if continent[c] != u32::MAX {
            let l = continent[c] as usize;
            let craton = score[c] < 0.5 * thr[l];
            crust[c] = if craton {
                CrustType::Craton
            } else {
                CrustType::Continental
            } as u8;
            age[c] = seeds[l].craton_age_myr as f32 * if craton { 1.0 } else { 0.5 };
        } else {
            age[c] = noise::fbm(age_seed, math::scale(p, 2.0), 3, 2.0, 0.5) as f32;
        }
    }
    steady_state_floor(mesh, &continent, &mut age);
    let hops = coast_hops(mesh, &crust);
    let thick: Vec<f32> = (0..n)
        .map(|c| {
            if continent[c] == u32::MAX {
                return OCEAN_THICKNESS;
            }
            let craton = crust[c] == CrustType::Craton as u8;
            let base = margin_target(hops[c], craton);
            // Broad interior highlands and basins that persist (slowly relaxing) in time.
            let interior = math::smoothstep(5.0, 8.0, f64::from(hops[c]));
            let nz = noise::fbm(
                noise_seed ^ 0x33,
                math::scale(mesh.points[c], 3.0),
                3,
                2.0,
                0.5,
            );
            (base + (interior * 2.4 * nz) as f32).max(base.min(35.3))
        })
        .collect();
    let cont_area: f64 = (0..n)
        .filter(|&c| continent[c] != u32::MAX)
        .map(|c| mesh.area[c])
        .sum();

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
        global_temp_c: super::carbon::temp_proxy_c(config.atmosphere.co2_ppm),
        contact: Default::default(),
        subduction_zones: Default::default(),
        jams: Default::default(),
        events: Vec::new(),
        reference: Default::default(),
        rot: Vec::new(),
        src: Vec::new(),
        since_resample_myr: 0.0,
        target_plates: n_plates as u32,
        cont_target: cont_area / total_area,
        surf: Vec::new(),
        sed: Vec::new(),
        exhum: Vec::new(),
        upl: Vec::new(),
        sea_level: 0.0,
        water_volume: 0.0,
        dyn_seed: key.derive("mantle-swells").0,
        mantle_heat: tc.mantle_heat.clamp(0.1, 4.0),
        mantle_clock: super::secular::Clock::of(config),
        blanket: Vec::new(),
        strata: Vec::new(),
        volc: vec![super::volcanism::Volc::NONE; n],
        basalt_pending: Vec::new(),
        ledger: Default::default(),
        supercontinent_since_myr: None,
        upwelling_center: [0.0, 0.0, 1.0],
        upwelling: 0.0,
        backarc: vec![0.0; n],
        stable_myr: vec![0.0; n],
        slab_dipole: [0.0; 3],
        overturn: [0.0; 3],
    };
    super::surface::init(
        &mut st,
        mesh,
        config.planet.g_rel(),
        config.planet.ocean_fraction,
    );
    st.resample();
    st
}
