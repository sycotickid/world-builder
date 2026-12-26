//! Chronicle host integration: document, renames reaching map labels / inspector / exports,
//! the history book PDF, and project save/reopen keeping renames and notes.

use std::sync::atomic::AtomicBool;

use worldcore::config::{PopulationDetail, Quality, WorldConfig};
use worldhost::api;
use worldhost::export::{UiExportRequest, run};
use worldhost::state::AppState;
use worldhost::store::ProjectFile;

fn config(chron: PopulationDetail) -> WorldConfig {
    let mut cfg = WorldConfig {
        seed: "chronicle-host".into(),
        quality: Quality::Draft,
        ..Default::default()
    };
    cfg.population.detail = PopulationDetail::Medium;
    cfg.population.chronicle_detail = Some(chron);
    cfg
}

/// A project with one finished world.
fn world(state: &AppState, chron: PopulationDetail) -> (String, String) {
    let info = api::create_project(state, config(chron), "Chronicle".into());
    let p = state.project(&info.id).unwrap();
    let rep = |_: &str, _: f64, _: Option<f64>| {};
    let never = AtomicBool::new(false);
    api::run_branch(&p, 0, 30.0, &rep, &never, &|| {}).unwrap();
    let w = api::finish_world(state, &info.id, 0, 30.0, None, &rep, &never).unwrap();
    (info.id, w.id)
}

fn export(state: &AppState, world: &str, kind: &str) -> Vec<u8> {
    let req: UiExportRequest = serde_json::from_value(serde_json::json!({
        "kind": kind, "projection": "equirectangular", "width": 64, "height": 32,
        "outPath": format!("out.{kind}")
    }))
    .unwrap();
    let rep = |_: f64, _: Option<f64>| {};
    let (names, out) = run(state, world, &req, true, &rep).unwrap();
    assert_eq!(names.len(), 1);
    out.take_files()
        .into_iter()
        .find(|f| f.0 == names[0])
        .unwrap()
        .1
}

fn first_mentioned_settlement(doc: &serde_json::Value) -> String {
    for e in doc["eras"].as_array().unwrap() {
        for t in e["paragraphs"].as_array().unwrap() {
            let t = t.as_str().unwrap();
            if let Some(i) = t.find("[[s:") {
                let r = &t[i + 2..];
                return r[..r.find("]]").unwrap()]
                    .split('@')
                    .next()
                    .unwrap()
                    .to_string();
            }
        }
    }
    panic!("no settlement in the chronicle prose");
}

#[test]
fn chronicle_renames_book_and_reopen() {
    let state = AppState::default();
    let (pid, wid) = world(&state, PopulationDetail::High);
    let doc: serde_json::Value =
        serde_json::from_str(&api::chronicle_doc(&state, &wid).unwrap()).unwrap();
    assert_eq!(doc["detail"], "high");
    assert!(!doc["backdrop"]["paragraphs"].as_array().unwrap().is_empty());
    assert!(
        !doc["backdrop"]["events"].as_array().unwrap().is_empty(),
        "plate-history markers in the backdrop"
    );
    let skey = first_mentioned_settlement(&doc);
    let old = doc["names"][&skey].as_str().unwrap().to_string();
    let id: u32 = skey[2..].parse().unwrap();

    // Rename + notes.
    let edits = serde_json::json!({
        "renames": { skey.clone(): "Zzyzxville", "era:0": "The Age of Testing" },
        "notes": { "era:0": "First note.", skey.clone(): "Founded by testers." }
    });
    api::save_chronicle_edits(&state, &wid, &edits.to_string()).unwrap();
    // Oversized edits are refused and leave the saved ones in place (HOST-21).
    let huge = serde_json::json!({ "renames": { skey.clone(): "x".repeat(5_000) } });
    assert!(api::save_chronicle_edits(&state, &wid, &huge.to_string()).is_err());
    let back: serde_json::Value =
        serde_json::from_str(&api::get_chronicle_edits(&state, &wid).unwrap()).unwrap();
    assert_eq!(back["renames"][&skey], "Zzyzxville");

    // Map labels.
    let fc: serde_json::Value =
        serde_json::from_str(&api::vectors(&state, &wid, "settlements").unwrap()).unwrap();
    let f = fc["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["properties"]["id"] == id)
        .unwrap();
    assert_eq!(f["properties"]["name"], "Zzyzxville");
    assert_eq!(f["properties"]["key"], skey.as_str());
    // Inspector: nearest settlement at its own position.
    let (lat, lon) = (
        f["geometry"]["coordinates"][1].as_f64().unwrap(),
        f["geometry"]["coordinates"][0].as_f64().unwrap(),
    );
    let info = api::inspect(&state, &wid, lat, lon).unwrap();
    if f["properties"]["ruin"] == false {
        assert_eq!(info.nearest_settlement.unwrap().name, "Zzyzxville");
    }
    // Era snapshot vectors carry keys and renames too.
    let t = doc["eras"][1]["snapshotKyrBp"].as_f64().unwrap();
    let era: serde_json::Value =
        serde_json::from_str(&api::vectors(&state, &wid, &format!("era-settlements:{t}")).unwrap())
            .unwrap();
    assert!(era["features"].as_array().is_some());

    // Exports: Markdown, JSON, poster labels, PDF.
    let md = String::from_utf8(export(&state, &wid, "chronicle")).unwrap();
    assert!(md.contains("Zzyzxville") && md.contains("The Age of Testing"));
    assert!(md.contains("> First note."));
    assert!(!md.contains(&format!("{old} ")) || old == "Zzyzxville");
    let js: serde_json::Value =
        serde_json::from_slice(&export(&state, &wid, "chronicleJson")).unwrap();
    assert_eq!(js["edits"]["renames"][&skey], "Zzyzxville");
    assert!(js["chronicle"]["eras"].as_array().unwrap().len() >= 3);

    let pdf = export(&state, &wid, "chronicleBook");
    assert!(pdf.starts_with(b"%PDF-1.7"));
    let pages = worldexport::pdf::page_count_of(&pdf);
    let titles = worldexport::pdf::outline_titles(&pdf);
    for want in [
        "Contents",
        "Foreword",
        "The Making of the World",
        "The Ages of the World",
        "Index of Places",
    ] {
        assert!(
            titles.iter().any(|t| t == want),
            "missing section {want}: {titles:?}"
        );
    }
    assert!(titles.iter().any(|t| t.starts_with("The Age of Testing")));
    let neras = doc["eras"].as_array().unwrap().len();
    let chapters: usize = doc["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["chapters"].as_array().unwrap().len())
        .sum();
    assert!(chapters > 0, "region chapters at High");
    // Title, contents, foreword, ages (≥ 1 page per era map), a page per chapter, index.
    assert!(pages >= 4 + neras + chapters, "{pages} pages");
    // Deterministic bytes.
    assert_eq!(pdf, export(&state, &wid, "chronicleBook"));

    // Save and reopen keeps renames and notes.
    let p = state.project(&pid).unwrap();
    let file = api::project_file(&state, &p);
    assert_eq!(file.chronicle.len(), 1);
    let json = serde_json::to_vec(&file).unwrap();
    let state2 = AppState::default();
    let file2: ProjectFile = serde_json::from_slice(&json).unwrap();
    let info2 = api::open(&state2, file2).unwrap();
    let pending = info2.branches[0].worlds[0].world_id.clone();
    let rep = |_: &str, _: f64, _: Option<f64>| {};
    let never = AtomicBool::new(false);
    let w2 = api::finish_world(&state2, &info2.id, 0, 30.0, None, &rep, &never).unwrap();
    assert_eq!(w2.id, pending);
    let back2: serde_json::Value =
        serde_json::from_str(&api::get_chronicle_edits(&state2, &w2.id).unwrap()).unwrap();
    assert_eq!(back2, back);
    let md2 = api::chronicle(&state2, &w2.id).unwrap();
    assert!(md2.contains("Zzyzxville") && md2.contains("Founded by testers."));
    // The recipe (shareable) carries no edits.
    let recipe = api::recipe(&state2, &info2.id).unwrap();
    let decoded = worldhost::store::decode_recipe(&recipe).unwrap();
    assert!(decoded.chronicle.is_empty());
}

#[test]
fn chronicle_at_extreme_detail_has_language_drift_and_causes() {
    let state = AppState::default();
    let (_, wid) = world(&state, PopulationDetail::Extreme);
    let doc: serde_json::Value =
        serde_json::from_str(&api::chronicle_doc(&state, &wid).unwrap()).unwrap();
    assert_eq!(doc["detail"], "extreme");
    assert!(!doc["migrations"].as_array().unwrap().is_empty());
    let pdf = export(&state, &wid, "chronicleBook");
    assert!(worldexport::pdf::page_count_of(&pdf) > 5);
}

/// A file saved by engine 0.16.4 (without `planetAgeGyr` and `secularCooling`) holding a
/// world and its re-run with less ocean, each with a note.
#[test]
fn notes_from_an_older_engine_reach_their_worlds() {
    let file = worldhost::validate::parse_project(include_bytes!("data/project-0.16.4.terracana"))
        .unwrap();
    let state = AppState::default();
    let rep = |_: &str, _: f64, _: Option<f64>| {};
    let never = AtomicBool::new(false);
    let info = api::open(&state, file).unwrap();
    let mut seen = Vec::new();
    for _ in 0..2 {
        let w = api::finish_world(&state, &info.id, 0, 10.0, None, &rep, &never).unwrap();
        let edits: serde_json::Value =
            serde_json::from_str(&api::get_chronicle_edits(&state, &w.id).unwrap()).unwrap();
        let ocean = state.get(&w.id).unwrap().config.planet.ocean_fraction;
        seen.push((ocean, edits["notes"]["era:0"].as_str().map(String::from)));
    }
    assert_eq!(
        seen,
        [
            (0.71, Some("original".into())),
            (0.55, Some("re-run".into()))
        ]
    );
    // Saved again by this engine, nothing needs to move.
    let saved = api::project_file(&state, &state.project(&info.id).unwrap());
    let json = serde_json::to_vec(&saved).unwrap();
    let again = worldhost::validate::parse_project(&json).unwrap();
    assert_eq!(again.chronicle.len(), 2);
    assert_eq!(worldhost::version::check(&again).unmatched_chronicles, 0);
}
