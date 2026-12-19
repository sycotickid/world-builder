//! Earth-likeness scorecard (research R7 + R1 continent health) for one or more seeds.
//!
//! `cargo run -p terraforge-worldcore --release --example scorecard -- [seed,seed,…] [draft|standard|high] [duration_myr] [out.md]`
//!
//! Builds each world (plate history + Phase F), samples the ETOPO1 test fixture to the same
//! mesh for the Earth reference, prints a Markdown report per seed plus a seed × metric
//! matrix, and optionally writes everything to `out.md`. See `docs/scorecard.md`.

use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::progress::Ctx;
use worldcore::scorecard;

fn main() {
    let mut args = std::env::args().skip(1);
    let seeds = args
        .next()
        .unwrap_or_else(|| "terraforge,alpha,kepler,beta".into());
    let quality = match args.next().as_deref() {
        Some("draft") => Quality::Draft,
        Some("high") => Quality::High,
        _ => Quality::Standard,
    };
    let duration: Option<f64> = args.next().and_then(|s| s.parse().ok());
    let out = args.next();

    let dem_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/earth_etopo1_0p5deg.i16");
    let dem = std::fs::read(&dem_path)
        .map(|b| scorecard::parse_dem(&b))
        .ok();
    if dem.is_none() {
        eprintln!(
            "warning: {} not found; using literature references only",
            dem_path.display()
        );
    }

    let mut reports = Vec::new();
    let mut text = String::new();
    for seed in seeds.split(',').filter(|s| !s.is_empty()) {
        let mut cfg = WorldConfig {
            seed: seed.to_string(),
            quality,
            ..Default::default()
        };
        if let Some(d) = duration {
            cfg.timeline.duration_myr = d;
        }
        let t = Instant::now();
        let r =
            scorecard::run(&cfg, dem.as_deref(), &Ctx::silent()).expect("silent ctx never cancels");
        eprintln!("[{seed}] built and scored in {:.1?}", t.elapsed());
        let md = r.markdown();
        println!("{md}");
        text.push_str(&md);
        text.push('\n');
        reports.push(r);
    }
    if reports.len() > 1 {
        let m = scorecard::matrix_markdown(&reports);
        println!("### Summary\n\n{m}");
        text.push_str("### Summary\n\n");
        text.push_str(&m);
    }
    for r in &reports {
        let hard = r.hard_failures();
        if !hard.is_empty() {
            let ids: Vec<&str> = hard.iter().map(|m| m.id).collect();
            eprintln!("[{}] hard failures: {}", r.seed, ids.join(", "));
        }
    }
    if let Some(path) = out {
        std::fs::write(&path, text).expect("write report");
        eprintln!("wrote {path}");
    }
}
