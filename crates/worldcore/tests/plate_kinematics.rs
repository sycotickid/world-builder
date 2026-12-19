//! Seafloor-age and plate-speed diagnostics over long Draft histories (research R10).
//! Ignored by default (about a minute per seed in release):
//!
//! `cargo test -p terraforge-worldcore --release --test plate_kinematics -- --ignored --nocapture`

use worldcore::config::{Quality, WorldConfig};
use worldcore::history::History;
use worldcore::progress::Ctx;
use worldcore::scorecard::{HistoryTrace, SETTLE_MYR};

#[test]
#[ignore]
fn plate_speeds_and_seafloor_ages_stay_earth_like() {
    for seed in ["terraforge", "alpha"] {
        let mut cfg = WorldConfig {
            seed: seed.into(),
            quality: Quality::Draft,
            ..Default::default()
        };
        cfg.timeline.duration_myr = 1000.0;
        let mut h = History::new(&cfg);
        h.run(0, cfg.timeline.duration_myr, &Ctx::silent())
            .expect("silent ctx never cancels");
        let trace = HistoryTrace::of(&h, 0, 100);
        let settled: Vec<_> = trace
            .kinematics
            .iter()
            .filter(|f| f.time_myr >= SETTLE_MYR)
            .collect();
        assert!(settled.len() > 50, "{seed}: {} frames", settled.len());
        let mean = |get: &dyn Fn(&&worldcore::scorecard::KinematicsFrame) -> f64| {
            settled.iter().map(get).sum::<f64>() / settled.len() as f64
        };
        let age = mean(&|f| f.age_mean_myr);
        let p99 = mean(&|f| f.age_p99_myr);
        let speed = mean(&|f| f.speed_median_cm_yr);
        let cont_max = settled
            .iter()
            .map(|f| f.speed_cont_max_cm_yr)
            .fold(0.0, f64::max);
        println!(
            "{seed}: mean age {age:.1} Myr, p99 {p99:.0} Myr, median speed {speed:.2} cm/yr, \
             continental max {cont_max:.2} cm/yr"
        );
        assert!((25.0..=110.0).contains(&age), "{seed}: mean age {age}");
        assert!((90.0..=350.0).contains(&p99), "{seed}: p99 age {p99}");
        assert!(
            (1.5..=12.0).contains(&speed),
            "{seed}: median speed {speed}"
        );
        assert!(
            cont_max <= 10.5 * cfg.tectonics.mantle_heat,
            "{seed}: continental plate at {cont_max} cm/yr"
        );
    }
}
