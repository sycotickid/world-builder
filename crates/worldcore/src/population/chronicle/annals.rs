//! Turning the event log into history: lesser, repetitive events (where the towns rose,
//! ruins, droughts, drowned land bridges, lineages, peoples spreading) are told in a few
//! sentences, and only notable events stay as list items (collapses, migrations, landfalls,
//! the world's turns of climate, a few lineages, ruins and ills). The full log stays in
//! [`super::Chronicle::events`] for the annals appendix ([`appendix`]).

use std::collections::BTreeMap;

use super::prose::{cap, in_centuries, list_and, number};
use super::{ChronEvent, Chronicle};

/// "in the wake of the great drought" for an event's causes (token text), or `None`.
pub fn after_phrase(cause: &ChronEvent) -> Option<String> {
    let t = cause.text.as_str();
    let l = t.to_lowercase();
    let what = if l.contains("drought") {
        "the great drought".to_string()
    } else if l.contains("pestilence") {
        "the pestilence".into()
    } else if l.contains("flood") {
        "the floods".into()
    } else if l.contains("turns cold") || l.contains("ice reaches") || l.contains("cold") {
        "the cold".into()
    } else if l.contains("thaw") {
        "the long thaw".into()
    } else if l.contains("seas begin to rise") || l.contains("rising seas") {
        "the rising seas".into()
    } else if l.contains("seas fall") || l.contains("falling seas") {
        "the falling seas".into()
    } else if l.contains("farming") {
        "the coming of the plough".into()
    } else if let Some((head, _)) = t.split_once(" strikes ") {
        // "A great storm strikes …" → "the great storm".
        let h = head.trim_start_matches("A ").trim_start_matches("An ");
        format!("the {}", h.to_lowercase())
    } else {
        return None;
    };
    Some(format!("in the wake of {what}"))
}

fn first_ref<'a>(e: &'a ChronEvent, prefix: &str) -> Option<&'a str> {
    e.refs
        .iter()
        .find(|r| r.starts_with(prefix))
        .map(String::as_str)
}

fn count_word(n: usize) -> String {
    match n {
        12 => "a dozen".into(),
        _ => number(n as u64),
    }
}

fn span(evs: &[&ChronEvent]) -> String {
    let hi = evs.iter().map(|e| e.kyr_bp).fold(f32::MIN, f32::max);
    let lo = evs.iter().map(|e| e.kyr_bp).fold(f32::MAX, f32::min);
    if super::prose::century(hi) - super::prose::century(lo) <= 2 {
        in_centuries(hi, lo)
    } else {
        "in the course of the age".into()
    }
}

fn times(n: usize) -> String {
    match n {
        1 => "once".into(),
        2 => "twice".into(),
        n => format!("{} times", number(n as u64)),
    }
}

/// Splits an era's (or a chapter section's) events into summary prose and notable event
/// keys (at most `cap_n`). Foundings and roads are already told by the settlement paragraph
/// (the greatest by name, the rest by count), so the summary adds only where and from where
/// the lesser towns rose; `spread` tells the peoples' spreading too (chapter sections, where
/// no paragraph does).
pub fn digest(
    doc: &Chronicle,
    keys: &[String],
    cap_n: usize,
    spread: bool,
) -> (Vec<String>, Vec<String>) {
    let by_key: BTreeMap<&str, &ChronEvent> =
        doc.events.iter().map(|e| (e.key.as_str(), e)).collect();
    let evs: Vec<&ChronEvent> = keys
        .iter()
        .filter_map(|k| by_key.get(k.as_str()).copied())
        .collect();
    let local_climate = |e: &ChronEvent| e.kind == "climate" && e.lat.is_some();
    let bridge = |e: &ChronEvent| e.kind == "geology" && e.text.contains("land bridge");

    // Notable, by priority: catastrophes and great movements, then the world's turns of
    // climate, the first land bridge drowned or laid bare, a few lineages, ruins and ills.
    let mut notable: Vec<&ChronEvent> = Vec::new();
    fn push<'a>(e: &'a ChronEvent, n: &mut Vec<&'a ChronEvent>, cap_n: usize) {
        if n.len() < cap_n && !n.iter().any(|x| x.key == e.key) {
            n.push(e);
        }
    }
    for e in evs
        .iter()
        .filter(|e| matches!(e.kind, "collapse" | "migration" | "landfall"))
    {
        push(e, &mut notable, cap_n);
    }
    for e in evs
        .iter()
        .filter(|e| e.kind == "climate" && e.lat.is_none())
    {
        push(e, &mut notable, cap_n);
    }
    for word in ["drown", "lay bare"] {
        if let Some(e) = evs.iter().find(|e| bridge(e) && e.text.contains(word)) {
            push(e, &mut notable, cap_n);
        }
    }
    for e in evs.iter().filter(|e| e.kind == "geology" && !bridge(e)) {
        push(e, &mut notable, cap_n);
    }
    for e in evs.iter().filter(|e| e.kind == "culture").take(2) {
        push(e, &mut notable, cap_n);
    }
    for e in evs.iter().filter(|e| e.kind == "abandonment").take(2) {
        push(e, &mut notable, cap_n);
    }
    for e in evs.iter().filter(|e| e.kind == "decline").take(2) {
        push(e, &mut notable, cap_n);
    }
    if let Some(e) = evs.iter().find(|e| local_climate(e)) {
        push(e, &mut notable, cap_n);
    }
    let is_notable = |e: &ChronEvent| notable.iter().any(|n| n.key == e.key);
    let rest: Vec<&ChronEvent> = evs.iter().copied().filter(|e| !is_notable(e)).collect();
    let of =
        |k: &str| -> Vec<&ChronEvent> { rest.iter().copied().filter(|e| e.kind == k).collect() };

    let mut sentences: Vec<String> = Vec::new();
    // Where and from where the towns rose.
    let f: Vec<&ChronEvent> = evs
        .iter()
        .copied()
        .filter(|e| e.kind == "founding")
        .collect();
    if f.len() >= 3 {
        let share = |n: usize| if n * 4 >= f.len() * 3 { "most" } else { "many" };
        let mut site = String::new();
        for (needle, phrase) in [
            ("two rivers meet", "where two rivers meet"),
            ("mouth of", "at the mouths of rivers"),
            ("river bank", "on river banks"),
            ("bay", "on sheltered bays"),
            ("coast", "on the coast"),
        ] {
            let n = f.iter().filter(|e| e.text.contains(needle)).count();
            if n * 2 > f.len() {
                site = format!("{} of the new towns rose {phrase}", cap(share(n)));
                break;
            }
        }
        let mut mothers: BTreeMap<String, usize> = BTreeMap::new();
        for e in &f {
            if let Some(i) = e.text.find("a colony of [[") {
                let r = &e.text[i + 12..];
                if let Some(j) = r.find("]]") {
                    *mothers.entry(r[..j + 2].to_string()).or_default() += 1;
                }
            }
        }
        let mut m: Vec<(String, usize)> = mothers.into_iter().filter(|x| x.1 >= 2).collect();
        m.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let colonies: usize = m.iter().map(|x| x.1).sum();
        let mothers: Vec<String> = m.iter().take(3).map(|x| x.0.clone()).collect();
        let col = (!mothers.is_empty()).then(|| {
            format!(
                "{} of them were colonies sent out from {}",
                share(colonies),
                list_and(&mothers)
            )
        });
        match (site.is_empty(), col) {
            (false, Some(c)) => sentences.push(format!("{site}, and {c}.")),
            (false, None) => sentences.push(format!("{site}.")),
            (true, Some(c)) => sentences.push(format!(
                "{}.",
                cap(&c.replacen(" of them ", " of the new towns ", 1))
            )),
            (true, None) => {}
        }
    }
    // Ruins.
    let a = of("abandonment");
    if a.len() >= 2 {
        let names: Vec<String> = a
            .iter()
            .filter_map(|e| first_ref(e, "s:"))
            .take(2)
            .map(|k| format!("[[{k}]]"))
            .collect();
        sentences.push(format!(
            "{}, {} more towns were abandoned and fell to ruin, among them {}.",
            cap(&span(&a)),
            count_word(a.len()),
            list_and(&names)
        ));
    } else if let Some(e) = a.first() {
        sentences.push(format!("{}.", cap(&e.text)));
    }
    // Roads that fell silent.
    let closed = of("route")
        .iter()
        .filter(|e| e.text.contains("falls silent"))
        .count();
    if closed > 0 {
        sentences.push(format!(
            "{} old {} fell silent.",
            cap(&count_word(closed)),
            if closed == 1 { "road" } else { "roads" }
        ));
    }
    // Ills.
    let c: Vec<&ChronEvent> = rest.iter().copied().filter(|e| local_climate(e)).collect();
    if !c.is_empty() {
        let d = c.iter().filter(|e| e.text.contains("drought")).count();
        let p = c.iter().filter(|e| e.text.contains("pestilence")).count();
        let o = c.len() - d - p;
        let mut parts = Vec::new();
        if d > 0 {
            parts.push(format!("drought struck {}", times(d)));
        }
        if p > 0 {
            parts.push(format!("pestilence came {}", times(p)));
        }
        if o > 0 {
            parts.push(format!("storm and flood {}", times(o)));
        }
        sentences.push(format!("{}, {}.", cap(&span(&c)), list_and(&parts)));
    }
    // More land bridges.
    let b: Vec<&ChronEvent> = rest.iter().copied().filter(|e| bridge(e)).collect();
    if !b.is_empty() {
        let drowned = b.iter().filter(|e| e.text.contains("drown")).count();
        let bared = b.len() - drowned;
        let mut parts = Vec::new();
        if drowned > 0 {
            parts.push(format!(
                "the rising seas drowned {} more {}",
                count_word(drowned),
                if drowned == 1 {
                    "land bridge"
                } else {
                    "land bridges"
                }
            ));
        }
        if bared > 0 {
            parts.push(format!("falling seas laid bare {} more", count_word(bared)));
        }
        sentences.push(format!("{}, {}.", cap(&span(&b)), list_and(&parts)));
    }
    // Lineages.
    let l = of("culture");
    if !l.is_empty() {
        let split = l
            .iter()
            .filter(|e| e.text.contains("break away") || e.text.contains("of their own"))
            .count();
        let gone = l.len() - split;
        let mut parts = Vec::new();
        if split > 0 {
            parts.push(format!(
                "{} more {} grew apart from their kin",
                count_word(split),
                if split == 1 { "people" } else { "peoples" }
            ));
        }
        if gone > 0 {
            parts.push(format!(
                "{} {} absorbed by their neighbours or passed away",
                count_word(gone),
                if gone == 1 { "was" } else { "were" }
            ));
        }
        sentences.push(format!("{}, {}.", cap(&span(&l)), list_and(&parts)));
    }
    // Peoples spreading.
    let x = of("expansion");
    if spread && !x.is_empty() {
        let mut folks: Vec<String> = Vec::new();
        for e in &x {
            if let Some(k) = first_ref(e, "c:") {
                let t = format!("the [[{k}]]");
                if !folks.contains(&t) {
                    folks.push(t);
                }
            }
        }
        let who = if folks.is_empty() {
            "the people".to_string()
        } else {
            list_and(&folks.iter().take(4).cloned().collect::<Vec<_>>())
        };
        sentences.push(format!("{}, {who} spread into new lands.", cap(&span(&x))));
    }
    let dcl = of("decline");
    if !dcl.is_empty() {
        sentences.push(format!(
            "In {} more {} the people grew fewer.",
            count_word(dcl.len()),
            if dcl.len() == 1 { "land" } else { "lands" }
        ));
    }
    // A time phrase said once: later sentences with the same one drop it.
    let mut seen: Vec<String> = Vec::new();
    for t in &mut sentences {
        if let Some((lead, body)) = t.split_once(", ")
            && (lead.starts_with("In the ") || lead.starts_with("Between the "))
        {
            if seen.iter().any(|x| x == lead) {
                *t = cap(body);
            } else {
                seen.push(lead.to_string());
            }
        }
    }
    let summary = if sentences.is_empty() {
        Vec::new()
    } else {
        vec![sentences.join(" ")]
    };
    let mut nk: Vec<&ChronEvent> = notable;
    nk.sort_by(|a, b| b.kyr_bp.total_cmp(&a.kyr_bp).then(a.key.cmp(&b.key)));
    (summary, nk.into_iter().map(|e| e.key.clone()).collect())
}

/// Event keys of one era, in order.
pub type EraRun = (u32, Vec<String>);

/// The full event log for the appendix: per civilization (after merges) the events of its
/// regions, then "the world" for everything else; each as (era, event keys) runs.
pub fn appendix(doc: &Chronicle, edits: &super::ChronicleEdits) -> Vec<(String, Vec<EraRun>)> {
    let mut taken = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    let group = |keys: Vec<&ChronEvent>| -> Vec<EraRun> {
        let mut runs: Vec<EraRun> = Vec::new();
        for e in keys {
            match runs.last_mut() {
                Some((era, v)) if *era == e.era => v.push(e.key.clone()),
                _ => runs.push((e.era, vec![e.key.clone()])),
            }
        }
        runs
    };
    for (part, chapters) in doc.merged_parts(edits) {
        if !part.key.starts_with("c:") {
            continue;
        }
        let regions: std::collections::BTreeSet<u16> = chapters
            .iter()
            .filter_map(|c| c.key.strip_prefix("r:").and_then(|x| x.parse().ok()))
            .collect();
        let evs: Vec<&ChronEvent> = doc
            .events
            .iter()
            .filter(|e| e.region.is_some_and(|r| regions.contains(&r)))
            .collect();
        if evs.is_empty() {
            continue;
        }
        for e in &evs {
            taken.insert(e.key.clone());
        }
        let title = super::edits::lower_inner_the(&format!(
            "The Annals of {}",
            doc.plain(edits, &part.title)
        ));
        out.push((title, group(evs)));
    }
    let rest: Vec<&ChronEvent> = doc
        .events
        .iter()
        .filter(|e| !taken.contains(&e.key))
        .collect();
    if !rest.is_empty() {
        let title = if out.is_empty() {
            "The Annals"
        } else {
            "The Annals of the Wider World"
        };
        out.push((title.to_string(), group(rest)));
    }
    out
}
