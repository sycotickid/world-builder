//! Which engine version a saved project was made with, compared with this one (SPEC §4.5).
//!
//! A project stores settings and branch steps, not terrain, so another engine version
//! rebuilds it into a different world. The UI asks for this check before it opens a file.

use std::cmp::Ordering;

use serde::Serialize;

use crate::store::ProjectFile;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VersionRelation {
    Same,
    Older,
    Newer,
    /// The file names no version, or one that has no order against this engine's (such as
    /// two research builds of the same release).
    Unknown,
}

/// Mirrored by `VersionCheck` in `packages/engine-api`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionCheck {
    /// Shortened for display; `None` when the file names no version.
    pub file_version: Option<String>,
    pub engine_version: String,
    pub relation: VersionRelation,
    /// Worlds whose chronicle renames and notes are in the file but belong to no world this
    /// engine can rebuild from it. They stay in the project, unseen.
    pub unmatched_chronicles: usize,
}

/// Compares a project's recorded engine version with this engine's.
pub fn check(file: &ProjectFile) -> VersionCheck {
    let recorded = file.engine_version.as_str();
    VersionCheck {
        file_version: (!recorded.is_empty()).then(|| shown(recorded)),
        engine_version: worldcore::ENGINE_VERSION.into(),
        relation: relation(recorded, worldcore::ENGINE_VERSION),
        unmatched_chronicles: crate::chronicle_keys::unmatched(file),
    }
}

/// Longest engine version kept from a file.
const MAX_VERSION_CHARS: usize = 1_000;

/// A version as a file records it, or `None` when it is damaged: empty, overlong, or with
/// characters that could hide or reorder the text around it, which is shown to the user.
pub(crate) fn readable(recorded: &str) -> Option<&str> {
    let version = recorded.trim_matches(' ');
    let printable = version.bytes().all(|b| (b' '..=b'~').contains(&b));
    (printable && (1..=MAX_VERSION_CHARS).contains(&version.len())).then_some(version)
}

/// A version cut to a length that fits a sentence.
fn shown(version: &str) -> String {
    const MAX_CHARS: usize = 40;
    match version.char_indices().nth(MAX_CHARS) {
        Some((end, _)) => format!("{}…", &version[..end]),
        None => version.into(),
    }
}

/// Explains a file this engine cannot read because a newer engine made it. `value` is the
/// file as plain JSON, so this works when it does not parse as a [`ProjectFile`].
pub(crate) fn newer_file_hint(value: &serde_json::Value) -> Option<String> {
    let recorded = readable(value.get("engineVersion")?.as_str()?)?;
    (relation(recorded, worldcore::ENGINE_VERSION) == VersionRelation::Newer).then(|| {
        let shown = shown(recorded);
        format!(
            "this project was made with engine {shown}, which is newer than this app's engine \
             {}; update the app (in a browser, reload the page) to open it",
            worldcore::ENGINE_VERSION
        )
    })
}

fn relation(recorded: &str, current: &str) -> VersionRelation {
    if recorded == current {
        return VersionRelation::Same;
    }
    match (numbers(recorded), numbers(current)) {
        (Some(a), Some(b)) => match a.cmp(&b) {
            Ordering::Less => VersionRelation::Older,
            Ordering::Greater => VersionRelation::Newer,
            // Only the tags differ. They name research branches, which have no order.
            Ordering::Equal => VersionRelation::Unknown,
        },
        _ => VersionRelation::Unknown,
    }
}

/// The numbers of `major.minor.patch`, optionally followed by `-tag`.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let (numbers, tag) = version.split_once('-').unwrap_or((version, "none"));
    let mut parts = numbers.split('.').map(|part| part.parse::<u32>().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    (parts.next().is_none() && !tag.is_empty()).then_some(numbers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use VersionRelation::*;

    #[test]
    fn versions_are_ordered_by_number_not_by_text() {
        for (recorded, current, expected) in [
            ("0.16.17", "0.16.17", Same),
            ("0.16.9", "0.16.17", Older),
            ("0.9.20", "0.16.0", Older),
            ("0.16.18", "0.16.17", Newer),
            ("1.0.0", "0.16.17", Newer),
            ("0.16.17-r28", "0.16.17", Unknown),
            ("0.16.17", "0.16.17-r28", Unknown),
            ("0.16.18-r28", "0.16.17", Newer),
            ("0.16.16-r25", "0.16.17", Older),
            ("0.16.17-r28", "0.16.17-r28", Same),
            ("0.16.17-r9", "0.16.17-r28", Unknown),
        ] {
            assert_eq!(relation(recorded, current), expected, "{recorded}");
        }
    }

    fn saved_with(version: Option<&str>) -> Vec<u8> {
        let mut file = serde_json::json!({
            "format": 1,
            "name": "T",
            "config": worldcore::config::WorldConfig::default(),
            "branches": [],
        });
        if let Some(version) = version {
            file["engineVersion"] = version.into();
        }
        serde_json::to_vec(&file).unwrap()
    }

    #[test]
    fn damaged_versions_open_as_unknown() {
        for version in [
            serde_json::Value::Null,
            17.into(),
            serde_json::json!({ "major": 0 }),
            "9".repeat(5_000).into(),
            "0.16.\u{200b}4".into(),
            "0.16.4\u{202e}".into(),
            "0.16.4\n".into(),
            "0.16.4-é".into(),
        ] {
            let mut file: serde_json::Value = serde_json::from_slice(&saved_with(None)).unwrap();
            file["engineVersion"] = version.clone();
            let json = serde_json::to_vec(&file).unwrap();
            let c = check(&crate::validate::parse_project(&json).unwrap());
            assert_eq!((c.file_version, c.relation), (None, Unknown), "{version}");
        }
    }

    #[test]
    fn a_deeply_nested_version_opens_as_unknown() {
        let nested = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
        let json = String::from_utf8(saved_with(Some("nested")))
            .unwrap()
            .replace("\"nested\"", &nested);
        let c = check(&crate::validate::parse_project(json.as_bytes()).unwrap());
        assert_eq!((c.file_version, c.relation), (None, Unknown));
    }

    #[test]
    fn long_versions_are_shortened() {
        let c = check_file(Some(&format!("0.1.0-{}", "x".repeat(200))));
        assert_eq!(c.relation, Older);
        assert_eq!(c.file_version.unwrap().chars().count(), 41);
    }

    fn check_file(version: Option<&str>) -> VersionCheck {
        check(&crate::validate::parse_project(&saved_with(version)).unwrap())
    }

    #[test]
    fn files_are_checked_against_this_engine() {
        let older = check_file(Some("0.1.0"));
        assert_eq!(older.file_version.as_deref(), Some("0.1.0"));
        assert_eq!(older.engine_version, worldcore::ENGINE_VERSION);
        assert_eq!(older.relation, Older);
        assert_eq!(check_file(Some(worldcore::ENGINE_VERSION)).relation, Same);
        assert_eq!(check_file(Some("999.0.0")).relation, Newer);
    }

    #[test]
    fn files_without_a_version_open_as_unknown() {
        for version in [None, Some(""), Some("  ")] {
            let c = check_file(version);
            assert_eq!((c.file_version, c.relation), (None, Unknown));
        }
    }

    /// Opening keeps the old version out of the project: only a save records this engine's.
    #[test]
    fn a_reopened_project_is_saved_with_this_engine() {
        let state = crate::state::AppState::default();
        let file = crate::validate::parse_project(&saved_with(Some("0.1.0"))).unwrap();
        let p = crate::api::load(&state, file).unwrap();
        let saved = crate::api::project_file(&state, &p);
        assert_eq!(check(&saved).relation, Same);
    }

    #[test]
    fn recipes_carry_their_version() {
        let mut file = crate::validate::parse_project(&saved_with(None)).unwrap();
        file.engine_version = "0.1.0".into();
        let decoded = crate::store::decode_recipe(&crate::store::encode_recipe(&file)).unwrap();
        assert_eq!(check(&decoded).relation, Older);
    }

    #[test]
    fn an_unreadable_file_from_a_newer_engine_says_so() {
        let with_new_quality = |version: &str| {
            let mut file: serde_json::Value =
                serde_json::from_slice(&saved_with(Some(version))).unwrap();
            file["config"]["quality"] = "colossal".into();
            crate::validate::parse_project(&serde_json::to_vec(&file).unwrap()).unwrap_err()
        };
        let newer = with_new_quality("999.0.0");
        assert!(newer.contains("engine 999.0.0"), "{newer}");
        assert!(newer.contains("update the app"), "{newer}");
        let disguised = with_new_quality("999.0.0\u{202e}");
        assert!(!disguised.contains('\u{202e}'), "{disguised}");
        let older = with_new_quality("0.1.0");
        assert!(older.starts_with("not a Terracana project"), "{older}");
    }

    #[test]
    fn unreadable_versions_are_unknown() {
        for recorded in ["", "x", "0.16", "0.16.17.1", "0.16.17-", "-1.0.0", "0.16.x"] {
            assert_eq!(relation(recorded, "0.16.17"), Unknown, "{recorded}");
        }
    }
}
