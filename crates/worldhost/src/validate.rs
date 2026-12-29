//! Validation of untrusted input: project files, `TF1.` recipes, configs and annotations
//! (HOST-03, HOST-21).
//!
//! Project files and recipes are shared between people, so their contents must never be
//! able to panic the host (which used to poison project locks for the rest of the session),
//! allocate without bound or start a replay that cannot finish. The bounds are generous —
//! well beyond what the setup UI offers — and only reject values the engine cannot handle.
//! Valid files load exactly as before.

use worldcore::config::WorldConfig;

use crate::api::R;
use crate::chronicle_keys;
use crate::store::ProjectFile;

/// Latest simulated time a branch may reach (Myr). Long histories are supported, but a
/// replay must stay finite.
pub const MAX_END_MYR: f64 = 20_000.0;
/// Largest project file / decoded recipe accepted (bytes).
pub const MAX_FILE_BYTES: usize = 64 << 20;
/// Largest annotations document (bytes of JSON).
pub const MAX_ANNOTATION_BYTES: usize = 16 << 20;
/// Most oceanic plates (plate ids are `u16`; real layouts use a few dozen).
pub const MAX_OCEANIC_PLATES: u32 = 512;
const MAX_BRANCHES: usize = 4096;
const MAX_FINISHED: usize = 4096;
/// Most worlds with chronicle edits: 16 for every finished world a file may list, as edits
/// of worlds that are no longer listed stay. Each was typed by hand.
const MAX_CHRONICLES: usize = 16 * MAX_FINISHED;
const MAX_NAME_CHARS: usize = 1000;

fn range(what: &str, v: f64, lo: f64, hi: f64) -> R<()> {
    if v.is_finite() && v >= lo && v <= hi {
        Ok(())
    } else {
        Err(format!("{what} = {v} is outside {lo}…{hi}"))
    }
}

fn name(what: &str, s: &str) -> R<()> {
    if s.chars().count() > MAX_NAME_CHARS {
        return Err(format!("{what} is longer than {MAX_NAME_CHARS} characters"));
    }
    Ok(())
}

/// Checks a world config's numeric bounds.
pub fn config(c: &WorldConfig) -> R<()> {
    name("seed", &c.seed)?;
    let p = &c.planet;
    range("planet.radiusEarths", p.radius_earths, 0.05, 10.0)?;
    range("planet.densityGcm3", p.density_gcm3, 0.1, 50.0)?;
    if let Some(g) = p.gravity_override {
        range("planet.gravityOverride", g, 0.0, 1000.0)?;
    }
    range("planet.axialTiltDeg", p.axial_tilt_deg, -180.0, 180.0)?;
    range(
        "planet.rotationPeriodHours",
        p.rotation_period_hours,
        0.1,
        1e6,
    )?;
    range(
        "planet.orbitalEccentricity",
        p.orbital_eccentricity,
        0.0,
        0.99,
    )?;
    range(
        "planet.perihelionLongitudeDeg",
        p.perihelion_longitude_deg,
        -720.0,
        720.0,
    )?;
    range("planet.solarConstant", p.solar_constant, 0.0, 1e6)?;
    range("planet.oceanFraction", p.ocean_fraction, 0.0, 1.0)?;
    let a = &c.atmosphere;
    range(
        "atmosphere.surfacePressureBar",
        a.surface_pressure_bar,
        0.0,
        1000.0,
    )?;
    range("atmosphere.co2Ppm", a.co2_ppm, 0.0, 1e7)?;
    range("atmosphere.ch4Ppb", a.ch4_ppb, 0.0, 1e9)?;
    range("atmosphere.o2Fraction", a.o2_fraction, 0.0, 1.0)?;
    range(
        "atmosphere.aerosolOpticalDepth",
        a.aerosol_optical_depth,
        0.0,
        100.0,
    )?;
    let t = &c.tectonics;
    if t.continental_seeds.len() > 256 {
        return Err("more than 256 continental seeds".into());
    }
    for s in &t.continental_seeds {
        range("continent seed lat", s.lat, -90.0, 90.0)?;
        range("continent seed lon", s.lon, -360.0, 360.0)?;
        range("continent seed size", s.size, 0.0, 100.0)?;
        range("continent seed cratonAgeMyr", s.craton_age_myr, 0.0, 1e5)?;
        if let Some(d) = &s.drift {
            range("continent drift bearingDeg", d.bearing_deg, -720.0, 720.0)?;
            range("continent drift cmPerYr", d.cm_per_yr, -1000.0, 1000.0)?;
        }
    }
    if let Some(n) = t.oceanic_plate_count
        && n > MAX_OCEANIC_PLATES
    {
        return Err(format!(
            "tectonics.oceanicPlateCount = {n} exceeds {MAX_OCEANIC_PLATES}"
        ));
    }
    range(
        "tectonics.continentalCrustFraction",
        t.continental_crust_fraction,
        0.0,
        1.0,
    )?;
    range("tectonics.mantleHeat", t.mantle_heat, 0.0, 100.0)?;
    if t.hotspot_count > 10_000 {
        return Err("tectonics.hotspotCount exceeds 10000".into());
    }
    let tl = &c.timeline;
    range("timeline.durationMyr", tl.duration_myr, 0.0, MAX_END_MYR)?;
    range("timeline.stepMyr", tl.step_myr, 0.1, 1000.0)?;
    range("timeline.frameIntervalMyr", tl.frame_interval_myr, 0.1, 1e5)?;
    range(
        "timeline.checkpointIntervalMyr",
        tl.checkpoint_interval_myr,
        0.1,
        1e5,
    )?;
    range("climate.variability", c.climate.variability, 0.0, 100.0)?;
    let h = &c.hydrology;
    range("hydrology.erosionStrength", h.erosion_strength, 0.0, 1000.0)?;
    range(
        "hydrology.riverThresholdM3s",
        h.river_threshold_m3s,
        0.0,
        1e9,
    )?;
    range(
        "hydrology.lakeEvaporationFactor",
        h.lake_evaporation_factor,
        0.0,
        1000.0,
    )?;
    if c.landforms.per_kind_cap.is_some_and(|n| n > 10_000) {
        return Err("landforms.perKindCap exceeds 10000".into());
    }
    let pop = &c.population;
    if pop.spawns.len() > 1000 {
        return Err("more than 1000 population spawns".into());
    }
    for s in &pop.spawns {
        range("spawn lat", s.lat, -90.0, 90.0)?;
        range("spawn lon", s.lon, -360.0, 360.0)?;
        range("spawn startKyrBp", s.start_kyr_bp, 0.0, 1e5)?;
        range("spawn initialSize", s.initial_size, 0.0, 1e10)?;
    }
    range("population.simYears", pop.sim_years, 0.0, 1e7)?;
    range("population.techMobility", pop.tech_mobility, 0.0, 1000.0)?;
    Ok(())
}

/// Checks a project file (or decoded recipe): configs, branch graph and times.
///
/// Branch rules (what `History` itself produces): ids are `0..n` in order, branch 0 is the
/// only root, every fork's parent has a smaller id, and a fork starts within its parent's
/// saved span.
pub fn project_file(f: &ProjectFile) -> R<()> {
    let bad = |m: String| Err(format!("invalid project file: {m}"));
    name("name", &f.name)?;
    config(&f.config)?;
    if f.branches.len() > MAX_BRANCHES {
        return bad(format!("more than {MAX_BRANCHES} branches"));
    }
    let mut ops: Vec<&crate::store::BranchOp> = f.branches.iter().collect();
    ops.sort_by_key(|b| b.id);
    for (i, op) in ops.iter().enumerate() {
        if op.id as usize != i {
            return bad(format!("branch ids must be 0…{} in order", ops.len() - 1));
        }
        name("branch name", &op.name)?;
        config(&op.config).map_err(|e| format!("invalid project file: branch {}: {e}", op.id))?;
        range("branch endMyr", op.end_myr, 0.0, MAX_END_MYR)
            .map_err(|e| format!("invalid project file: branch {}: {e}", op.id))?;
        match op.parent {
            None if op.id == 0 => {}
            None => {
                return bad(format!(
                    "branch {} has no parent (only branch 0 may)",
                    op.id
                ));
            }
            Some(_) if op.id == 0 => return bad("branch 0 must be the root".into()),
            Some(p) if p >= op.id => {
                return bad(format!("branch {} forks from later branch {p}", op.id));
            }
            Some(p) => {
                let parent_end = ops[p as usize].end_myr;
                if !(op.fork_myr.is_finite()
                    && op.fork_myr >= 0.0
                    && op.fork_myr <= parent_end + 1e-6)
                {
                    return bad(format!(
                        "branch {} forks at {} Myr, outside its parent's 0…{parent_end} Myr",
                        op.id, op.fork_myr
                    ));
                }
                if op.end_myr + 1e-6 < op.fork_myr {
                    return bad(format!("branch {} ends before it forks", op.id));
                }
            }
        }
    }
    if f.finished.len() > MAX_FINISHED {
        return bad(format!("more than {MAX_FINISHED} finished worlds"));
    }
    for w in &f.finished {
        let end = match ops.get(w.branch as usize) {
            Some(op) => op.end_myr,
            None if ops.is_empty() && w.branch == 0 => 0.0,
            None => return bad(format!("finished world on unknown branch {}", w.branch)),
        };
        if !(w.time_myr.is_finite() && w.time_myr >= 0.0 && w.time_myr <= end + 1e-6) {
            return bad(format!(
                "finished world at {} Myr is outside branch {}'s 0…{end} Myr",
                w.time_myr, w.branch
            ));
        }
        if let Some(c) = &w.config {
            config(c).map_err(|e| format!("invalid project file: finished world: {e}"))?;
        }
    }
    if let Some(a) = &f.annotations {
        annotations_value(a)?;
    }
    if f.thumbnail.as_ref().is_some_and(|t| t.len() > 8 << 20) {
        return bad("thumbnail is too large".into());
    }
    if f.chronicle.len() > MAX_CHRONICLES {
        return bad(format!(
            "chronicle edits of more than {MAX_CHRONICLES} worlds"
        ));
    }
    for (k, e) in &f.chronicle {
        name("chronicle key", k)?;
        let n = serde_json::to_vec(e).map_or(usize::MAX, |v| v.len());
        if n > MAX_ANNOTATION_BYTES {
            return bad("chronicle edits are too large".into());
        }
        crate::chronicle::check_edits(e).map_err(|e| format!("invalid project file: {e}"))?;
    }
    Ok(())
}

/// Parses and validates a project file from bytes (size cap, JSON, [`project_file`]).
pub fn parse_project(bytes: &[u8]) -> R<ProjectFile> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(format!(
            "project file is larger than {} MB",
            MAX_FILE_BYTES >> 20
        ));
    }
    read_project(bytes, "not a Terracana project")
}

/// Reads and validates project JSON. A file from a newer engine that this one cannot read is
/// reported as such, not as damaged.
pub(crate) fn read_project(json: &[u8], problem: &str) -> R<ProjectFile> {
    let read = || {
        let mut f: ProjectFile =
            serde_json::from_slice(json).map_err(|e| format!("{problem}: {e}"))?;
        project_file(&f)?;
        chronicle_keys::adopt(&mut f, json);
        Ok(f)
    };
    read().map_err(|error: String| {
        serde_json::from_slice(json)
            .ok()
            .and_then(|value| crate::version::newer_file_hint(&value))
            .map_or_else(|| error.clone(), |hint| format!("{hint} ({error})"))
    })
}

fn annotations_value(v: &serde_json::Value) -> R<()> {
    let ok = v.get("type").and_then(|t| t.as_str()) == Some("FeatureCollection")
        && v.get("features").is_some_and(|f| f.is_array());
    if ok {
        Ok(())
    } else {
        Err("annotations must be a GeoJSON FeatureCollection".into())
    }
}

/// Validates an annotations document (GeoJSON FeatureCollection, size-capped).
pub fn annotations(json: &str) -> R<()> {
    if json.len() > MAX_ANNOTATION_BYTES {
        return Err(format!(
            "annotations are larger than {} MB",
            MAX_ANNOTATION_BYTES >> 20
        ));
    }
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("invalid GeoJSON: {e}"))?;
    annotations_value(&v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{BranchOp, FinishedRef};

    fn file() -> ProjectFile {
        let config = WorldConfig::default();
        ProjectFile {
            format: 1,
            engine_version: "x".into(),
            name: "T".into(),
            config: config.clone(),
            branches: vec![
                BranchOp {
                    id: 0,
                    name: "main".into(),
                    parent: None,
                    fork_myr: 0.0,
                    config: config.clone(),
                    end_myr: 30.0,
                },
                BranchOp {
                    id: 1,
                    name: "b".into(),
                    parent: Some(0),
                    fork_myr: 10.0,
                    config,
                    end_myr: 40.0,
                },
            ],
            finished: vec![FinishedRef {
                branch: 1,
                time_myr: 20.0,
                config: None,
            }],
            annotations: None,
            thumbnail: None,
            chronicle: Default::default(),
        }
    }

    #[test]
    fn accepts_valid_files() {
        project_file(&file()).unwrap();
        config(&WorldConfig::default()).unwrap();
    }

    #[test]
    fn bounds_the_number_of_worlds_with_chronicle_edits() {
        let mut f = file();
        f.chronicle = (0..MAX_CHRONICLES)
            .map(|i| (format!("0@{i}#0"), Default::default()))
            .collect();
        project_file(&f).unwrap();
        f.chronicle.insert("0@0.5#0".into(), Default::default());
        assert!(project_file(&f).unwrap_err().contains("chronicle edits"));
    }

    #[test]
    fn rejects_bad_branch_graphs_and_bounds() {
        type Mutate = Box<dyn Fn(&mut ProjectFile)>;
        let cases: Vec<(&str, Mutate)> = vec![
            (
                "unknown parent",
                Box::new(|f| f.branches[1].parent = Some(7)),
            ),
            ("second root", Box::new(|f| f.branches[1].parent = None)),
            ("gap in ids", Box::new(|f| f.branches[1].id = 5)),
            ("duplicate id", Box::new(|f| f.branches[1].id = 0)),
            (
                "fork after parent end",
                Box::new(|f| f.branches[1].fork_myr = 99.0),
            ),
            ("NaN fork", Box::new(|f| f.branches[1].fork_myr = f64::NAN)),
            ("huge end", Box::new(|f| f.branches[0].end_myr = 1e9)),
            (
                "huge plate count",
                Box::new(|f| f.config.tectonics.oceanic_plate_count = Some(1_000_000)),
            ),
            (
                "plate count in a branch",
                Box::new(|f| f.branches[1].config.tectonics.oceanic_plate_count = Some(70_000)),
            ),
            (
                "NaN radius",
                Box::new(|f| f.config.planet.radius_earths = f64::NAN),
            ),
            ("zero step", Box::new(|f| f.config.timeline.step_myr = 0.0)),
            (
                "finished off branch",
                Box::new(|f| f.finished[0].branch = 9),
            ),
            (
                "finished after end",
                Box::new(|f| f.finished[0].time_myr = 41.0),
            ),
            (
                "annotations not a collection",
                Box::new(|f| f.annotations = Some(serde_json::json!(5))),
            ),
        ];
        for (what, mutate) in cases {
            let mut f = file();
            mutate(&mut f);
            assert!(project_file(&f).is_err(), "{what} accepted");
        }
    }

    #[test]
    fn annotations_must_be_feature_collections() {
        annotations(crate::state::EMPTY_ANNOTATIONS).unwrap();
        assert!(annotations("5").is_err());
        assert!(annotations(r#"{"type":"Feature"}"#).is_err());
        assert!(annotations("{").is_err());
    }
}
