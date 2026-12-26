//! Finds the chronicle edits of a project whose configs this engine writes differently
//! (SPEC §4.5).
//!
//! Edits are stored under a key that includes a fingerprint of the world's config as JSON
//! (`chronicle::world_key`). Engines write that JSON differently, because settings are added
//! and removed, sometimes without a new version number, so the same world gets another key.
//! The file still holds the config as its engine wrote it, which reproduces the old key
//! exactly.
//!
//! Files are untrusted and may list thousands of configs and keys, so both sides meet in an
//! index ([`Worlds`]) instead of being compared pair by pair.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::value::RawValue;
use worldcore::config::WorldConfig;

use crate::chronicle::fingerprint;
use crate::store::ProjectFile;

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
        work::count();
        fingerprint(&serde_json::to_vec(&self.config.sanitized()).unwrap_or_default())
    }
}

/// The worlds of one branch that share a config.
struct Listed {
    /// Position of the first of their candidates.
    order: usize,
    any_time: bool,
    /// Ascending, once the index is complete.
    times: Vec<f64>,
}

impl Listed {
    fn covers(&self, time_myr: f64) -> bool {
        const TOLERANCE_MYR: f64 = 1e-6;
        let next = self.times.partition_point(|&t| {
            work::count();
            t <= time_myr - TOLERANCE_MYR
        });
        self.any_time
            || self
                .times
                .get(next)
                .is_some_and(|&t| t < time_myr + TOLERANCE_MYR)
    }
}

/// Candidates by branch and config fingerprint.
#[derive(Default)]
struct Worlds(HashMap<(u32, String), Listed>);

impl Worlds {
    fn new<'a>(candidates: impl Iterator<Item = (String, &'a Candidate<'a>)>) -> Self {
        let mut worlds = Self::default();
        for (order, (fingerprint, candidate)) in candidates.enumerate() {
            let listed = worlds
                .0
                .entry((candidate.branch, fingerprint))
                .or_insert(Listed {
                    order,
                    any_time: false,
                    times: Vec::new(),
                });
            match candidate.time_myr {
                Some(t) => listed.times.push(t),
                None => listed.any_time = true,
            }
        }
        for listed in worlds.0.values_mut() {
            listed.times.sort_by(f64::total_cmp);
        }
        worlds
    }

    /// The candidates `key` belongs to.
    fn find(&self, key: &Key) -> Option<&Listed> {
        self.0
            .get(&(key.branch, key.fingerprint.to_owned()))
            .filter(|listed| listed.covers(key.time_myr))
    }
}

/// Counts the steps that a crafted file could multiply.
mod work {
    #[cfg(test)]
    thread_local!(pub static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

    #[inline]
    pub fn count() {
        #[cfg(test)]
        STEPS.with(|steps| steps.set(steps.get() + 1));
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

/// `world#fingerprint`, where the world is `branch@time`.
struct Key<'a> {
    world: &'a str,
    branch: u32,
    time_myr: f64,
    fingerprint: &'a str,
}

fn parse_key(key: &str) -> Option<Key<'_>> {
    work::count();
    let (world, fingerprint) = key.rsplit_once('#')?;
    let (branch, time) = world.split_once('@')?;
    Some(Key {
        world,
        branch: branch.parse().ok()?,
        time_myr: time.parse().ok()?,
        fingerprint,
    })
}

/// Moves chronicle edits to the keys this engine looks them up by. `json` is the text `file`
/// was read from.
///
/// Only an exact fingerprint moves edits, so files of any version can be treated alike. Edits
/// of any other world, such as a patched re-run that is no longer listed, keep their key
/// ([`unmatched`]) rather than reach a wrong world.
pub(crate) fn adopt(file: &mut ProjectFile, json: &[u8]) {
    if file.chronicle.is_empty() {
        return;
    }
    let Some(written) = written_configs(file, json) else {
        return;
    };
    let candidates = candidates(file);
    let old: Vec<String> = written
        .iter()
        .map(|config| fingerprint(&compact(config.get())))
        .collect();
    let new: Vec<String> = candidates.iter().map(Candidate::fingerprint).collect();
    let worlds = Worlds::new(old.iter().cloned().zip(&candidates));
    let mut moves: Vec<(usize, String, String)> = file
        .chronicle
        .keys()
        .filter_map(|text| {
            let key = parse_key(text)?;
            let order = worlds.find(&key)?.order;
            (new[order] != key.fingerprint)
                .then(|| (order, text.clone(), format!("{}#{}", key.world, new[order])))
        })
        .collect();
    moves.sort_by_key(|&(order, ..)| order);
    for (_, old, new) in moves {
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
    let candidates = candidates(file);
    let worlds = Worlds::new(candidates.iter().map(|c| (c.fingerprint(), c)));
    file.chronicle
        .iter()
        .filter(|(_, edits)| !edits.is_empty())
        .filter(|(key, _)| parse_key(key).is_none_or(|key| worlds.find(&key).is_none()))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::version::{VersionRelation, check};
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

    /// A setting can be added without a new version number, which changes the keys too.
    #[test]
    fn files_of_this_version_keep_their_notes_too() {
        let text = OLD.replacen("\"0.16.4\"", &format!("{:?}", worldcore::ENGINE_VERSION), 1);
        let file = crate::validate::parse_project(text.as_bytes()).unwrap();
        assert_eq!(check(&file).relation, VersionRelation::Same);
        let rerun = file.finished[1].config.as_ref().unwrap();
        assert_eq!(note(&file, &key_here(&file.config)), Some("original"));
        assert_eq!(note(&file, &key_here(rerun)), Some("re-run"));
        // Notes that fit no world keep their key, and the check reports them.
        let stray = text.replace(RERUN, "0@10#0000000000000000");
        let file = crate::validate::parse_project(stray.as_bytes()).unwrap();
        assert_eq!(note(&file, "0@10#0000000000000000"), Some("re-run"));
        assert_eq!(check(&file).unmatched_chronicles, 1);
    }

    /// Keys that are right already stay as they are.
    #[test]
    fn files_written_by_this_engine_do_not_change() {
        let first = crate::validate::parse_project(OLD.as_bytes()).unwrap();
        let again =
            crate::validate::parse_project(&serde_json::to_vec_pretty(&first).unwrap()).unwrap();
        assert!(again.chronicle.keys().eq(first.chronicle.keys()));
        assert_eq!(check(&again).unmatched_chronicles, 0);
    }

    /// A note under `key`.
    fn notes(text: &str) -> Value {
        json!({ "renames": {}, "notes": { "era:0": text } })
    }

    /// Main branch and a fork at 5 Myr with less ocean, both to 10 Myr and with a world there.
    fn forked() -> Value {
        let mut file = old();
        let mut fork = file["branches"][0].clone();
        fork["id"] = 1.into();
        fork["parent"] = 0.into();
        fork["forkMyr"] = 5.0.into();
        fork["config"]["planet"]["oceanFraction"] = 0.6.into();
        file["branches"].as_array_mut().unwrap().push(fork);
        file["finished"] =
            json!([{ "branch": 0, "timeMyr": 10.0 }, { "branch": 1, "timeMyr": 10.0 }]);
        file
    }

    fn written_fingerprint(config: &Value) -> String {
        fingerprint(&serde_json::to_vec(config).unwrap())
    }

    #[test]
    fn a_fork_with_its_own_config_keeps_its_notes() {
        let mut file = forked();
        let main = written_fingerprint(&file["config"]);
        let fork = written_fingerprint(&file["branches"][1]["config"]);
        assert_ne!(main, fork);
        file["chronicle"] = json!({
            format!("0@10#{main}"): notes("main"),
            format!("1@10#{fork}"): notes("fork"),
        });
        let read = read(&file);
        let here = |config: &WorldConfig| key_here(config).split_off("0@10".len());
        assert_eq!(note(&read, &key_here(&read.config)), Some("main"));
        let fork = here(&read.branches[1].config);
        assert_eq!(note(&read, &format!("1@10{fork}")), Some("fork"));
        assert_eq!((read.chronicle.len(), unmatched(&read)), (2, 0));
    }

    /// The right config is not enough: the branch and, for a re-run, the time must fit too.
    #[test]
    fn notes_of_another_branch_or_time_do_not_move() {
        let mut file = forked();
        let fork = written_fingerprint(&file["branches"][1]["config"]);
        let mut rerun = file["config"].clone();
        rerun["planet"]["oceanFraction"] = 0.55.into();
        file["finished"] = json!([{ "branch": 0, "timeMyr": 10.0, "config": rerun }]);
        let rerun = written_fingerprint(&rerun);
        let strays = [
            format!("0@10#{fork}"),
            format!("1@10#{rerun}"),
            format!("0@9#{rerun}"),
        ];
        file["chronicle"] = strays
            .iter()
            .map(|key| (key.clone(), notes("stray")))
            .chain([(format!("0@10#{rerun}"), notes("re-run"))])
            .collect::<serde_json::Map<_, _>>()
            .into();
        let read = read(&file);
        for key in &strays {
            assert_eq!(note(&read, key), Some("stray"), "{key}");
        }
        let config = read.finished[0].config.as_ref().unwrap();
        assert_eq!(note(&read, &key_here(config)), Some("re-run"));
        assert_eq!((read.chronicle.len(), unmatched(&read)), (4, 3));
        // The same worlds, under the fingerprints of this engine, count the same.
        let here = |config: &WorldConfig| key_here(config).split_off("0@10".len());
        let (fork, rerun) = (here(&read.branches[1].config), here(config));
        let mut moved = read.clone();
        moved.chronicle = [
            format!("0@10{fork}"),
            format!("1@10{rerun}"),
            format!("0@9{rerun}"),
            format!("1@7{fork}"),
            format!("0@10{rerun}"),
        ]
        .map(|key| (key, read.chronicle[&strays[0]].clone()))
        .into();
        assert_eq!(unmatched(&moved), 3);
    }

    /// Worlds are finished with the sanitized config, so that is what their keys name.
    #[test]
    fn keys_name_the_config_that_worlds_are_finished_with() {
        let mut file = old();
        file["config"]["planet"]["radiusEarths"] = 3.0.into();
        file["branches"][0]["config"] = file["config"].clone();
        file["finished"] = json!([{ "branch": 0, "timeMyr": 10.0 }]);
        let written = written_fingerprint(&file["config"]);
        file["chronicle"] = json!({ format!("0@10#{written}"): notes("large") });
        let read = read(&file);
        assert_ne!(
            serde_json::to_value(&read.config).unwrap(),
            serde_json::to_value(read.config.sanitized()).unwrap(),
            "the test needs a config that is changed"
        );
        assert_eq!(note(&read, &key_here(&read.config)), Some("large"));
        assert_eq!(unmatched(&read), 0);
    }

    #[test]
    fn worlds_without_edits_are_not_reported() {
        let mut file = old();
        file["chronicle"] = json!({
            "0@10#0000000000000000": { "renames": {}, "notes": {} },
            "0@10#0000000000000001": notes("stray"),
        });
        assert_eq!(unmatched(&read(&file)), 1);
    }

    /// Many configs times many keys once took minutes, in any mix of branches, times and
    /// equal configs.
    #[test]
    fn the_work_grows_with_the_file_and_not_with_its_square() {
        const WORLDS: usize = 2_000;
        const KEYS: usize = 20_000;
        let mut file = old();
        let mut config = file["config"].clone();
        let mut fingerprints = Vec::new();
        file["finished"] = (0..WORLDS)
            .map(|i| {
                // Every other re-run has the same config and nearly the same time.
                let ocean = if i % 2 == 0 {
                    0.5
                } else {
                    0.1 + 0.0004 * i as f64
                };
                config["planet"]["oceanFraction"] = ocean.into();
                fingerprints.push(written_fingerprint(&config));
                json!({ "branch": 0, "timeMyr": 9.0 + 1e-8 * i as f64, "config": config })
            })
            .collect();
        file["chronicle"] = (0..KEYS)
            .map(|i| {
                let fingerprint = &fingerprints[i % WORLDS];
                let time = 9.0 + 1e-8 * (i % WORLDS) as f64 + 1e-12 * (i / WORLDS) as f64;
                let key = format!("0@{time}#{fingerprint}");
                (key, notes("note"))
            })
            .collect::<serde_json::Map<_, _>>()
            .into();
        let json = serde_json::to_vec(&file).unwrap();
        work::STEPS.set(0);
        let read = crate::validate::parse_project(&json).unwrap();
        assert_eq!((read.chronicle.len(), unmatched(&read)), (KEYS, 0));
        let steps = work::STEPS.get();
        assert!(steps > KEYS);
        assert!(steps < 50 * (WORLDS + KEYS), "{steps} steps");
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
