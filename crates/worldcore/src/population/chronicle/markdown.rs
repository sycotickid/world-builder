//! Markdown rendering of a chronicle with the user's renames and notes applied.

use std::fmt::Write as _;

use super::{Chronicle, ChronicleEdits};
use crate::config::PopulationDetail;

/// "12.3 kyr BP" / "present".
pub fn kyr(t: f32) -> String {
    if t.abs() < 0.05 {
        "present".into()
    } else {
        format!("{t:.1} kyr BP")
    }
}

fn note(out: &mut String, edits: &ChronicleEdits, key: &str) {
    if let Some(n) = edits.note(key) {
        for line in n.lines() {
            let _ = writeln!(out, "> {line}");
        }
        let _ = writeln!(out);
    }
}

/// A list of events (dates, text with causes folded in, notes).
fn events(out: &mut String, doc: &Chronicle, edits: &ChronicleEdits, head: &str, keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    if !head.is_empty() {
        let _ = writeln!(out, "{head}\n");
    }
    for k in keys {
        let Some(ev) = doc.events.iter().find(|x| x.key == *k) else {
            continue;
        };
        let _ = writeln!(
            out,
            "- **{}**: {}",
            kyr(ev.kyr_bp),
            doc.event_line(edits, ev)
        );
        if let Some(n) = edits.note(&ev.key) {
            let _ = writeln!(out, "  - *Note:* {}", n.replace('\n', " "));
        }
    }
    let _ = writeln!(out);
}

pub fn render(doc: &Chronicle, edits: &ChronicleEdits) -> String {
    let t = |s: &str| doc.plain(edits, s);
    let mut out = String::new();
    let _ = writeln!(out, "# {}\n", doc.title);
    let _ = writeln!(out, "*As set down by {}*\n", t(&doc.historian));
    for p in &doc.preface {
        let _ = writeln!(out, "{}\n", t(p));
    }
    note(&mut out, edits, "preface");

    if !doc.backdrop.paragraphs.is_empty() {
        let _ = writeln!(out, "## The Making of the World\n");
        // The opening, the story told by groups, then the present face of the world.
        let (first, rest) = doc.backdrop.paragraphs.split_at(1);
        for p in first {
            let _ = writeln!(out, "{p}\n");
        }
        for g in &doc.backdrop.groups {
            let _ = writeln!(out, "### {}\n\n{}\n", g.title, g.text);
            for k in &g.events {
                note(&mut out, edits, k);
            }
        }
        for p in rest {
            let _ = writeln!(out, "{p}\n");
        }
        note(&mut out, edits, "backdrop");
    }

    if !doc.eras.is_empty() {
        let _ = writeln!(out, "## The Ages of the World\n");
    }
    for e in &doc.eras {
        let _ = writeln!(
            out,
            "### {} ({} – {})\n",
            doc.name_of(edits, &e.key),
            kyr(e.start_kyr_bp),
            kyr(e.end_kyr_bp)
        );
        let _ = writeln!(
            out,
            "*An age of {}. Sea level {:+.0} m; {} people at its close.*\n",
            e.kind,
            e.sea_level_m,
            super::prose::grouped(e.population_end.round().max(0.0) as u64)
        );
        for p in &e.paragraphs {
            let _ = writeln!(out, "{}\n", t(p));
        }
        note(&mut out, edits, &e.key);
        for p in &e.summary {
            let _ = writeln!(out, "{}\n", t(p));
        }
        events(&mut out, doc, edits, "**Notable events**", &e.notable);
    }

    for (part, chapters) in doc.merged_parts(edits) {
        let _ = writeln!(out, "## {}\n", t(&part.title));
        if part.key.starts_with("c:")
            && let Some(d) = edits.note(&part.key)
        {
            // A civilization's description, quoted by the historian.
            let _ = writeln!(out, "Of them it is written: “{}”\n", d.replace('\n', " "));
        }
        for p in &part.intro {
            let _ = writeln!(out, "{}\n", t(p));
        }
        if !part.key.starts_with("c:") {
            note(&mut out, edits, &part.key);
        }
        for ch in chapters {
            let _ = writeln!(out, "### {}\n", t(&ch.title));
            for p in &ch.intro {
                let _ = writeln!(out, "{}\n", t(p));
            }
            note(&mut out, edits, &ch.key);
            for s in &ch.sections {
                let ek = format!("era:{}", s.era);
                let _ = writeln!(out, "#### {}\n", doc.name_of(edits, &ek));
                for p in s.paragraphs.iter().chain(&s.summary) {
                    let _ = writeln!(out, "{}\n", t(p));
                }
                events(&mut out, doc, edits, "", &s.notable);
            }
        }
    }

    if doc.detail >= PopulationDetail::High && !doc.migrations.is_empty() {
        let _ = writeln!(out, "## Great Migrations\n");
        for m in &doc.migrations {
            let _ = writeln!(
                out,
                "- **{}**: {:.0} km, {} – {}{}.",
                doc.name_of(edits, &m.key),
                m.distance_km,
                kyr(m.start_kyr_bp),
                kyr(m.end_kyr_bp),
                if m.sea_crossing {
                    ", across the sea"
                } else {
                    ""
                }
            );
            if let Some(n) = edits.note(&m.key) {
                let _ = writeln!(out, "  - *Note:* {}", n.replace('\n', " "));
            }
        }
        let _ = writeln!(out);
    }

    let annals = super::annals::appendix(doc, edits);
    if !annals.is_empty() {
        let _ = writeln!(out, "## Appendix: The Annals\n");
        for (title, runs) in &annals {
            let _ = writeln!(out, "### {title}\n");
            for (era, keys) in runs {
                let ek = format!("era:{era}");
                events(
                    &mut out,
                    doc,
                    edits,
                    &format!("*{}*", doc.name_of(edits, &ek)),
                    keys,
                );
            }
        }
    }

    if !doc.places.is_empty() {
        let _ = writeln!(out, "## Index of Places\n");
        let mut places: Vec<(String, &super::Place)> = doc
            .places
            .iter()
            .map(|p| (doc.name_of(edits, &p.key).to_string(), p))
            .collect();
        places.sort_by(|a, b| {
            a.0.to_lowercase()
                .cmp(&b.0.to_lowercase())
                .then(a.1.key.cmp(&b.1.key))
        });
        for (name, p) in places {
            let mut line = format!(
                "- **{name}** ({}, founded {}",
                p.kind,
                kyr(p.founded_kyr_bp)
            );
            if let Some(a) = p.abandoned_kyr_bp {
                let _ = write!(line, ", abandoned {}", kyr(a));
            }
            if let Some(c) = &p.colony_of {
                let _ = write!(line, ", a colony of {}", doc.name_of(edits, c));
            }
            line.push(')');
            if let Some(forms) = doc.forms.get(&p.key) {
                let olds: Vec<String> = forms
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| !f.is_empty() && doc.names.get(&p.key) != Some(*f))
                    .map(|(i, f)| format!("{f} in {}", doc.name_of(edits, &format!("era:{i}"))))
                    .collect();
                if !olds.is_empty() {
                    let _ = write!(line, "; called {}", olds.join(", "));
                }
            }
            let _ = writeln!(out, "{line}");
            if let Some(n) = edits.note(&p.key) {
                let _ = writeln!(out, "  - *Note:* {}", n.replace('\n', " "));
            }
        }
        let _ = writeln!(out);
    }
    out
}
