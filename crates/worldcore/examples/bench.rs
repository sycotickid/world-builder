//! Rough stage timings: `cargo run -p terraforge-worldcore --release --example bench [quality]`.

use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};

fn main() {
    let q = match std::env::args().nth(1).as_deref() {
        Some("draft") => Quality::Draft,
        Some("high") => Quality::High,
        Some("ultra") => Quality::Ultra,
        _ => Quality::Standard,
    };
    let cfg = WorldConfig {
        quality: q,
        ..Default::default()
    };
    let t = Instant::now();
    let mesh = worldcore::terrain::build_mesh(&cfg);
    println!("mesh {:?}: {} cells in {:.2?}", q, mesh.len(), t.elapsed());
    let t = Instant::now();
    let e = worldcore::terrain::noise_elevation(&cfg, &mesh);
    println!("noise elevation: {:.2?} ({} values)", t.elapsed(), e.len());
    worldcore::golden::bench(&cfg);
}
