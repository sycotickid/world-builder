//! Long timelines run an Earth-like supercontinent cycle with compact continents (SPEC §6.2
//! "Continental coherence"): over billions of years continents rift, drift and re-assemble,
//! but a supercontinent must not form too often or last too long, the dispersed continents
//! must not degrade into thin ribbons ("spaghettification"), and the continental area budget
//! holds.
//!
//! Earth's last three supercontinents, Nuna (≈ 1.6 Ga), Rodinia (≈ 0.95 Ga) and Pangaea
//! (≈ 0.32 Ga), assembled ≈ 600–650 Myr apart and stayed whole for ≈ 100–250 Myr (Nance,
//! Murphy & Santosh 2014; Mitchell et al. 2021); counting Nuna's long tenure, the continents
//! spent roughly a quarter to two fifths of the last 2 Gyr assembled. A supercontinent holds
//! about three quarters of the continental crust (Meert 2012).
//!
//! Compactness is the mean core and strip shares over several seeds at each checked time, because
//! one seed's late history is a single chaotic realization that small surface changes push either
//! way; no single world may exceed the top of Earth's strip range. Supercontinent spacing is
//! pooled over the same seeds for the same reason: one seed's 3 Gyr holds only a handful of
//! assemblies. Area, tenure and fatness checks follow one seed through every sample.

use std::thread;

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::tectonics::shape::{self, CycleSummary, ShapeMetrics, SupercontinentCycle};
use worldcore::tectonics::sim::SimParams;

#[test]
fn long_run_cycles_supercontinents_and_keeps_continents_compact() {
    let runs: Vec<SeedRun> = thread::scope(|scope| {
        let handles: Vec<_> = SEEDS
            .iter()
            .map(|&seed| scope.spawn(move || run_seed(seed)))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("seed run panicked"))
            .collect()
    });
    for run in &runs {
        for (time, metrics) in CHECKED_MYR.iter().zip(&run.checked) {
            eprintln!("{} t={time}: {metrics:?}", run.seed);
        }
    }

    for (index, time) in CHECKED_MYR.iter().enumerate() {
        let core_fracs: Vec<f64> = runs
            .iter()
            .map(|run| run.checked[index].core_frac)
            .collect();
        let mean = core_fracs.iter().sum::<f64>() / core_fracs.len() as f64;
        eprintln!("t={time}: core_frac {core_fracs:?} over {SEEDS:?}, mean {mean:.3}");
        assert!(
            mean > CORE_MIN,
            "continental cores eroded at {time} Myr: mean core_frac {mean:.3} over {SEEDS:?} ({core_fracs:?})"
        );
        let thin_fracs: Vec<f64> = runs
            .iter()
            .map(|run| run.checked[index].thin_frac)
            .collect();
        let mean_thin = thin_fracs.iter().sum::<f64>() / thin_fracs.len() as f64;
        eprintln!("t={time}: thin_frac {thin_fracs:?} over {SEEDS:?}, mean {mean_thin:.4}");
        assert!(
            mean_thin < THIN_MAX,
            "continents in thin strips at {time} Myr: mean thin_frac {mean_thin:.4} over {SEEDS:?} ({thin_fracs:?})"
        );
        let worst_thin = thin_fracs.iter().copied().fold(0.0, f64::max);
        assert!(
            worst_thin < THIN_WORLD_MAX,
            "a world in thin strips at {time} Myr: thin_frac {worst_thin:.4} over {SEEDS:?} ({thin_fracs:?})"
        );
    }

    let spacings: Vec<f64> = runs.iter().flat_map(|run| run.cycle.spacings()).collect();
    let mean_spacing = spacings.iter().sum::<f64>() / spacings.len().max(1) as f64;
    let close_share = spacings
        .iter()
        .filter(|&&spacing| spacing < CLOSE_SPACING_MYR)
        .count() as f64
        / spacings.len().max(1) as f64;
    eprintln!(
        "spacings {spacings:?} over {SEEDS:?}: mean {mean_spacing:.0} Myr, share closer than {CLOSE_SPACING_MYR} Myr {close_share:.2}"
    );
    assert!(
        spacings.len() >= SPACINGS_MIN,
        "too few supercontinent cycles over {SEEDS:?}: spacings {spacings:?}"
    );
    assert!(
        (MEAN_SPACING_MYR[0]..=MEAN_SPACING_MYR[1]).contains(&mean_spacing),
        "supercontinent spacing {mean_spacing:.0} Myr outside {MEAN_SPACING_MYR:?} over {SEEDS:?}: {spacings:?}"
    );
    assert!(
        close_share <= CLOSE_SHARE_MAX,
        "supercontinents re-assemble too often: {close_share:.2} of spacings under {CLOSE_SPACING_MYR} Myr over {SEEDS:?}: {spacings:?}"
    );

    let cycle_run = runs
        .iter()
        .find(|run| run.seed == CYCLE_SEED)
        .expect("the cycle seed runs");
    for (time, metrics) in CHECKED_MYR.iter().zip(&cycle_run.checked) {
        assert!(
            (metrics.cont_frac - cycle_run.initial.cont_frac).abs() < 0.02,
            "continental area drifted by {time} Myr: {} → {}",
            cycle_run.initial.cont_frac,
            metrics.cont_frac
        );
    }
    let summary = &cycle_run.cycle;
    eprintln!("{summary:?}");
    assert!(
        summary.assembled_share < ASSEMBLED_SHARE_MAX,
        "supercontinent assembled too long: {summary:?}"
    );
    assert!(
        summary
            .tenures
            .iter()
            .all(|&tenure| tenure <= TENURE_MAX_MYR),
        "a supercontinent never broke up: {summary:?}"
    );
    assert!(
        summary.dispersed_fatness_mean > DISPERSED_FATNESS_MEAN_MIN
            && summary.dispersed_fatness_min > DISPERSED_FATNESS_MIN,
        "dispersed continents elongated: {summary:?}"
    );
}

struct SeedRun {
    seed: &'static str,
    initial: ShapeMetrics,
    checked: Vec<ShapeMetrics>,
    cycle: CycleSummary,
}

fn run_seed(seed: &'static str) -> SeedRun {
    let mut config = WorldConfig {
        seed: seed.into(),
        ..Default::default()
    };
    config.timeline.duration_myr = DURATION_MYR;
    let history = History::new(&config);
    let params = SimParams::from_config(&config);
    let key = history.branches[0].key;
    let mut state = history.branches[0].head.clone();
    let initial = shape::shape_metrics(&history.mesh, &state.crust);
    let mut checked = Vec::new();
    let mut cycle = SupercontinentCycle::default();
    let mut time = 0.0;
    while time <= DURATION_MYR + 1e-9 {
        while state.time_myr + 1e-9 < time {
            state.step(&history.mesh, &params, key);
        }
        let is_checked = CHECKED_MYR
            .iter()
            .any(|&checked_time| (time - checked_time).abs() < 1e-9);
        let metrics = shape::shape_metrics(&history.mesh, &state.crust);
        cycle.record(state.time_myr, SAMPLE_MYR, &metrics);
        if is_checked {
            checked.push(metrics);
        }
        time += SAMPLE_MYR;
    }
    SeedRun {
        seed,
        initial,
        checked,
        cycle: cycle.summary(),
    }
}

const SEEDS: [&str; 4] = ["terraforge", "alpha", "kepler", "beta"];
const CYCLE_SEED: &str = "terraforge";
const CHECKED_MYR: [f64; 3] = [1000.0, 2000.0, 3000.0];
const DURATION_MYR: f64 = 3000.0;
const SAMPLE_MYR: f64 = 10.0;
const CORE_MIN: f64 = 0.70;
const THIN_MAX: f64 = 0.042;
// ETOPO1 on the same Draft mesh scores 0.04–0.05 for contours from −200 to −2000 m; no single
// world may be stringier than the top of Earth's range.
const THIN_WORLD_MAX: f64 = 0.05;
// Earth: ≈ 0.25–0.4 of the last 2 Gyr; one seed's 3 Gyr may run longer, but not most of it.
const ASSEMBLED_SHARE_MAX: f64 = 0.45;
// Earth's supercontinents since Kenorland/Superia (≈ 2.6 Ga): Nuna ≈ 1.75 Ga, Rodinia ≈ 1.0 Ga,
// Pannotia ≈ 0.6 Ga (contested, partial) and Pangaea ≈ 0.33 Ga, so successive assemblies came
// ≈ 850, 750, 400 and 270 Myr apart: a mean of ≈ 570 Myr with Pannotia, ≈ 760 Myr without,
// and none closer than ≈ 250 Myr. The pooled mean spacing must fall within Earth's range
// widened by about two standard errors of a mean over ≈ 10 spacings, at most a fifth of the
// re-assemblies may come within 200 Myr, and the four seeds together must complete at least
// four cycles (Earth would complete 12–16 in four 3 Gyr runs).
const MEAN_SPACING_MYR: [f64; 2] = [400.0, 900.0];
const CLOSE_SPACING_MYR: f64 = 200.0;
const CLOSE_SHARE_MAX: f64 = 0.2;
const SPACINGS_MIN: usize = 4;
// Nuna, the longest-lived, held together ≈ 300–500 Myr (1.6–1.3 Ga at most).
const TENURE_MAX_MYR: f64 = 600.0;
// Before the coherence fixes (engine 0.13) continents turned into ribbons and arms at
// fatness ≈ 0.33; compact dispersed continents average ≈ 0.5–0.65.
const DISPERSED_FATNESS_MEAN_MIN: f64 = 0.45;
const DISPERSED_FATNESS_MIN: f64 = 0.30;
