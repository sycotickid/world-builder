//! User edits to a chronicle: renames and notes (SPEC §6.10.1). Edits are stored in the
//! project file next to the recipe and never change simulation output; they are applied
//! when names are displayed (map labels, inspector, exports, the chronicle itself).
//!
//! Entries are addressed by stable keys of the generated data:
//! `s:<settlement id>`, `r:<region id>`, `c:<culture id>`, `m:<chronicle migration index>`,
//! `era:<global era index>`, `ev:<chronicle event index>`, `l:<land index>`, `bd:<backdrop
//! event index>`, plus `preface` and `backdrop` for notes. Chronicle prose refers to entries
//! with tokens `[[key]]` (current name) and `[[key@era]]` (the name form used in that era).
//!
//! **Civilizations** (root cultures, `c:<id>`) are first-class and replaceable: besides a
//! rename and a description (its note, quoted by the book and the Markdown), a civilization
//! can carry its own name list or naming style, from which the names of its settlements,
//! regions and migrations are regenerated ([`ChronicleEdits::resolve_derived`],
//! deterministic), and it can be merged into another civilization (its chapters join that
//! civilization's part of the book and it is called by that name).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Chronicle;
use crate::population::People;
use crate::population::names::{self, Language};
use crate::rng::Key;

/// A user's replacement of a generated civilization's naming.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CivilizationEdit {
    /// Place names to use (largest settlements first); further names are generated in
    /// their style.
    pub names: Vec<String>,
    /// Built-in naming style (language index) to regenerate names with when no name list
    /// is given.
    pub style: Option<u32>,
    /// Merge this civilization into another (root culture id).
    pub merge_into: Option<u16>,
}

impl CivilizationEdit {
    fn is_empty(&self) -> bool {
        self.names.iter().all(|n| n.trim().is_empty())
            && self.style.is_none()
            && self.merge_into.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ChronicleEdits {
    /// Key → new name (or, for events, new title).
    pub renames: BTreeMap<String, String>,
    /// Key → free-text note (for a civilization: its description).
    pub notes: BTreeMap<String, String>,
    /// Civilization key (`c:<root culture>`) → naming replacement / merge.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub civilizations: BTreeMap<String, CivilizationEdit>,
    /// Names regenerated from civilization edits (filled by the host from the world's
    /// people, never read from the project file). Explicit renames take precedence.
    #[serde(skip_deserializing, skip_serializing_if = "BTreeMap::is_empty")]
    pub derived: BTreeMap<String, String>,
    /// Generated people names → current names, for literal names inside generated text
    /// (regional era names, migration names). Filled with `derived`.
    #[serde(skip)]
    pub substitutions: Vec<(String, String)>,
}

impl ChronicleEdits {
    pub fn is_empty(&self) -> bool {
        self.renames.is_empty() && self.notes.is_empty() && self.civilizations.is_empty()
    }

    /// Drops empty names/notes and trims whitespace (so clearing a rename restores the
    /// generated name).
    pub fn normalized(mut self) -> Self {
        let clean = |m: &mut BTreeMap<String, String>| {
            m.retain(|k, v| {
                *v = v.trim().to_string();
                !k.is_empty() && !v.is_empty()
            });
        };
        clean(&mut self.renames);
        clean(&mut self.notes);
        self.civilizations.retain(|k, c| {
            c.names = c
                .names
                .iter()
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty())
                .collect();
            k.starts_with("c:") && !c.is_empty()
        });
        self.derived.clear();
        self.substitutions.clear();
        self
    }

    /// Civilization (root culture) a culture belongs to, after merges.
    pub fn civilization_of(&self, people: &People, culture: u16) -> Option<u16> {
        let mut root = people.cultures.get(usize::from(culture))?.root;
        for _ in 0..8 {
            match self
                .civilizations
                .get(&format!("c:{root}"))
                .and_then(|c| c.merge_into)
            {
                Some(t) if t != root && usize::from(t) < people.cultures.len() => root = t,
                _ => break,
            }
        }
        Some(root)
    }

    /// Fills `derived` and `substitutions` from the civilization edits: names of the
    /// settlements, regions and migrations of a civilization with its own name list or
    /// style, and the names of merged civilizations. A pure function of the people and the
    /// edits.
    pub fn resolve_derived(&mut self, people: &People) {
        self.derived.clear();
        self.substitutions.clear();
        let key = Key(0x7E57_C1F1).derive("civilization-names");
        let mut used: std::collections::BTreeSet<String> = people
            .settlements
            .iter()
            .map(|s| s.name.clone())
            .chain(people.regions.iter().map(|r| r.name.clone()))
            .collect();
        for (ck, civ) in &self.civilizations {
            let Some(root) = ck.strip_prefix("c:").and_then(|x| x.parse::<u16>().ok()) else {
                continue;
            };
            if civ.names.is_empty() && civ.style.is_none() {
                continue;
            }
            let mut namer = super::namegen::NameGen::new(
                key.child(u64::from(root)),
                civ.style.unwrap_or(0),
                &civ.names,
            );
            let in_civ = |c: u16| {
                people
                    .cultures
                    .get(usize::from(c))
                    .is_some_and(|x| x.root == root)
            };
            let mut list: Vec<&crate::population::Settlement> = people
                .settlements
                .iter()
                .filter(|s| in_civ(s.culture))
                .collect();
            list.sort_by_key(|s| (s.ruin, if s.rank == 0 { u32::MAX } else { s.rank }, s.id));
            let regions: Vec<&crate::population::Region> = people
                .regions
                .iter()
                .filter(|r| in_civ(r.culture))
                .collect();
            for s in &list {
                used.remove(&s.name);
            }
            for r in &regions {
                used.remove(&r.name);
            }
            for s in list {
                let name = namer.settlement(u64::from(s.cell), &mut used);
                self.derived.insert(format!("s:{}", s.id), name);
            }
            for r in regions {
                let name = namer.region(u64::from(r.id), &mut used);
                self.derived.insert(format!("r:{}", r.id), name);
            }
            let lang = if civ.names.is_empty() {
                Language::new(key.child(u64::from(root)), civ.style.unwrap_or(0))
            } else {
                Language::from_names(
                    key.child(u64::from(root)),
                    civ.style.unwrap_or(0),
                    &civ.names,
                )
            };
            if !self.renames.contains_key(ck.as_str()) {
                let stem = lang.word(0xF0_0000 + u64::from(root), 4, 7);
                self.derived
                    .insert(ck.clone(), names::capitalize(&lang.folk(&stem)));
            }
        }
        // Merged civilizations are called by their new civilization's name.
        for (ck, civ) in &self.civilizations {
            if let Some(t) = civ.merge_into {
                let tk = format!("c:{t}");
                let name = self
                    .renames
                    .get(&tk)
                    .or_else(|| self.derived.get(&tk))
                    .cloned()
                    .or_else(|| people.cultures.get(usize::from(t)).map(|c| c.name.clone()));
                if let Some(n) = name
                    && !self.renames.contains_key(ck.as_str())
                {
                    self.derived.insert(ck.clone(), n);
                }
            }
        }
        // Literal people names inside generated names and text.
        for c in &people.cultures {
            let k = format!("c:{}", c.id);
            if let Some(new) = self.renames.get(&k).or_else(|| self.derived.get(&k))
                && *new != c.name
                && !c.name.is_empty()
            {
                self.substitutions.push((c.name.clone(), new.clone()));
            }
        }
        // Longest first, so "Velani" is not replaced inside "Velanian".
        self.substitutions
            .sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
        if !self.substitutions.is_empty() {
            let list: &[crate::population::Migration] = if !people.migrations.is_empty() {
                &people.migrations
            } else {
                people
                    .eras
                    .as_ref()
                    .map_or(&[], |e| e.migrations.as_slice())
            };
            for (i, m) in list.iter().enumerate() {
                let n = self.substitute(&m.name);
                if n != m.name {
                    self.derived.insert(format!("m:{i}"), n);
                }
            }
            if let Some(e) = &people.eras {
                for (i, g) in e.global.iter().enumerate() {
                    let n = self.substitute(&g.name);
                    if n != g.name {
                        self.derived.insert(format!("era:{i}"), n);
                    }
                }
            }
        }
    }

    /// Replaces generated people names in literal text by their current names (whole
    /// words only).
    pub fn substitute(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (old, new) in &self.substitutions {
            let mut res = String::with_capacity(out.len());
            let mut rest = out.as_str();
            while let Some(i) = rest.find(old.as_str()) {
                let before = rest[..i].chars().next_back();
                let after = rest[i + old.len()..].chars().next();
                let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                res.push_str(&rest[..i]);
                if word(before) || word(after) {
                    res.push_str(old);
                } else {
                    res.push_str(new);
                }
                rest = &rest[i + old.len()..];
            }
            res.push_str(rest);
            out = res;
        }
        out
    }

    /// The user's name for an entry: an explicit rename, else one regenerated from a
    /// civilization edit.
    pub fn rename(&self, key: &str) -> Option<&str> {
        self.renames
            .get(key)
            .or_else(|| self.derived.get(key))
            .map(String::as_str)
    }

    pub fn note(&self, key: &str) -> Option<&str> {
        self.notes.get(key).map(String::as_str)
    }

    /// Name overrides by entity id, for the map, inspector and exports.
    pub fn overrides(&self) -> NameOverrides {
        let mut o = NameOverrides::default();
        for (k, v) in self.derived.iter().chain(&self.renames) {
            let Some((kind, id)) = k.split_once(':') else {
                continue;
            };
            match kind {
                "s" => {
                    if let Ok(i) = id.parse() {
                        o.settlements.insert(i, v.clone());
                    }
                }
                "r" => {
                    if let Ok(i) = id.parse() {
                        o.regions.insert(i, v.clone());
                    }
                }
                "c" => {
                    if let Ok(i) = id.parse() {
                        o.cultures.insert(i, v.clone());
                    }
                }
                _ => {}
            }
        }
        o
    }
}

/// Renamed settlements, regions and peoples by id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameOverrides {
    pub settlements: BTreeMap<u32, String>,
    pub regions: BTreeMap<u16, String>,
    pub cultures: BTreeMap<u16, String>,
}

impl NameOverrides {
    pub fn is_empty(&self) -> bool {
        self.settlements.is_empty() && self.regions.is_empty() && self.cultures.is_empty()
    }

    pub fn settlement<'a>(&'a self, people: &'a People, id: u32) -> &'a str {
        self.settlements.get(&id).map_or_else(
            || {
                people
                    .settlements
                    .get(id as usize)
                    .map_or("", |s| s.name.as_str())
            },
            String::as_str,
        )
    }

    pub fn region<'a>(&'a self, people: &'a People, id: u16) -> &'a str {
        self.regions.get(&id).map_or_else(
            || {
                people
                    .regions
                    .get(usize::from(id))
                    .map_or("", |r| r.name.as_str())
            },
            String::as_str,
        )
    }

    pub fn culture<'a>(&'a self, people: &'a People, id: u16) -> &'a str {
        self.cultures.get(&id).map_or_else(
            || {
                people
                    .cultures
                    .get(usize::from(id))
                    .map_or("", |c| c.name.as_str())
            },
            String::as_str,
        )
    }

    /// Generated region name → renamed region name (for auto labels, which carry text only).
    pub fn region_text_map(&self, people: &People) -> BTreeMap<String, String> {
        self.regions
            .iter()
            .filter_map(|(&id, new)| {
                people
                    .regions
                    .get(usize::from(id))
                    .map(|r| (r.name.clone(), new.clone()))
            })
            .collect()
    }
}

/// A piece of resolved chronicle text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Span {
    Text(String),
    /// A reference to an entry: its key and the name to display.
    Ref {
        key: String,
        text: String,
    },
}

impl Chronicle {
    /// Current display name of an entry: the user's rename, else the generated name.
    pub fn name_of<'a>(&'a self, edits: &'a ChronicleEdits, key: &str) -> &'a str {
        edits
            .rename(key)
            .or_else(|| self.names.get(key).map(String::as_str))
            .unwrap_or("")
    }

    /// Name of an entry as spoken in era `era` (language drift, Extreme): the era's older
    /// form when it differs from the generated present name, else the current name.
    pub fn name_in_era<'a>(&'a self, edits: &'a ChronicleEdits, key: &str, era: usize) -> &'a str {
        // Names regenerated from a civilization's own name list replace the drift forms.
        if edits.derived.contains_key(key) && !edits.renames.contains_key(key) {
            return self.name_of(edits, key);
        }
        if let (Some(forms), Some(now)) = (self.forms.get(key), self.names.get(key))
            && let Some(f) = forms.get(era)
            && !f.is_empty()
            && f != now
        {
            return f;
        }
        self.name_of(edits, key)
    }

    /// Resolves `[[key]]` / `[[key@era]]` tokens.
    pub fn resolve(&self, edits: &ChronicleEdits, text: &str) -> Vec<Span> {
        let mut out = Vec::new();
        let mut rest = text;
        while let Some(i) = rest.find("[[") {
            let Some(j) = rest[i + 2..].find("]]") else {
                break;
            };
            if i > 0 {
                out.push(Span::Text(rest[..i].to_string()));
            }
            let tok = &rest[i + 2..i + 2 + j];
            let (key, era) = match tok.split_once('@') {
                Some((k, e)) => (k, e.parse::<usize>().ok()),
                None => (tok, None),
            };
            let name = match era {
                Some(e) => self.name_in_era(edits, key, e),
                None => self.name_of(edits, key),
            };
            out.push(Span::Ref {
                key: key.to_string(),
                text: name.to_string(),
            });
            rest = &rest[i + 2 + j + 2..];
        }
        if !rest.is_empty() {
            out.push(Span::Text(rest.to_string()));
        }
        out
    }

    /// Plain text with tokens resolved (and renamed peoples substituted in literal text).
    pub fn plain(&self, edits: &ChronicleEdits, text: &str) -> String {
        let s: String = self
            .resolve(edits, text)
            .into_iter()
            .map(|s| match s {
                Span::Text(t) => edits.substitute(&t),
                Span::Ref { text, .. } => text,
            })
            .collect();
        lower_inner_the(&s)
    }

    /// Book / Markdown grouping after civilization merges: (part, chapters of the part and
    /// of every civilization merged into it).
    pub fn merged_parts<'a>(
        &'a self,
        edits: &ChronicleEdits,
    ) -> Vec<(&'a super::Part, Vec<&'a super::Chapter>)> {
        let target = |key: &str| -> String {
            let mut k = key.to_string();
            for _ in 0..8 {
                match edits.civilizations.get(&k).and_then(|c| c.merge_into) {
                    Some(t)
                        if format!("c:{t}") != k
                            && self.parts.iter().any(|p| p.key == format!("c:{t}")) =>
                    {
                        k = format!("c:{t}");
                    }
                    _ => break,
                }
            }
            k
        };
        let mut out: Vec<(&super::Part, Vec<&super::Chapter>)> = Vec::new();
        for p in &self.parts {
            if target(&p.key) == p.key {
                out.push((p, p.chapters.iter().collect()));
            }
        }
        for p in &self.parts {
            let t = target(&p.key);
            if t != p.key
                && let Some(o) = out.iter_mut().find(|o| o.0.key == t)
            {
                o.1.extend(p.chapters.iter());
            }
        }
        out
    }

    /// Display text of an event: the user's title when renamed, else its resolved text.
    pub fn event_text(&self, edits: &ChronicleEdits, ev: &super::ChronEvent) -> String {
        edits
            .rename(&ev.key)
            .map_or_else(|| self.plain(edits, &ev.text), str::to_string)
    }

    /// An event as a sentence for a list: its text with its causes folded in ("…, in the
    /// wake of the great drought").
    pub fn event_line(&self, edits: &ChronicleEdits, ev: &super::ChronEvent) -> String {
        let mut t = self.event_text(edits, ev);
        if let Some(a) = &ev.after {
            t.push_str(", ");
            t.push_str(&self.plain(edits, a));
        }
        t
    }
}

/// "the Age of the X" inside a sentence: a "The " that follows a lowercase word, a comma,
/// a semicolon, a colon or an opening bracket is lowercased (names keep "The" at a sentence start
/// and in headings).
pub fn lower_inner_the(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("The ") {
        out.push_str(&rest[..i]);
        let prev = out.chars().last();
        let starts_word = prev.is_none_or(|c| c.is_whitespace() || c == '(');
        let before = out.chars().rev().find(|c| !c.is_whitespace());
        let lower = starts_word
            && prev.is_some()
            && before.is_some_and(|c| c.is_lowercase() || matches!(c, ',' | ';' | ':' | '('));
        out.push_str(if lower { "the " } else { "The " });
        rest = &rest[i + 4..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod the_tests {
    #[test]
    fn inner_the() {
        let f = super::lower_inner_the;
        assert_eq!(f("The Age of Iron came."), "The Age of Iron came.");
        assert_eq!(
            f("people knew The Age of the Essanen"),
            "people knew the Age of the Essanen"
        );
        assert_eq!(f("Done. The Age began"), "Done. The Age began");
        assert_eq!(
            f("ages: The A, The B and The C"),
            "ages: the A, the B and the C"
        );
        assert_eq!(f("OtherThe X"), "OtherThe X");
    }
}
