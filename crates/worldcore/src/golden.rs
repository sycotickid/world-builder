//! Per-stage fingerprints for the golden determinism test, plus the "most complete world"
//! builder used by preview examples. Each milestone adds its stages here so the
//! cross-platform CI check covers the whole pipeline.

use crate::config::WorldConfig;
use crate::hashing::Fingerprint;
use crate::history::History;
use crate::progress::Ctx;
use crate::render::{Layer, render_tile};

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
    let mut world = world;
    crate::pipeline::finish(&mut world, &Ctx::silent()).expect("not cancelled");
    let mut f = Fingerprint::default();
    f.f32s(&world.elevation);
    if let Some(h) = &world.hydro {
        f.f32s(&h.discharge).bytes(&h.order);
    }
    v.push(("hydrology", f.hex()));
    if let Some(c) = &world.climate {
        let mut f = Fingerprint::default();
        for (t, p) in c.temp.iter().zip(&c.precip) {
            f.f32s(t).f32s(p);
        }
        v.push(("climate", f.hex()));
    }
    if let Some(e) = &world.epoch {
        let mut f = Fingerprint::default();
        f.f32s(&e.ice).f32s(&e.aridity);
        v.push(("epoch", f.hex()));
    }
    if let Some(lf) = &world.landforms {
        let mut f = Fingerprint::default();
        f.f32s(&world.elevation);
        for l in &lf.features {
            f.bytes(l.kind.id().as_bytes());
            for c in &l.cells {
                f.bytes(&c.to_le_bytes());
            }
        }
        v.push(("landforms", f.hex()));
    }
    if let Some(l) = &world.life {
        let mut f = Fingerprint::default();
        f.bytes(&l.biome).bytes(&l.koppen).f32s(&l.npp);
        v.push(("biomes", f.hex()));
    }
    if let Some(p) = &world.people {
        let mut f = Fingerprint::default();
        f.f32s(&p.density);
        for r in &p.region {
            f.bytes(&r.to_le_bytes());
        }
        v.push(("population", f.hex()));
    }
    let tiles = |layers: &[Layer]| {
        let mut f = Fingerprint::default();
        for &layer in layers {
            for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                f.bytes(&render_tile(&world, layer, 1, x, y, 256));
            }
        }
        f.hex()
    };
    v.push(("satellite-tiles", tiles(&[Layer::Satellite])));
    v.push(("class-tiles", tiles(&[Layer::Biome, Layer::Koppen])));
    v
}

/// Hook for the bench example to time later pipeline stages. Native only: `Instant` panics
/// on wasm32-unknown-unknown (audit L14).
#[cfg(not(target_arch = "wasm32"))]
pub fn bench(cfg: &WorldConfig) {
    let t = std::time::Instant::now();
    let mut h = History::new(cfg);
    h.run(0, cfg.timeline.duration_myr, &Ctx::silent())
        .expect("not cancelled");
    println!(
        "history {} Myr: {:.2?}",
        cfg.timeline.duration_myr,
        t.elapsed()
    );
    let t = std::time::Instant::now();
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, cfg);
    println!("finish terrain: {:.2?}", t.elapsed());
    let report = |stage: &str, f: f64| {
        if f >= 1.0 {
            println!("  {stage} done");
        }
    };
    let never = std::sync::atomic::AtomicBool::new(false);
    let t = std::time::Instant::now();
    crate::pipeline::finish(&mut w, &Ctx::new(&report, &never)).expect("not cancelled");
    println!("phase F stages: {:.2?}", t.elapsed());
}

/// The most complete world the pipeline can currently build (used by the preview example).
pub fn preview_world(cfg: &WorldConfig) -> crate::world::World {
    let mut h = History::new(cfg);
    h.run(0, cfg.timeline.duration_myr, &Ctx::silent())
        .expect("not cancelled");
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, cfg);
    crate::pipeline::finish(&mut w, &Ctx::silent()).expect("not cancelled");
    w
}
