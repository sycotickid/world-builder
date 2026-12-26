//! Finds the chronicle edits of a project saved by another engine version (SPEC §4.5).
//!
//! Edits are stored under a key that includes a fingerprint of the world's config as JSON
//! (`chronicle::world_key`). Engine versions write that JSON differently, because settings are
//! added and removed, so the same world gets another key. The file still holds the config as
//! its engine wrote it, which reproduces the old key exactly.

use serde::Deserialize;
use serde_json::value::RawValue;
use worldcore::config::WorldConfig;

use crate::chronicle::fingerprint;
use crate::store::ProjectFile;
use crate::version::{VersionRelation, check_relation};

/// The configs of a project file as text.
#[derive(Deserialize)]
struct WrittenFile<'a> {
    #[serde(borrow)]
    config: &'a RawValue,
    #[serde(borrow)]
    branches: Vec<WrittenConfig<'a>>,
    #[serde(borrow, default)]
    finished: Vec<WrittenConfig<'a>>,
}

#[derive(Deserialize)]
struct WrittenConfig<'a> {
    #[serde(borrow, default)]
    config: Option<&'a RawValue>,
}

/// A config that worlds of the project may have been finished with.
struct Candidate<'a> {
    branch: u32,
    /// `None`: a branch's own config, valid at any time.
    time_myr: Option<f64>,
    config: &'a WorldConfig,
}

impl Candidate<'_> {
    /// Fingerprint of the config as this engine uses it (`api::finish` sanitizes it).
    fn fingerprint(&self) -> String {
        fingerprint(&serde_json::to_vec(&self.config.sanitized()).unwrap_or_default())
    }

    fn covers(&self, branch: u32, time_myr: f64) -> bool {
        self.branch == branch && self.time_myr.is_none_or(|t| (t - time_myr).abs() < 1e-6)
    }
}

/// Branch configs first, then those of patched re-runs, in file order.
fn candidates(file: &ProjectFile) -> Vec<Candidate<'_>> {
    let branches = file.branches.iter().map(|b| Candidate {
        branch: b.id,
        time_myr: None,
        // The main branch is replayed with the project's config (`History::new`).
        config: if b.id == 0 { &file.config } else { &b.config },
    });
    let patched = file.finished.iter().filter_map(|f| {
        f.config.as_ref().map(|config| Candidate {
            branch: f.branch,
            time_myr: Some(f.time_myr),
            config,
        })
    });
    branches.chain(patched).collect()
}

/// The [`candidates`]' configs as written in the file, in the same order.
fn written_configs<'a>(file: &ProjectFile, json: &'a [u8]) -> Option<Vec<&'a RawValue>> {
    let written: WrittenFile = serde_json::from_slice(json).ok()?;
    let mut configs = Vec::new();
    for (b, w) in file.branches.iter().zip(&written.branches) {
        configs.push(if b.id == 0 { written.config } else { w.config? });
    }
    configs.extend(written.finished.iter().filter_map(|f| f.config));
    Some(configs)
}

/// JSON without the whitespace of a pretty-printed file, as `chronicle::world_key` hashes it.
fn compact(json: &str) -> Vec<u8> {
    let (mut in_string, mut escaped) = (false, false);
    json.bytes()
        .filter(|&b| {
            if in_string {
                in_string = escaped || b != b'"';
                escaped = !escaped && b == b'\\';
                return true;
            }
            in_string = b == b'"';
            !b.is_ascii_whitespace()
        })
        .collect()
}

/// `branch@time#fingerprint` → branch, time and the two parts around `#`.
fn parse_key(key: &str) -> Option<(u32, f64, &str, &str)> {
    let (world, fingerprint) = key.rsplit_once('#')?;
    let (branch, time) = world.split_once('@')?;
    Some((branch.parse().ok()?, time.parse().ok()?, world, fingerprint))
}

/// Moves chronicle edits to the keys this engine looks them up by, in a file from another
/// engine version. `json` is the text `file` was read from.
///
/// Only an exact fingerprint moves edits. Edits of any other world, such as a patched re-run
/// that is no longer listed, keep their key ([`unmatched`]) rather than reach a wrong world.
pub(crate) fn adopt(file: &mut ProjectFile, json: &[u8]) {
    if file.chronicle.is_empty() || check_relation(file) == VersionRelation::Same {
        return;
    }
    let Some(written) = written_configs(file, json) else {
        return;
    };
    let mut moves = Vec::new();
    for (candidate, written) in candidates(file).iter().zip(written) {
        let old = fingerprint(&compact(written.get()));
        let new = candidate.fingerprint();
        if old == new {
            continue;
        }
        for key in file.chronicle.keys() {
            if let Some((branch, time, world, fingerprint)) = parse_key(key)
                && fingerprint == old
                && candidate.covers(branch, time)
            {
                moves.push((key.clone(), format!("{world}#{new}")));
            }
        }
    }
    for (old, new) in moves {
        // Two worlds can become one here, when they differed in a setting this engine does
        // not know. The first keeps the key; the other's edits stay where they are.
        if !file.chronicle.contains_key(&new)
            && let Some(edits) = file.chronicle.remove(&old)
        {
            file.chronicle.insert(new, edits);
        }
    }
}

/// Number of worlds with chronicle edits that no world rebuilt from `file` will show.
pub(crate) fn unmatched(file: &ProjectFile) -> usize {
    if file.chronicle.is_empty() {
        return 0;
    }
    let candidates: Vec<_> = candidates(file)
        .into_iter()
        .map(|c| (c.fingerprint(), c))
        .collect();
    let shown = |key: &str| {
        parse_key(key).is_some_and(|(branch, time, _, fingerprint)| {
            candidates
                .iter()
                .any(|(f, c)| f == fingerprint && c.covers(branch, time))
        })
    };
    file.chronicle
        .iter()
        .filter(|(key, edits)| !edits.is_empty() && !shown(key))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// Saved by engine 0.16.4, which wrote no `planetAgeGyr` and `secularCooling`: a world
    /// at 10 Myr, its re-run with less ocean, and a note on each.
    const OLD: &str = include_str!("../tests/data/project-0.16.4.terracana");
    const ORIGINAL: &str = "0@10#d525b3f545cfc259";
    const RERUN: &str = "0@10#895fbac37d1bf727";

    fn old() -> Value {
        serde_json::from_str(OLD).unwrap()
    }

    /// Reads a file whose text has the key order `serde_json::Value` gives it.
    fn read(value: &Value) -> ProjectFile {
        crate::validate::parse_project(&serde_json::to_vec_pretty(value).unwrap()).unwrap()
    }

    /// The key, in this engine, of a world finished with `config` at 10 Myr.
    fn key_here(config: &WorldConfig) -> String {
        let json = serde_json::to_vec(&config.sanitized()).unwrap();
        format!("0@10#{}", fingerprint(&json))
    }

    fn note<'a>(file: &'a ProjectFile, key: &str) -> Option<&'a str> {
        Some(file.chronicle.get(key)?.notes.values().next()?.as_str())
    }

    #[test]
    fn a_real_old_file_keeps_each_worlds_notes() {
        let written: Value = old();
        assert_eq!(written["engineVersion"], "0.16.4");
        assert!(written["config"]["tectonics"].get("planetAgeGyr").is_none());
        let file = crate::validate::parse_project(OLD.as_bytes()).unwrap();
        let rerun = file.finished[1].config.as_ref().unwrap();
        assert_eq!(note(&file, &key_here(&file.config)), Some("original"));
        assert_eq!(note(&file, &key_here(rerun)), Some("re-run"));
        assert_eq!((file.chronicle.len(), unmatched(&file)), (2, 0));
    }

    /// The notes of a re-run whose config is gone must not reach the world that is left.
    #[test]
    fn notes_of_an_unlisted_rerun_stay_apart() {
        let start = OLD.find("\"finished\": [").unwrap();
        let end = OLD.find("\"annotations\"").unwrap();
        let both = format!(
            "{}\"finished\": [{{\"branch\": 0, \"timeMyr\": 10.0}}],\n  {}",
            &OLD[..start],
            &OLD[end..]
        );
        let file = crate::validate::parse_project(both.as_bytes()).unwrap();
        assert_eq!(note(&file, &key_here(&file.config)), Some("original"));
        assert_eq!(note(&file, RERUN), Some("re-run"));
        assert_eq!(unmatched(&file), 1);
        // Even when they are the only notes at that time.
        let rerun_only = both.replace(ORIGINAL, "0@5#d525b3f545cfc25a");
        let file = crate::validate::parse_project(rerun_only.as_bytes()).unwrap();
        assert_eq!(note(&file, &key_here(&file.config)), None);
        assert_eq!(note(&file, RERUN), Some("re-run"));
        assert_eq!(unmatched(&file), 2);
    }

    #[test]
    fn files_of_this_version_are_left_alone() {
        let text = OLD.replacen("\"0.16.4\"", &format!("{:?}", worldcore::ENGINE_VERSION), 1);
        let file = crate::validate::parse_project(text.as_bytes()).unwrap();
        assert_eq!(check_relation(&file), VersionRelation::Same);
        assert_eq!(note(&file, ORIGINAL), Some("original"));
        assert_eq!(note(&file, RERUN), Some("re-run"));
    }

    /// A newer project: `configs[0]` is the branch's, the others are patched re-runs. Every
    /// world has a note naming its position.
    fn newer(configs: &[Value]) -> Value {
        let mut file = old();
        file["engineVersion"] = "999.0.0".into();
        file["config"] = configs[0].clone();
        file["branches"][0]["config"] = configs[0].clone();
        file["finished"] = configs
            .iter()
            .enumerate()
            .map(|(i, c)| match i {
                0 => json!({ "branch": 0, "timeMyr": 10.0 }),
                _ => json!({ "branch": 0, "timeMyr": 10.0, "config": c }),
            })
            .collect();
        file["chronicle"] = Value::Object(
            configs
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let key = format!("0@10#{}", fingerprint(&serde_json::to_vec(c).unwrap()));
                    let edits =
                        json!({ "renames": {}, "notes": { "era:0": format!("world {i}") } });
                    (key, edits)
                })
                .collect(),
        );
        file
    }

    fn with(mut config: Value, group: &str, name: &str, value: Value) -> Value {
        config[group][name] = value;
        config
    }

    #[test]
    fn settings_of_a_newer_engine_do_not_lose_notes() {
        let base = with(old()["config"].clone(), "planet", "ringMass", 0.25.into());
        let rerun = with(base.clone(), "planet", "oceanFraction", 0.6.into());
        let file = read(&newer(&[base, rerun]));
        let rerun = file.finished[1].config.as_ref().unwrap();
        assert_eq!(note(&file, &key_here(&file.config)), Some("world 0"));
        assert_eq!(note(&file, &key_here(rerun)), Some("world 1"));
        assert_eq!(unmatched(&file), 0);
    }

    /// Worlds that differ only in a setting this engine does not know become the same world.
    #[test]
    fn worlds_that_become_one_keep_both_notes() {
        let base = with(old()["config"].clone(), "planet", "ringMass", 0.25.into());
        let rerun = with(base.clone(), "planet", "ringMass", 0.5.into());
        let file = read(&newer(&[base, rerun]));
        assert_eq!(note(&file, &key_here(&file.config)), Some("world 0"));
        assert_eq!((file.chronicle.len(), unmatched(&file)), (2, 1));
        assert!(
            file.chronicle
                .values()
                .any(|e| e.notes["era:0"] == "world 1")
        );
    }

    #[test]
    fn compact_removes_only_formatting() {
        let value = json!({ "a b": "x \" y \\", "c": [1.0, " \t{", null] });
        let pretty = serde_json::to_string_pretty(&value).unwrap();
        assert_eq!(compact(&pretty), serde_json::to_vec(&value).unwrap());
    }
}
