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

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::tectonics::shape::{self, ShapeMetrics, SupercontinentCycle};
use worldcore::tectonics::sim::SimParams;

#[test]
fn long_run_cycles_supercontinents_and_keeps_continents_compact() {
    let mut cfg = WorldConfig {
        seed: "terraforge".into(),
        ..Default::default()
    };
    cfg.timeline.duration_myr = DURATION_MYR;
    let h = History::new(&cfg);
    let params = SimParams::from_config(&cfg);
    let key = h.branches[0].key;
    let mut st = h.branches[0].head.clone();
    let m0 = shape::shape_metrics(&h.mesh, &st.crust);
    let mut worst = ShapeMetrics {
        core_frac: 1.0,
        ..m0
    };
    let mut max_thin: f64 = 0.0;
    let mut cycle = SupercontinentCycle::default();
    let mut t = 0.0;
    while t <= DURATION_MYR + 1e-9 {
        while st.time_myr + 1e-9 < t {
            st.step(&h.mesh, &params, key);
        }
        let m = shape::shape_metrics(&h.mesh, &st.crust);
        cycle.record(st.time_myr, SAMPLE_MYR, &m);
        if t > 0.0 && t % 1000.0 < 1e-9 {
            eprintln!("t={t}: {m:?}");
            assert!(
                (m.cont_frac - m0.cont_frac).abs() < 0.02,
                "continental area drifted: {} → {}",
                m0.cont_frac,
                m.cont_frac
            );
            worst.core_frac = worst.core_frac.min(m.core_frac);
            max_thin = max_thin.max(m.thin_frac);
        }
        t += SAMPLE_MYR;
    }
    let summary = cycle.summary();
    eprintln!("{summary:?}");
    assert!(
        worst.core_frac > CORE_MIN,
        "continental cores eroded: {worst:?}"
    );
    assert!(max_thin < THIN_MAX, "continents in thin strips: {max_thin}");
    assert!(
        summary.assembled_share < ASSEMBLED_SHARE_MAX,
        "supercontinent assembled too long: {summary:?}"
    );
    assert!(
        summary.min_spacing >= SPACING_MIN_MYR,
        "supercontinents assemble too often: {summary:?}"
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

const DURATION_MYR: f64 = 3000.0;
const SAMPLE_MYR: f64 = 10.0;
const CORE_MIN: f64 = 0.70;
const THIN_MAX: f64 = 0.042;
// Earth: ≈ 0.25–0.4 of the last 2 Gyr; one seed's 3 Gyr may run longer, but not most of it.
const ASSEMBLED_SHARE_MAX: f64 = 0.45;
// Earth's shortest gap between successive supercontinents is ≈ 250–300 Myr (Pannotia, if it
// existed, to Pangaea); the typical one ≈ 600 Myr.
const SPACING_MIN_MYR: f64 = 200.0;
// Nuna, the longest-lived, held together ≈ 300–500 Myr (1.6–1.3 Ga at most).
const TENURE_MAX_MYR: f64 = 600.0;
// Before the coherence fixes (engine 0.13) continents turned into ribbons and arms at
// fatness ≈ 0.33; compact dispersed continents average ≈ 0.5–0.65.
const DISPERSED_FATNESS_MEAN_MIN: f64 = 0.45;
const DISPERSED_FATNESS_MIN: f64 = 0.30;
