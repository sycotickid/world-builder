//! Earth-likeness scorecard (research R7, with the R1 continent-health metrics).
//! See `docs/scorecard.md`. Ignored by default (several minutes in release):
//!
//! `cargo test -p terraforge-worldcore --release --test earth_scorecard -- --ignored --nocapture`
//!
//! - `earth_scores_itself`: ETOPO1 sampled to the Standard mesh must pass every shape metric
//!   it can be scored on (a sanity check of the metric code and bands). Because that is
//!   self-referential (aggregate 1.000 by construction), the same Earth is also scored
//!   against the literature fallbacks only (`earth = None`: ETOPO-only metrics must be n/a,
//!   cited values must pass), and at 2 R⊕ to check the radius scaling.
//! - `scorecard_four_seeds`: builds four default worlds and fails on any `hard` metric that
//!   scores 0 (catastrophic only; warnings and soft failures are printed, not fatal).
//!
//! Environment overrides: `SCORECARD_SEEDS` (comma list), `SCORECARD_QUALITY`
//! (`draft|standard|high`), `SCORECARD_MYR` (history length), `SCORECARD_OUT` (Markdown file).

use std::sync::Arc;

use worldcore::config::{Quality, WorldConfig};
use worldcore::progress::Ctx;
use worldcore::scorecard::{self, Shape, Status};

fn dem() -> Vec<i16> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/earth_etopo1_0p5deg.i16");
    scorecard::parse_dem(&std::fs::read(path).expect("Earth DEM fixture"))
}

#[test]
#[ignore]
fn earth_scores_itself() {
    let cfg = WorldConfig {
        seed: "earth-validation".into(),
        quality: Quality::Standard,
        ..Default::default()
    };
    let mesh = Arc::new(worldcore::terrain::build_mesh(&cfg));
    let earth = scorecard::earth_on_mesh(&dem(), mesh, &cfg);
    let shape = Shape::of(&earth);
    let r = scorecard::evaluate(&earth, Some(&shape), None);
    println!("{}", r.markdown());
    // Literature cross-checks of the fixture on the mesh (validation-stats.md §1, §3).
    assert!(
        (shape.land_pct - 29.0).abs() < 1.5,
        "land {}",
        shape.land_pct
    );
    assert!((shape.mean_ocean_depth_m - 3686.0).abs() < 150.0);
    assert!((shape.coast_median_km - 445.0).abs() < 90.0);
    assert!((shape.largest_share - 0.54).abs() < 0.08);
    let bad: Vec<_> = r
        .metrics
        .iter()
        .filter(|m| matches!(m.status, Status::Warn | Status::Fail))
        .map(|m| format!("{} = {:.3}", m.id, m.value))
        .collect();
    assert!(bad.is_empty(), "Earth fails its own scorecard: {bad:?}");
    assert!(r.aggregate() >= 0.95, "aggregate {}", r.aggregate());

    // Not self-referential: score the same Earth against the literature fallbacks only.
    // ETOPO-only metrics must be n/a (not FAIL), and the cited values must still pass.
    let lit = scorecard::evaluate(&earth, None, None);
    println!("{}", lit.markdown());
    for id in [
        "w1_land_m",
        "w1_ocean_m",
        "shelf_width_km",
        "coast_dim",
        "shore_dev",
        "elev_coast_0_150_m",
        "elev_coast_150_500_m",
        "elev_coast_500_m",
        "relief_1km_pct",
    ] {
        let m = lit.metric(id).unwrap();
        assert_eq!(m.status, Status::NotAvailable, "{id} without DEM");
        assert!(
            !m.source.starts_with("ETOPO1 on mesh"),
            "{id} source {}",
            m.source
        );
    }
    let bad: Vec<_> = lit
        .metrics
        .iter()
        .filter(|m| {
            matches!(m.group, "Hypsometry" | "Continents" | "Relief")
                && matches!(m.status, Status::Warn | Status::Fail)
        })
        .map(|m| format!("{} = {:.3} (ref {:.3})", m.id, m.value, m.reference))
        .collect();
    assert!(bad.is_empty(), "Earth vs literature: {bad:?}");
    assert!(lit.hard_failures().is_empty());
    assert!(
        lit.aggregate() >= 0.95,
        "literature aggregate {}",
        lit.aggregate()
    );

    // A scaled Earth (2 R⊕) on its own scaled reference scores exactly like Earth.
    let mut big = cfg.clone();
    big.planet.radius_earths = 2.0;
    let earth2 = scorecard::earth_on_mesh(&dem(), earth.mesh.clone(), &big);
    let shape2 = Shape::of(&earth2);
    assert!((shape2.coast_median_km / shape.coast_median_km - 2.0).abs() < 1e-9);
    assert_eq!(shape2.n_landmasses, shape.n_landmasses);
    let r2 = scorecard::evaluate(&earth2, Some(&shape2), None);
    assert!((r2.aggregate() - r.aggregate()).abs() < 1e-9);
    // …and against the radius-scaled literature fallbacks too.
    let lit2 = scorecard::evaluate(&earth2, None, None);
    assert!((lit2.aggregate() - lit.aggregate()).abs() < 0.02);
}

#[test]
#[ignore]
fn scorecard_four_seeds() {
    let seeds =
        std::env::var("SCORECARD_SEEDS").unwrap_or_else(|_| "terraforge,alpha,kepler,beta".into());
    let quality = match std::env::var("SCORECARD_QUALITY").as_deref() {
        Ok("draft") => Quality::Draft,
        Ok("high") => Quality::High,
        _ => Quality::Standard,
    };
    let myr: Option<f64> = std::env::var("SCORECARD_MYR")
        .ok()
        .and_then(|s| s.parse().ok());
    let dem = dem();
    let mut reports = Vec::new();
    for seed in seeds.split(',').filter(|s| !s.is_empty()) {
        let mut cfg = WorldConfig {
            seed: seed.into(),
            quality,
            ..Default::default()
        };
        if let Some(m) = myr {
            cfg.timeline.duration_myr = m;
        }
        let r = scorecard::run(&cfg, Some(&dem), &Ctx::silent()).expect("silent ctx never cancels");
        println!("{}", r.markdown());
        reports.push(r);
    }
    let matrix = scorecard::matrix_markdown(&reports);
    println!("### Summary\n\n{matrix}");
    if let Ok(path) = std::env::var("SCORECARD_OUT") {
        let mut text: String = reports.iter().map(|r| r.markdown() + "\n").collect();
        text.push_str("### Summary\n\n");
        text.push_str(&matrix);
        std::fs::write(path, text).expect("write report");
    }
    let hard: Vec<String> = reports
        .iter()
        .flat_map(|r| {
            r.hard_failures()
                .into_iter()
                .map(move |m| format!("{}: {} = {:.3}", r.seed, m.id, m.value))
        })
        .collect();
    assert!(hard.is_empty(), "hard scorecard failures: {hard:?}");
}
