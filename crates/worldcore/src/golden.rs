//! Per-stage fingerprints for the golden determinism test, plus the "most complete world"
//! builder used by preview examples. Each milestone adds its stages here so the
//! cross-platform CI check covers the whole pipeline.

use crate::config::WorldConfig;
use crate::hashing::Fingerprint;
use crate::history::History;
use crate::progress::Ctx;

pub fn stages(cfg: &WorldConfig) -> Vec<(&'static str, String)> {
    let mut v = Vec::new();
    let mut h = History::new(cfg);
    h.run(0, 40.0, &Ctx::silent()).expect("not cancelled");
    let st = &h.branches[0].head;
    let mut f = Fingerprint::default();
    f.f32s(&st.thick).f32s(&st.age).bytes(&st.crust);
    for p in &st.plate {
        f.bytes(&p.to_le_bytes());
    }
    v.push(("tectonics-40myr", f.hex()));
    let world = h.finish_terrain(0, 40.0, cfg);
    let mut f = Fingerprint::default();
    f.f32s(&world.elevation);
    v.push(("terrain", f.hex()));
    v
}

/// Hook for the bench example to time later pipeline stages.
pub fn bench(cfg: &WorldConfig) {
    let t = std::time::Instant::now();
    let mut h = History::new(cfg);
    h.run(0, cfg.timeline.duration_myr, &Ctx::silent()).expect("not cancelled");
    println!("history {} Myr: {:.2?}", cfg.timeline.duration_myr, t.elapsed());
    let t = std::time::Instant::now();
    let _ = h.finish_terrain(0, cfg.timeline.duration_myr, cfg);
    println!("finish terrain: {:.2?}", t.elapsed());
}

/// The most complete world the pipeline can currently build (used by the preview example).
pub fn preview_world(cfg: &WorldConfig) -> crate::world::World {
    let mut h = History::new(cfg);
    h.run(0, cfg.timeline.duration_myr, &Ctx::silent()).expect("not cancelled");
    h.finish_terrain(0, cfg.timeline.duration_myr, cfg)
}
