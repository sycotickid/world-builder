use crate::config::{PopulationDetail, Quality, WorldConfig};
use crate::population::{GlacialHistory, People, simulate};
use crate::progress::Ctx;
use crate::terrain;
use crate::world::World;

use super::*;

fn world(pop: PopulationDetail, chron: Option<PopulationDetail>, seed: &str) -> World {
    let mut cfg = WorldConfig {
        seed: seed.into(),
        quality: Quality::Draft,
        ..Default::default()
    };
    cfg.population.detail = pop;
    cfg.population.chronicle_detail = chron;
    terrain::noise_world(&cfg)
}

fn people(w: &World) -> People {
    let h = GlacialHistory::new(w);
    simulate(w, &h, &Ctx::silent()).unwrap()
}

fn json(doc: &Chronicle) -> String {
    serde_json::to_string(doc).unwrap()
}

#[test]
fn default_chronicle_detail_follows_population_tier() {
    for d in [PopulationDetail::Low, PopulationDetail::Medium] {
        let a = people(&world(d, None, "chron-default"));
        let b = people(&world(d, Some(d), "chron-default"));
        assert_eq!(a.chronicle_detail, d);
        assert_eq!(a.density, b.density);
        assert_eq!(a.settlements.len(), b.settlements.len());
        assert_eq!(
            serde_json::to_string(&a.eras).unwrap(),
            serde_json::to_string(&b.eras).unwrap()
        );
    }
}

#[test]
fn deeper_chronicle_keeps_the_density_simulation() {
    // A chronicle above the population tier adds bookkeeping (settlements, regions, band
    // agents) but the density core keeps the population tier's time step.
    let base = people(&world(PopulationDetail::Low, None, "chron-deep"));
    let deep = people(&world(
        PopulationDetail::Low,
        Some(PopulationDetail::Extreme),
        "chron-deep",
    ));
    assert_eq!(base.density, deep.density);
    assert_eq!(deep.detail, PopulationDetail::Low);
    assert_eq!(deep.chronicle_detail, PopulationDetail::Extreme);
    assert!(base.settlements.is_empty());
    assert!(!deep.settlements.is_empty());
    assert!(!deep.cultures.is_empty());
}

#[test]
fn chronicle_is_deterministic_and_deepens_with_the_tier() {
    let mut prev_len = 0;
    for chron in [
        PopulationDetail::Low,
        PopulationDetail::Medium,
        PopulationDetail::High,
        PopulationDetail::Extreme,
    ] {
        let w = world(PopulationDetail::Medium, Some(chron), "chron-tiers");
        let p = people(&w);
        let a = build(&w, &p, None);
        let b = build(&w, &p, None);
        assert_eq!(json(&a), json(&b), "{chron:?}");
        // A second simulation gives the same chronicle.
        let c = build(&w, &people(&w), None);
        assert_eq!(json(&a), json(&c), "{chron:?}");
        assert_eq!(a.detail, chron);
        assert!((3..=6).contains(&a.eras.len()));
        assert!(!a.preface.is_empty() && !a.backdrop.paragraphs.is_empty());
        for e in &a.eras {
            assert!(!e.paragraphs.is_empty());
        }
        for (i, ev) in a.events.iter().enumerate() {
            assert_eq!(ev.key, format!("ev:{i}"));
            if i > 0 {
                assert!(ev.kyr_bp <= a.events[i - 1].kyr_bp, "events oldest first");
            }
        }
        match chron {
            PopulationDetail::Low => assert!(a.events.is_empty()),
            PopulationDetail::Medium => {
                assert!(a.events.iter().any(|e| e.kind == "founding"));
                assert!(a.parts.iter().all(|p| p.key == "lands"));
            }
            PopulationDetail::High => {
                assert!(!a.parts.is_empty() && a.parts.iter().all(|p| p.key != "lands"));
                assert!(
                    a.parts
                        .iter()
                        .any(|p| p.chapters.iter().any(|c| c.key.starts_with("r:")))
                );
            }
            _ => {
                assert!(!a.migrations.is_empty());
                assert!(a.events.iter().any(|e| !e.causes.is_empty()));
            }
        }
        let md = markdown::render(&a, &ChronicleEdits::default());
        assert!(!md.contains("[["), "unresolved token in markdown");
        assert!(!md.contains("(after:"), "causes are folded into prose");
        // Notable events are a few of each era's events; the annals keep them all.
        for e in &a.eras {
            assert!(e.notable.len() <= 10);
            assert!(e.notable.iter().all(|k| e.events.contains(k)));
        }
        if !a.events.is_empty() {
            assert!(md.contains("## Appendix: The Annals"));
            let listed = md.matches("\n- **").count();
            assert!(listed >= a.events.len(), "every event in the annals");
        }
        assert!(
            md.len() >= prev_len,
            "{chron:?} shorter than the tier below"
        );
        prev_len = md.len();
    }
}

#[test]
fn renames_and_notes_propagate() {
    let w = world(PopulationDetail::High, None, "chron-rename");
    let p = people(&w);
    let doc = build(&w, &p, None);
    // A settlement mentioned in the prose.
    let mentioned = doc
        .eras
        .iter()
        .flat_map(|e| e.paragraphs.iter())
        .find_map(|t| {
            let i = t.find("[[s:")?;
            let r = &t[i + 2..];
            Some(r[..r.find("]]")?].split('@').next()?.to_string())
        })
        .expect("a settlement in the prose");
    let old = doc.names[&mentioned].clone();
    let mut edits = ChronicleEdits::default();
    edits.renames.insert(mentioned.clone(), "Zzyzxville".into());
    edits
        .renames
        .insert("era:0".into(), "The Age of Testing".into());
    edits
        .notes
        .insert("era:0".into(), "A note on the first age.".into());
    let md = markdown::render(&doc, &edits);
    assert!(md.contains("Zzyzxville"));
    assert!(md.contains("The Age of Testing"));
    assert!(md.contains("> A note on the first age."));
    let plain = markdown::render(&doc, &ChronicleEdits::default());
    assert!(plain.contains(&old));
    assert!(!plain.contains("Zzyzxville"));
    // Overrides by id for the map, inspector and exports.
    let id: u32 = mentioned[2..].parse().unwrap();
    let o = edits.overrides();
    assert_eq!(o.settlement(&p, id), "Zzyzxville");
    // Resolution of tokens with era forms.
    let spans = doc.resolve(&edits, &format!("x [[{mentioned}]] y"));
    assert_eq!(
        spans[1],
        Span::Ref {
            key: mentioned.clone(),
            text: "Zzyzxville".into()
        }
    );
    // Clearing a rename restores the generated name.
    let mut cleared = edits.clone();
    cleared.renames.insert(mentioned.clone(), "  ".into());
    assert_eq!(doc.name_of(&cleared.normalized(), &mentioned), old);
}

#[test]
fn era_density_snapshots_and_paleo_layers() {
    let w = world(PopulationDetail::Medium, None, "chron-snap");
    let mut w2 = w.clone();
    let p = people(&w);
    let e = p.eras.as_ref().unwrap();
    assert_eq!(e.density.len(), e.global.len());
    for (d, g) in e.density.iter().zip(&e.global) {
        assert!((d.kyr_bp - g.end_kyr_bp).abs() <= 0.5);
        assert_eq!(d.density.len(), w.mesh.len());
    }
    let t = e.global[1].end_kyr_bp;
    w2.people = Some(p);
    let layer = crate::render::Layer::parse(&format!("population-at:{t}")).unwrap();
    let tile = crate::render::render_tile(&w2, layer, 0, 0, 0, 64);
    assert_eq!(tile.len(), 64 * 64 * 4);
    assert!(crate::render::Layer::parse("paleo:12.5").is_some());
}

#[test]
fn civilizations_are_replaceable() {
    let w = world(PopulationDetail::High, None, "chron-civ");
    let p = people(&w);
    let doc = build(&w, &p, None);
    let civs: Vec<&Part> = doc
        .parts
        .iter()
        .filter(|x| x.key.starts_with("c:"))
        .collect();
    assert!(!civs.is_empty());
    let a = civs[0].key.clone();
    let root: u16 = a[2..].parse().unwrap();
    let old_folk = p.cultures[usize::from(root)].name.clone();
    let mut e = ChronicleEdits::default();
    e.renames.insert(a.clone(), "Testfolk".into());
    e.notes
        .insert(a.clone(), "A people of my own invention.".into());
    e.civilizations.insert(
        a.clone(),
        edits::CivilizationEdit {
            names: vec![
                "Ashford".into(),
                "Brindlemere".into(),
                "Coldharbour".into(),
                "Dunmore".into(),
            ],
            ..Default::default()
        },
    );
    let mut e = e.normalized();
    e.resolve_derived(&p);
    let ours: Vec<&super::super::Settlement> = p
        .settlements
        .iter()
        .filter(|s| p.cultures[usize::from(s.culture)].root == root)
        .collect();
    assert!(!ours.is_empty());
    let mut given: Vec<String> = ours
        .iter()
        .filter_map(|s| e.derived.get(&format!("s:{}", s.id)).cloned())
        .collect();
    assert_eq!(
        given.len(),
        ours.len(),
        "every settlement of the civilization renamed"
    );
    assert!(given.contains(&"Ashford".to_string()));
    assert!(
        e.derived
            .values()
            .all(|n| !n.chars().any(|c| c.is_ascii_digit())),
        "generated names are never numbered"
    );
    given.sort();
    given.dedup();
    assert_eq!(given.len(), ours.len(), "unique names");
    // Deterministic.
    let mut e2 = e.clone();
    e2.resolve_derived(&p);
    assert_eq!(e2.derived, e.derived);
    let md = markdown::render(&doc, &e);
    assert!(md.contains("Testfolk"));
    assert!(md.contains("Of them it is written: “A people of my own invention.”"));
    assert!(md.contains("Ashford"));
    if !old_folk.is_empty() {
        assert!(
            !md.contains(&format!("the {old_folk} ")),
            "old people name left in the prose"
        );
    }
    // Overrides reach the map / exports.
    let s0 = ours
        .iter()
        .find(|s| e.derived[&format!("s:{}", s.id)] == "Ashford")
        .unwrap();
    assert_eq!(e.overrides().settlement(&p, s0.id), "Ashford");
    // Merge another civilization into the first.
    if civs.len() > 1 {
        let b = civs[1].key.clone();
        let mut m = e.clone();
        m.civilizations.insert(
            b.clone(),
            edits::CivilizationEdit {
                merge_into: Some(root),
                ..Default::default()
            },
        );
        m.resolve_derived(&p);
        let parts = doc.merged_parts(&m);
        assert_eq!(parts.len(), doc.parts.len() - 1);
        let merged = parts.iter().find(|x| x.0.key == a).unwrap();
        assert_eq!(
            merged.1.len(),
            civs[0].chapters.len() + civs[1].chapters.len()
        );
        assert_eq!(doc.name_of(&m, &b), "Testfolk");
    }
}
