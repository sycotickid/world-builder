//! Additional per-stage fingerprints for the golden determinism test. Each milestone adds
//! its stages here so the cross-platform CI check covers the whole pipeline.

use crate::config::WorldConfig;

pub fn stages(_cfg: &WorldConfig) -> Vec<(&'static str, String)> {
    Vec::new()
}

/// Hook for the bench example to time later pipeline stages.
pub fn bench(_cfg: &WorldConfig) {}

/// The most complete world the pipeline can currently build (used by the preview example).
pub fn preview_world(cfg: &WorldConfig) -> crate::world::World {
    crate::terrain::noise_world(cfg)
}
