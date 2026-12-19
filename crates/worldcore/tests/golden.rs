//! Golden determinism hashes (SPEC §4.6).
//!
//! Generates reference outputs for a fixed set of seeds and compares stage fingerprints
//! against `tests/golden/hashes.txt`. Any intentional output change must bump
//! `ENGINE_VERSION` and re-bless with `TERRAFORGE_BLESS=1 cargo test -p terraforge-worldcore --test golden --release`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use worldcore::config::{Quality, WorldConfig};
use worldcore::hashing::Fingerprint;

const SEEDS: &[&str] = &["aurora-7", "pangaea", "0", "terraforge", "ÿ-unicode-✓"];

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/hashes.txt")
}

/// Collects `name → fingerprint` for every stage of every reference seed.
fn compute() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for seed in SEEDS {
        let cfg = WorldConfig {
            seed: (*seed).into(),
            quality: Quality::Draft,
            ..Default::default()
        };
        for (stage, hash) in golden_stages(&cfg) {
            out.insert(format!("{seed}/{stage}"), hash);
        }
    }
    out
}

fn golden_stages(cfg: &WorldConfig) -> Vec<(&'static str, String)> {
    let mut v = Vec::new();
    let world = worldcore::terrain::noise_world(cfg);
    let mut f = Fingerprint::default();
    f.vec3s(&world.mesh.points)
        .u32s(&world.mesh.triangles.concat())
        .f64s(&world.mesh.area);
    v.push(("mesh", f.hex()));
    let mut f = Fingerprint::default();
    f.f32s(&world.elevation);
    v.push(("noise-elevation", f.hex()));
    v.extend(worldcore::golden::stages(cfg));
    v
}

#[test]
fn golden_hashes() {
    let actual = compute();
    let path = golden_path();
    if std::env::var_os("TERRAFORGE_BLESS").is_some() {
        let mut s = format!("# engine {}\n", worldcore::ENGINE_VERSION);
        for (k, h) in &actual {
            writeln!(s, "{k} {h}").unwrap();
        }
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, s).unwrap();
        return;
    }
    let text =
        std::fs::read_to_string(&path).expect("golden file missing; run with TERRAFORGE_BLESS=1");
    // A re-bless without an engine bump would hide an output change (SPEC §4.5).
    let header = text.lines().next().unwrap_or_default();
    assert_eq!(
        header,
        format!("# engine {}", worldcore::ENGINE_VERSION),
        "golden file was blessed for another engine version: bump ENGINE_VERSION and re-bless"
    );
    let expected: BTreeMap<String, String> = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            l.split_once(' ')
                .map(|(a, b)| (a.to_string(), b.trim().to_string()))
        })
        .collect();
    let mut diffs = Vec::new();
    for (k, h) in &actual {
        match expected.get(k) {
            Some(e) if e == h => {}
            Some(e) => diffs.push(format!("{k}: expected {e}, got {h}")),
            None => diffs.push(format!("{k}: not in golden file (got {h})")),
        }
    }
    assert!(diffs.is_empty(), "determinism drift:\n{}", diffs.join("\n"));
}
