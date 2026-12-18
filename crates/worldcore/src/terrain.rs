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
