use std::sync::OnceLock;

use super::*;
use crate::config::{Quality, WorldConfig};
use crate::history::History;
use crate::hydro::NO_FLOW;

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
    crate::hydro::route(&mut w, &ctx).unwrap();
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

/// Towers need a wet climate: meltwater that arrives from an ice sheet is not enough.
#[test]
fn meltwater_raises_no_karst_towers() {
    let mut w = base().clone();
    let n = w.mesh.len();
    let geology = w.geology.as_mut().unwrap();
    geology
        .lith_top
        .fill(crate::tectonics::strata::Lith::Carbonate as u8);
    geology.karst_myr.fill(10.0);
    w.epoch.as_mut().unwrap().t_ann.fill(25.0);
    let hydro = w.hydro.as_mut().unwrap();
    hydro.runoff_mm.fill(1000.0);
    let towers = |melt_mm: f32| {
        let mut hydro = w.hydro.clone().unwrap();
        hydro.melt_mm = vec![melt_mm; n];
        let mut s = Sculpt::new(&w, w.elevation.clone(), Some(hydro));
        let mut t = Trace::new(n);
        layered::karst(&mut s, &mut t);
        t.tower.iter().filter(|&&tower| tower).count()
    };
    assert!(towers(0.0) > 0);
    assert_eq!(towers(400.0), 0);
}

/// A river under the ice follows its pressure, but it cannot come out above where it went in.
#[test]
fn water_that_leaves_the_ice_above_its_entry_is_invalid() {
    let mut w = base().clone();
    let n = w.mesh.len();
    let hy = w.hydro.as_mut().unwrap();
    let mut donors = vec![0; n];
    for &to in hy.flow_to.iter().filter(|&&to| to != NO_FLOW) {
        donors[to as usize] += 1;
    }
    let dry = |c: usize| w.elevation[c] >= 0.0 && hy.lake[c] == 0 && !hy.is_under_ice(c);
    let near_lake = |c: usize| w.mesh.neighbors(c).iter().any(|&j| !dry(j as usize));
    let onward = |c: usize| {
        let next = hy.flow_to[c];
        (next != NO_FLOW && dry(next as usize) && donors[next as usize] == 1)
            .then_some(next as usize)
    };
    let way = |spring: usize| {
        let entry = onward(spring)?;
        let bed = onward(entry)?;
        let exit = onward(bed)?;
        (dry(spring) && donors[spring] == 0 && !near_lake(exit))
            .then_some([spring, entry, bed, exit])
    };
    let [spring, entry, bed, exit] = (0..n).find_map(way).unwrap();
    hy.under_ice[entry] = true;
    hy.under_ice[bed] = true;
    w.elevation[bed] = w.elevation[spring] + 500.0;
    validate_hydro(&w).unwrap();
    w.elevation[exit] = w.elevation[spring] + 100.0;
    let error = validate_hydro(&w).unwrap_err();
    assert!(error.contains(&format!("from {bed} to {exit}")), "{error}");
}

/// Only a planet without an ocean may have a sink that holds no lake.
#[test]
fn a_dry_sink_without_a_lake_is_invalid_beside_an_ocean() {
    let mut w = base().clone();
    let n = w.mesh.len();
    let hy = w.hydro.as_mut().unwrap();
    let mut fed = vec![false; n];
    for &to in hy.flow_to.iter().filter(|&&to| to != NO_FLOW) {
        fed[to as usize] = true;
    }
    let spring = (0..n)
        .find(|&c| w.elevation[c] >= 0.0 && hy.lake[c] == 0 && !fed[c])
        .unwrap();
    hy.flow_to[spring] = NO_FLOW;
    hy.discharge[spring] = 0.0;
    let error = validate_hydro(&w).unwrap_err();
    assert!(
        error.contains(&format!("land cell {spring} is a sink")),
        "{error}"
    );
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

fn with(f: impl Fn(&mut crate::config::LandformsConfig)) -> Landforms {
    let mut w = base().clone();
    f(&mut w.config.landforms);
    apply(&mut w, &Ctx::silent()).unwrap()
}

#[test]
fn all_recorded_labels_limited() {
    let (_, lf) = applied();
    let labelled = lf.labelled();
    assert!(labelled.len() <= 30, "default labels {}", labelled.len());
    assert_eq!(
        labelled.len(),
        lf.features.len().min(30),
        "labels fill the budget"
    );
    // Label ranks are 0..n without gaps.
    for (i, f) in labelled.iter().enumerate() {
        assert_eq!(f.label_rank, Some(i as u32));
    }
    // A wider label budget labels more but records the same features.
    let l150 = with(|c| c.max_labelled = 150);
    assert_eq!(l150.features.len(), lf.features.len());
    assert_eq!(l150.cell_feature, lf.cell_feature);
    assert!(l150.labelled().len() >= labelled.len());
    assert_eq!(l150.labelled().len(), lf.features.len().min(150));
    let l10 = with(|c| c.max_labelled = 10);
    assert!(l10.labelled().len() <= 10);
    // Out-of-range settings clamp; still deterministic.
    assert_eq!(with(|c| c.max_labelled = 1000).features, l150.features);
}

#[test]
fn optional_per_kind_cap() {
    let (_, lf) = applied();
    let capped = with(|c| c.per_kind_cap = Some(4));
    assert!(capped.features.len() <= lf.features.len());
    for k in LandformKind::ALL {
        assert!(capped.count(k) <= k.cap(), "{} over cap", k.label());
    }
    let tight = with(|c| c.per_kind_cap = Some(1));
    for k in LandformKind::ALL {
        assert!(
            tight.count(k) <= k.cap_for(Some(1)),
            "{} over cap",
            k.label()
        );
    }
}

#[test]
fn cap_scaling() {
    assert_eq!(LandformKind::AlluvialFan.cap_for(None), usize::MAX);
    assert_eq!(LandformKind::AlluvialFan.cap_for(Some(4)), 4);
    assert_eq!(LandformKind::Esker.cap_for(Some(4)), 3);
    assert_eq!(LandformKind::AlluvialFan.cap_for(Some(8)), 8);
    assert_eq!(LandformKind::Esker.cap_for(Some(1)), 1);
    assert_eq!(LandformKind::Mesa.cap_for(None), usize::MAX);
    assert_eq!(LandformKind::Mesa.cap_for(Some(4)), 3);
    // Calderas are detected from the magmatism fields too: no limit by default.
    assert_eq!(LandformKind::Caldera.cap_for(None), usize::MAX);
    assert_eq!(LandformKind::Caldera.cap_for(Some(4)), 2);
}

#[test]
fn capped_and_local() {
    let (w, lf) = applied();
    for k in LandformKind::ALL {
        assert!(lf.count(k) <= k.cap_for(None), "{} over cap", k.label());
    }
    let n = w.mesh.len();
    let claimed = lf.cell_feature.iter().filter(|&&f| f != 0).count();
    assert!(claimed * 10 < n, "landforms cover {claimed} of {n} cells");
    // Every feature's cells are recorded and `at` resolves to a feature that owns them.
    for f in &lf.features {
        assert!(!f.cells.is_empty());
        assert!(!f.kind.label().is_empty());
        let anchor = lf.at(f.name_hint_cell as usize).expect("anchor resolves");
        assert!(anchor.cells.contains(&f.name_hint_cell) || anchor.kind != f.kind);
    }
    // Elevation changes stay inside the process domains: former ice beds, river
    // corridors and lakes, coasts, and the features themselves, plus two cells of
    // spill-over (fans, valley walls), and basins filled behind any dam a process raised.
    let base = base();
    let ep = base.epoch.as_ref().unwrap();
    let h0 = base.hydro.as_ref().unwrap();
    let coast = |c: usize| {
        w.mesh
            .neighbors(c)
            .iter()
            .any(|&j| base.is_land(j as usize) != base.is_land(c))
    };
    // Layered cover: caprock over weak strata (scarp retreat) and exposed limestone (karst).
    let layered = |c: usize| {
        base.geology.as_ref().is_some_and(|g| {
            use crate::tectonics::strata::Lith;
            g.lith_top.len() == n && {
                let k = Lith::from_u8(g.lith_top[c]);
                (k.resistant() && g.weak_below_m[c] > 0.0) || k == Lith::Carbonate
            }
        })
    };
    let mut dom: Vec<bool> = (0..n)
        .map(|c| {
            lf.cell_feature[c] != 0
                || layered(c)
                || ep.ice_lgm[c] >= 0.5
                || h0.order[c] > 0
                || h0.lake[c] != 0
                || coast(c)
        })
        .collect();
    // Outwash trains: meltwater carries its load up to 8 cells down the flow paths that
    // leave a former ice margin, channelled or not.
    for c in (0..n).filter(|&c| ep.ice_lgm[c] >= 0.5) {
        for &j in w.mesh.neighbors(c) {
            let mut cur = j as usize;
            for _ in 0..8 {
                dom[cur] = true;
                match h0.flow_to[cur] {
                    crate::hydro::NO_FLOW => break,
                    r => cur = r as usize,
                }
            }
        }
    }
    for _ in 0..2 {
        dom = (0..n)
            .map(|c| dom[c] || w.mesh.neighbors(c).iter().any(|&j| dom[j as usize]))
            .collect();
    }
    for fill in &lf.basin_fills {
        let outlet = fill.spill_outlet as usize;
        if fill.spill_outlet != crate::hydro::NO_FLOW
            && w.elevation[outlet] > base.elevation[outlet]
        {
            dom[fill.cell as usize] = true;
        }
    }
    let changed = (0..n)
        .filter(|&c| (w.elevation[c] - base.elevation[c]).abs() > 1.0)
        .count();
    assert!(changed > 0, "nothing sculpted");
    for c in 0..n {
        if (w.elevation[c] - base.elevation[c]).abs() <= 1.0 {
            continue;
        }
        assert!(
            dom[c],
            "cell {c} changed outside any process domain: {} -> {} (lat {:.1})",
            base.elevation[c],
            w.elevation[c],
            crate::math::to_lat_lon(w.mesh.points[c]).0
        );
    }
}

#[test]
fn glacial_features_lie_on_former_ice() {
    let (w, lf) = applied();
    let ep = base().epoch.as_ref().unwrap();
    let iced_near = |c: usize| {
        ep.ice_lgm[c] >= 0.5
            || w.mesh
                .neighbors(c)
                .iter()
                .any(|&j| ep.ice_lgm[j as usize] >= 0.5)
    };
    use LandformKind as K;
    for f in &lf.features {
        if matches!(
            f.kind,
            K::Fjord | K::FingerLake | K::TerminalMoraine | K::DrumlinField | K::Esker
        ) {
            let on = f.cells.iter().filter(|&&c| iced_near(c as usize)).count();
            assert!(on > 0, "{} off the former ice", f.kind.label());
        }
    }
}

#[test]
fn depression_pass_is_identity_without_edits() {
    let w = base();
    let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let depressions = basins::resolve(&mut s, |_, _, _| true);
    assert!(depressions.lakes.is_empty());
    assert!(depressions.fills.is_empty());
    assert_eq!(s.e, w.elevation);
    let (h0, h1) = (w.hydro.as_ref().unwrap(), s.hy.as_ref().unwrap());
    assert_eq!(h0.flow_to, h1.flow_to);
    assert_eq!(h0.discharge, h1.discharge);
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
    // Terrain only: every process needs rivers, ice or climate.
    let mut w = crate::terrain::noise_world(&cfg("bare", Quality::Draft));
    let e0 = w.elevation.clone();
    let lf = apply(&mut w, &Ctx::silent()).unwrap();
    assert!(lf.features.is_empty(), "features without their inputs");
    assert_eq!(w.elevation, e0);
    // Hydrology only: no glacial or coastal (wind-driven) features.
    let mut w = crate::terrain::noise_world(&cfg("bare", Quality::Draft));
    crate::hydro::simulate(&mut w, &Ctx::silent()).unwrap();
    let lf = apply(&mut w, &Ctx::silent()).unwrap();
    validate_hydro(&w).unwrap();
    use LandformKind as K;
    for f in &lf.features {
        assert!(
            !matches!(
                f.kind,
                K::Fjord
                    | K::FingerLake
                    | K::TerminalMoraine
                    | K::MoraineIsland
                    | K::MoraineForeland
                    | K::OutwashPlain
                    | K::Spit
                    | K::BarrierIsland
                    | K::Tombolo
                    | K::SeaCliff
            ),
            "{} without its inputs",
            f.kind.label()
        );
    }
}

#[test]
fn mesas_and_karst_emerge_from_the_layered_cover() {
    use crate::tectonics::strata::Lith;
    for k in [
        LandformKind::Mesa,
        LandformKind::Karst,
        LandformKind::SinkholePlain,
    ] {
        assert!(!k.placed(), "{} must be detected, not placed", k.label());
    }
    let (_, lf) = applied();
    let g = base().geology.as_ref().unwrap();
    for f in &lf.features {
        let c = f.name_hint_cell as usize;
        let lith = Lith::from_u8(g.lith_top[c]);
        match f.kind {
            // Anchored on a surviving cap of resistant rock over weak strata.
            LandformKind::Mesa => {
                assert!(
                    lith.resistant() && g.weak_below_m[c] > 0.0,
                    "mesa on {lith:?}"
                )
            }
            // Anchored on exposed limestone.
            LandformKind::Karst | LandformKind::SinkholePlain => {
                assert_eq!(lith, Lith::Carbonate, "karst on {lith:?}")
            }
            _ => {}
        }
    }
}

#[test]
fn calderas_emerge_from_magma_fields() {
    // A strong, recent silicic magma supply under thick continental crust collapses a
    // caldera there; with the supply switched off, none forms at that site.
    let mut w = base().clone();
    let n = w.mesh.len();
    let site = (0..n)
        .filter(|&c| {
            w.elevation[c] > 400.0
                && w.hydro.as_ref().unwrap().lake[c] == 0
                && w.hydro.as_ref().unwrap().order[c] == 0
                && w.epoch.as_ref().unwrap().ice[c] < 0.5
                && w.mesh
                    .neighbors(c)
                    .iter()
                    .all(|&j| w.elevation[j as usize] > 100.0)
        })
        .max_by(|&a, &b| w.elevation[a].total_cmp(&w.elevation[b]).then(b.cmp(&a)))
        .expect("a highland site");
    {
        let g = w.geology.as_mut().unwrap();
        assert!(g.has_volcanism(n));
        for c in 0..n {
            g.magma_flux[c] = 0.0;
            g.eruption_age_myr[c] = crate::tectonics::volcanism::NEVER_MYR;
        }
        g.crust[site] = crate::tectonics::CrustType::Continental as u8;
        g.thickness[site] = 45.0;
        g.magma_flux[site] = 400.0;
        g.magma_silicic[site] = 0.8;
        g.eruption_age_myr[site] = 0.0;
    }
    let lf = apply(&mut w, &Ctx::silent()).unwrap();
    let cal: Vec<&Landform> = lf.of_kind(LandformKind::Caldera).collect();
    assert_eq!(cal.len(), 1, "one caldera from one magma system");
    assert_eq!(cal[0].name_hint_cell as usize, site);
    // ≈ 1600 km³ per cycle: a Yellowstone-sized caldera (≈ 40 km across).
    assert!(
        (30.0..60.0).contains(&cal[0].length_km),
        "{}",
        cal[0].length_km
    );
    assert!(w.elevation[site] < base().elevation[site]);
    validate_hydro(&w).expect("hydrology valid after collapse");
}

#[test]
fn finished_rivers_and_lakes_agree_with_the_ground() {
    for seed in ["cedar", "larch", "dr-26", "quartz"] {
        let mut w = to_epoch(&cfg(seed, Quality::Draft));
        let fills = apply(&mut w, &Ctx::silent()).unwrap().basin_fills;
        validate_hydro(&w).unwrap_or_else(|error| panic!("{seed}: {error}"));
        // Rivers are done cutting when pits are filled: no fill stands above its way out.
        for fill in fills {
            let (ground, way_out) = (fill.cell as usize, fill.spill_outlet as usize);
            let hy = w.hydro.as_ref().unwrap();
            let above = w.elevation[ground] - w.elevation[way_out].max(hy.lake_level[way_out]);
            assert!(above < 1.0, "{seed}: fill {above} m above its way out");
        }
    }
}

/// Checks every big river that crosses a moraine on former sea floor; returns how many.
fn check_rivers_cut_risen_moraines(seed: &str, w: &World) -> usize {
    let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let mut t = Trace::new(s.n());
    ice::run(&mut s, &mut t);
    let emerged: Vec<usize> = (0..s.n())
        .filter(|&c| w.elevation[c] < 0.0 && s.e[c] > 20.0)
        .collect();
    rivers::settle(&mut s, &mut t, &Ctx::silent()).unwrap();
    let mut mouths = 0;
    for c in emerged {
        let Some(r) = s.rcv(c).filter(|_| s.lake(c) == 0) else {
            continue;
        };
        if s.q(c) >= 1000.0 {
            let water = s.water_surface(r).max(edit::LAND_FLOOR);
            assert!(s.e[c] >= edit::LAND_FLOOR, "{seed}: cell {c} became sea");
            assert!(
                s.e[c] - water < rivers::MIN_CUT,
                "{seed}: cell {c} still dammed"
            );
            mouths += 1;
        }
    }
    mouths
}

/// Not every world has such a river, and which ones do changes with the plate history.
#[test]
fn rivers_cut_moraines_that_rose_out_of_the_sea() {
    let mut mouths = check_rivers_cut_risen_moraines("ridge-9", base());
    for seed in ["dr-26", "thistle"] {
        let w = to_epoch(&cfg(seed, Quality::Draft));
        mouths += check_rivers_cut_risen_moraines(seed, &w);
    }
    assert!(mouths > 0, "no big river crosses a moraine from the sea");
}

#[test]
fn no_sediment_is_left_behind_a_dam_the_river_cut() {
    let mut w = to_epoch(&cfg("thistle", Quality::Draft));
    let before = w.elevation.clone();
    apply(&mut w, &Ctx::silent()).unwrap();
    let hy = w.hydro.as_ref().unwrap();
    let mut rivers = 0;
    for c in (0..w.mesh.len()).filter(|&c| hy.order[c] > 0 && hy.discharge[c] >= 1000.0) {
        let r = hy.flow_to[c] as usize;
        if !w.is_land(c) || !w.is_land(r) || hy.lake[c] != 0 || hy.lake[r] != 0 {
            continue;
        }
        rivers += 1;
        let raised = w.elevation[c] - before[c];
        let drop = w.elevation[c] - w.elevation[r];
        let added = drop.min(drop - (before[c] - before[r]));
        assert!(
            raised < 20.0 || added < 65.0,
            "cell {c}: {raised} m of new ground end in a drop of {drop} m, {added} m of it new"
        );
    }
    assert!(rivers > 50, "only {rivers} cells of big rivers");
}

/// Makes a lake of two cells of a river out of its first and third cell, 10 m deep, at the
/// level of the third. The second lies dry between them, exactly at that level. Returns the
/// world, the dry cell and a cell beside it from which water does not come back to the lake.
fn lake_in_two_parts() -> (World, usize, usize) {
    let mut w = base().clone();
    let s = Sculpt::new(&w, w.elevation.clone(), w.hydro.clone());
    let is_dry = |c: usize| w.is_land(c) && s.lake(c) == 0;
    let neighbors = |c: usize| w.mesh.neighbors(c).iter().map(|&j| j as usize);
    let (path, beside) = rivers_by_size(&w)
        .into_iter()
        .map(|c| s.path_down(c, 4))
        .filter(|path| path.len() == 4 && path.iter().all(|&c| is_dry(c)))
        .filter(|path| {
            let holds = |c: usize| path.contains(&c) || w.elevation[c] >= w.elevation[path[2]];
            neighbors(path[0]).chain(neighbors(path[2])).all(holds)
        })
        .find_map(|path| {
            let leads_away = |j: usize| s.path_down(j, 1000).iter().all(|c| !path.contains(c));
            let beside = neighbors(path[1]).find(|&j| is_dry(j) && leads_away(j))?;
            Some((path, beside))
        })
        .expect("a river in a valley, with a slope beside it that drains elsewhere");
    drop(s);
    let (upper, dry, lower, outlet) = (path[0], path[1], path[2], path[3]);
    let level = w.elevation[lower];
    w.elevation[upper] = level - 10.0;
    w.elevation[dry] = level;
    w.elevation[lower] = level - 10.0;
    let area_km2 = w.cell_area_km2(upper) + w.cell_area_km2(lower);
    let hy = w.hydro.as_mut().unwrap();
    let id = hy.lakes.len() as u32 + 1;
    for c in [upper, lower] {
        hy.lake[c] = id;
        hy.lake_level[c] = level;
    }
    hy.lakes.push(crate::hydro::Lake {
        id,
        level,
        endorheic: false,
        salt: false,
        outlet: outlet as u32,
        area_km2,
        center: lower as u32,
        depth_m: 10.0,
        inflow_m3s: hy.discharge[lower],
        outflow_m3s: hy.discharge[lower],
    });
    (w, dry, beside)
}

#[test]
fn parts_of_a_lake_may_meet_over_a_dry_cell_at_its_level() {
    let (w, dry, beside) = lake_in_two_parts();
    let check = |height: f32, leads_to: Option<usize>| {
        let mut w = w.clone();
        w.elevation[dry] += height;
        let hy = w.hydro.as_mut().unwrap();
        if let Some(to) = leads_to {
            hy.flow_to[dry] = to as u32;
        }
        // More than any slope around the lake brings to the dry cell.
        hy.discharge[dry] = 1e9;
        validate_hydro(&w)
    };
    check(0.0, None).unwrap();
    assert!(check(0.01, None).is_err());
    let error = check(0.0, Some(beside)).unwrap_err();
    assert!(error.contains("sends"), "{error}");
}

#[test]
fn an_outwash_plain_needs_ground_the_rivers_left() {
    let w = base();
    let land = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let cells: Vec<usize> = (0..w.mesh.len())
        .map(|site| land.rings(&[site], 2, |j| w.elevation[j] > 0.0))
        .find(|around| around.len() == 19)
        .expect("a site away from the coast")
        .into_iter()
        .map(|(c, _)| c)
        .collect();
    let plains = |cells_cut: usize| {
        let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
        let mut t = Trace::new(s.n());
        for (index, &c) in cells.iter().enumerate() {
            // Thickest at the center, so that all cells belong to one plain.
            t.outwash[c] = if index == 0 { 60.0 } else { 50.0 };
            t.lgm_ice[c] = true;
            t.cut_dam[c] = if index < cells_cut { t.outwash[c] } else { 0.0 };
        }
        detect::run(&mut s, &t, &[]);
        let plain = |f: &&Landform| f.kind == LandformKind::OutwashPlain;
        s.features.iter().filter(plain).count()
    };
    assert_eq!(plains(0), 1);
    assert_eq!(plains(15), 1, "a fifth of the plain is left");
    assert_eq!(plains(18), 0, "a twentieth of the plain is left");
    assert_eq!(plains(cells.len()), 0);
}

/// The base world with its ice gone and a thaw on all ground, since no lake lies on ice.
fn thawed() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        let mut w = base().clone();
        let climate = w.climate.as_mut().unwrap();
        climate.ice_thickness.fill(0.0);
        for months in climate
            .temp
            .iter_mut()
            .filter(|m| m.iter().all(|&t| t <= 0.0))
        {
            months[6] = 1.0;
        }
        crate::hydro::route(&mut w, &Ctx::silent()).unwrap();
        w
    })
}

/// That world with every open lake that drains into a river dammed 100 m high.
fn dammed() -> (Sculpt<'static>, Vec<u32>) {
    let w = thawed();
    let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let hy = w.hydro.as_ref().unwrap();
    let mut dams = Vec::new();
    for lake in hy.lakes.iter().filter(|l| !l.endorheic) {
        let outlet = lake.outlet as usize;
        if hy.lake[outlet] == 0 && w.is_land(outlet) {
            s.e[outlet] += 100.0;
            dams.push(lake.id);
        }
    }
    assert!(dams.len() > 5, "only {} lakes to dam", dams.len());
    (s, dams)
}

#[test]
fn a_dammed_lake_rises_to_its_new_spill_point() {
    let (mut s, dams) = dammed();
    let before = s.hy.clone().unwrap();
    let fills = basins::resolve(&mut s, |_, _, _| false).fills;
    let after = crate::hydro::reroute(s.w, &s.e, before.clone(), &Ctx::silent()).unwrap();
    let dam_count = dams.len();
    let (mut risen, mut flooded) = (0, 0);
    for id in dams {
        let lake = &before.lakes[id as usize - 1];
        let center = lake.center as usize;
        if after.lake[center] == 0 || after.lakes[after.lake[center] as usize - 1].endorheic {
            continue;
        }
        let raised = &after.lakes[after.lake[center] as usize - 1];
        assert!(raised.level >= lake.level, "lake {id} fell");
        risen += usize::from(raised.level > lake.level + 1.0);
        assert!(
            raised.level <= lake.level + 100.1,
            "lake {id} above its dam"
        );
        flooded += (0..s.n())
            .filter(|&c| after.lake[c] == raised.id && before.lake[c] == 0)
            .count();
    }
    assert!(2 * risen > dam_count, "{risen} of {dam_count} lakes rose");
    assert!(flooded > 0, "the lakes flooded no new ground");
    let drowned = |f: &&BasinFill| before.lake[f.spill_outlet as usize] != 0;
    assert_eq!(fills.iter().filter(drowned).count(), 0);
}

/// Lays `depth` m of moraine on a cell.
fn lay_moraine(s: &mut Sculpt<'_>, t: &mut Trace, c: usize, depth: f32) {
    t.preglacial_bed[c] = s.e[c];
    t.moraine[c] = depth;
    s.e[c] += depth;
}

/// The base world with the ice gone at the same time everywhere: cells iced above this
/// glacial index are free since then, and `f32::INFINITY` means since the glacial maximum.
fn deglaciated(ice_onset: f32) -> World {
    let mut w = base().clone();
    w.epoch.as_mut().unwrap().ice_onset.fill(ice_onset);
    w
}

/// River cells whose receiver is a river cell on land, by falling discharge.
fn rivers_by_size(w: &World) -> Vec<usize> {
    let s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let mut rivers: Vec<usize> = (0..s.n())
        .filter(|&c| s.order(c) > 0 && s.path_down(c, 6).len() == 6)
        .collect();
    rivers.sort_by(|&a, &b| s.q(b).total_cmp(&s.q(a)).then(a.cmp(&b)));
    rivers
}

/// Ground left above the old bed of `cells[0]` when its river met 100 m of moraine on
/// each of `cells`.
fn moraine_left(w: &World, cells: &[usize]) -> f32 {
    let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let mut t = Trace::new(s.n());
    for &c in cells {
        lay_moraine(&mut s, &mut t, c, 100.0);
    }
    rivers::cut_dams(&mut s, &mut t);
    assert!(!rivers::cut_dams(&mut s, &mut t), "cut twice");
    let c = cells[0];
    let left = s.e[c] - w.elevation[c];
    assert_eq!(t.moraine[c], 100.0, "the moraine beside the river is gone");
    assert!((t.cut_dam[c] - (100.0 - left)).abs() < 0.01);
    left
}

#[test]
fn rivers_cut_glacial_dams_they_had_time_for() {
    let w = deglaciated(f32::INFINITY);
    let rivers = rivers_by_size(&w);
    let q = |c: usize| w.hydro.as_ref().unwrap().discharge[c];
    let cut = rivers.partition_point(|&c| q(c) > 0.0 && moraine_left(&w, &[c]) < 0.01);
    let (last, first_dammed) = (rivers[cut - 1], rivers[cut]);
    assert!(moraine_left(&w, &[first_dammed]) > 99.9);
    // About 20,000 years through a dam 20 km wide, on cells more than 100 km apart.
    assert!(q(last) > 100.0 && q(first_dammed) < 400.0, "{}", q(last));
    let s = Sculpt::new(&w, w.elevation.clone(), w.hydro.clone());
    assert!(moraine_left(&w, &s.path_down(last, 6)) < 0.01);
}

#[test]
fn rivers_have_only_the_time_since_the_ice_left() {
    let early = deglaciated(f32::INFINITY);
    let late = deglaciated(0.0);
    let river = rivers_by_size(&early)[0];
    assert!(moraine_left(&early, &[river]) < 0.01);
    assert!(moraine_left(&late, &[river]) > 99.9);
}

/// Where the sea has returned, no ice stands today, however cold it is.
#[test]
fn rivers_cut_moraines_on_sea_floor_since_the_sea_came_back() {
    let mut w = deglaciated(0.0);
    let river = rivers_by_size(&w)[0];
    w.elevation[river] = -20.0;
    let mut s = Sculpt::new(&w, w.elevation.clone(), w.hydro.clone());
    let mut t = Trace::new(s.n());
    lay_moraine(&mut s, &mut t, river, 900.0);
    let below = s.rcv(river).unwrap();
    s.e[below] = 1.0;
    assert!(rivers::cut_dams(&mut s, &mut t));
    assert_eq!(s.e[river], 1.0);
}

#[test]
fn rivers_cut_down_to_the_water_below_them() {
    let w = deglaciated(f32::INFINITY);
    let river = rivers_by_size(&w)[0];
    let mut s = Sculpt::new(&w, w.elevation.clone(), w.hydro.clone());
    let mut t = Trace::new(s.n());
    lay_moraine(&mut s, &mut t, river, 100.0);
    let below = s.rcv(river).unwrap();
    s.e[below] = w.elevation[river] + 40.0;
    assert!(rivers::cut_dams(&mut s, &mut t));
    assert_eq!(s.e[river], s.e[below]);
}

#[test]
fn cuts_take_what_is_left_on_the_old_bed_and_no_rock() {
    let w = deglaciated(f32::INFINITY);
    let river = rivers_by_size(&w)[0];
    let ground_left = |sediment: f32, lava: f32, washed_away: f32| {
        let mut s = Sculpt::new(&w, w.elevation.clone(), w.hydro.clone());
        let mut t = Trace::new(s.n());
        lay_moraine(&mut s, &mut t, river, 100.0);
        t.fluvial_dep[river] = sediment;
        s.e[river] += sediment + lava - washed_away;
        let below = s.rcv(river).unwrap();
        s.e[below] -= 50.0;
        rivers::cut_dams(&mut s, &mut t);
        s.e[river] - w.elevation[river]
    };
    assert!(ground_left(9.0, 0.0, 0.0).abs() < 0.01);
    assert!((ground_left(9.0, 30.0, 0.0) - 30.0).abs() < 0.01);
    assert!(ground_left(0.0, 0.0, 60.0).abs() < 0.01);
}

/// The base world without ice but for one sheet that lay across the valley of river cell `dam`
/// while the glacial index was above 0.3.
fn with_ice_across(dam: usize) -> World {
    let mut w = base().clone();
    let reach = 1.5 * w.mesh.spacing;
    let covered: Vec<bool> = (0..w.mesh.len())
        .map(|c| w.mesh.dist(dam, c) <= reach)
        .collect();
    let epoch = w.epoch.as_mut().unwrap();
    for (c, &covered) in covered.iter().enumerate() {
        epoch.ice_lgm[c] = f32::from(u8::from(covered));
        epoch.ice_onset[c] = if covered { 0.3 } else { f32::INFINITY };
    }
    w
}

/// A river dammed by ice until it broke out, with the flood cells that ended below the ground
/// the ice had left before any deposit.
fn scoured_by_floods() -> (Sculpt<'static>, Trace, Vec<usize>) {
    fn sculpted(w: &World) -> (Sculpt<'_>, Trace) {
        let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
        let mut t = Trace::new(s.n());
        ice::run(&mut s, &mut t);
        (s, t)
    }
    static W: OnceLock<World> = OnceLock::new();
    let w = W.get_or_init(|| {
        rivers_by_size(base())
            .into_iter()
            .map(with_ice_across)
            .find(|w| !sculpted(w).1.flood_paths.is_empty())
            .expect("ice across a river dams a lake that breaks out")
    });
    let (s, t) = sculpted(w);
    let scoured = (0..s.n())
        .filter(|&c| t.flood[c] > t.moraine[c] + t.outwash[c] + 5.0)
        .collect();
    (s, t, scoured)
}

#[test]
fn a_megaflood_lowers_the_bed_that_dams_are_cut_to() {
    let (s, t, scoured) = scoured_by_floods();
    assert!(!scoured.is_empty(), "no flood cut below the old bed");
    for c in 0..s.n() {
        assert!(
            t.preglacial_bed[c] <= s.e[c],
            "the bed of cell {c} is {} m above its ground",
            t.preglacial_bed[c] - s.e[c]
        );
    }
}

#[test]
fn sediment_in_a_flood_channel_is_cut_down_to_the_scoured_ground() {
    let (mut s, mut t, scoured) = scoured_by_floods();
    let mut cut_to_scoured_ground = 0;
    for c in scoured {
        let Some(below) = s.rcv(c).filter(|_| s.lake(c) == 0 && s.e[c] >= 0.0) else {
            continue;
        };
        let scoured_ground = s.e[c];
        s.hy.as_mut().unwrap().discharge[c] = 20_000.0;
        t.outwash[c] += 1.0;
        t.fluvial_dep[c] = 40.0;
        s.e[c] += 41.0;
        rivers::cut_dams(&mut s, &mut t);
        let water = s.water_surface(below).max(edit::LAND_FLOOR);
        let left = s.e[c] - scoured_ground.max(water);
        assert!(left < rivers::MIN_CUT, "{left} m left on cell {c}");
        cut_to_scoured_ground += usize::from(scoured_ground > water);
    }
    assert!(cut_to_scoured_ground > 0);
}

#[test]
fn the_ground_under_a_lake_is_not_cut() {
    let w = &deglaciated(f32::INFINITY);
    let hy = w.hydro.as_ref().unwrap();
    // Meters cut from moraine that stands 50 m above the water below the cell.
    let cut = |c: usize| {
        let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
        let mut t = Trace::new(s.n());
        let below = s.rcv(c).unwrap();
        let depth = s.water_surface(below).max(s.e[c]) + 50.0 - s.e[c];
        lay_moraine(&mut s, &mut t, c, depth);
        let laid = s.e[c];
        rivers::cut_dams(&mut s, &mut t);
        assert!((laid - s.e[c] - t.cut_dam[c]).abs() < 0.01);
        t.cut_dam[c]
    };
    let lake_ends: Vec<usize> = (0..w.mesh.len())
        .filter(|&c| hy.lake[c] != 0 && hy.discharge[c] >= 1000.0)
        .filter(|&c| {
            let lake = &hy.lakes[hy.lake[c] as usize - 1];
            !lake.endorheic && hy.flow_to[c] == lake.outlet && w.is_land(lake.outlet as usize)
        })
        .collect();
    assert!(!lake_ends.is_empty(), "no open lake with a big outflow");
    for c in lake_ends {
        assert!(cut(c) == 0.0, "the bed of a lake was cut at cell {c}");
    }
    let river = rivers_by_size(w).into_iter().find(|&c| hy.lake[c] == 0);
    assert!(cut(river.unwrap()) >= 49.0);
}

/// River cells with a donor whose only way out leads through them, up to 40 m higher.
fn narrow_valleys(w: &World) -> Vec<(usize, usize)> {
    let s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let enclosed = |c: usize, above: usize| {
        let mut around = s.mesh.neighbors(above).iter().map(|&j| j as usize);
        s.lake(above) == 0 && around.all(|j| j == c || s.e[j] > s.e[above] + 40.0)
    };
    rivers_by_size(w)
        .into_iter()
        .filter(|&c| s.lake(c) == 0)
        .filter_map(|c| {
            let mut donors = s.donors_of(c).iter().map(|&d| d as usize);
            donors.find(|&above| enclosed(c, above)).map(|d| (c, d))
        })
        .collect()
}

#[test]
fn a_big_river_empties_its_dammed_lake_and_a_small_one_does_not() {
    let w = &deglaciated(f32::INFINITY);
    let hy = w.hydro.as_ref().unwrap();
    let valleys = narrow_valleys(w);
    // Water (m) on the ground above a moraine that stands 40 m higher than that ground.
    let depths = |min_m3s: f32, max_m3s: f32| -> Vec<f32> {
        valleys
            .iter()
            .filter(|&&(c, _)| (min_m3s..max_m3s).contains(&hy.discharge[c]))
            .take(10)
            .map(|&(c, above)| {
                let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
                let mut t = Trace::new(s.n());
                let depth = s.e[above] - s.e[c] + 40.0;
                lay_moraine(&mut s, &mut t, c, depth);
                rivers::settle(&mut s, &mut t, &Ctx::silent()).unwrap();
                s.water_surface(above) - w.elevation[above]
            })
            .collect()
    };
    let (small, big) = (depths(10.0, 100.0), depths(1000.0, f32::INFINITY));
    assert!(
        !small.is_empty() && small.iter().all(|&d| d > 15.0),
        "{small:?}"
    );
    assert!(!big.is_empty() && big.iter().all(|&d| d == 0.0), "{big:?}");
}

/// A dam behind a higher one stands under water until the river empties that lake.
#[test]
fn rivers_cut_dams_that_emerge_from_an_emptied_lake() {
    let w = &deglaciated(f32::INFINITY);
    let hy = w.hydro.as_ref().unwrap();
    let (mut emerged, mut upper_dams_cut) = (0, 0);
    for &upper in rivers_by_size(w).iter().take(20) {
        let lower = hy.flow_to[upper] as usize;
        let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
        let mut t = Trace::new(s.n());
        lay_moraine(&mut s, &mut t, upper, 5.0);
        let above_upper = s.e[upper] - w.elevation[lower] + 20.0;
        lay_moraine(&mut s, &mut t, lower, above_upper);
        let full = crate::hydro::reroute(w, &s.e, hy.clone(), &Ctx::silent()).unwrap();
        if full.lake[upper] == 0 || hy.lake[upper] != 0 || hy.lake[lower] != 0 {
            continue;
        }
        rivers::settle(&mut s, &mut t, &Ctx::silent()).unwrap();
        if s.rcv(upper) == Some(lower) {
            assert!((s.e[lower] - w.elevation[lower]).abs() < 0.01);
            emerged += 1;
            // The emptied lake can leave its river on a lower way around the upper dam.
            let river_runs_over_upper_dam = s.order(upper) > 0;
            if river_runs_over_upper_dam {
                let bed = w.elevation[upper].max(w.elevation[lower]);
                assert!((s.e[upper] - bed).abs() < rivers::MIN_CUT);
                upper_dams_cut += 1;
            }
        }
    }
    assert!(emerged > 0, "no dam emerged from an emptied lake");
    assert!(upper_dams_cut > 0, "no river runs over an upper dam");
}

#[test]
fn rivers_keep_channels_that_still_run_downhill() {
    let w = base();
    let hy = w.hydro.as_ref().unwrap();
    let reroute = |e: &[f32]| crate::hydro::reroute(w, e, hy.clone(), &Ctx::silent()).unwrap();
    let unchanged = reroute(&w.elevation);
    assert_eq!(unchanged.flow_to, hy.flow_to);
    assert_eq!(unchanged.runoff_mm, hy.runoff_mm);
    assert_eq!(unchanged.discharge, hy.discharge);
    // Raise the bed below a river cell to just under it: another neighbor is now steeper.
    let steeper_way = |c: usize, r: usize| {
        w.mesh.neighbors(c).iter().any(|&j| {
            j as usize != r
                && w.is_land(j as usize)
                && w.elevation[j as usize] < w.elevation[c] - 50.0
        })
    };
    let (c, r) = (0..w.mesh.len())
        .filter(|&c| hy.order[c] > 0 && hy.flow_to[c] != crate::hydro::NO_FLOW)
        .map(|c| (c, hy.flow_to[c] as usize))
        .find(|&(c, r)| w.is_land(r) && hy.lake[r] == 0 && steeper_way(c, r))
        .unwrap();
    let mut e = w.elevation.clone();
    e[r] = e[c] - 1.0;
    assert_eq!(reroute(&e).flow_to[c], r as u32);
}

#[test]
fn lowered_ground_is_warmer_and_loses_more_water() {
    let w = base();
    let hy = w.hydro.as_ref().unwrap();
    let lowered: Vec<f32> = w.elevation.iter().map(|&e| e.min(e * 0.5)).collect();
    let after = crate::hydro::reroute(w, &lowered, hy.clone(), &Ctx::silent()).unwrap();
    let land_runoff = |h: &crate::hydro::Hydrology| -> f32 {
        (0..w.mesh.len())
            .filter(|&c| w.elevation[c] > 1000.0)
            .map(|c| h.runoff_mm[c])
            .sum()
    };
    assert!(land_runoff(&after) < land_runoff(hy));
}

#[test]
fn water_may_climb_out_of_shallow_hollows_only() {
    let mut w = base().clone();
    let hy = w.hydro.as_ref().unwrap();
    let s = Sculpt::new(base(), w.elevation.clone(), w.hydro.clone());
    let (source, below) = (0..s.n())
        .filter(|&c| w.is_land(c) && s.donors_of(c).is_empty())
        .filter_map(|c| s.rcv(c).map(|r| (c, r)))
        .find(|&(c, r)| {
            let dry = hy.lake[c] == 0 && hy.lake[r] == 0 && w.is_land(r);
            let open = !hy.is_under_ice(c) && !hy.is_under_ice(r);
            dry && open && s.donors_of(r).len() == 1
        })
        .expect("a source above a river of its own");
    let mut climb = |meters: f32| {
        w.elevation[below] = w.elevation[source] + meters;
        validate_hydro(&w)
    };
    climb(5.0).unwrap();
    let error = climb(5.1).unwrap_err();
    assert!(error.starts_with("water climbs"), "{error}");
}

#[test]
fn routing_the_finished_ground_keeps_the_sediment_layer() {
    let sediment = |w: &World| w.hydro.as_ref().unwrap().sediment.clone();
    let before = sediment(base());
    assert!(before.iter().any(|&depth| depth > 0.0));
    assert!(sediment(&applied().0) == before);
}

#[test]
fn a_moraine_the_rivers_cut_stays_recorded() {
    let w = base();
    let land = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let cells = (0..w.mesh.len())
        .map(|site| land.rings(&[site], 1, |c| w.elevation[c] > 50.0))
        .find(|around| around.len() == 7)
        .expect("a site away from the coast");
    // Moraines on ground that is now 10 m lower than before the ice.
    let moraines = |cut: f32| {
        let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
        let mut t = Trace::new(s.n());
        for &(c, _) in &cells {
            s.e[c] -= 10.0;
            t.moraine[c] = 150.0;
            t.lgm_ice[c] = true;
            t.cut_dam[c] = cut;
        }
        detect::run(&mut s, &t, &[]);
        let moraine = |f: &&Landform| f.kind == LandformKind::TerminalMoraine;
        s.features.iter().filter(moraine).count()
    };
    assert_eq!(moraines(150.0), 1);
    assert_eq!(moraines(0.0), 0);
}

#[test]
fn a_dam_above_a_lake_is_cut_to_the_water_not_to_the_lake_bed() {
    let w = &deglaciated(f32::INFINITY);
    let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let mut t = Trace::new(s.n());
    let mut into_lakes: Vec<(usize, usize)> = (0..s.n())
        .filter(|&c| w.is_land(c) && s.lake(c) == 0)
        .filter_map(|c| s.rcv(c).filter(|&r| s.lake(r) != 0).map(|r| (c, r)))
        .filter(|&(_, r)| s.water_surface(r) - s.e[r] > 20.0)
        .collect();
    into_lakes.sort_by(|a, b| s.q(b.0).total_cmp(&s.q(a.0)));
    let (river, lake) = into_lakes[0];
    let level = s.water_surface(lake);
    s.e[river] = s.e[lake];
    let depth = level + 50.0 - s.e[lake];
    lay_moraine(&mut s, &mut t, river, depth);
    assert!(rivers::cut_dams(&mut s, &mut t));
    assert_eq!(s.e[river], level);
}

/// Finger lakes, by their number of cells, found when a glacial trough of six cells holds a
/// lake of this depth (m) and only one of its cells is a new basin.
fn finger_lakes(depth_m: f32) -> Vec<usize> {
    let w = base();
    let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let mut t = Trace::new(s.n());
    let trough = rivers_by_size(w)
        .into_iter()
        .map(|c| s.path_down(c, 6))
        .find(|path| {
            let straight = s.dist_km(path[0], path[5]) > 4.0 * s.spacing_km;
            straight && path.iter().all(|&c| s.lake(c) == 0)
        })
        .expect("a straight valley");
    let hy = s.hy.as_mut().unwrap();
    let mut lake = hy.lakes[0].clone();
    lake.id = hy.lakes.len() as u32 + 1;
    lake.depth_m = depth_m;
    for &c in &trough {
        hy.lake[c] = lake.id;
        t.glacial_ero[c] = 300.0;
        t.lgm_ice[c] = true;
    }
    hy.lakes.push(lake);
    detect::run(&mut s, &t, &[vec![trough[0] as u32]]);
    let finger_lake = |f: &&Landform| f.kind == LandformKind::FingerLake;
    let found = s.features.iter().filter(finger_lake);
    found.map(|f| f.cells.len()).collect()
}

#[test]
fn finger_lakes_are_deep_and_cover_the_whole_lake() {
    assert_eq!(finger_lakes(101.0), [6]);
    assert!(finger_lakes(99.0).is_empty());
}

#[test]
fn pits_hold_lakes_on_former_ice_beds_and_are_filled_elsewhere() {
    let w = base();
    let pit = rivers_by_size(w)
        .into_iter()
        .find(|&c| {
            let mut near = w.mesh.neighbors(c).iter().map(|&j| j as usize);
            let hy = w.hydro.as_ref().unwrap();
            // Ground at most 30 m lower: a pit 60 m deep is closed.
            let rim = |j: usize| hy.lake[j] == 0 && w.elevation[j] > w.elevation[c] - 30.0;
            w.elevation[c] > 100.0 && hy.lake[c] == 0 && near.all(rim)
        })
        .unwrap();
    let holds_lake = |iced: bool| {
        let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
        let mut t = Trace::new(s.n());
        t.lgm_ice[pit] = iced;
        s.e[pit] -= 60.0;
        let depressions = route_finished_ground(&mut s, &mut t, &Ctx::silent()).unwrap();
        let filled = depressions.fills.iter().any(|f| f.cell == pit as u32);
        assert_eq!(filled, !iced);
        s.lake(pit) != 0
    };
    assert!(holds_lake(true));
    assert!(!holds_lake(false));
}

#[test]
fn new_ground_in_an_old_hollow_is_not_filled_above_its_way_out() {
    let w = base();
    let hy = w.hydro.as_ref().unwrap();
    let land = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let near = |c: usize| w.mesh.neighbors(c).iter().map(|&j| j as usize);
    let hollow = (0..w.mesh.len())
        .find(|&c| {
            let around = land.rings(&[c], 3, |_| true);
            around.iter().all(|&(j, _)| w.is_land(j) && hy.lake[j] == 0)
        })
        .expect("dry land three cells from any water");
    let highest = land.rings(&[hollow], 3, |_| true).into_iter();
    let floor = highest.fold(0.0f32, |top, (j, _)| top.max(w.elevation[j])) + 10.0;
    let spill = near(hollow).next().unwrap();
    let side = near(hollow)
        .find(|&j| j != spill && !near(spill).any(|x| x == j))
        .unwrap();
    // A hollow 4 m deep, older than the stage, with walls everywhere but at its spill.
    let mut elevation = w.elevation.clone();
    for c in near(hollow).chain(near(side)) {
        elevation[c] = floor + 50.0;
    }
    elevation[hollow] = floor;
    elevation[spill] = floor + 4.0;
    elevation[side] = floor + 20.0;
    let mut s = Sculpt::new(w, elevation, w.hydro.clone());
    s.e[side] = floor - 2.0;
    let fills = basins::resolve(&mut s, |_, _, _| false).fills;
    let filled: Vec<u32> = fills.iter().map(|f| f.cell).collect();
    assert_eq!(filled, [side as u32]);
    assert_eq!(fills[0].spill_outlet, hollow as u32);
    let above = s.e[side] - s.e[hollow];
    assert!((0.0..0.1).contains(&above), "{above} m above its way out");
}

/// The base world after the river deposits.
fn after_sediment() -> (Sculpt<'static>, Trace) {
    let w = base();
    let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let mut t = Trace::new(s.n());
    rivers::sediment(&mut s, &mut t);
    (s, t)
}

#[test]
fn river_deposits_end_in_no_step_the_river_would_wear_down() {
    let (s, t) = after_sediment();
    let mut rivers = 0;
    for c in (0..s.n()).filter(|&c| s.order(c) > 0 && t.fluvial_dep[c] > 1.0) {
        let r = s.rcv(c).unwrap();
        let drop = s.e[c] - s.e[r];
        let carries_its_load = t.graded_slope[c] * (s.dist_km(c, r) * 1000.0) as f32;
        assert!(
            drop < carries_its_load + 1.0,
            "cell {c} drops {drop} m; {carries_its_load} m carry the load on"
        );
        rivers += 1;
    }
    assert!(rivers > 20, "only {rivers} river cells with deposits");
}

#[test]
fn rivers_lay_nothing_down_under_an_ice_sheet() {
    let (s, t) = after_sediment();
    let ice = &s.w.epoch.as_ref().unwrap().ice;
    let iced = |c: &usize| ice[*c] >= 0.5;
    assert!((0..s.n()).any(|c| iced(&c) && s.order(c) > 0));
    let buried = (0..s.n()).filter(iced).find(|&c| t.fluvial_dep[c] > 0.0);
    assert_eq!(buried, None);
}

#[test]
fn river_sediment_above_a_cut_dam_goes_down_to_the_slope_of_the_load() {
    let w = &deglaciated(f32::INFINITY);
    let ground_left = |river: usize, rise: f32| {
        let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
        let mut t = Trace::new(s.n());
        let below = s.rcv(river).unwrap();
        s.e[river] = s.e[below];
        lay_moraine(&mut s, &mut t, below, 60.0);
        t.preglacial_bed[river] = s.e[river];
        t.fluvial_dep[river] = 50.0;
        t.graded_slope[river] = rise / (s.dist_km(river, below) * 1000.0) as f32;
        s.e[river] += 50.0;
        let ground = s.e[river] - t.fluvial_dep[river];
        rivers::cut_dams(&mut s, &mut t);
        assert!((s.e[river] - t.fluvial_dep[river] - ground).abs() < 0.01);
        assert_eq!(t.cut_dam[river], 0.0);
        s.e[river] - s.e[below]
    };
    let rivers = rivers_by_size(w);
    let big = rivers[0];
    assert!((ground_left(big, 0.0)).abs() < 0.1);
    assert!((ground_left(big, 20.0) - 20.0).abs() < 0.1);
    let hy = w.hydro.as_ref().unwrap();
    let q_below = |c: usize| hy.discharge[hy.flow_to[c] as usize];
    let small = rivers
        .into_iter()
        .min_by(|&a, &b| q_below(a).total_cmp(&q_below(b)));
    let small = small.unwrap();
    assert!(ground_left(small, 0.0) < -9.0, "a small river cut its dam");
}

/// Hillslopes shed four times the sediment under an ice sheet, whose water runs off as ice.
#[test]
fn ice_sheets_wear_hillslopes_faster() {
    let mut w = base().clone();
    let slope = Sculpt::new(base(), w.elevation.clone(), w.hydro.clone());
    let steep = |&c: &usize| {
        let wet = w.hydro.as_ref().unwrap().local_runoff_mm(c) > 300.0;
        wet && slope.e[c] > 0.0 && slope.lake(c) == 0 && slope.relief0[c] > 200.0
    };
    let c = (0..slope.n()).find(steep).unwrap();
    let hydro = w.hydro.as_mut().unwrap();
    hydro.ground_runoff_mm = (0..slope.n()).map(|j| hydro.local_runoff_mm(j)).collect();
    let supply = |w: &World| {
        let s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
        rivers::supply(&s, &Trace::new(s.n()))[c]
    };
    w.epoch.as_mut().unwrap().ice.fill(0.0);
    let open = supply(&w);
    w.epoch.as_mut().unwrap().ice[c] = 1.0;
    let hydro = w.hydro.as_mut().unwrap();
    hydro.under_ice.resize(slope.n(), false);
    hydro.under_ice[c] = true;
    (hydro.runoff_mm[c], hydro.melt_mm[c]) = (0.0, 0.0);
    let iced = supply(&w);
    assert!(open > 0.0);
    assert!((iced / open - 4.0).abs() < 1e-6, "{open} to {iced} m³/yr");
}

/// River deposits (m) on the first two cells of a level reach and their bank, and the rise
/// (m) from the second to the first cell on which it carries the load on.
struct LevelReach {
    first: f32,
    second: f32,
    bank: f32,
    rise: f32,
}

/// Lays sediment on a level reach of a river of 20,000 m³/s that carries nothing but `worn` m
/// of rock from its first cell. The bank stands `bank_height` m above it, maybe under ice.
fn level_reach(worn: f32, bank_height: f32, icy_bank: bool) -> LevelReach {
    let mut w = base().clone();
    let land = Sculpt::new(base(), w.elevation.clone(), w.hydro.clone());
    let bank_of = |c: usize| {
        let mut sides = land.donors_of(c).iter().map(|&d| d as usize);
        sides.find(|&d| land.order(d) == 0 && land.lake(d) == 0)
    };
    let reach = |c: usize| land.path_down(c, 4);
    let dry = |c: usize| reach(c).iter().all(|&j| land.lake(j) == 0);
    let (first, bank) = rivers_by_size(base())
        .into_iter()
        .filter(|&c| dry(c))
        .find_map(|c| bank_of(c).map(|bank| (c, bank)))
        .unwrap();
    let path = reach(first);
    let ice = &mut w.epoch.as_mut().unwrap().ice;
    ice.fill(0.0);
    ice[bank] = f32::from(u8::from(icy_bank));
    let mut s = Sculpt::new(&w, w.elevation.clone(), w.hydro.clone());
    let mut t = Trace::new(s.n());
    for &c in &path {
        for &j in w.mesh.neighbors(c) {
            s.e[j as usize] = 900.0;
        }
        s.hy.as_mut().unwrap().discharge[c] = 20_000.0;
    }
    for &j in land.donors_of(bank) {
        s.e[j as usize] = 900.0;
    }
    for &c in &path {
        s.e[c] = 500.0;
    }
    s.e[bank] = 500.0 + bank_height;
    s.relief0.fill(0.0);
    t.incision[first] = worn;
    rivers::sediment(&mut s, &mut t);
    LevelReach {
        first: t.fluvial_dep[path[0]],
        second: t.fluvial_dep[path[1]],
        bank: t.fluvial_dep[bank],
        rise: t.graded_slope[path[0]] * (s.dist_km(path[0], path[1]) * 1000.0) as f32,
    }
}

#[test]
fn a_heavy_load_builds_no_wall_on_a_level_river() {
    let reach = level_reach(11_000.0, 29.0, false);
    let (step, rise) = (reach.first - reach.second, reach.rise);
    let laid = reach.first;
    assert!(laid > 1.0 && rise < 4.0, "{laid} m laid, rise {rise} m");
    assert!(step < rise + 1.0, "a step of {step} m where {rise} m do");
}

#[test]
fn rivers_lay_sediment_on_their_banks_but_not_on_ice() {
    assert!(level_reach(11_000.0, 29.0, false).bank > 0.5);
    assert_eq!(level_reach(11_000.0, 29.0, true).bank, 0.0);
}

#[test]
fn river_deposits_stop_at_their_greatest_depth_and_thin_ones_add_up() {
    let thick = level_reach(1.0e6, 400.0, false).first;
    assert!(
        (thick - 60.0).abs() < 0.01,
        "{thick} m where the cap is 60 m"
    );
    let thin = level_reach(300.0, 29.0, false).first;
    assert!(thin > 0.02, "{thin} m from a light load");
}

#[test]
fn river_sediment_that_does_not_stay_on_land_reaches_its_end() {
    let w = base();
    let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let mut t = Trace::new(s.n());
    let supply = rivers::supply(&s, &t);
    let laid = rivers::lay_sediment(&mut s, &mut t, &supply);
    // Banks are left out: what they get is not taken from the load.
    let rivers = (0..s.n()).filter(|&c| s.order(c) > 0);
    let on_land: f64 = rivers
        .map(|c| f64::from(laid.dep[c]) * w.cell_area_km2(c) * 1e6 / 15_000.0)
        .sum();
    let supply: f64 = supply.iter().sum();
    let left: f64 = laid.left.iter().sum();
    assert!(on_land > 0.01 * supply && left > 0.01 * supply);
    let missing = (supply - on_land - left) / supply;
    assert!(missing.abs() < 1e-4, "{missing} of the supply is missing");

    let sea_load = |c: usize| s.rcv(c).is_some_and(|r| s.e[r] < 0.0) && s.lake(c) == 0;
    let to_sea: f64 = (0..s.n())
        .filter(|&c| s.e[c] >= 0.0 && sea_load(c))
        .map(|c| laid.left[c])
        .sum();
    let (s, t) = after_sediment();
    let in_deltas: f64 = (0..s.n())
        .map(|c| f64::from(t.delta_dep[c]) * w.cell_area_km2(c) * 1e6 / 7_000.0)
        .sum();
    let along_coast: f64 = t.river_to_coast.iter().map(|&q| f64::from(q)).sum();
    assert!(in_deltas > 0.0 && along_coast > 0.0);
    assert!(
        in_deltas + along_coast <= to_sea * 1.0001,
        "{in_deltas} m³/yr in deltas and {along_coast} along the coast from {to_sea}"
    );
}

#[test]
fn rivers_cut_their_sediment_but_not_the_rock_below() {
    let w = &deglaciated(f32::INFINITY);
    let river = rivers_by_size(w)[0];
    let mut s = Sculpt::new(w, w.elevation.clone(), w.hydro.clone());
    let mut t = Trace::new(s.n());
    let below = s.rcv(river).unwrap();
    let rock = s.water_surface(below).max(0.0) + 100.0;
    s.e[river] = rock + 20.0;
    t.fluvial_dep[river] = 20.0;
    assert!(rivers::cut_dams(&mut s, &mut t));
    assert!((s.e[river] - rock).abs() < 0.01, "cut to {}", s.e[river]);
    assert_eq!(t.fluvial_dep[river], 0.0);
}
