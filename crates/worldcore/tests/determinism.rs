//! Determinism contract checks beyond the per-stage golden hashes (SPEC §4.6, audit H4):
//!
//! - a long timeline (Draft, 200 Myr) with a fork and a resume from a checkpoint,
//! - the pipeline gives the same output on 1 thread and on N threads,
//! - `pipeline::run_from` on a finished world equals a fresh generation (audit C1).

use worldcore::config::{Quality, WorldConfig};
use worldcore::hashing::Fingerprint;
use worldcore::history::History;
use worldcore::pipeline::{self, Stage};
use worldcore::progress::Ctx;
use worldcore::tectonics::sim::SimState;
use worldcore::world::World;

fn draft(seed: &str) -> WorldConfig {
    WorldConfig {
        seed: seed.into(),
        quality: Quality::Draft,
        ..Default::default()
    }
}

fn state_hash(st: &SimState) -> String {
    let mut f = Fingerprint::default();
    f.f32s(&st.thick).f32s(&st.age).bytes(&st.crust);
    for p in &st.plate {
        f.bytes(&p.to_le_bytes());
    }
    f.hex()
}

/// Fingerprint of every Phase F output a rerun can touch.
fn world_hashes(w: &World) -> Vec<(&'static str, String)> {
    let mut v = Vec::new();
    let mut f = Fingerprint::default();
    f.f32s(&w.elevation);
    v.push(("elevation", f.hex()));
    if let Some(c) = &w.climate {
        let mut f = Fingerprint::default();
        for (t, p) in c.temp.iter().zip(&c.precip) {
            f.f32s(t).f32s(p);
        }
        for m in &c.wind {
            for u in m {
                f.f32s(u);
            }
        }
        v.push(("climate", f.hex()));
    }
    if let Some(h) = &w.hydro {
        let mut f = Fingerprint::default();
        f.f32s(&h.discharge)
            .bytes(&h.order)
            .u32s(&h.flow_to)
            .u32s(&h.lake)
            .f32s(&h.sediment);
        v.push(("hydro", f.hex()));
    }
    if let Some(e) = &w.epoch {
        let mut f = Fingerprint::default();
        f.f32s(&e.ice).f32s(&e.aridity);
        v.push(("epoch", f.hex()));
    }
    if let Some(lf) = &w.landforms {
        let mut f = Fingerprint::default();
        for l in &lf.features {
            f.bytes(l.kind.id().as_bytes());
            f.u32s(&l.cells);
        }
        v.push(("landforms", f.hex()));
    }
    if let Some(l) = &w.life {
        let mut f = Fingerprint::default();
        f.bytes(&l.biome).bytes(&l.koppen).f32s(&l.npp);
        v.push(("biomes", f.hex()));
    }
    if let Some(p) = &w.people {
        let mut f = Fingerprint::default();
        f.f32s(&p.density);
        v.push(("population", f.hex()));
    }
    v
}

#[test]
fn long_history_fork_and_resume() {
    let cfg = draft("kepler");
    let mut h = History::new(&cfg);
    h.run(0, 200.0, &Ctx::silent()).expect("not cancelled");
    let end = state_hash(&h.branches[0].head);

    // Resuming from a checkpoint (re-simulating to a time between checkpoints) matches the
    // continuous run to that time.
    let mut fresh = History::new(&cfg);
    fresh.run(0, 137.0, &Ctx::silent()).expect("not cancelled");
    assert_eq!(
        state_hash(&h.state_at(0, 137.0)),
        state_hash(&fresh.branches[0].head),
        "state_at(137) from checkpoints differs from a continuous run to 137 Myr"
    );

    // A fork is a pure function of (parent, time, config): two histories fork identically,
    // and forking does not disturb the parent branch.
    let fork_hash = |h: &mut History| {
        let id = h.fork(0, 100.0, cfg.clone(), "f".into());
        h.run(id, 200.0, &Ctx::silent()).expect("not cancelled");
        state_hash(&h.branch(id).expect("fork").head)
    };
    let a = fork_hash(&mut h);
    let mut h2 = History::new(&cfg);
    h2.run(0, 200.0, &Ctx::silent()).expect("not cancelled");
    let b = fork_hash(&mut h2);
    assert_eq!(a, b, "fork is not deterministic");
    assert_eq!(
        state_hash(&h.branches[0].head),
        end,
        "fork changed its parent"
    );

    // A long timeline must still finish into a valid world (catches late-history NaNs).
    let w = h.finish_terrain(0, 200.0, &cfg);
    assert!(w.elevation.iter().all(|e| e.is_finite()));
}

#[test]
fn thread_count_independent() {
    let cfg = draft("aurora-7");
    let run = |threads: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("pool")
            .install(|| worldcore::golden::stages(&cfg))
    };
    let one = run(1);
    let many = run(6);
    assert_eq!(one, many, "output depends on the rayon thread count");
}

#[test]
fn rerun_from_equals_fresh_generation() {
    let cfg = draft("terraforge");
    let mut h = History::new(&cfg);
    h.run(0, 40.0, &Ctx::silent()).expect("not cancelled");
    let mut fresh = h.finish_terrain(0, 40.0, &cfg);
    pipeline::finish(&mut fresh, &Ctx::silent()).expect("not cancelled");
    let expect = world_hashes(&fresh);
    for stage in [
        Stage::Climate,
        Stage::Hydrology,
        Stage::Epoch,
        Stage::Landforms,
        Stage::Biomes,
        Stage::Population,
    ] {
        let mut w = fresh.clone();
        pipeline::run_from(&mut w, stage, &Ctx::silent()).expect("not cancelled");
        assert_eq!(
            world_hashes(&w),
            expect,
            "rerun from {} differs from a fresh generation",
            stage.name()
        );
        // Twice in a row must not compound either.
        pipeline::run_from(&mut w, stage, &Ctx::silent()).expect("not cancelled");
        assert_eq!(
            world_hashes(&w),
            expect,
            "second rerun from {}",
            stage.name()
        );
    }
}

#[test]
fn config_with_zero_gravity_stays_finite() {
    let mut cfg = draft("0");
    cfg.planet.gravity_override = Some(0.0);
    cfg.planet.density_gcm3 = 0.0;
    let mut h = History::new(&cfg);
    h.run(0, 10.0, &Ctx::silent()).expect("not cancelled");
    let w = h.finish_terrain(0, 10.0, &cfg);
    assert!(w.elevation.iter().all(|e| e.is_finite()));
}
