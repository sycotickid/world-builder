//! `World`: a finished (or preview) planet snapshot. Fields are struct-of-arrays indexed by
//! cell id on the Tier A mesh (SPEC §3.3). Stage outputs are optional so partially built
//! worlds (previews, history frames) render with whatever is available.

use std::sync::{Arc, OnceLock};

use rayon::prelude::*;

use crate::config::WorldConfig;
use crate::math::{self, Vec3};
use crate::mesh::SphereMesh;
use crate::noise;
use crate::rng::Key;

#[derive(Clone, Debug)]
pub struct World {
    pub config: WorldConfig,
    pub mesh: Arc<SphereMesh>,
    /// Simulation time this snapshot represents (Myr since start of history).
    pub time_myr: f64,
    /// Metres relative to sea level.
    pub elevation: Vec<f32>,
    pub geology: Option<crate::tectonics::Geology>,
    pub climate: Option<crate::climate::Climate>,
    pub hydro: Option<crate::hydro::Hydrology>,
    pub life: Option<crate::biome::Life>,
    pub epoch: Option<crate::epoch::RecentEpoch>,
    pub people: Option<crate::population::People>,
    pub landforms: Option<crate::landforms::Landforms>,
    detail_seed: u64,
    relief: OnceLock<Vec<f32>>,
}

impl World {
    pub fn new(config: WorldConfig, mesh: Arc<SphereMesh>, elevation: Vec<f32>) -> Self {
        let detail_seed = Key::from_seed(&config.seed).derive("detail").0;
        Self {
            config,
            mesh,
            time_myr: 0.0,
            elevation,
            geology: None,
            climate: None,
            hydro: None,
            life: None,
            epoch: None,
            people: None,
            landforms: None,
            detail_seed,
            relief: OnceLock::new(),
        }
    }

    /// Local relief per cell: max elevation difference to any neighbour (m).
    pub fn relief(&self) -> &[f32] {
        if let Some(r) = self.relief.get() {
            return r;
        }
        // Computed OUTSIDE `get_or_init`: a rayon job blocking on a OnceLock whose
        // initialiser is itself a parallel job (possibly on the same worker's stack, via
        // work stealing) deadlocks the pool. Racing threads compute identical values.
        let r: Vec<f32> = (0..self.mesh.len())
            .into_par_iter()
            .map(|c| {
                let e = self.elevation[c];
                self.mesh
                    .neighbors(c)
                    .iter()
                    .map(|&n| (self.elevation[n as usize] - e).abs())
                    .fold(0.0, f32::max)
            })
            .collect();
        let _ = self.relief.set(r);
        self.relief.get().expect("just set")
    }

    /// Invalidates derived caches after `elevation` changes.
    pub fn elevation_changed(&mut self) {
        self.relief = OnceLock::new();
    }

    /// Sub-cell procedural elevation detail at `p` near cell `c` (SPEC §3.2 Tier B, §7.4).
    /// Deterministic and independent of zoom, so tiles and exports agree.
    pub fn detail(&self, p: Vec3, c: usize) -> f32 {
        self.detail_at(p, c, self.elevation[c])
    }

    /// [`World::detail`] for a point whose interpolated base elevation is `base` (m).
    ///
    /// Detail fades out toward sea level, so it never scatters single-pixel islets and
    /// ponds along coasts; coastline shape at sub-cell scale comes from
    /// [`World::coast_warp`] instead. In mountains, ridged noise (valleys and crests) takes
    /// over from rolling fBm.
    pub fn detail_at(&self, p: Vec3, c: usize, base: f32) -> f32 {
        let relief = f64::from(self.relief()[c]);
        let amp = 30.0 + 0.3 * relief;
        let k = math::smoothstep(0.0, 1.2 * amp, f64::from(base).abs());
        if k <= 0.0 {
            return 0.0;
        }
        let q = math::scale(p, 2.5 / self.mesh.spacing);
        let rough = noise::fbm(self.detail_seed, q, 4, 2.07, 0.47);
        let ridges = noise::ridged(self.detail_seed ^ 0x5bd1, q, 4, 2.13, 0.55) - 0.5;
        let mountain = (relief / 1500.0).min(1.0);
        let full = rough * (1.0 - mountain) + (ridges * 1.4 + rough * 0.3) * mountain;
        (amp * full * k) as f32
    }

    /// Where to sample the interpolated base surface for point `p`: a smooth domain warp
    /// of about a fifth of a cell. It bends coastlines (and contours) into coherent
    /// sub-cell bays and headlands, and hides mesh triangles, without creating new islets
    /// (a gentle warp only deforms shapes; it does not tear them).
    pub fn coast_warp(&self, p: Vec3) -> Vec3 {
        let f = 2.0 / self.mesh.spacing;
        let q = math::scale(p, f);
        let w = noise::warp(
            self.detail_seed ^ 0xC0A5,
            q,
            0.22 * self.mesh.spacing * f,
            3,
        );
        math::normalize(w)
    }

    pub fn radius_km(&self) -> f64 {
        self.config.planet.radius_km()
    }

    /// Cell area in km².
    pub fn cell_area_km2(&self, c: usize) -> f64 {
        let r = self.radius_km();
        self.mesh.area[c] * r * r
    }

    pub fn is_land(&self, c: usize) -> bool {
        self.elevation[c] >= 0.0
    }
}
