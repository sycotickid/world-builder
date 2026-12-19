//! Writes a world's chronicle (Markdown, JSON) and history book (PDF) and reports timings.
//!
//! `cargo run -p terraforge-worldhost --release --example chronicle_book -- <out dir> [chronicle tier] [draft|standard] [population tier] [civ]`
//!
//! With `civ`, every civilization gets a five-name list (as a user replacing them would),
//! so the book shows generated names.

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use worldcore::config::{PopulationDetail, Quality, WorldConfig};
use worldhost::{api, chronicle};

fn tier(s: &str) -> PopulationDetail {
    serde_json::from_value(serde_json::Value::String(s.into())).expect("tier")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = std::path::PathBuf::from(args.get(1).cloned().unwrap_or_else(|| ".".into()));
    let chron = tier(args.get(2).map_or("high", String::as_str));
    let quality = if args.get(3).map(String::as_str) == Some("standard") {
        Quality::Standard
    } else {
        Quality::Draft
    };
    let pop = args.get(4).map_or(PopulationDetail::Medium, |s| tier(s));
    let mut cfg = WorldConfig {
        seed: "aurora-7".into(),
        quality,
        ..Default::default()
    };
    cfg.population.detail = pop;
    cfg.population.chronicle_detail = Some(chron);
    let state = worldhost::state::AppState::default();
    let info = api::create_project(&state, cfg, "Book".into());
    let p = state.project(&info.id).unwrap();
    let rep = |_: &str, _: f64, _: Option<f64>| {};
    let never = AtomicBool::new(false);
    let end = if quality == Quality::Draft {
        60.0
    } else {
        400.0
    };
    api::run_branch(&p, 0, end, &rep, &never, &|| {}).unwrap();
    let t0 = Instant::now();
    let w = api::finish_world(&state, &info.id, 0, end, None, &rep, &never).unwrap();
    println!("finish {:.1}s", t0.elapsed().as_secs_f64());
    if args.get(5).map(String::as_str) == Some("civ") {
        let v: serde_json::Value =
            serde_json::from_str(&chronicle::doc_json(&state, &w.id).unwrap()).unwrap();
        let lists = [
            [
                "Ashford",
                "Kingsbridge",
                "Coldharbour",
                "Elmstead",
                "Wexley",
            ],
            ["Toledo", "Alcara", "Murcia", "Sevilla", "Granada"],
            ["Kyoto", "Nara", "Osaka", "Sendai", "Hakata"],
        ];
        let mut civs = serde_json::Map::new();
        for (i, part) in v["parts"].as_array().unwrap().iter().enumerate() {
            let k = part["key"].as_str().unwrap();
            if k.starts_with("c:") {
                civs.insert(k.into(), serde_json::json!({ "names": lists[i % 3] }));
            }
        }
        let edits = serde_json::json!({ "renames": {}, "notes": {}, "civilizations": civs });
        chronicle::save_edits(&state, &w.id, &edits.to_string()).unwrap();
    }
    let t1 = Instant::now();
    let _ = chronicle::doc(&state, &w.id).unwrap();
    println!("chronicle doc {:.2}s", t1.elapsed().as_secs_f64());
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(
        out.join("chronicle.md"),
        chronicle::markdown(&state, &w.id).unwrap(),
    )
    .unwrap();
    std::fs::write(
        out.join("chronicle.json"),
        chronicle::json_export(&state, &w.id).unwrap(),
    )
    .unwrap();
    let t2 = Instant::now();
    let pdf = chronicle::book(&state, &w.id, &|_| {}).unwrap();
    println!(
        "book {:.1}s, {} pages, {} KB",
        t2.elapsed().as_secs_f64(),
        worldexport::pdf::page_count_of(&pdf),
        pdf.len() / 1024
    );
    std::fs::write(out.join("book.pdf"), pdf).unwrap();
}
