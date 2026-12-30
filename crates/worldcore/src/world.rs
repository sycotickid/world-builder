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

/// Surfaces the pipeline stages started from (rerun contract, SPEC §6.1). Hydrology
/// erodes and breaches `World::elevation` in place and landforms sculpts it, so a rerun
/// restores the snapshot matching its first stage instead of re-processing the finished
/// surface. Shared (`Arc`) by clones.
#[derive(Clone, Debug, Default)]
pub(crate) struct StageInputs {
    /// Elevation as produced by terrain synthesis (input of the first climate pass).
    pub terrain: Option<Arc<Vec<f32>>>,
    /// Elevation and hydrology after the hydrology stage (input of epoch and landforms).
    pub pre_landforms: Option<Arc<(Vec<f32>, Option<crate::hydro::Hydrology>)>>,
}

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
    pub(crate) inputs: StageInputs,
    detail_seed: u64,
    relief: OnceLock<Vec<f32>>,
    bathy_grad: OnceLock<Vec<[f32; 3]>>,
}

/// Extra amplitude (m) of the sub-cell detail on high ground, for cells 60 km apart. At the
/// same relief between cells, Earth's ground above 3 km has about 200 m more relief (standard
/// deviation) within a cell than lower ground.
const HIGHLAND_DETAIL_M: f64 = 700.0;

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
            inputs: StageInputs::default(),
            detail_seed,
            relief: OnceLock::new(),
            bathy_grad: OnceLock::new(),
        }
    }

    /// Atmospheric CO₂ (ppm) of this snapshot: the tectonic carbon cycle's value when it
    /// ran (`co2Evolution: tectonic`), else the configured `co2Ppm`.
    pub fn co2_ppm(&self) -> f64 {
        self.geology
            .as_ref()
            .and_then(|g| g.co2_ppm)
            .unwrap_or(self.config.atmosphere.co2_ppm)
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
        self.bathy_grad = OnceLock::new();
    }

    /// Per-cell gradient of the bathymetry `min(elevation, 0)` (m per radian, a tangent
    /// vector), by least squares over the neighbours. Cached like [`World::relief`]
    /// (computed outside `OnceLock::get_or_init`: no rayon job inside an initialiser).
    fn bathy_grad(&self) -> &[[f32; 3]] {
        if let Some(g) = self.bathy_grad.get() {
            return g;
        }
        let b = |c: usize| f64::from(self.elevation[c].min(0.0));
        let g: Vec<[f32; 3]> = (0..self.mesh.len())
            .into_par_iter()
            .map(|c| {
                let pc = self.mesh.points[c];
                let (e, n) = math::tangent_basis(pc);
                let (mut sxx, mut sxy, mut syy, mut sxz, mut syz) = (0.0, 0.0, 0.0, 0.0, 0.0);
                for &j in self.mesh.neighbors(c) {
                    let d = math::sub(self.mesh.points[j as usize], pc);
                    let (x, y) = (math::dot(d, e), math::dot(d, n));
                    let z = b(j as usize) - b(c);
                    sxx += x * x;
                    sxy += x * y;
                    syy += y * y;
                    sxz += x * z;
                    syz += y * z;
                }
                let det = sxx * syy - sxy * sxy;
                if det.abs() < 1e-30 {
                    return [0.0; 3];
                }
                let gx = (sxz * syy - syz * sxy) / det;
                let gy = (syz * sxx - sxz * sxy) / det;
                let v = math::add(math::scale(e, gx), math::scale(n, gy));
                [v[0] as f32, v[1] as f32, v[2] as f32]
            })
            .collect();
        let _ = self.bathy_grad.set(g);
        self.bathy_grad.get().expect("just set")
    }

    /// Warm the lazy caches (relief, bathymetry gradients) before parallel rendering.
    pub fn warm_caches(&self) {
        let _ = (self.relief(), self.bathy_grad());
    }

    /// Smooth sea-floor depth for colouring water at `p` (m, negative), where the detailed
    /// surface is sea. Linear interpolation across the coarse mesh draws shelf contours
    /// as straight triangle-edge zigzags; instead the bathymetry is sampled through a
    /// broad domain warp (about 0.4 cell, on top of [`World::coast_warp`]) and
    /// interpolated quadratically from per-vertex gradients (continuous across triangle
    /// edges, curved contours), kept within the triangle's depth range, plus the sub-cell
    /// detail. Pure function of the world and `p`. Never above `-0.5` m, so the sea stays
    /// sea; the coastline itself is unchanged. `hint` speeds up the mesh lookup.
    pub fn sea_depth(&self, p: Vec3, hint: Option<u32>) -> (f32, u32) {
        let f = 1.1 / self.mesh.spacing;
        let q = math::scale(self.coast_warp(p), f);
        let q = math::normalize(noise::warp(
            self.detail_seed ^ 0x5E1F,
            q,
            0.4 * self.mesh.spacing * f,
            3,
        ));
        let (t, w, c) = self.mesh.locate(q, hint);
        let grad = self.bathy_grad();
        let relief = self.relief();
        let b = |k: usize| f64::from(self.elevation[k].min(0.0));
        let (mut v, mut r) = (0.0f64, 0.0f64);
        for i in 0..3 {
            let k = t[i] as usize;
            let g = grad[k];
            let d = math::sub(q, self.mesh.points[k]);
            let lin = f64::from(g[0]) * d[0] + f64::from(g[1]) * d[1] + f64::from(g[2]) * d[2];
            // Each vertex's planar estimate stays within its neighbourhood's depth range
            // (per vertex, so the blend stays continuous across triangle edges).
            let (lo, hi) = self
                .mesh
                .neighbors(k)
                .iter()
                .fold((b(k), b(k)), |(lo, hi), &j| {
                    (lo.min(b(j as usize)), hi.max(b(j as usize)))
                });
            v += w[i] * (b(k) + lin).clamp(lo, hi);
            r += w[i] * f64::from(relief[k]);
        }
        let base = v as f32;
        let e = base + self.detail_with_relief(p, r, base);
        (e.min(-0.5), c)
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
        self.detail_with_relief(p, f64::from(self.relief()[c]), base)
    }

    /// [`World::detail_at`] with the local relief (m) given by the caller.
    fn detail_with_relief(&self, p: Vec3, relief: f64, base: f32) -> f32 {
        let gk = 1.0 / self.config.planet.g_rel();
        let high = math::smoothstep(700.0 * gk, 3200.0 * gk, f64::from(base));
        let cell = math::pow(self.mesh.spacing * self.radius_km() / 60.0, 0.4);
        let amp = 30.0 + 0.3 * relief + HIGHLAND_DETAIL_M * gk * cell * high;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Quality;

    fn detail_spread(world: &World, base: f32) -> f64 {
        let values: Vec<f64> = (0..5000)
            .map(|index| math::from_lat_lon(f64::from(index % 97) - 48.0, f64::from(index) * 0.07))
            .map(|point| f64::from(world.detail_with_relief(point, 200.0, base)))
            .collect();
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let squares: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
        (squares / values.len() as f64).sqrt()
    }

    #[test]
    fn high_ground_keeps_relief_inside_its_cells() {
        let config = WorldConfig {
            quality: Quality::Draft,
            ..Default::default()
        };
        let world = crate::terrain::noise_world(&config);
        let low = detail_spread(&world, 600.0);
        let high = detail_spread(&world, 4500.0);
        assert!(low < 40.0, "{low:.0} m on low ground");
        assert!((150.0..400.0).contains(&high), "{high:.0} m on high ground");
    }
}
