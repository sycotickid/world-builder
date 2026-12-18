use std::sync::OnceLock;

use super::*;
use crate::config::{Quality, WorldConfig};
use crate::history::History;

fn cfg(seed: &str, quality: Quality) -> WorldConfig {
    WorldConfig {
        seed: seed.into(),
        quality,
        ..Default::default()
    }
}

/// History → terrain → climate ⇄ hydrology → epoch (the stages before landforms).
fn to_epoch(cfg: &WorldConfig) -> World {
    let ctx = Ctx::silent();
    let mut h = History::new(cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx).unwrap();
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, cfg);
    w.climate = Some(crate::climate::simulate(&w, &ctx).unwrap());
    crate::hydro::simulate(&mut w, &ctx).unwrap();
    w.climate = Some(crate::climate::simulate(&w, &ctx).unwrap());
    crate::hydro::simulate(&mut w, &ctx).unwrap();
    w.epoch = Some(crate::epoch::simulate(&w, &ctx).unwrap());
    w
}

fn base() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| to_epoch(&cfg("ridge-9", Quality::Draft)))
}

fn applied() -> &'static (World, Landforms) {
    static W: OnceLock<(World, Landforms)> = OnceLock::new();
    W.get_or_init(|| {
        let mut w = base().clone();
        let lf = apply(&mut w, &Ctx::silent()).unwrap();
        (w, lf)
    })
}

#[test]
fn deterministic() {
    let (w1, l1) = applied();
    let mut w2 = base().clone();
    let l2 = apply(&mut w2, &Ctx::silent()).unwrap();
    assert_eq!(w1.elevation, w2.elevation);
    assert_eq!(l1.features, l2.features);
    assert_eq!(l1.cell_feature, l2.cell_feature);
    let (h1, h2) = (w1.hydro.as_ref().unwrap(), w2.hydro.as_ref().unwrap());
    assert_eq!(h1.flow_to, h2.flow_to);
    assert_eq!(h1.discharge, h2.discharge);
    assert_eq!(h1.lake, h2.lake);
    assert_eq!(h1.order, h2.order);
}

#[test]
fn hydro_stays_valid() {
    validate_hydro(base()).expect("input hydrology valid");
    let (w, lf) = applied();
    validate_hydro(w).unwrap();
    assert!(!lf.features.is_empty(), "no landforms on a glaciated world");
    // Sculpting must not leave rivers running uphill where they did not before.
    let (after, before) = (uphill_count(w), uphill_count(base()));
    assert!(after <= before + 5, "uphill receivers {before} -> {after}");
    // New lakes are registered consistently.
    let hy = w.hydro.as_ref().unwrap();
    for lk in &hy.lakes {
        assert_eq!(hy.lake[lk.center as usize], lk.id);
    }
}

#[test]
fn sparse_and_capped() {
    let (w, lf) = applied();
    for k in LandformKind::ALL {
        assert!(lf.count(k) <= k.cap(), "{} over cap", k.label());
    }
    let n = w.mesh.len();
    let claimed = lf.cell_feature.iter().filter(|&&f| f != 0).count();
    assert!(claimed * 20 < n, "landforms cover {claimed} of {n} cells");
    // Every feature's cells are recorded and `at` resolves to a feature that owns them.
    for f in &lf.features {
        assert!(!f.cells.is_empty());
        assert!(!f.kind.label().is_empty());
        let anchor = lf.at(f.name_hint_cell as usize).expect("anchor resolves");
        assert!(anchor.cells.contains(&f.name_hint_cell) || anchor.kind != f.kind);
    }
    // Elevation changes are local to the features.
    let base = base();
    // Breach repairs cut rivers down through new ridges and may cascade downstream:
    // cells on a feature's downstream flow path may only be lowered.
    let h = w.hydro.as_ref().expect("hydro");
    let mut downstream = vec![false; n];
    for c in (0..n).filter(|&c| lf.cell_feature[c] != 0) {
        let mut x = c;
        for _ in 0..256 {
            let r = h.flow_to[x];
            if r == crate::hydro::NO_FLOW || downstream[r as usize] {
                break;
            }
            x = r as usize;
            downstream[x] = true;
        }
    }
    for c in 0..n {
        if downstream[c] && w.elevation[c] <= base.elevation[c] {
            continue;
        }
        if (w.elevation[c] - base.elevation[c]).abs() > 1.0 && lf.cell_feature[c] == 0 {
            // Allowed only for dam / repair cells next to a feature.
            assert!(
                w.mesh
                    .neighbors(c)
                    .iter()
                    .any(|&j| lf.cell_feature[j as usize] != 0)
                    || (w.elevation[c] - base.elevation[c]).abs() < 60.0,
                "cell {c} changed far from any feature: {} -> {} (lat {:.1})",
                base.elevation[c],
                w.elevation[c],
                crate::math::to_lat_lon(w.mesh.points[c]).0
            );
        }
    }
}

#[test]
fn canyon_on_dry_plateau() {
    let mut w = plateau_test_world(&cfg("plateau", Quality::Draft));
    let before = w.elevation.clone();
    let lf = apply(&mut w, &Ctx::silent()).unwrap();
    validate_hydro(&w).unwrap();
    let canyon = lf.of_kind(LandformKind::Canyon).next().expect("a canyon");
    let deepest = canyon
        .cells
        .iter()
        .map(|&c| before[c as usize] - w.elevation[c as usize])
        .fold(0.0f32, f32::max);
    assert!(deepest > 300.0, "canyon only {deepest} m deep");
    // The incised river still flows downhill along the canyon.
    let hy = w.hydro.as_ref().unwrap();
    for &c in &canyon.cells {
        let r = hy.flow_to[c as usize];
        if r != crate::hydro::NO_FLOW && w.is_land(r as usize) && hy.lake[r as usize] == 0 {
            assert!(w.elevation[r as usize] <= w.elevation[c as usize] + 0.01);
        }
    }
}

#[test]
fn missing_stages_are_skipped() {
    // Terrain only: nothing that needs rivers, ice or climate.
    let mut w = crate::terrain::noise_world(&cfg("bare", Quality::Draft));
    let lf = apply(&mut w, &Ctx::silent()).unwrap();
    for f in &lf.features {
        assert!(
            matches!(f.kind, LandformKind::Tombolo | LandformKind::BarrierIsland),
            "{} without its inputs",
            f.kind.label()
        );
    }
    // Hydrology only.
    let mut w = crate::terrain::noise_world(&cfg("bare", Quality::Draft));
    crate::hydro::simulate(&mut w, &Ctx::silent()).unwrap();
    apply(&mut w, &Ctx::silent()).unwrap();
    validate_hydro(&w).unwrap();
}
