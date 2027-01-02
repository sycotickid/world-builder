//! Terrain synthesis (SPEC §6.4). M1 provides the noise-only planet used for previews and
//! tests; feature-aware detail on top of tectonics lands with M2.

use std::sync::Arc;

use rayon::prelude::*;

use crate::config::WorldConfig;
use crate::math::{self, Vec3};
use crate::mesh::{self, SphereMesh};
use crate::noise;
use crate::rng::Key;
use crate::sealevel;
use crate::tectonics::sim::COLLAPSE_KM;
use crate::tectonics::units::Units;
use crate::tectonics::{CONT_THICKNESS, DEFAULT_GRAVITY};
use crate::world::World;

/// Builds the Tier A mesh for a config (seeded, jittered, one Lloyd pass).
pub fn build_mesh(config: &WorldConfig) -> SphereMesh {
    let key = Key::from_seed(&config.seed).derive("mesh");
    SphereMesh::build(mesh::cells_for_quality(config.quality), key, 0.5, 1)
}

/// Noise-only elevation: warped continental fBm plus ridged mountains, sea level solved to
/// the configured ocean fraction. Returns metres relative to sea level.
pub fn noise_elevation(config: &WorldConfig, mesh: &SphereMesh) -> Vec<f32> {
    let key = Key::from_seed(&config.seed).derive("noise-planet");
    let (s_cont, s_warp, s_mtn) = (
        key.derive("continents").0,
        key.derive("warp").0,
        key.derive("mountains").0,
    );
    let raw: Vec<f32> = mesh
        .points
        .par_iter()
        .map(|&p| {
            let q = noise::warp(s_warp, crate::math::scale(p, 1.6), 0.45, 3);
            let cont = noise::fbm(s_cont, crate::math::scale(q, 1.2), 6, 2.0, 0.5);
            let mtn = noise::ridged(s_mtn, crate::math::scale(q, 3.0), 5, 2.1, 0.5);
            let land_bias = crate::math::smoothstep(-0.05, 0.25, cont);
            (cont * 4000.0 + mtn * mtn * 3500.0 * land_bias) as f32
        })
        .collect();
    let sl = sealevel::solve(&raw, &mesh.area, config.planet.ocean_fraction);
    raw.into_iter()
        .map(|e| {
            let r = e - sl;
            // Deepen the ocean and keep land relief plausible.
            if r < 0.0 { r * 1.6 - 200.0 } else { r }
        })
        .collect()
}

/// A complete noise-only preview world.
pub fn noise_world(config: &WorldConfig) -> World {
    let mesh = Arc::new(build_mesh(config));
    let elev = noise_elevation(config, &mesh);
    let geology = noise_geology(&elev);
    let mut w = World::new(config.clone(), mesh, elev);
    w.geology = Some(geology);
    w
}

/// Default geology for a noise-only world (no plate history): one plate, land on
/// continental crust and sea on oceanic crust, no boundaries or uplift. Surface fields
/// (SPEC §6.8b) get plausible defaults: the noise surface as relief, sediment cover on
/// lowlands and continental shelves, erodibility from that cover.
pub fn noise_geology(elev: &[f32]) -> crate::tectonics::Geology {
    use crate::math::smoothstep;
    use crate::tectonics::{CONT_THICKNESS, CrustType, OCEAN_THICKNESS};
    let n = elev.len();
    let mut g = crate::tectonics::Geology {
        plate: vec![0; n],
        boundary: vec![0; n],
        uplift: vec![0.0; n],
        stress_dir: vec![[0.0; 3]; n],
        uplift_recent_m: vec![0.0; n],
        exhumation_m: vec![0.0; n],
        ..Default::default()
    };
    for &e in elev {
        let land = e >= -150.0;
        let crust = if land {
            CrustType::Continental
        } else {
            CrustType::Oceanic
        } as u8;
        let age = if land { 800.0 } else { 80.0 };
        let sed = if land {
            1200.0 * (1.0 - smoothstep(0.0, 900.0, f64::from(e))) as f32
        } else {
            300.0
        };
        g.crust.push(crust);
        g.crust_age.push(age);
        g.thickness.push(if land {
            CONT_THICKNESS
        } else {
            OCEAN_THICKNESS
        });
        g.relief_m.push(e);
        g.sediment_m.push(sed);
        g.erodibility
            .push(crate::tectonics::surface::erodibility(crust, age, sed, 0.0));
    }
    g
}

/// Distance fields (km, `INFINITY` where unreached) that place fine tectonic detail.
struct Fields {
    /// Continental crust, plus small oceanic inclusions inside continents.
    land_like: Vec<bool>,
    /// From subducting-plate cells through oceanic crust: trenches.
    trench: Vec<f32>,
    /// From rift crust: fault blocks.
    rift: Vec<f32>,
}

/// Oceanic regions smaller than this (cells) inside continents are treated as continental.
const MIN_OCEAN_CELLS: usize = 150;

fn fields(mesh: &SphereMesh, g: &crate::tectonics::Geology, r: f64) -> Fields {
    use crate::graph::distance_field;
    use crate::tectonics::{Boundary, CrustType, is_cont};
    let n = mesh.len();
    // Small oceanic inclusions inside continents (relic basins, upsampling specks) count as
    // continental, so they get continental detail rather than abyssal hills.
    let mut land_like: Vec<bool> = (0..n).map(|c| is_cont(g.crust[c])).collect();
    let (_, oceans) = crate::graph::components(mesh, |c| !land_like[c]);
    for cells in oceans.iter().filter(|cs| cs.len() < MIN_OCEAN_CELLS) {
        for &c in cells {
            land_like[c as usize] = true;
        }
    }
    let cont = |c: usize| land_like[c];
    let to_km =
        |v: Vec<f32>| -> Vec<f32> { v.into_iter().map(|d| (f64::from(d) * r) as f32).collect() };
    let sub = Boundary::Subduction as u8;
    let trench = to_km(distance_field(
        mesh,
        (0..n).filter(|&c| g.boundary[c] == sub),
        |c| !cont(c),
        250.0 / r,
    ));
    let rift = to_km(distance_field(
        mesh,
        (0..n).filter(|&c| g.crust[c] == CrustType::Rift as u8),
        |_| true,
        250.0 / r,
    ));
    Fields {
        land_like,
        trench,
        rift,
    }
}

/// Seeds for every noise channel used by synthesis.
struct Seeds {
    region: u64,
    region_warp: u64,
    rugged: u64,
    hills: u64,
    coast: u64,
    plateau: u64,
    mountains: u64,
    volcanic: u64,
    rift: u64,
    abyss: u64,
}

impl Seeds {
    fn new(key: Key) -> Self {
        let s = |l: &str| key.derive(l).0;
        Self {
            region: s("region"),
            region_warp: s("region-warp"),
            rugged: s("rugged"),
            hills: s("hills"),
            coast: s("coast"),
            plateau: s("plateau"),
            mountains: s("mountains"),
            volcanic: s("volcanic"),
            rift: s("rift"),
            abyss: s("abyss"),
        }
    }
}

/// One cell's elevation split into the large-scale form (`broad`, which decides where
/// coasts fall) and fine relief (`detail`, damped near sea level so coasts stay coherent).
/// Raw metres.
#[derive(Clone, Copy, Default)]
struct Parts {
    broad: f32,
    detail: f32,
    /// Share of the near-sea-level detail kept (small on flat ground, so wide coastal
    /// flats and shelves do not break into speckled islets and ponds).
    shore_detail: f32,
}

/// The simulated surface on the fine mesh (m relative to sea level). Falls back to the
/// isostasy of the crust when the geology carries no surface evolution.
fn simulated_relief(
    config: &WorldConfig,
    mesh: &SphereMesh,
    g: &crate::tectonics::Geology,
) -> Vec<f32> {
    if g.relief_m.len() == mesh.len() {
        return g.relief_m.clone();
    }
    let raw: Vec<f32> = (0..mesh.len())
        .map(|c| crate::tectonics::sim::isostasy(g.crust[c], g.thickness[c], g.crust_age[c]))
        .collect();
    let sl = sealevel::solve(&raw, &mesh.area, config.planet.ocean_fraction);
    raw.into_iter().map(|e| e - sl).collect()
}

/// Smooths the simulated surface where it is low and flat near sea level, so shorelines
/// across wide coastal flats and shelves follow smooth curves instead of the history
/// mesh's cell-scale ripples. Steep or high ground keeps its form.
fn smooth_flats(mesh: &SphereMesh, relief: Vec<f32>, r: f64) -> Vec<f32> {
    use crate::math::smoothstep;
    let n = mesh.len();
    // Repeated neighbour averaging is diffusion: its reach grows with spacing·√passes, so
    // the pass count scales with the inverse square of the spacing. That keeps the same
    // smoothing length (about 110 km; one pass at Draft) at every quality, so coastlines on
    // wide flats have the same character at Draft and Ultra (audit M10).
    let k = 150.0 / (mesh.spacing * r);
    let passes = ((0.5 * k * k).round() as usize).clamp(1, 200);
    let mut s = relief.clone();
    let mut next = vec![0.0f32; n];
    for _ in 0..passes {
        next.par_iter_mut().enumerate().for_each(|(c, out)| {
            let nb = mesh.neighbors(c);
            let m: f32 = nb.iter().map(|&j| s[j as usize]).sum::<f32>() / nb.len() as f32;
            *out = 0.5 * (s[c] + m);
        });
        std::mem::swap(&mut s, &mut next);
    }
    (0..n)
        .into_par_iter()
        .map(|c| {
            let near = 1.0 - smoothstep(150.0, 600.0, f64::from(relief[c].abs()));
            let flat = 1.0 - smoothstep(150.0, 500.0, f64::from((relief[c] - s[c]).abs()));
            let w = (near * flat) as f32;
            relief[c] + (s[c] - relief[c]) * w
        })
        .collect()
}

/// Phase F terrain synthesis from upsampled geology (SPEC §6.4, §6.8b).
///
/// The broad form is the simulated surface of the plate history (`Geology::relief_m`):
/// ranges, plateaus, foreland and intracratonic basins, shelves and rises all come from
/// isostasy, flexure, mantle swells, erosion and sediment routing during the history,
/// not from placement rules. A gentle low-frequency coast noise bends shorelines into
/// bays and headlands. Rule-based relief is kept only as sub-cell texture, scaled by the
/// simulated surface: ridged crests where
/// the surface is high and steep, hills whose ruggedness follows local slope and rock
/// erodibility, terraced mesas on uplifted sediment-covered plateaus, volcanic cones,
/// rift fault blocks, trenches and abyssal hills. Detail fades near sea level, so
/// coastlines keep their shape without speckled islets and ponds; a last pass drowns
/// stray non-volcanic islets and fills tiny enclosed seas. Returns metres relative to
/// sea level.
pub fn synthesize(
    config: &WorldConfig,
    mesh: &SphereMesh,
    g: &crate::tectonics::Geology,
) -> Vec<f32> {
    let r = config.planet.radius_km();
    let ceiling = relief_ceiling(config.planet.g_rel() as f32);
    let n = mesh.len();
    let key = Key::from_seed(&config.seed).derive("terrain");
    let seeds = Seeds::new(key);
    let f = fields(mesh, g, r);
    let simulated = simulated_relief(config, mesh, g);
    // Simulated relief is measured from the history's own sea level, so the detailed surface
    // keeps the ocean area the history ended with.
    let of = if g.relief_m.len() == n {
        sealevel::ocean_fraction(&simulated, &mesh.area)
    } else {
        config.planet.ocean_fraction
    };
    let relief = smooth_flats(mesh, simulated, r);
    // Broad slope of the simulated surface (m per km), at the history mesh's scale.
    let slope: Vec<f32> = (0..n)
        .into_par_iter()
        .map(|c| {
            let mut s = 0.0f64;
            for &j in mesh.neighbors(c) {
                let j = j as usize;
                let d = mesh.dist(c, j) * r;
                s = s.max(f64::from((relief[j] - relief[c]).abs()) / d.max(1.0));
            }
            s as f32
        })
        .collect();
    let parts: Vec<Parts> = (0..n)
        .into_par_iter()
        .map(|c| cell_terms(c, mesh, g, &f, &seeds, &relief, &slope, r, ceiling))
        .collect();

    // Provisional sea level on the broad form decides where fine relief must stay gentle.
    let broad: Vec<f32> = parts.iter().map(|p| p.broad).collect();
    let sl0 = sealevel::solve(&broad, &mesh.area, of);
    let raw: Vec<f32> = parts
        .iter()
        .map(|p| {
            let h = f64::from((p.broad - sl0).abs());
            let k = f64::from(p.shore_detail) + 0.82 * crate::math::smoothstep(0.0, 450.0, h);
            p.broad + p.detail * k as f32
        })
        .collect();
    let sl = sealevel::solve(&raw, &mesh.area, of);
    let mut elev: Vec<f32> = raw.into_iter().map(|e| e - sl).collect();
    tidy_coasts(mesh, g, &mut elev);
    elev
}

/// Height (m) of the mountain texture from valley to crest at full weight, on hard rock, at
/// any gravity. Set so that finished land between 1 and 5 km has the relief from cell to cell
/// that Earth's ground has when averaged over the same cells.
const RIDGE_AMPLITUDE_M: f64 = 1500.0;

/// Spacing (km) of the broadest octave of the ridged noise along a stress vector that is the
/// same everywhere, and `1 + RIDGE_STRETCH` times that across it. In a world each cell has its
/// own vector, tangent to the ground there, so along it the noise is stretched like across it.
const RIDGE_WAVELENGTH_KM: f64 = 240.0;

/// How much farther the noise is stretched across a constant stress vector than along it.
const RIDGE_STRETCH: f64 = 1.8;

/// Mean of the ridged noise with the few octaves used here.
const RIDGE_MEAN: f64 = 0.45;

/// Ridged noise around 0 at `p`, where the convergence vector is `stress`. The farther apart
/// the cells (`spacing_km`), the fewer octaves: narrow ridges belong to the sub-cell detail.
fn ridge_texture(p: Vec3, stress: [f32; 3], seed: u64, radius_km: f64, spacing_km: f64) -> f64 {
    let stress = stress.map(f64::from);
    let across = 1.0 + RIDGE_STRETCH;
    let base = math::scale(p, radius_km / (RIDGE_WAVELENGTH_KM * across));
    let along = math::scale(stress, math::dot(base, stress) * RIDGE_STRETCH);
    let warped = noise::warp(seed ^ 0x51, math::add(base, along), 0.35 / across, 2);
    let finer = math::log2(RIDGE_WAVELENGTH_KM / (2.0 * spacing_km)).floor();
    let octaves = 1 + finer.clamp(0.0, 5.0) as u32;
    noise::ridged(seed, warped, octaves, 2.05, 0.5) - RIDGE_MEAN
}

/// Height (m) above which the broad form is compressed: 6 km on the default planet, and
/// elsewhere as much higher or lower as the highest plateau stands.
fn relief_ceiling(g_rel: f32) -> f64 {
    6000.0 * (1.0 / f64::from(DEFAULT_GRAVITY)) * height_of_highest_plateau(g_rel)
}

/// How high the highest lasting plateau stands, relative to the default planet.
pub(crate) fn height_of_highest_plateau(g_rel: f32) -> f64 {
    let height = |units: Units| f64::from(units.thickness_limit(COLLAPSE_KM) - CONT_THICKNESS);
    height(Units::new(g_rel)) / height(Units::new(DEFAULT_GRAVITY))
}

/// Broad form and texture of cell `c`.
#[allow(clippy::too_many_arguments)]
fn cell_terms(
    c: usize,
    mesh: &SphereMesh,
    g: &crate::tectonics::Geology,
    f: &Fields,
    s: &Seeds,
    relief: &[f32],
    slope: &[f32],
    r: f64,
    ceiling: f64,
) -> Parts {
    use crate::math::smoothstep;
    use crate::tectonics::CrustType;

    let p = mesh.points[c];
    let crust = g.crust[c];
    let lift = 1.0 / f64::from(DEFAULT_GRAVITY);
    let d = |v: &[f32]| f64::from(v[c]);
    let b0 = f64::from(relief[c]);
    let sl = f64::from(slope[c]);
    let mut detail = 0.0f64;

    // Volcanoes from the simulated magmatism (the piles themselves are in the broad form).
    detail += volcano_detail(c, p, g, s, r);

    if !f.land_like[c] {
        let mut b = b0;
        let dt = d(&f.trench);
        // Trench trough ≈ 60 km wide (Earth's trenches are 50–100 km across).
        if dt.is_finite() {
            b -= 2600.0 * math::exp(-(dt / 60.0) * (dt / 60.0));
        }
        detail += noise::fbm(s.abyss, math::scale(p, r / 150.0), 4, 2.0, 0.5) * 260.0;
        return Parts {
            broad: b as f32,
            detail: detail as f32,
            shore_detail: 0.18,
        };
    }

    let erod = g.erodibility.get(c).map_or(0.4, |&e| f64::from(e));
    let sed = g.sediment_m.get(c).map_or(0.0, |&e| f64::from(e));
    let upl = g.uplift_recent_m.get(c).map_or(0.0, |&e| f64::from(e));

    // Broad form: the simulated surface, with coast-bending noise near sea level and a
    // faint regional undulation that hides the history mesh's facets on flat ground.
    let mut b = b0;
    // Coast noise shifts the shoreline sideways by up to ≈ 70 km: its height scales with the
    // broad slope, so flat coastal plains and shelves are not broken into islets.
    let near_sea = 1.0 - smoothstep(120.0, 700.0, b0.abs());
    let coast_amp = (sl * 70.0).clamp(15.0, 380.0);
    b += noise::fbm(s.coast, math::scale(p, r / 650.0), 3, 2.1, 0.5) * coast_amp * near_sea;
    let q = noise::warp(s.region_warp, math::scale(p, r / 900.0), 0.5, 2);
    let flat = 1.0 - smoothstep(1.5, 6.0, sl);
    b += noise::fbm(s.region, q, 3, 2.0, 0.5) * 90.0 * lift * flat * (1.0 - near_sea);

    // Hills: regional ruggedness, rougher on steep ground and hard rock, smoother on
    // soft sediment plains.
    let rug_n = smoothstep(
        -0.15,
        0.35,
        noise::fbm(s.rugged, math::scale(p, r / 1800.0), 3, 2.0, 0.5),
    );
    let steep = smoothstep(0.5, 8.0, sl);
    let rock = 1.15 - 0.6 * smoothstep(0.45, 0.95, erod);
    let rug = (50.0 + 380.0 * rug_n + 520.0 * steep) * rock;
    let hq = noise::warp(s.hills ^ 0x3, math::scale(p, r / 380.0), 0.4, 2);
    // Mountain texture: ridged crests where the simulated surface is high or steep. On high
    // ground it takes the place of the hills; steep low coasts and islands keep theirs.
    let high = smoothstep(700.0 * lift, 3200.0 * lift, b0);
    let high_w = high * (0.45 + 0.55 * steep);
    let ridge_w = (0.75 * smoothstep(3.0, 14.0, sl)).max(high_w);
    detail += noise::fbm(s.hills, hq, 5, 2.1, 0.5) * 2.0 * rug * lift * (1.0 - high_w);
    if ridge_w > 0.01 {
        let ridge = ridge_texture(p, g.stress_dir[c], s.mountains, r, mesh.spacing * r);
        detail += RIDGE_AMPLITUDE_M * lift * ridge_w * ridge * (0.8 + 0.4 * (1.0 - erod));
    }

    // Layered plateaus: uplifted, sediment-covered, gently sloping ground weathers into
    // stepped mesas and escarpments, where the history left hard caprock over soft strata
    // (`Geology::lith_top`; everywhere on thick cover when stratigraphy is unknown).
    let layered = match (
        g.lith_top.get(c),
        g.lith_top_m.get(c),
        g.weak_below_m.get(c),
    ) {
        (Some(&k), Some(&m), Some(&w)) => {
            if crate::tectonics::strata::Lith::from_u8(k).resistant() {
                smoothstep(10.0, 80.0, f64::from(m)) * smoothstep(30.0, 200.0, f64::from(w))
            } else {
                0.0
            }
        }
        _ => 1.0,
    };
    let plateau = layered
        * smoothstep(300.0, 1500.0, sed)
        * smoothstep(500.0 * lift, 1300.0 * lift, b0)
        * (1.0 - smoothstep(3.0, 8.0, sl))
        * (0.6 + 0.4 * smoothstep(0.0, 400.0, upl));
    if plateau > 0.02 {
        let wq = noise::warp(s.plateau, math::scale(p, r / 260.0), 0.45, 2);
        let v = noise::fbm(s.plateau ^ 0x1, wq, 3, 2.0, 0.5) * 3.0;
        let stepped = (v.floor() + smoothstep(0.75, 1.0, v - v.floor())) / 3.0;
        detail += plateau * 420.0 * lift * stepped;
    }

    // Rift floors: tilted fault blocks (the graben itself is in the simulated surface).
    if d(&f.rift).is_finite() && crust == CrustType::Rift as u8 {
        let blocks = noise::worley3(s.rift, math::scale(p, r / 120.0), 1.0);
        detail += (blocks.f2 - blocks.f1) * 500.0 * lift;
    }

    if b > ceiling {
        b = ceiling + (b - ceiling) * 0.3;
    }
    Parts {
        broad: b as f32,
        detail: detail as f32,
        shore_detail: (0.03 + 0.15 * smoothstep(0.8, 5.0, sl)) as f32,
    }
}

/// Sub-cell volcanic edifices from the history's magmatism fields (m): steep
/// stratovolcano cones on silicic and intermediate piles (arcs), broad shields and
/// seamounts on basaltic ones (plumes). Edifices on land stand while active and are worn
/// away within ≈ 25 Myr of the last eruption (the pile itself, already in the broad form,
/// remains as a plateau); submarine edifices and guyots persist at half height.
fn volcano_detail(
    c: usize,
    p: crate::math::Vec3,
    g: &crate::tectonics::Geology,
    s: &Seeds,
    r: f64,
) -> f64 {
    use crate::math::smoothstep;
    if !g.has_volcanism(g.crust.len()) {
        return 0.0;
    }
    let pile = f64::from(g.volcanic_m[c]);
    if pile < 30.0 {
        return 0.0;
    }
    let fresh = 1.0 - smoothstep(2.0, 25.0, f64::from(g.eruption_age_myr[c]));
    let keep = if crate::tectonics::is_cont(g.crust[c]) {
        fresh
    } else {
        0.5 + 0.5 * fresh
    };
    if keep <= 0.0 {
        return 0.0;
    }
    let sil = f64::from(g.volcanic_silicic[c]);
    let w = noise::worley3(s.volcanic, math::scale(p, r / 120.0), 0.9);
    if sil < 0.3 {
        // Shield or seamount: broad, gently convex.
        let shape = (1.0 - w.f1 * 1.6).max(0.0);
        shape * shape.sqrt() * pile.min(6000.0) * 0.45 * keep
    } else {
        let cone = (1.0 - w.f1 * 2.2).max(0.0);
        cone * cone * 1800.0 * smoothstep(100.0, 800.0, pile) * keep
    }
}

/// Largest stray islet (cells) drowned unless volcanic, and largest enclosed sea filled.
const MAX_STRAY_ISLET: usize = 3;
const MAX_STRAY_SEA: usize = 24;

/// Drowns tiny non-volcanic islets and turns tiny enclosed seas into land depressions
/// (hydrology then decides whether they hold lakes).
fn tidy_coasts(mesh: &SphereMesh, g: &crate::tectonics::Geology, elev: &mut [f32]) {
    use crate::tectonics::{CrustType, is_cont};
    let volcanic = |c: usize| {
        g.crust[c] == CrustType::VolcanicArc as u8
            || (!is_cont(g.crust[c]) && g.thickness[c] > 12.0)
            || (g.volcanic_m.get(c).is_some_and(|&v| v > 300.0)
                && g.eruption_age_myr.get(c).is_some_and(|&t| t < 10.0))
    };
    let (_, islands) = crate::graph::components(mesh, |c| elev[c] >= 0.0);
    for cells in islands.iter().filter(|cs| cs.len() <= MAX_STRAY_ISLET) {
        if cells.iter().any(|&c| volcanic(c as usize)) {
            continue;
        }
        for &c in cells {
            elev[c as usize] = -40.0;
        }
    }
    let (_, seas) = crate::graph::components(mesh, |c| elev[c] < 0.0);
    for cells in seas.iter().filter(|cs| cs.len() <= MAX_STRAY_SEA) {
        // Rim height: the lowest land neighbour.
        let mut rim = f32::INFINITY;
        for &c in cells {
            for &j in mesh.neighbors(c as usize) {
                let e = elev[j as usize];
                if e >= 0.0 {
                    rim = rim.min(e);
                }
            }
        }
        let rim = if rim.is_finite() { rim } else { 5.0 };
        for &c in cells {
            elev[c as usize] = (rim * 0.6).max(2.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tectonics::{CONT_THICKNESS, CrustType, Geology, OCEAN_THICKNESS};

    fn spread(values: &[f64]) -> f64 {
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let squares: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
        (squares / values.len() as f64).sqrt()
    }

    fn texture(spacing_km: f64) -> Vec<f64> {
        (0..4000)
            .map(|index| {
                let latitude = f64::from(index % 61) - 30.0;
                let place = math::from_lat_lon(latitude, f64::from(index) * 0.09);
                ridge_texture(place, [0.0; 3], 7, 6371.0, spacing_km)
            })
            .collect()
    }

    #[test]
    fn ridges_do_not_raise_the_land() {
        for spacing_km in [112.0, 56.0, 28.0] {
            let values = texture(spacing_km);
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            assert!(mean.abs() < 0.05, "mean {mean:.3} at {spacing_km} km");
        }
    }

    #[test]
    fn closer_cells_show_narrower_ridges() {
        let roughness = |spacing_km: f64| {
            let ridges = |degrees_east: f64| -> Vec<f64> {
                (0..4000)
                    .map(|index| {
                        let latitude = f64::from(index % 61) - 30.0;
                        let longitude = f64::from(index) * 0.09 + degrees_east;
                        let place = math::from_lat_lon(latitude, longitude);
                        ridge_texture(place, [0.0; 3], 7, 6371.0, spacing_km)
                    })
                    .collect()
            };
            let here = ridges(0.0);
            let steps: Vec<f64> = here.iter().zip(ridges(0.2)).map(|(a, b)| b - a).collect();
            spread(&steps) / spread(&here)
        };
        let [draft, standard, high] = [112.0, 56.0, 28.0].map(roughness);
        assert!(
            standard > 1.03 * draft && high > 1.03 * standard,
            "{draft:.3}, {standard:.3} and {high:.3} of the relief within 0.2 degrees"
        );
    }

    /// What the finished terrain adds (standard deviation, m) to land of height `height(z)`,
    /// where `z` is the sine of the latitude, above an ocean in the far south.
    fn added_relief(gravity: f64, height: impl Fn(f64) -> f64) -> f64 {
        let mut config = WorldConfig {
            seed: "plateau".into(),
            quality: crate::config::Quality::Draft,
            ..Default::default()
        };
        config.planet.gravity_override = Some(gravity * 9.81);
        let mesh = build_mesh(&config);
        let cells = mesh.len();
        let land: Vec<bool> = mesh.points.iter().map(|p| p[2] > -0.6).collect();
        let relief: Vec<f32> = (0..cells)
            .map(|c| {
                if land[c] {
                    height(mesh.points[c][2]) as f32
                } else {
                    -4000.0
                }
            })
            .collect();
        let pick = |on_land: u8, at_sea: u8| -> Vec<u8> {
            land.iter()
                .map(|&l| if l { on_land } else { at_sea })
                .collect()
        };
        let geology = Geology {
            plate: vec![0; cells],
            crust: pick(CrustType::Orogen as u8, CrustType::Oceanic as u8),
            crust_age: vec![300.0; cells],
            thickness: land
                .iter()
                .map(|&l| if l { CONT_THICKNESS } else { OCEAN_THICKNESS })
                .collect(),
            boundary: vec![0; cells],
            uplift: vec![0.0; cells],
            stress_dir: vec![[0.0; 3]; cells],
            relief_m: relief.clone(),
            ..Default::default()
        };
        let finished = synthesize(&config, &mesh, &geology);
        let added: Vec<f64> = (0..cells)
            .filter(|&c| mesh.points[c][2] > -0.4)
            .map(|c| f64::from(finished[c] - relief[c]))
            .collect();
        spread(&added)
    }

    /// Land that rises and falls by 8 m per km between 3,300 and 4,700 m.
    fn slopes(z: f64) -> f64 {
        let phase = (math::asin(z) * 6371.0 / 180.0).rem_euclid(2.0);
        3300.0 + 1400.0 * (1.0 - (phase - 1.0).abs())
    }

    #[test]
    fn the_mountain_texture_has_its_set_strength_at_any_gravity() {
        let level = added_relief(1.0, |_| 4000.0);
        let steep = added_relief(1.0, slopes);
        assert!(
            (165.0..205.0).contains(&level),
            "{level:.0} m on level land"
        );
        assert!(
            (385.0..470.0).contains(&steep),
            "{steep:.0} m on steep land"
        );
        let low_plateau = added_relief(1.0, |_| 3000.0);
        for gravity in [0.3, 2.0] {
            let ratio = added_relief(gravity, |_| 3000.0) / low_plateau;
            assert!(
                (ratio - 1.0).abs() < 0.01,
                "{ratio:.2} times as much at {gravity} g"
            );
        }
    }

    #[derive(Clone, Copy, Debug)]
    enum Ground {
        Bare,
        Covered,
        Rifted,
    }

    /// Level land at 1,000 and 2,500 m beside an ocean: the standard deviation (m) of the
    /// finished heights around each, and the heights. Covered land carries 2 km of sediment,
    /// which weathers into mesas, and rifted land breaks into tilted blocks.
    fn level_land(ground: Ground, radius_earths: f64, gravity: f64) -> ([f64; 2], Vec<f32>) {
        let mut config = WorldConfig {
            seed: "level".into(),
            ..Default::default()
        };
        config.planet.radius_earths = radius_earths;
        config.planet.gravity_override = Some(gravity * 9.81);
        let mesh = SphereMesh::build(20_000, Key::from_seed("level"), 0.4, 1);
        let n = mesh.len();
        let height = |c: usize| match mesh.points[c][2] {
            z if z < -0.3 => -4000.0,
            z if z < 0.3 => 1000.0,
            _ => 2500.0,
        };
        let crust = |c: usize| {
            let land = height(c) > 0.0;
            let kind = match ground {
                _ if !land => crate::tectonics::CrustType::Oceanic,
                Ground::Rifted => crate::tectonics::CrustType::Rift,
                Ground::Bare | Ground::Covered => crate::tectonics::CrustType::Continental,
            };
            kind as u8
        };
        let sediment_m = match ground {
            Ground::Covered => vec![2000.0; n],
            Ground::Bare | Ground::Rifted => Vec::new(),
        };
        let geology = crate::tectonics::Geology {
            sediment_m,
            plate: vec![0; n],
            crust: (0..n).map(crust).collect(),
            crust_age: vec![500.0; n],
            thickness: vec![35.0; n],
            boundary: vec![0; n],
            uplift: vec![0.0; n],
            stress_dir: vec![[0.0; 3]; n],
            relief_m: (0..n).map(|c| height(c) as f32).collect(),
            ..Default::default()
        };
        let finished = synthesize(&config, &mesh, &geology);
        let spread = [-0.15..0.15, 0.45..1.0].map(|band: std::ops::Range<f64>| {
            let heights: Vec<f64> = (0..n)
                .filter(|&c| band.contains(&mesh.points[c][2]))
                .map(|c| f64::from(finished[c]))
                .collect();
            let mean = heights.iter().sum::<f64>() / heights.len() as f64;
            let squares: f64 = heights.iter().map(|h| (h - mean).powi(2)).sum();
            (squares / heights.len() as f64).sqrt()
        });
        (spread, finished)
    }

    #[test]
    fn ground_is_as_rugged_at_any_gravity_and_planet_size() {
        let (earth, _) = level_land(Ground::Bare, 1.0, 1.0);
        for ground in [Ground::Bare, Ground::Covered, Ground::Rifted] {
            let (_, heights) = level_land(ground, 1.0, 1.0);
            for gravity in [0.3, 2.0] {
                let (_, other) = level_land(ground, 1.0, gravity);
                assert!(other == heights, "{ground:?} land changes at {gravity} g");
            }
        }
        for radius_earths in [0.5, 2.0] {
            let (spread, _) = level_land(Ground::Bare, radius_earths, 1.0);
            for (here, there) in spread.iter().zip(earth) {
                let ratio = here / there;
                assert!(
                    (0.75..1.33).contains(&ratio),
                    "{here:.0} m against {there:.0} m at {radius_earths} radii"
                );
            }
        }
    }

    #[test]
    fn cover_weathers_into_mesas_and_rifts_break_into_blocks() {
        let (_, bare) = level_land(Ground::Bare, 1.0, 1.0);
        for ground in [Ground::Covered, Ground::Rifted] {
            let (_, heights) = level_land(ground, 1.0, 1.0);
            let highest_step = heights
                .iter()
                .zip(&bare)
                .map(|(textured, plain)| (textured - plain).abs())
                .fold(0.0, f32::max);
            assert!(highest_step > 200.0, "{highest_step} m on {ground:?} land");
        }
    }

    /// The ceiling is 6 km at 1 g and moves with the height of the thickest lasting plateau,
    /// (limit − 35 km): 30 km of extra crust at 1 g, 71 km at 0.3 g and 17 km at 2 g.
    #[test]
    fn the_relief_ceiling_follows_the_highest_plateau() {
        for (gravity, expected) in [(0.3, 14_190.0), (1.0, 6_000.0), (2.0, 3_440.0)] {
            let ceiling = relief_ceiling(gravity);
            assert!(
                (ceiling / expected - 1.0).abs() < 0.01,
                "{ceiling:.0} m at {gravity} g, expected {expected}"
            );
        }
    }
}
