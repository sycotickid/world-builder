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
//! about three quarters of the continental crust (Meert 2012). Here it counts as assembled while
//! that much is one body and closely gathered (`shape::GatheringCycle`), so continents strung
//! together by narrow necks do not count.
//!
//! Compactness is the mean core and strip shares over eight seeds at each checked time, because
//! one seed's late history is a single chaotic realization that small surface changes push either
//! way; every world must also stay above a core floor, below Earth's top strip share and within
//! its area budget. The supercontinent cadence is the assembly rate over the same eight seeds, so
//! worlds that never re-assemble count. Tenure and fatness checks follow one seed through every
//! sample.

use std::thread;

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::tectonics::shape::{
    self, CycleSummary, GatheringCycle, ShapeMetrics, SupercontinentCycle,
};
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
        let worst_core = core_fracs.iter().copied().fold(1.0, f64::min);
        assert!(
            worst_core >= CORE_WORLD_MIN,
            "a world's continental cores eroded at {time} Myr: core_frac {worst_core:.3} over {SEEDS:?} ({core_fracs:?})"
        );
        for run in &runs {
            let drift = run.checked[index].cont_frac - run.initial.cont_frac;
            assert!(
                drift.abs() < AREA_DRIFT_MAX,
                "continental area of {} drifted by {drift:+.4} by {time} Myr",
                run.seed
            );
        }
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

    let assemblies: usize = runs
        .iter()
        .map(|run| {
            run.cycle
                .starts
                .iter()
                .filter(|&&start| start > 0.0)
                .count()
        })
        .sum();
    let seed_gyr = runs.len() as f64 * DURATION_MYR / 1000.0;
    let rate = assemblies as f64 / seed_gyr;
    let spacings: Vec<f64> = runs.iter().flat_map(|run| run.cycle.spacings()).collect();
    let close_share = spacings
        .iter()
        .filter(|&&spacing| spacing < CLOSE_SPACING_MYR)
        .count() as f64
        / spacings.len().max(1) as f64;
    eprintln!(
        "{assemblies} assemblies over {SEEDS:?}: {rate:.2} per Gyr per seed; spacings {spacings:?}, share closer than {CLOSE_SPACING_MYR} Myr {close_share:.2}"
    );
    assert!(
        (ASSEMBLIES_PER_GYR[0]..=ASSEMBLIES_PER_GYR[1]).contains(&rate),
        "supercontinents assemble {rate:.2} times per Gyr per seed, outside {ASSEMBLIES_PER_GYR:?}, over {SEEDS:?}"
    );
    assert!(
        spacings.len() >= SPACINGS_MIN,
        "too few supercontinent cycles over {SEEDS:?}: spacings {spacings:?}"
    );
    assert!(
        close_share <= CLOSE_SHARE_MAX,
        "supercontinents re-assemble too often: {close_share:.2} of spacings under {CLOSE_SPACING_MYR} Myr over {SEEDS:?}: {spacings:?}"
    );

    let cycle_run = runs
        .iter()
        .find(|run| run.seed == CYCLE_SEED)
        .expect("the cycle seed runs");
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
    let mut gatherings = GatheringCycle::default();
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
        gatherings.record(
            state.time_myr,
            SAMPLE_MYR,
            &shape::gathering(&history.mesh, &state.crust),
        );
        if is_checked {
            checked.push(metrics);
        }
        time += SAMPLE_MYR;
    }
    let episodes = gatherings.episodes();
    let starts: Vec<f64> = episodes.iter().map(|episode| episode.0).collect();
    let tenures: Vec<f64> = episodes
        .iter()
        .map(|episode| episode.1 - episode.0)
        .collect();
    let min_spacing = starts
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .fold(f64::INFINITY, f64::min);
    SeedRun {
        seed,
        initial,
        checked,
        cycle: CycleSummary {
            assemblies: episodes.len(),
            assembled_share: tenures.iter().sum::<f64>() / DURATION_MYR,
            starts,
            tenures,
            min_spacing,
            ..cycle.summary()
        },
    }
}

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
const CYCLE_SEED: &str = "terraforge";
const CHECKED_MYR: [f64; 3] = [1000.0, 2000.0, 3000.0];
const DURATION_MYR: f64 = 3000.0;
const SAMPLE_MYR: f64 = 10.0;
const CORE_MIN: f64 = 0.70;
// Earth's continental crust on the same mesh scores 0.74–0.76, a quarter of its area near a
// coast or a neck; no world may have more than 1.4 times Earth's share there (a dispersed phase
// of more, smaller continents).
const CORE_WORLD_MIN: f64 = 0.65;
const AREA_DRIFT_MAX: f64 = 0.02;
const THIN_MAX: f64 = 0.042;
// ETOPO1 on the same Draft mesh scores 0.04–0.05 for contours from −200 to −2000 m; no single
// world may be stringier than the top of Earth's range.
const THIN_WORLD_MAX: f64 = 0.05;
// Earth by the same measure: 0.2 of the last 1 Gyr in the plate reconstruction of Merdith et al.
// (2021), about 0.6 in Scotese's (2016).
const ASSEMBLED_SHARE_MAX: f64 = 0.30;
// Earth since 3.0 Ga: Nuna (≈ 1.75 Ga), Rodinia (≈ 1.0 Ga) and Pangaea (≈ 0.33 Ga) are agreed;
// Kenorland/Superia (≈ 2.7–2.5 Ga) and Pannotia (≈ 0.6 Ga) are contested: 3–5 assemblies per
// 3 Gyr, 1.0–1.67 per Gyr. Assemblies after the start (the initial continent is not one) are
// counted over eight seeds, so worlds that never re-assemble count too; the band widens Earth's
// range by two Poisson standard errors of the pooled count over 24 seed-Gyr: 1.0 − 2√24/24 and
// 1.67 + 2√40/24.
const ASSEMBLIES_PER_GYR: [f64; 2] = [0.59, 2.19];
// Earth's 3–4 spacings include none under 250 Myr, which bounds the true share only below ≈ 0.5;
// 200 Myr is about the shortest time to break up and close an ocean again (Iapetus). At most a
// fifth of completed spacings may be that short, and the eight seeds must complete at least four.
const CLOSE_SPACING_MYR: f64 = 200.0;
const CLOSE_SHARE_MAX: f64 = 0.2;
const SPACINGS_MIN: usize = 4;
// Nuna, the longest-lived, held together ≈ 300–500 Myr (1.6–1.3 Ga at most).
const TENURE_MAX_MYR: f64 = 600.0;
// Before the coherence fixes (engine 0.13) continents turned into ribbons and arms at
// fatness ≈ 0.33; compact dispersed continents average ≈ 0.5–0.65.
const DISPERSED_FATNESS_MEAN_MIN: f64 = 0.45;
const DISPERSED_FATNESS_MIN: f64 = 0.30;
