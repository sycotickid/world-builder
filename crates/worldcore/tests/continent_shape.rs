//! Long timelines keep continents compact (SPEC §6.2 "Continental coherence"): over
//! billions of years continents rift, drift and re-assemble, but must not degrade into
//! thin ribbons ("spaghettification"), and the continental area budget holds.

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::tectonics::shape::{self, ShapeMetrics};
use worldcore::tectonics::sim::SimParams;

#[test]
fn long_run_keeps_continents_compact() {
    let mut cfg = WorldConfig {
        seed: "terraforge".into(),
        ..Default::default()
    };
    cfg.timeline.duration_myr = 3000.0;
    let h = History::new(&cfg);
    let params = SimParams::from_config(&cfg);
    let key = h.branches[0].key;
    let mut st = h.branches[0].head.clone();
    let m0 = shape::shape_metrics(&h.mesh, &st.crust);
    let mut worst = ShapeMetrics {
        core_frac: 1.0,
        fatness: f64::INFINITY,
        ..m0
    };
    let mut max_thin: f64 = 0.0;
    for t in [1000.0, 2000.0, 3000.0] {
        while st.time_myr + 1e-9 < t {
            st.step(&h.mesh, &params, key);
        }
        let m = shape::shape_metrics(&h.mesh, &st.crust);
        eprintln!("t={t}: {m:?}");
        assert!(
            (m.cont_frac - m0.cont_frac).abs() < 0.02,
            "continental area drifted: {} → {}",
            m0.cont_frac,
            m.cont_frac
        );
        worst.core_frac = worst.core_frac.min(m.core_frac);
        worst.fatness = worst.fatness.min(m.fatness);
        max_thin = max_thin.max(m.thin_frac);
    }
    assert!(
        worst.core_frac > CORE_MIN,
        "continental cores eroded: {worst:?}"
    );
    assert!(max_thin < THIN_MAX, "continents in thin strips: {max_thin}");
    assert!(worst.fatness > FAT_MIN, "continents elongated: {worst:?}");
}

const CORE_MIN: f64 = 0.70;
const THIN_MAX: f64 = 0.042;
// Before the coherence fixes (engine 0.13) this seed ended at fatness ≈ 0.33 from 1 Gyr on
// (continents as ribbons and arms); now ≈ 0.50–0.62.
const FAT_MIN: f64 = 0.42;
