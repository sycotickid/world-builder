//! Project files and shareable recipes. A project stores only its recipe (config, branch
//! operations, finished-world times) plus user annotations; everything else is regenerated
//! deterministically on open (SPEC §10).

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::progress::{Ctx, StageResult};

pub const EXTENSION: &str = "terracana";
/// Earlier builds saved `.terraforge` files; still listed and opened.
pub const LEGACY_EXTENSIONS: [&str; 1] = ["terraforge"];

pub fn is_project_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|x| x.to_str())
        .is_some_and(|x| x == EXTENSION || LEGACY_EXTENSIONS.contains(&x))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchOp {
    pub id: u32,
    pub name: String,
    pub parent: Option<u32>,
    pub fork_myr: f64,
    pub config: WorldConfig,
    pub end_myr: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishedRef {
    pub branch: u32,
    pub time_myr: f64,
    /// Phase F config the world was finished with (re-runs may patch it); absent in older
    /// files, which re-finish with the branch config.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<WorldConfig>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFile {
    pub format: u32,
    /// Engine that last saved the file; empty when the file does not say (`version::check`).
    #[serde(default, deserialize_with = "lenient_version")]
    pub engine_version: String,
    pub name: String,
    pub config: WorldConfig,
    pub branches: Vec<BranchOp>,
    #[serde(default)]
    pub finished: Vec<FinishedRef>,
    #[serde(default)]
    pub annotations: Option<serde_json::Value>,
    /// PNG data URL.
    #[serde(default)]
    pub thumbnail: Option<String>,
    /// Chronicle renames and notes per finished world (key: `chronicle::world_key`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub chronicle:
        std::collections::BTreeMap<String, worldcore::population::chronicle::ChronicleEdits>,
}

/// Anything but a readable text is no version, so that a damaged version gets the notice of an
/// unknown one instead of making the project unreadable. Taken as raw text first, which has no
/// nesting limit.
fn lenient_version<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let written = Box::<serde_json::value::RawValue>::deserialize(d)?;
    let text: Option<String> = serde_json::from_str(written.get()).ok();
    Ok(text
        .as_deref()
        .and_then(crate::version::readable)
        .unwrap_or_default()
        .into())
}

pub fn branch_ops(h: &History) -> Vec<BranchOp> {
    let mut v: Vec<BranchOp> = h
        .branches
        .iter()
        .map(|b| BranchOp {
            id: b.id,
            name: b.name.clone(),
            parent: b.parent,
            fork_myr: b.fork_myr,
            config: b.config.clone(),
            end_myr: b.end_myr(),
        })
        .collect();
    v.sort_by_key(|b| b.id);
    v
}

/// Rebuilds a history by replaying branch operations in id order (parents first).
pub fn replay(config: &WorldConfig, ops: &[BranchOp], ctx: &Ctx) -> StageResult<History> {
    let mut h = History::new(config);
    let mut ops = ops.to_vec();
    ops.sort_by_key(|b| b.id);
    for op in &ops {
        let id = match op.parent {
            None => 0,
            Some(p) => {
                let id = h.fork(p, op.fork_myr, op.config.clone(), op.name.clone());
                if id != op.id {
                    // Ids are sequential; a mismatch means a corrupted file. Keep going with
                    // the id the history assigned.
                    eprintln!("branch id {} replayed as {id}", op.id);
                }
                id
            }
        };
        h.run(id, op.end_myr, ctx)?;
    }
    Ok(h)
}

const RECIPE_PREFIX: &str = "TF1.";

pub fn encode_recipe(file: &ProjectFile) -> String {
    let mut f = file.clone();
    f.annotations = None;
    f.thumbnail = None;
    f.chronicle.clear();
    let json = serde_json::to_vec(&f).expect("serializable");
    format!(
        "{RECIPE_PREFIX}{}",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json)
    )
}

pub fn decode_recipe(s: &str) -> Result<ProjectFile, String> {
    let body = s
        .trim()
        .strip_prefix(RECIPE_PREFIX)
        .ok_or("not a Terracana recipe (expected TF1. prefix)")?;
    if body.len() > crate::validate::MAX_FILE_BYTES / 3 * 4 + 4 {
        return Err("recipe is too large".into());
    }
    let json = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(body)
        .map_err(|e| format!("bad recipe encoding: {e}"))?;
    crate::validate::read_project(&json, "bad recipe")
}

/// File-name-safe stem.
pub fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() { "world".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipe_round_trip() {
        let config = WorldConfig::default();
        let f = ProjectFile {
            format: 1,
            engine_version: "x".into(),
            name: "Test".into(),
            config: config.clone(),
            branches: vec![BranchOp {
                id: 0,
                name: "main".into(),
                parent: None,
                fork_myr: 0.0,
                config,
                end_myr: 10.0,
            }],
            finished: vec![],
            annotations: None,
            thumbnail: None,
            chronicle: Default::default(),
        };
        let r = encode_recipe(&f);
        let back = decode_recipe(&r).unwrap();
        assert_eq!(back.name, "Test");
        assert_eq!(back.branches.len(), 1);
    }

    #[test]
    fn replay_reproduces_forks() {
        let config = WorldConfig {
            quality: worldcore::config::Quality::Draft,
            ..Default::default()
        };
        let mut h = History::new(&config);
        h.run(0, 30.0, &Ctx::silent()).unwrap();
        let mut hot = config.clone();
        hot.tectonics.mantle_heat = 2.0;
        let f = h.fork(0, 15.0, hot, "hot".into());
        h.run(f, 30.0, &Ctx::silent()).unwrap();
        let r = replay(&config, &branch_ops(&h), &Ctx::silent()).unwrap();
        assert_eq!(r.branches.len(), 2);
        assert_eq!(r.branch(f).unwrap().head, h.branch(f).unwrap().head);
    }
}
