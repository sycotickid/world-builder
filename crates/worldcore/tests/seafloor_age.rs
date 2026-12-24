//! Old ocean floor sinks before it grows much older than any on Earth. The oldest percentile of
//! Earth's floor is ≈ 150–180 Myr old and its mean age is 64 Myr (Müller et al. 2008). One
//! world's oldest floor is a chance of which basin closes last, so the bounds hold for the mean
//! of eight seeds over the time after the starting map is recycled. The upper bound lies above
//! Earth's range because the start rate of trenches also has to keep the continents' cores.

use std::thread;

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::tectonics::is_cont;
use worldcore::tectonics::sim::SimParams;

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
const SAMPLED_MYR: std::ops::RangeInclusive<u32> = 400..=1000;
const SAMPLE_EVERY_MYR: usize = 50;
const OLDEST_PERCENTILE_MYR: std::ops::RangeInclusive<f64> = 150.0..=245.0;
const MEAN_AGE_MIN_MYR: f64 = 50.0;

#[test]
fn old_ocean_floor_sinks_at_earths_age_without_recycling_the_young() {
    let ages: Vec<(f64, f64)> = thread::scope(|scope| {
        let runs: Vec<_> = SEEDS
            .iter()
            .map(|&seed| scope.spawn(move || seafloor_ages(seed)))
            .collect();
        runs.into_iter()
            .map(|run| run.join().expect("seed run panicked"))
            .collect()
    });
    let count = ages.len() as f64;
    let mean_age = ages.iter().map(|age| age.0).sum::<f64>() / count;
    let oldest = ages.iter().map(|age| age.1).sum::<f64>() / count;
    eprintln!("mean age {mean_age:.1}, 99th percentile {oldest:.1} Myr: {ages:?}");
    assert!(
        OLDEST_PERCENTILE_MYR.contains(&oldest),
        "99th-percentile seafloor age {oldest:.0} Myr over {SEEDS:?}"
    );
    assert!(
        mean_age > MEAN_AGE_MIN_MYR,
        "mean seafloor age {mean_age:.0} Myr over {SEEDS:?}"
    );
}

/// Mean and 99th-percentile age of the ocean floor, averaged over the sampled times.
fn seafloor_ages(seed: &str) -> (f64, f64) {
    let mut config = WorldConfig {
        seed: seed.into(),
        ..Default::default()
    };
    config.timeline.duration_myr = f64::from(*SAMPLED_MYR.end());
    let history = History::new(&config);
    let mesh = &history.mesh;
    let params = SimParams::from_config(&config);
    let key = history.branches[0].key;
    let mut state = history.branches[0].head.clone();
    let (mut mean_sum, mut oldest_sum, mut samples) = (0.0, 0.0, 0.0);
    for time in SAMPLED_MYR.step_by(SAMPLE_EVERY_MYR) {
        while state.time_myr + 1e-9 < f64::from(time) {
            state.step(mesh, &params, key);
        }
        let mut floor: Vec<(f64, f64)> = (0..mesh.len())
            .filter(|&c| !is_cont(state.crust[c]))
            .map(|c| (f64::from(state.age[c]), mesh.area[c]))
            .collect();
        floor.sort_by(|a, b| b.0.total_cmp(&a.0));
        let area: f64 = floor.iter().map(|cell| cell.1).sum();
        mean_sum += floor.iter().map(|cell| cell.0 * cell.1).sum::<f64>() / area;
        let mut older = 0.0;
        oldest_sum += floor
            .iter()
            .find(|cell| {
                older += cell.1;
                older >= 0.01 * area
            })
            .map_or(0.0, |cell| cell.0);
        samples += 1.0;
    }
    (mean_sum / samples, oldest_sum / samples)
}
