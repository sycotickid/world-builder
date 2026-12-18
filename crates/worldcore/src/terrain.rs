//! Terrain synthesis (SPEC §6.4). M1 provides the noise-only planet used for previews and
//! tests; feature-aware detail on top of tectonics lands with M2.

use std::sync::Arc;

use rayon::prelude::*;

use crate::config::WorldConfig;
use crate::mesh::{self, SphereMesh};
use crate::noise;
use crate::rng::Key;
use crate::sealevel;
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
    World::new(config.clone(), mesh, elev)
}

/// Phase F terrain synthesis from upsampled geology (SPEC §6.4): Airy isostasy, passive
/// margins and shelves, trenches, then feature-aware detail (anisotropic ridged orogens
/// aligned perpendicular to convergence, volcanic cones, rift grabens, abyssal hills),
/// and finally a sea-level solve. Returns metres relative to sea level.
pub fn synthesize(
    config: &WorldConfig,
    mesh: &SphereMesh,
    g: &crate::tectonics::Geology,
) -> Vec<f32> {
    use crate::graph;
    use crate::math::{self, smoothstep};
    use crate::tectonics::{Boundary, CrustType, is_cont, sim::isostasy};

    let r = config.planet.radius_km();
    let g_rel = config.planet.g_rel() as f32;
    let n = mesh.len();
    let key = Key::from_seed(&config.seed).derive("terrain");
    let (s_int, s_int2, s_mtn, s_vol, s_rift, s_abyss) = (
        key.derive("interior").0,
        key.derive("interior2").0,
        key.derive("mountains").0,
        key.derive("volcanic").0,
        key.derive("rift").0,
        key.derive("abyss").0,
    );

    let d_ocean = graph::distance_field(
        mesh,
        (0..n).filter(|&c| !is_cont(g.crust[c])),
        |_| true,
        300.0 / r,
    );
    let d_trench = graph::distance_field(
        mesh,
        (0..n).filter(|&c| g.boundary[c] == Boundary::Subduction as u8),
        |c| !is_cont(g.crust[c]),
        250.0 / r,
    );
    // Feature frequencies are physical (wavelength in km), so they scale with planet radius.
    let f_interior = r / 900.0;
    let f_mtn = r / 260.0;
    let f_vol = r / 120.0;
    let f_abyss = r / 150.0;

    let raw: Vec<f32> = (0..n)
        .into_par_iter()
        .map(|c| {
            let p = mesh.points[c];
            let crust = g.crust[c];
            let thick = g.thickness[c];
            let mut e = isostasy(crust, thick, g.crust_age[c], g_rel);
            if is_cont(crust) {
                let excess = (thick - crate::tectonics::CONT_THICKNESS).max(0.0);
                // Passive margins: coastal plains and shelves taper toward oceanic crust.
                let dk = f64::from(d_ocean[c]) * r;
                if dk.is_finite() {
                    let active = (excess / 8.0).min(1.0);
                    e -= (1.0 - smoothstep(0.0, 250.0, dk)) as f32 * 900.0 * (1.0 - active);
                }
                let craton = if crust == CrustType::Craton as u8 {
                    0.5
                } else {
                    1.0
                };
                let q = noise::warp(s_int2, math::scale(p, f_interior), 0.5, 2);
                e += craton * (noise::fbm(s_int, q, 5, 2.0, 0.5) * 260.0) as f32;
                if excess > 0.5 {
                    // Anisotropic ridged relief: stretch along convergence so crests run across it.
                    let s = g.stress_dir[c];
                    let s = [f64::from(s[0]), f64::from(s[1]), f64::from(s[2])];
                    let q = math::scale(p, f_mtn);
                    let along = math::dot(q, s);
                    let q = math::add(q, math::scale(s, along * 1.6));
                    let ridge =
                        noise::ridged(s_mtn, noise::warp(s_mtn ^ 0x51, q, 0.35, 2), 5, 2.05, 0.5);
                    let amp = excess * 150.0 / g_rel * 0.55;
                    e += amp * ((ridge as f32) * 2.0 - 1.0);
                }
                if crust == CrustType::VolcanicArc as u8 {
                    let w = noise::worley3(s_vol, math::scale(p, f_vol), 0.9);
                    let cone = (1.0 - w.f1 * 2.2).max(0.0);
                    e += (cone * cone) as f32 * 1400.0 / g_rel;
                }
                if crust == CrustType::Rift as u8 {
                    let blocks = noise::worley3(s_rift, math::scale(p, f_vol), 1.0);
                    e += -250.0 + ((blocks.f2 - blocks.f1) * 300.0) as f32;
                }
            } else {
                let dt = f64::from(d_trench[c]) * r;
                if dt.is_finite() {
                    e -= (3000.0 * math::exp(-(dt / 110.0) * (dt / 110.0))) as f32;
                }
                e += (noise::fbm(s_abyss, math::scale(p, f_abyss), 4, 2.0, 0.5) * 220.0) as f32;
                if thick > 12.0 {
                    // Hotspot / island-arc volcanoes on oceanic crust.
                    let w = noise::worley3(s_vol, math::scale(p, f_vol), 0.9);
                    e += ((1.0 - w.f1 * 2.0).max(0.0) * (thick - 12.0) as f64 * 120.0) as f32;
                }
            }
            e
        })
        .collect();
    let sl = sealevel::solve(&raw, &mesh.area, config.planet.ocean_fraction);
    raw.into_iter().map(|e| e - sl).collect()
}
