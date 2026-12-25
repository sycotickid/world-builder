//! Supercontinent cadence over long timelines.
//! `cargo run -p terraforge-worldcore --release --example supercontinent_cycle -- [seeds,...] [myr] [every]`
//! Samples the continental crust every `every` Myr and prints, per seed, the assembly episodes
//! (largest connected landmass holding at least three quarters of the continental crust), the
//! spacing between assemblies, the share of time assembled and the fatness while dispersed.

use std::time::Instant;

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::tectonics::shape::{self, SupercontinentCycle};
use worldcore::tectonics::sim::{MANTLE_FLOW_CM_PER_YR, SimParams};

fn main() {
    let mut arguments = std::env::args().skip(1);
    let seeds: Vec<String> = arguments
        .next()
        .unwrap_or_else(|| "terraforge,alpha,kepler,beta,gamma,delta,omega,zeta".into())
        .split(',')
        .map(str::to_owned)
        .collect();
    let duration: f64 = arguments
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3000.0);
    let every: f64 = arguments
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(10.0);
    let verbose = std::env::var("CYCLE_TRACE").is_ok();
    let mut summaries = Vec::new();
    for seed in &seeds {
        let started = Instant::now();
        let mut config = WorldConfig {
            seed: seed.clone(),
            ..Default::default()
        };
        config.timeline.duration_myr = duration;
        let history = History::new(&config);
        let params = SimParams::from_config(&config);
        let key = history.branches[0].key;
        let mut state = history.branches[0].head.clone();
        let mut cycle = SupercontinentCycle::default();
        let mut time = 0.0;
        while time <= duration + 1e-9 {
            while state.time_myr + 1e-9 < time {
                state.step(&history.mesh, &params, key);
            }
            let metrics = shape::shape_metrics(&history.mesh, &state.crust);
            cycle.record(state.time_myr, every, &metrics);
            if verbose {
                let girdle = state.landmass_girdle(&history.mesh, params.radius_km);
                let big = (0..girdle.area.len())
                    .max_by(|a, b| girdle.area[*a].total_cmp(&girdle.area[*b]))
                    .unwrap_or(0);
                let largest = girdle.share.get(big).copied().unwrap_or(0.0);
                let mesh = &history.mesh;
                let (mut flow_sum, mut cont_area) = (0.0, 0.0);
                for c in 0..mesh.len() {
                    if worldcore::tectonics::is_cont(state.crust[c]) {
                        flow_sum +=
                            worldcore::math::len(state.slabs.flow(mesh.points[c])) * mesh.area[c];
                        cont_area += mesh.area[c];
                    }
                }
                print!(
                    "dipole {:.2} flow {:.2} cm/yr | ",
                    worldcore::math::len(state.slabs.dipole) / state.slabs.mass.max(1e-12),
                    MANTLE_FLOW_CM_PER_YR * params.mantle_heat * flow_sum / cont_area.max(1e-12)
                );
                println!(
                    "{seed} t {:>5.0} big {:.2} major {} fat {:.3} plates {} girdle {:.2} upwelling {:.2}",
                    state.time_myr,
                    metrics.largest_share,
                    metrics.major,
                    metrics.fatness,
                    state.alive_plates(),
                    largest,
                    state.upwelling
                );
            }
            time += every;
        }
        let summary = cycle.summary();
        println!(
            "{seed}: assemblies {} at {:?} tenures {:?} min spacing {:.0} assembled {:.3} dispersed fatness min {:.3} mean {:.3} ({:.0} s)",
            summary.assemblies,
            summary.starts,
            summary.tenures,
            summary.min_spacing,
            summary.assembled_share,
            summary.dispersed_fatness_min,
            summary.dispersed_fatness_mean,
            started.elapsed().as_secs_f64()
        );
        summaries.push(summary);
    }
    let count = summaries.len() as f64;
    let assemblies: usize = summaries.iter().map(|summary| summary.assemblies).sum();
    let tenures: Vec<f64> = summaries
        .iter()
        .flat_map(|summary| summary.tenures.iter().copied())
        .collect();
    let spacings: Vec<f64> = summaries
        .iter()
        .flat_map(|summary| summary.spacings())
        .collect();
    let mean = |values: &[f64]| {
        if values.is_empty() {
            f64::NAN
        } else {
            values.iter().sum::<f64>() / values.len() as f64
        }
    };
    println!(
        "all: assemblies {assemblies} ({:.2} per Gyr per seed), mean tenure {:.0} Myr, mean spacing {:.0} Myr, min spacing {:.0}, assembled share {:.3}, dispersed fatness min {:.3}",
        assemblies as f64 / count / (duration / 1000.0),
        mean(&tenures),
        mean(&spacings),
        spacings.iter().copied().fold(f64::INFINITY, f64::min),
        summaries
            .iter()
            .map(|summary| summary.assembled_share)
            .sum::<f64>()
            / count,
        summaries
            .iter()
            .map(|summary| summary.dispersed_fatness_min)
            .fold(f64::INFINITY, f64::min)
    );
}
