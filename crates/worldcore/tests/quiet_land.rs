//! Quiet land keeps its height (SPEC §6.8b): ground without orogeny, arc, rift, eruption or plate
//! boundary for 50 Myr rises and sinks against the sea no faster than on Earth. This
//! measures height only, not how steady coastlines are.
//!
//! The limit comes from published rates, scaled to 50 Myr: mantle topography ≈ 125 m (passive
//! margins sank up to 350 m in 140 Myr, Müller et al. 2018), sea level ≈ 105 m (170 m in 80 Myr,
//! Müller et al. 2008) and denudation after rebound ≈ 30 m. Their root sum of squares is 166 m; a
//! normal distribution of that width has a mean absolute change of 0.8 × 166 ≈ 135 m.
//! `docs/research/r09-dynamic-topography.md` §11 records how far these sources were checked.

use std::thread;

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::mesh::SphereMesh;
use worldcore::rng::Key;
use worldcore::tectonics::is_cont;
use worldcore::tectonics::sim::{SimParams, SimState, StepStage};

const SEEDS: [&str; 8] = [
    "terraforge",
    "alpha",
    "kepler",
    "beta",
    "gamma",
    "delta",
    "omega",
    "zeta",
];
const START_MYR: f64 = 200.0;
const END_MYR: f64 = 400.0;
const WINDOW_MYR: f64 = 50.0;
const MEAN_CHANGE_MAX_M: f64 = 135.0;

#[test]
fn quiet_land_rises_and_sinks_no_faster_than_on_earth() {
    let means: Vec<f64> = thread::scope(|scope| {
        let handles: Vec<_> = SEEDS
            .iter()
            .map(|&seed| scope.spawn(move || mean_change(seed)))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("seed run panicked"))
            .collect()
    });
    let mean = means.iter().sum::<f64>() / means.len() as f64;
    eprintln!("quiet land changes height by {mean:.0} m per {WINDOW_MYR} Myr: {means:.0?}");
    assert!(
        mean <= MEAN_CHANGE_MAX_M,
        "quiet land changes height by {mean:.0} m per {WINDOW_MYR} Myr, more than {MEAN_CHANGE_MAX_M} m: {means:.0?} over {SEEDS:?}"
    );
}

/// Area-weighted mean absolute height change (m, against the sea) of quiet land per window.
fn mean_change(seed: &str) -> f64 {
    let mut cfg = WorldConfig {
        seed: seed.into(),
        ..Default::default()
    };
    cfg.timeline.duration_myr = END_MYR;
    let history = History::new(&cfg);
    let mesh = &history.mesh;
    let params = SimParams::from_config(&cfg);
    let key = history.branches[0].key;
    let mut state = history.branches[0].head.clone();
    while state.time_myr < START_MYR - 1e-9 {
        state.step(mesh, &params, key);
    }
    let (mut change, mut area) = (0.0, 0.0);
    while state.time_myr + WINDOW_MYR <= END_MYR + 1e-9 {
        let before: Vec<f32> = state.surf.iter().map(|&z| z - state.sea_level).collect();
        let origin = follow_parcels(&mut state, mesh, &params, key);
        for (cell, &from) in origin.iter().enumerate() {
            let from = from as usize;
            let quiet = f64::from(state.stable_myr[cell]) >= WINDOW_MYR;
            if quiet && is_cont(state.crust[cell]) && before[from] > 0.0 {
                let after = state.surf[cell] - state.sea_level;
                change += f64::from((after - before[from]).abs()) * mesh.area[cell];
                area += mesh.area[cell];
            }
        }
    }
    assert!(area > 0.0, "{seed} has no quiet land");
    change / area
}

/// Runs one window and returns the cell where each cell's parcel stood at its start.
fn follow_parcels(
    state: &mut SimState,
    mesh: &SphereMesh,
    params: &SimParams,
    key: Key,
) -> Vec<u32> {
    let end = state.time_myr + WINDOW_MYR;
    let mut origin: Vec<u32> = (0..mesh.len() as u32).collect();
    // Origin of each parcel of the reference crust, which the simulator copies cells from.
    let mut reference = origin.clone();
    for (cell, &source) in state.src.iter().enumerate() {
        if let Some(slot) = reference.get_mut(source as usize) {
            *slot = cell as u32;
        }
    }
    while state.time_myr < end - 1e-9 {
        state.step_observed(mesh, params, key, |stage, now| {
            if stage == StepStage::Surface {
                for (slot, &source) in origin.iter_mut().zip(&now.src) {
                    if let Some(&from) = reference.get(source as usize) {
                        *slot = from;
                    }
                }
            }
        });
        if state.since_resample_myr == 0.0 {
            reference.copy_from_slice(&origin);
        }
    }
    origin
}
