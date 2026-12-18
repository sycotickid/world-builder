//! `World::relief()` must not deadlock when first called from inside rayon jobs
//! (tile rendering does exactly that).
use rayon::prelude::*;
use worldcore::config::{Quality, WorldConfig};

#[test]
fn relief_first_use_inside_parallel_jobs() {
    let cfg = WorldConfig {
        seed: "relief".into(),
        quality: Quality::Draft,
        ..Default::default()
    };
    for _ in 0..4 {
        let w = worldcore::terrain::noise_world(&cfg);
        let sums: Vec<f32> = (0..256)
            .into_par_iter()
            .map(|i| w.relief()[i * 7])
            .collect();
        assert_eq!(sums.len(), 256);
    }
}
