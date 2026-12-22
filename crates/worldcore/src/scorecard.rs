//! Earth-likeness scorecard (research item R7, with the R1 continent-health metrics).
//!
//! Pure diagnostics on a finished world: about 40 metrics in seven groups (hypsometry,
//! continents, relief, rivers & lakes, climate, people & landforms, continent health over
//! the plate history). Each metric gets a "good" band (score 1) and a "fail" edge (score 0)
//! with a linear ramp between, so a metric is **pass** (score 1), **warn** (0 < score < 1)
//! or **fail** (score 0). Metrics flagged `hard` are catastrophic-only gates used by the
//! ignored `earth_scorecard` test.
//!
//! **Reference values.** Shape metrics (hypsometry, landmasses, distance to coast, coastline,
//! relief) take their Earth reference from the ETOPO1 test fixture **sampled to the same
//! mesh as the world** ([`earth_on_mesh`] + [`Shape::of`]), so stencil and resolution biases
//! cancel. Rivers, climate, people and crust metrics use cited literature values
//! (`docs/scorecard.md`, `docs/research/validation-stats.md`). Without the DEM, shape
//! metrics fall back to cited grid / Standard-mesh values, and metrics that only have an
//! ETOPO reference (W₁, shelf width, coastline dimension, shoreline development, relief
//! profile) are reported n/a rather than failed.
//!
//! **Planet radius.** km thresholds are Earth values × r / R⊕ and km² thresholds × (r / R⊕)²;
//! the ETOPO reference is built at the world's radius, so a scaled Earth scores like Earth.
//!
//! **Land mask.** Elevation ≥ 0 or a lake cell ([`land_mask`]): lakes whose bed lies below
//! sea level are inland water, not ocean.
//!
//! Nothing here feeds back into generation: running the scorecard never changes world output.
//! Reductions are sequential in cell order, priority-queue ties break by cell id, and
//! transcendentals come from `crate::math`, so reports are deterministic too.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::fmt::Write as _;
use std::sync::Arc;

use crate::biome::koppen;
use crate::config::WorldConfig;
use crate::history::History;
use crate::hydro::NO_FLOW;
use crate::math::{self, Vec3};
use crate::mesh::SphereMesh;
use crate::tectonics::CrustType;
use crate::world::World;

pub mod kinematics;
pub use kinematics::KinematicsFrame;

/// ETOPO1 fixture grid (`tests/fixtures/earth_etopo1_0p5deg.i16`): 720 × 360, 0.5°,
/// rows north → south from 89.75°N, columns west → east from 179.75°W.
pub const DEM_W: usize = 720;
pub const DEM_H: usize = 360;

/// Literature references (see `docs/scorecard.md` for the full citations).
pub mod lit {
    /// ETOPO1 land fraction and mean land height on the 0.5° grid (validation-stats.md §1).
    pub const LAND_FRACTION_PCT: f64 = 29.0;
    pub const MEAN_LAND_M: f64 = 798.0;
    /// Mean ocean depth, 3682.2 m (Charette & Smith 2010).
    pub const MEAN_OCEAN_DEPTH_M: f64 = 3682.0;
    /// Land above 1 / 2 / 3 km and shelf (0 to −200 m) share of the surface, ETOPO1 0.5° grid.
    pub const LAND_ABOVE_PCT: [f64; 3] = [25.8, 10.6, 4.9];
    pub const SHELF_PCT: f64 = 4.7;
    /// Largest-landmass and top-3 share of land (0.5° grid, 8-connectivity; the bilinearly
    /// sampled Standard mesh gives 0.54 / 0.90 too).
    pub const LARGEST_SHARE: f64 = 0.54;
    pub const TOP3_SHARE: f64 = 0.90;
    /// Landmasses ≥ 10⁴ km² (0.5° grid; 44 on the Standard mesh).
    pub const N_LANDMASSES: f64 = 43.0;
    /// Korčák slope over 10⁴–10⁶ km².
    pub const KORCAK: f64 = -0.49;
    /// Distance to coast (ETOPO1 0.5° grid, km, at Earth's radius).
    pub const COAST_MEDIAN_KM: f64 = 445.0;
    pub const COAST_P90_KM: f64 = 1218.0;
    /// Land more than 500 km from the coast (%), ETOPO1 0.5° grid.
    pub const INTERIOR_PCT: f64 = 45.9;
    /// Hack's law exponent (Hack 1957; Dodds & Rothman 2000).
    pub const HACK: f64 = 0.57;
    /// Horton bifurcation ratio (Horton 1945; Strahler 1957; Tarboton 1996).
    pub const HORTON_RB: f64 = 4.0;
    /// Natural lakes, share of land (HydroLAKES, Messager et al. 2016).
    pub const LAKE_PCT: f64 = 1.8;
    /// Endorheic share of land (≈ 20 %, Wang et al. 2018).
    pub const ENDORHEIC_PCT: f64 = 20.0;
    /// Köppen major-class land shares A, B, C, D, E as published by Peel et al. 2007, whose
    /// land area excludes Antarctica.
    pub const KOPPEN_PEEL: [f64; 5] = [19.0, 30.2, 13.4, 24.6, 12.8];
    /// Antarctica's area (≈ 14.0 × 10⁶ km², ice shelves included, as in the ETOPO1 ice
    /// surface) and the rest of the land (≈ 134.9 × 10⁶ km²).
    pub const ANTARCTICA_MKM2: f64 = 14.0;
    pub const LAND_EX_ANTARCTICA_MKM2: f64 = 134.9;
    /// Peel's shares renormalised to *all* land, Antarctica counted as 100 % E (EF/ET):
    /// A–D × 134.9 / 148.9 ≈ × 0.906, E = (12.8 % · 134.9 + 14.0) / 148.9 ≈ 21.0 %.
    /// Generated worlds include their polar land, so this is the reference they are scored on.
    pub const KOPPEN: [f64; 5] = [17.2, 27.4, 12.1, 22.3, 21.0];
    /// Hot + cold desert (BW) share of land: engine target (SPEC §6.9) around Peel's BWh 14.2 %.
    pub const BW_PCT: f64 = 17.0;
    /// Hyper-arid + arid (P/PET < 0.2) and all drylands (P/PET < 0.65), Millennium
    /// Ecosystem Assessment 2005 ch. 22.
    pub const ARID_PCT: f64 = 17.2;
    pub const DRYLAND_PCT: f64 = 41.3;
    /// Glaciated land (NSIDC).
    pub const ICE_PCT: f64 = 10.0;
    /// Share of people within 100 km of the coast (UN Atlas of the Oceans, ≈ 40 %).
    pub const COASTAL_POP_PCT: f64 = 40.0;
    /// Continental crust incl. shelves and slopes, share of the surface (Cogley 1984).
    pub const CONT_CRUST_PCT: f64 = 41.0;
    /// Number of continental-crust blocks (Cogley 1984).
    pub const CONT_BLOCKS: f64 = 14.0;
    /// Ocean on continental crust (shelves, slopes, rises), share of the ocean: Cogley's
    /// 41 % continental crust minus 29 % land is ≈ 12 % of the surface, 17 % of the ocean.
    pub const OCEAN_ON_CONT_PCT: f64 = 17.0;
    /// Depth of the ridge crests below sea level (Parsons & Sclater 1977; Stein & Stein 1992).
    pub const RIDGE_DEPTH_M: f64 = 2600.0;
    /// Mean shelf width on passive and active margins (Harris et al. 2014).
    pub const SHELF_WIDTH_PASSIVE_KM: f64 = 88.0;
    pub const SHELF_WIDTH_ACTIVE_KM: f64 = 31.0;
    /// Coastline within this distance (km × r/R⊕) of a convergent or subduction boundary
    /// counts as an active margin.
    pub const ACTIVE_MARGIN_KM: f64 = 300.0;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Warn,
    Fail,
    /// Not scored (stage missing or too little data).
    NotAvailable,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Pass => "pass",
            Status::Warn => "warn",
            Status::Fail => "FAIL",
            Status::NotAvailable => "n/a",
        }
    }
}

/// One scored metric.
#[derive(Clone, Debug)]
pub struct Metric {
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub value: f64,
    /// Earth value (`NaN` when the metric is a project target without an Earth number).
    pub reference: f64,
    /// Where the reference comes from ("ETOPO1 on mesh" or a short citation).
    pub source: &'static str,
    /// Score 1 inside `[good.0, good.1]`.
    pub good: (f64, f64),
    /// Score 0 at or beyond `[fail.0, fail.1]`.
    pub fail: (f64, f64),
    pub weight: f64,
    pub hard: bool,
    pub score: f64,
    pub status: Status,
}

impl Metric {
    #[allow(clippy::too_many_arguments)]
    fn new(
        id: &'static str,
        group: &'static str,
        name: &'static str,
        unit: &'static str,
        value: f64,
        reference: f64,
        source: &'static str,
        good: (f64, f64),
        fail: (f64, f64),
        weight: f64,
        hard: bool,
    ) -> Self {
        let (score, status) = score(value, good, fail);
        Self {
            id,
            group,
            name,
            unit,
            value,
            reference,
            source,
            good,
            fail,
            weight,
            hard,
            score,
            status,
        }
    }
}

fn score(v: f64, good: (f64, f64), fail: (f64, f64)) -> (f64, Status) {
    // A missing value *or* a missing reference (bands derived from a NaN reference, e.g.
    // an ETOPO-only metric run without the DEM fixture) is not scored.
    if ![v, good.0, good.1, fail.0, fail.1]
        .iter()
        .all(|x| x.is_finite())
    {
        return (f64::NAN, Status::NotAvailable);
    }
    let s = if v >= good.0 && v <= good.1 {
        1.0
    } else if v < good.0 {
        if v <= fail.0 {
            0.0
        } else {
            (v - fail.0) / (good.0 - fail.0)
        }
    } else if v >= fail.1 {
        0.0
    } else {
        (fail.1 - v) / (fail.1 - good.1)
    };
    let st = if s >= 1.0 {
        Status::Pass
    } else if s > 0.0 {
        Status::Warn
    } else {
        Status::Fail
    };
    (s, st)
}

/// Bands at multiplicative factors around a positive reference.
fn factor(r: f64, good: f64, fail: f64) -> ((f64, f64), (f64, f64)) {
    ((r / good, r * good), (r / fail, r * fail))
}

/// Bands at absolute offsets around a reference.
fn offset(r: f64, good: f64, fail: f64) -> ((f64, f64), (f64, f64)) {
    ((r - good, r + good), (r - fail, r + fail))
}

/// A full scorecard for one world.
#[derive(Clone, Debug)]
pub struct Report {
    pub seed: String,
    pub cells: usize,
    pub time_myr: f64,
    pub metrics: Vec<Metric>,
    /// Continental mass-budget table of the history (Markdown; empty without a history).
    pub budget: String,
}

impl Report {
    /// Weighted geometric mean of the scored metrics, each floored at 0.05 so one
    /// catastrophic metric drags the total down.
    pub fn aggregate(&self) -> f64 {
        let (mut s, mut w) = (0.0, 0.0);
        for m in &self.metrics {
            if m.status != Status::NotAvailable {
                s += m.weight * math::ln(m.score.max(0.05));
                w += m.weight;
            }
        }
        if w > 0.0 { math::exp(s / w) } else { f64::NAN }
    }

    pub fn count(&self, st: Status) -> usize {
        self.metrics.iter().filter(|m| m.status == st).count()
    }

    /// Metrics flagged `hard` that scored 0.
    pub fn hard_failures(&self) -> Vec<&Metric> {
        self.metrics
            .iter()
            .filter(|m| m.hard && m.status == Status::Fail)
            .collect()
    }

    pub fn metric(&self, id: &str) -> Option<&Metric> {
        self.metrics.iter().find(|m| m.id == id)
    }

    /// Markdown table: metric, world value, Earth reference, band, status.
    pub fn markdown(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "### Scorecard: `{}` ({} cells, {:.0} Myr)\n\nAggregate **{:.3}** · {} pass · {} warn · {} fail · {} n/a · hard failures: {}\n",
            self.seed,
            self.cells,
            self.time_myr,
            self.aggregate(),
            self.count(Status::Pass),
            self.count(Status::Warn),
            self.count(Status::Fail),
            self.count(Status::NotAvailable),
            self.hard_failures().len()
        );
        s.push_str("| Group | Metric | World | Earth | Good band | Fail edge | Score | Status |\n");
        s.push_str("|---|---|---|---|---|---|---|---|\n");
        for m in &self.metrics {
            let hard = if m.hard { " (hard)" } else { "" };
            let _ = writeln!(
                s,
                "| {} | {} `{}`{} | {} | {} | {} | {} | {} | {} |",
                m.group,
                m.name,
                m.id,
                hard,
                fmt_val(m.value, m.unit),
                fmt_ref(m),
                fmt_band(m.good, m.unit),
                fmt_band(m.fail, m.unit),
                if m.score.is_finite() {
                    format!("{:.2}", m.score)
                } else {
                    "–".into()
                },
                m.status.label()
            );
        }
        if !self.budget.is_empty() {
            s.push('\n');
            s.push_str(&self.budget);
        }
        s
    }
}

/// Compact matrix over several worlds: one row per metric, one value/status column per seed.
pub fn matrix_markdown(reports: &[Report]) -> String {
    let Some(first) = reports.first() else {
        return String::new();
    };
    let mut s = String::from("| Metric | Earth | Good band |");
    for r in reports {
        let _ = write!(s, " `{}` |", r.seed);
    }
    s.push_str("\n|---|---|---|");
    for _ in reports {
        s.push_str("---|");
    }
    s.push('\n');
    for (i, m) in first.metrics.iter().enumerate() {
        let _ = write!(
            s,
            "| {}{} | {} | {} |",
            m.name,
            if m.hard { " (hard)" } else { "" },
            fmt_ref(m),
            fmt_band(m.good, m.unit)
        );
        for r in reports {
            match r.metrics.get(i) {
                Some(x) if x.id == m.id => {
                    let mark = match x.status {
                        Status::Pass => "",
                        Status::Warn => " ⚠",
                        Status::Fail => " ✗",
                        Status::NotAvailable => "",
                    };
                    let _ = write!(s, " {}{} |", fmt_val(x.value, x.unit), mark);
                }
                _ => s.push_str(" – |"),
            }
        }
        s.push('\n');
    }
    s.push_str("| **Aggregate** | | |");
    for r in reports {
        let _ = write!(s, " **{:.3}** |", r.aggregate());
    }
    s.push('\n');
    s
}

fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "–".into();
    }
    let a = v.abs();
    if a >= 100.0 {
        format!("{v:.0}")
    } else if a >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

fn fmt_val(v: f64, unit: &str) -> String {
    if v.is_finite() {
        format!("{}{}", fmt_num(v), unit)
    } else {
        "n/a".into()
    }
}

fn fmt_ref(m: &Metric) -> String {
    if m.reference.is_finite() {
        format!("{}{} ({})", fmt_num(m.reference), m.unit, m.source)
    } else {
        format!("– ({})", m.source)
    }
}

fn fmt_band(b: (f64, f64), unit: &str) -> String {
    if b.0.is_nan() || b.1.is_nan() {
        return "–".into();
    }
    let lo = b.0 > -1e8;
    let hi = b.1 < 1e8;
    match (lo, hi) {
        (true, true) => format!("{}–{}{}", fmt_num(b.0), fmt_num(b.1), unit),
        (true, false) => format!("≥ {}{}", fmt_num(b.0), unit),
        (false, true) => format!("≤ {}{}", fmt_num(b.1), unit),
        (false, false) => "any".into(),
    }
}

const NEG: f64 = -1e9;
const POS: f64 = 1e9;

// ---------------------------------------------------------------------------------------
// Earth on the mesh
// ---------------------------------------------------------------------------------------

/// Bilinear sample of the ETOPO1 fixture at (`lat`, `lon`) in degrees. Grid-cell centres
/// sit at 89.75° − 0.5°·row and −179.75° + 0.5°·col; longitude wraps, latitude clamps at the
/// polar rows.
pub fn dem_bilinear(dem: &[i16], lat: f64, lon: f64) -> f64 {
    let y = ((89.75 - lat) / 0.5).clamp(0.0, (DEM_H - 1) as f64);
    let x = (lon + 179.75) / 0.5;
    let x = x - (x / DEM_W as f64).floor() * DEM_W as f64; // wrap into [0, W)
    let (r0, c0) = (y.floor() as usize, (x.floor() as usize).min(DEM_W - 1));
    let r1 = (r0 + 1).min(DEM_H - 1);
    let c1 = (c0 + 1) % DEM_W;
    let (fy, fx) = (y - r0 as f64, (x - c0 as f64).clamp(0.0, 1.0));
    let at = |r: usize, c: usize| f64::from(dem[r * DEM_W + c]);
    let top = at(r0, c0) * (1.0 - fx) + at(r0, c1) * fx;
    let bot = at(r1, c0) * (1.0 - fx) + at(r1, c1) * fx;
    top * (1.0 - fy) + bot * fy
}

/// Elevation-only world built from the ETOPO1 fixture (`dem`, [`DEM_W`] × [`DEM_H`] i16)
/// on `mesh`, bilinearly interpolated at each cell centre (High/Ultra cells are finer than
/// the 0.5° grid, so nearest-cell sampling would leave staircase coasts).
///
/// The planet keeps `config`'s radius: Earth's *shape* is scaled onto the world's sphere, so
/// distances in the reference scale by r / R⊕ and areas by (r / R⊕)², exactly like the
/// radius-scaled thresholds in [`Shape::of`].
pub fn earth_on_mesh(dem: &[i16], mesh: Arc<SphereMesh>, config: &WorldConfig) -> World {
    assert_eq!(dem.len(), DEM_W * DEM_H, "ETOPO1 fixture size");
    let elev: Vec<f32> = mesh
        .points
        .iter()
        .map(|&p| {
            let (lat, lon) = math::to_lat_lon(p);
            dem_bilinear(dem, lat, lon) as f32
        })
        .collect();
    World::new(config.clone(), mesh, elev)
}

/// Planet radius relative to Earth's; km thresholds scale by this, km² by its square.
fn radius_scale(r_km: f64) -> f64 {
    r_km / crate::config::EARTH_RADIUS_KM
}

/// Land mask used by every scorecard metric: elevation ≥ 0 **or** a lake cell (a lake whose
/// bed lies below sea level is still inland water, not ocean).
pub fn land_mask(world: &World) -> Vec<bool> {
    let lake = world.hydro.as_ref().map(|h| &h.lake);
    (0..world.mesh.len())
        .map(|c| world.is_land(c) || lake.is_some_and(|l| l.get(c).is_some_and(|&id| id != 0)))
        .collect()
}

// ---------------------------------------------------------------------------------------
// Shape statistics (computed identically for the world and for Earth on the same mesh)
// ---------------------------------------------------------------------------------------

/// Number of area-weighted quantiles used for the hypsometric W₁ distances.
const NQ: usize = 100;
/// Coast-distance bands (km at Earth's radius, scaled by r / R⊕) for the relief profile.
pub const COAST_BANDS_KM: [(f64, f64); 3] = [(0.0, 150.0), (150.0, 500.0), (500.0, 1e9)];

/// Geometry of land and sea: hypsometry, landmasses, distance to coast, coastline, relief.
#[derive(Clone, Debug)]
pub struct Shape {
    pub land_pct: f64,
    pub mean_land_m: f64,
    pub mean_ocean_depth_m: f64,
    /// Share of land at or above 1, 2 and 3 km (%).
    pub land_above_pct: [f64; 3],
    /// Area-weighted quantiles of land elevation and of ocean depth.
    pub land_q: Vec<f64>,
    pub ocean_q: Vec<f64>,
    /// Surface share between −200 m and sea level (%).
    pub shelf_pct: f64,
    /// Shelf area / coastline length (km).
    pub shelf_width_km: f64,
    /// Geomorphic shelf, from the coast to the shelf break, share of the ocean (%).
    pub break_shelf_pct: f64,
    /// Area-weighted median depth of the shelf break (m).
    pub shelf_break_m: f64,
    pub largest_share: f64,
    pub top3_share: f64,
    /// Landmasses ≥ 10⁴ km² × (r / R⊕)².
    pub n_landmasses: f64,
    pub korcak: f64,
    pub coast_median_km: f64,
    pub coast_p90_km: f64,
    /// Share of land farther than 500 km × r / R⊕ from the coast (%).
    pub interior_pct: f64,
    /// Box-counting dimension of the coastline (cube-map boxes ≈ 2500–156 km).
    pub coast_dim: f64,
    /// Shoreline development: coastline length / circumference of a circle of the land area.
    pub shore_dev: f64,
    /// Mean land elevation per [`COAST_BANDS_KM`] band.
    pub band_elev_m: [f64; 3],
    /// Share of land whose local relief (max neighbour difference) exceeds 1 km (%).
    pub relief_1km_pct: f64,
    /// Distance to the coast (km) per cell, 0 for ocean cells.
    pub coast_km: Vec<f64>,
}

impl Shape {
    pub fn of(world: &World) -> Self {
        let mesh = &world.mesh;
        let n = mesh.len();
        let r = world.radius_km();
        // Distance thresholds are Earth values scaled to this planet (km × k, km² × k²).
        let k = radius_scale(r);
        let land = land_mask(world);
        let total: f64 = mesh.area.iter().sum();
        let (mut la, mut le, mut oa, mut od) = (0.0, 0.0, 0.0, 0.0);
        let mut above = [0.0f64; 3];
        let mut shelf = 0.0;
        for c in 0..n {
            let a = mesh.area[c];
            let e = f64::from(world.elevation[c]);
            if land[c] {
                la += a;
                le += a * e;
                for (i, t) in [1000.0, 2000.0, 3000.0].iter().enumerate() {
                    if e >= *t {
                        above[i] += a;
                    }
                }
            } else {
                oa += a;
                od += a * -e;
                if e >= -200.0 {
                    shelf += a;
                }
            }
        }
        let land_q = quantiles(
            (0..n)
                .filter(|&c| land[c])
                .map(|c| (f64::from(world.elevation[c]), mesh.area[c])),
        );
        let ocean_q = quantiles(
            (0..n)
                .filter(|&c| !land[c])
                .map(|c| (-f64::from(world.elevation[c]), mesh.area[c])),
        );

        // Landmasses (BFS over the Delaunay adjacency, in cell order).
        let km2 = r * r;
        let mut comp = vec![u32::MAX; n];
        let mut areas: Vec<f64> = Vec::new();
        let mut stack = Vec::new();
        for s in 0..n {
            if !land[s] || comp[s] != u32::MAX {
                continue;
            }
            let id = areas.len() as u32;
            let mut a = 0.0;
            comp[s] = id;
            stack.push(s as u32);
            while let Some(c) = stack.pop() {
                let c = c as usize;
                a += mesh.area[c] * km2;
                for &nb in mesh.neighbors(c) {
                    let nb = nb as usize;
                    if land[nb] && comp[nb] == u32::MAX {
                        comp[nb] = id;
                        stack.push(nb as u32);
                    }
                }
            }
            areas.push(a);
        }
        areas.sort_by(|a, b| b.total_cmp(a));
        let land_km2 = la * km2;
        let share = |top: usize| areas.iter().take(top).sum::<f64>() / land_km2.max(1e-9);
        let n_landmasses = areas.iter().filter(|&&a| a >= 1e4 * k * k).count() as f64;
        let mut pts = Vec::new();
        for i in 0..=8 {
            let a = math::pow(10.0, 4.0 + 0.25 * f64::from(i)) * k * k;
            let cnt = areas.iter().filter(|&&x| x >= a).count();
            if cnt > 0 {
                pts.push((math::log10(a), math::log10(cnt as f64)));
            }
        }
        let korcak = if pts.len() >= 3 && pts.first().map(|p| p.1) != pts.last().map(|p| p.1) {
            ols_slope(&pts)
        } else {
            f64::NAN
        };

        // Distance to the coast: multi-source Dijkstra from every ocean cell.
        let coast_km: Vec<f64> = dijkstra(mesh, &|c| !land[c])
            .into_iter()
            .map(|d| d * r)
            .collect();
        let dist_pairs: Vec<(f64, f64)> = (0..n)
            .filter(|&c| land[c])
            .map(|c| (coast_km[c], mesh.area[c]))
            .collect();
        let coast_median_km = weighted_quantile(&dist_pairs, 0.5);
        let coast_p90_km = weighted_quantile(&dist_pairs, 0.9);
        let interior = dist_pairs
            .iter()
            .filter(|p| p.0 > 500.0 * k)
            .map(|p| p.1)
            .sum::<f64>();

        // Coastline: Voronoi edges between land and ocean cells.
        let mut coast_len = 0.0;
        let mut mids: Vec<Vec3> = Vec::new();
        for a in 0..n {
            if !land[a] {
                continue;
            }
            let nb = mesh.neighbors(a);
            let tr = mesh.cell_tris(a);
            let k = nb.len();
            for i in 0..k {
                let b = nb[i] as usize;
                if land[b] {
                    continue;
                }
                let t0 = tr[(i + k - 1) % k] as usize;
                let t1 = tr[i] as usize;
                coast_len += math::angle(mesh.circumcenters[t0], mesh.circumcenters[t1]) * r;
                mids.push(math::normalize(math::add(mesh.points[a], mesh.points[b])));
            }
        }
        let mut dim_pts = Vec::new();
        for &nbox in &[4usize, 8, 16, 32, 64] {
            let mut keys: Vec<u64> = mids.iter().map(|&p| cube_box(p, nbox)).collect();
            keys.sort_unstable();
            keys.dedup();
            if !keys.is_empty() {
                dim_pts.push((math::ln(nbox as f64), math::ln(keys.len() as f64)));
            }
        }
        let coast_dim = if dim_pts.len() >= 3 {
            ols_slope(&dim_pts)
        } else {
            f64::NAN
        };
        let shore_dev = if la > 0.0 {
            coast_len / (2.0 * math::sqrt(math::PI * land_km2))
        } else {
            f64::NAN
        };

        // Relief profile and local relief.
        let mut band = [(0.0f64, 0.0f64); 3];
        let relief = world.relief();
        let mut rel1 = 0.0;
        for c in 0..n {
            if !land[c] {
                continue;
            }
            let a = mesh.area[c];
            for (b, (lo, hi)) in COAST_BANDS_KM.iter().enumerate() {
                if coast_km[c] >= lo * k && coast_km[c] < hi * k {
                    band[b].0 += a * f64::from(world.elevation[c]);
                    band[b].1 += a;
                }
            }
            if relief[c] > 1000.0 {
                rel1 += a;
            }
        }
        let pct = |x: f64, of: f64| if of > 0.0 { 100.0 * x / of } else { f64::NAN };
        let (break_shelf, shelf_break_m) = shelf_break(mesh, &world.elevation, &land, r);
        Self {
            land_pct: pct(la, total),
            mean_land_m: if la > 0.0 { le / la } else { f64::NAN },
            mean_ocean_depth_m: if oa > 0.0 { od / oa } else { f64::NAN },
            land_above_pct: above.map(|x| pct(x, la)),
            land_q,
            ocean_q,
            shelf_pct: pct(shelf, total),
            shelf_width_km: if coast_len > 0.0 {
                shelf * km2 / coast_len
            } else {
                f64::NAN
            },
            largest_share: share(1),
            top3_share: share(3),
            n_landmasses,
            korcak,
            coast_median_km,
            coast_p90_km,
            interior_pct: pct(interior, la),
            coast_dim,
            shore_dev,
            band_elev_m: band.map(|(s, a)| if a > 0.0 { s / a } else { f64::NAN }),
            relief_1km_pct: pct(rel1, la),
            break_shelf_pct: pct(break_shelf, oa),
            shelf_break_m,
            coast_km,
        }
    }
}

/// Seafloor gradient (m/km) above which the shelf ends: a shelf dips ≈ 0.1° and a continental
/// slope 3–6° (Shepard 1963; Harris et al. 2014), so 5 m/km (0.3°) separates them at any
/// mesh spacing from ≈ 10 to 100 km.
const SHELF_BREAK_GRADIENT: f64 = 5.0;
/// Deepest seafloor counted as shelf (m); keeps deep flat basins off the shelf.
const SHELF_MAX_DEPTH_M: f64 = 1000.0;

/// Geomorphic shelf and shelf break: ocean cells reached from the coast through seafloor
/// that dips less than [`SHELF_BREAK_GRADIENT`], and the depth at which the dip first
/// exceeds it. Returns the shelf area (unit sphere) and the area-weighted median depth (m)
/// of the shelf cells at the break.
pub fn shelf_break(mesh: &SphereMesh, elevation: &[f32], land: &[bool], r: f64) -> (f64, f64) {
    let n = mesh.len();
    let depth_ok = |c: usize| f64::from(elevation[c]) >= -SHELF_MAX_DEPTH_M;
    let gradient = |a: usize, b: usize| {
        f64::from(elevation[a] - elevation[b]) / (mesh.dist(a, b) * r).max(1e-9)
    };
    let mut shelf = vec![false; n];
    let mut stack: Vec<usize> = (0..n)
        .filter(|&c| {
            !land[c] && depth_ok(c) && mesh.neighbors(c).iter().any(|&nb| land[nb as usize])
        })
        .collect();
    for &c in &stack {
        shelf[c] = true;
    }
    while let Some(c) = stack.pop() {
        for &nb in mesh.neighbors(c) {
            let nb = nb as usize;
            if !land[nb] && !shelf[nb] && depth_ok(nb) && gradient(c, nb) < SHELF_BREAK_GRADIENT {
                shelf[nb] = true;
                stack.push(nb);
            }
        }
    }
    let mut area = 0.0;
    let mut breaks = Vec::new();
    for c in 0..n {
        if !shelf[c] {
            continue;
        }
        area += mesh.area[c];
        let at_break = mesh.neighbors(c).iter().any(|&nb| {
            let nb = nb as usize;
            !land[nb] && !shelf[nb] && gradient(c, nb) >= SHELF_BREAK_GRADIENT
        });
        if at_break {
            breaks.push((-f64::from(elevation[c]), mesh.area[c]));
        }
    }
    let depth = if breaks.is_empty() {
        f64::NAN
    } else {
        weighted_quantile(&breaks, 0.5)
    };
    (area, depth)
}

/// Cube-map box index of a unit vector at `nbox` × `nbox` equal-angle boxes per face.
fn cube_box(p: Vec3, nbox: usize) -> u64 {
    let ax = [p[0].abs(), p[1].abs(), p[2].abs()];
    let (f, m) = if ax[0] >= ax[1] && ax[0] >= ax[2] {
        (0, 0)
    } else if ax[1] >= ax[2] {
        (1, 1)
    } else {
        (2, 2)
    };
    let face = 2 * f + usize::from(p[m] < 0.0);
    let (u, v) = match m {
        0 => (p[1] / ax[0], p[2] / ax[0]),
        1 => (p[0] / ax[1], p[2] / ax[1]),
        _ => (p[0] / ax[2], p[1] / ax[2]),
    };
    let to = |x: f64| -> u64 {
        let t = (math::atan(x) / (math::PI / 4.0) + 1.0) * 0.5;
        ((t * nbox as f64) as u64).min(nbox as u64 - 1)
    };
    ((face as u64 * nbox as u64) + to(u)) * nbox as u64 + to(v)
}

/// Area-weighted quantiles at (i + 0.5) / NQ.
fn quantiles(it: impl Iterator<Item = (f64, f64)>) -> Vec<f64> {
    let mut v: Vec<(f64, f64)> = it.collect();
    if v.is_empty() {
        return Vec::new();
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = v.iter().map(|p| p.1).sum();
    let mut out = Vec::with_capacity(NQ);
    let (mut acc, mut j) = (0.0, 0usize);
    for i in 0..NQ {
        let target = (i as f64 + 0.5) / NQ as f64 * total;
        while j + 1 < v.len() && acc + v[j].1 < target {
            acc += v[j].1;
            j += 1;
        }
        out.push(v[j].0);
    }
    out
}

fn weighted_quantile(pairs: &[(f64, f64)], q: f64) -> f64 {
    if pairs.is_empty() {
        return f64::NAN;
    }
    let mut v = pairs.to_vec();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = v.iter().map(|p| p.1).sum();
    let target = q * total;
    let mut acc = 0.0;
    for p in &v {
        acc += p.1;
        if acc >= target {
            return p.0;
        }
    }
    v[v.len() - 1].0
}

/// Mean absolute difference of two quantile functions (W₁ distance).
fn w1(a: &[f64], b: &[f64]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return f64::NAN;
    }
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f64>() / a.len() as f64
}

fn ols_slope(pts: &[(f64, f64)]) -> f64 {
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for p in pts {
        sxy += (p.0 - mx) * (p.1 - my);
        sxx += (p.0 - mx) * (p.0 - mx);
    }
    if sxx > 0.0 { sxy / sxx } else { f64::NAN }
}

#[derive(PartialEq)]
struct Item(f64, u32);
impl Eq for Item {}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        // Min-heap on distance, ties by cell id.
        o.0.total_cmp(&self.0).then_with(|| o.1.cmp(&self.1))
    }
}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Great-circle graph distance (radians) from the nearest source cell, over the mesh
/// adjacency. Cells unreachable from any source get `INFINITY`.
pub fn dijkstra(mesh: &SphereMesh, is_source: &dyn Fn(usize) -> bool) -> Vec<f64> {
    let n = mesh.len();
    let mut d = vec![f64::INFINITY; n];
    let mut heap = BinaryHeap::new();
    for (c, dc) in d.iter_mut().enumerate() {
        if is_source(c) {
            *dc = 0.0;
            heap.push(Item(0.0, c as u32));
        }
    }
    while let Some(Item(dc, c)) = heap.pop() {
        let c = c as usize;
        if dc > d[c] {
            continue;
        }
        for &nb in mesh.neighbors(c) {
            let nb = nb as usize;
            let nd = dc + mesh.dist(c, nb);
            if nd < d[nb] {
                d[nb] = nd;
                heap.push(Item(nd, nb as u32));
            }
        }
    }
    d
}

// ---------------------------------------------------------------------------------------
// Rivers and lakes
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct RiverStats {
    pub hack: f64,
    pub horton_rb: f64,
    /// Median main-stem sinuosity, divided by the mesh's own path inflation
    /// ([`mesh_path_inflation`]) so only meandering beyond the cell stencil counts.
    pub sinuosity: f64,
    /// Raw median main-stem sinuosity (flow-path length / great-circle distance).
    pub sinuosity_raw: f64,
    /// Shortest mesh-path length / great-circle distance on this mesh.
    pub path_inflation: f64,
    pub lake_pct: f64,
    pub endorheic_pct: f64,
    pub largest_basin_pct: f64,
}

/// Median of the shortest mesh-path length over the great-circle distance, for node pairs
/// 8–40 cell spacings apart from four fixed sources. Flow paths can only step between
/// neighbouring cells, so even a straight river is this much longer than its chord. Hack's
/// exponent (a log-log slope) is unaffected by a constant factor; sinuosity is divided by it.
pub fn mesh_path_inflation(mesh: &SphereMesh) -> f64 {
    let n = mesh.len();
    if n < 64 {
        return 1.0;
    }
    let sp = mesh.spacing;
    let mut ratios = Vec::new();
    for s in [0, n / 4, n / 2, 3 * n / 4] {
        let d = dijkstra(mesh, &|c| c == s);
        let ps = mesh.points[s];
        for (c, &dc) in d.iter().enumerate().step_by(7) {
            let g = math::angle(ps, mesh.points[c]);
            if g >= 8.0 * sp && g <= 40.0 * sp && dc.is_finite() {
                ratios.push(dc / g);
            }
        }
    }
    if ratios.is_empty() {
        return 1.0;
    }
    median(&mut ratios)
}

/// True median (mean of the two middle values for an even count); NaN when empty.
fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    let m = v.len() / 2;
    if v.len().is_multiple_of(2) {
        0.5 * (v[m - 1] + v[m])
    } else {
        v[m]
    }
}

impl RiverStats {
    pub fn of(world: &World) -> Option<Self> {
        let h = world.hydro.as_ref()?;
        let mesh = &world.mesh;
        let n = mesh.len();
        let r = world.radius_km();
        let km2 = r * r;
        // Area thresholds are Earth values × (r / R⊕)².
        let k2 = radius_scale(r) * radius_scale(r);
        let mask = land_mask(world);
        let land = |c: usize| mask[c];
        let rcv = |c: usize| -> Option<usize> {
            let t = h.flow_to[c];
            (t != NO_FLOW && t as usize != c).then_some(t as usize)
        };
        // Topological order (Kahn) over the flow forest, sources first.
        let mut indeg = vec![0u32; n];
        for c in 0..n {
            if let Some(t) = rcv(c) {
                indeg[t] += 1;
            }
        }
        let mut order: Vec<usize> = (0..n).filter(|&c| indeg[c] == 0).collect();
        let mut i = 0;
        while i < order.len() {
            if let Some(t) = rcv(order[i]) {
                indeg[t] -= 1;
                if indeg[t] == 0 {
                    order.push(t);
                }
            }
            i += 1;
        }
        let mut area = vec![0.0f64; n];
        let mut len = vec![0.0f64; n];
        let mut src: Vec<usize> = (0..n).collect();
        for c in 0..n {
            if land(c) {
                area[c] = mesh.area[c] * km2;
            }
        }
        for &c in &order {
            if !land(c) {
                continue;
            }
            if let Some(t) = rcv(c)
                && land(t)
            {
                area[t] += area[c];
                let l = len[c] + mesh.dist(c, t) * r;
                if l > len[t] {
                    len[t] = l;
                    src[t] = src[c];
                }
            }
        }
        // Hack: log-binned means of log L over log A, 10⁴–10⁷ km² (× k²). Mesh path inflation
        // multiplies every L by the same factor, so the slope h is unaffected by it.
        let mut bins = [(0.0f64, 0.0f64, 0u32); 12];
        for c in 0..n {
            if land(c) && area[c] >= 1e4 * k2 && area[c] < 1e7 * k2 && len[c] > 0.0 {
                let la = math::log10(area[c]);
                let b = (((math::log10(area[c] / k2) - 4.0) / 0.25) as usize).min(11);
                bins[b].0 += la;
                bins[b].1 += math::log10(len[c]);
                bins[b].2 += 1;
            }
        }
        let pts: Vec<(f64, f64)> = bins
            .iter()
            .filter(|b| b.2 >= 5)
            .map(|b| (b.0 / f64::from(b.2), b.1 / f64::from(b.2)))
            .collect();
        let hack = if pts.len() >= 3 {
            ols_slope(&pts)
        } else {
            f64::NAN
        };
        // Horton: stream segments per Strahler order.
        let mut segs = [0u32; 16];
        for c in 0..n {
            let k = h.order[c];
            if k == 0 || !land(c) {
                continue;
            }
            let end = match rcv(c) {
                Some(t) => h.order[t] != k || !land(t),
                None => true,
            };
            if end {
                segs[usize::from(k).min(15)] += 1;
            }
        }
        let hp: Vec<(f64, f64)> = (1..16)
            .filter(|&k| segs[k] >= 2)
            .map(|k| (k as f64, math::ln(f64::from(segs[k]))))
            .collect();
        let horton_rb = if hp.len() >= 3 {
            math::exp(-ols_slope(&hp))
        } else {
            f64::NAN
        };
        // Basins, mouths, sinuosity, endorheic share.
        let mut basin_area = vec![0.0f64; n];
        let (mut land_a, mut endo, mut lake_a) = (0.0, 0.0, 0.0);
        let mut sinu = Vec::new();
        for c in 0..n {
            // `land` includes lake cells (also those with a bed below sea level).
            if !land(c) {
                continue;
            }
            let a = mesh.area[c] * km2;
            land_a += a;
            if h.lake[c] != 0 {
                lake_a += a;
            }
            let b = h.basin[c] as usize;
            if b < n {
                basin_area[b] += a;
                // Terminal cell on land or in a lake with no receiver: an endorheic sink
                // (lake sinks below sea level included).
                if land(b) && rcv(b).is_none() {
                    endo += a;
                }
            }
        }
        for c in 0..n {
            let mouth = land(c) && rcv(c).is_some_and(|t| !land(t));
            if mouth && area[c] >= 1e5 * k2 {
                let straight = mesh.dist(src[c], c) * r;
                if straight > 0.0 {
                    sinu.push(len[c] / straight);
                }
            }
        }
        let sinuosity_raw = median(&mut sinu);
        let path_inflation = if sinu.is_empty() {
            f64::NAN
        } else {
            mesh_path_inflation(mesh)
        };
        let largest = basin_area.iter().copied().fold(0.0, f64::max);
        let pct = |x: f64| {
            if land_a > 0.0 {
                100.0 * x / land_a
            } else {
                f64::NAN
            }
        };
        Some(Self {
            hack,
            horton_rb,
            sinuosity: sinuosity_raw / path_inflation,
            sinuosity_raw,
            path_inflation,
            lake_pct: pct(lake_a),
            endorheic_pct: pct(endo),
            largest_basin_pct: pct(largest),
        })
    }
}

// ---------------------------------------------------------------------------------------
// Continent health over the plate history (R1)
// ---------------------------------------------------------------------------------------

/// Continental-crust statistics of one history frame (Draft history mesh).
#[derive(Clone, Debug)]
pub struct CrustFrame {
    pub time_myr: f64,
    /// Continental crust share of the surface (%).
    pub crust_pct: f64,
    /// Continental fragments ≥ 10⁵ km².
    pub fragments: u32,
    pub largest_share: f64,
    /// Median / 90th percentile distance from continental crust to oceanic crust (km).
    pub median_km: f64,
    pub p90_km: f64,
    /// Continental mass budget of the frame (history mesh, sediment and ledger).
    pub budget: crate::tectonics::ledger::Budget,
    /// Mean elevation of land (m) and share of land at or above 1 km on the history mesh.
    pub land_mean_m: f64,
    pub land_1km_frac: f64,
}

/// History frames before this time are skipped by the trend and minimum metrics.
pub const SETTLE_MYR: f64 = 100.0;

/// Continent-health trace over a history branch.
#[derive(Clone, Debug, Default)]
pub struct HistoryTrace {
    pub frames: Vec<CrustFrame>,
    /// Planet radius (km) of the history.
    pub radius_km: f64,
    /// Seafloor-age and plate-speed statistics of the same frames (R10).
    pub kinematics: Vec<KinematicsFrame>,
    /// (time Myr, history sea level minus the configured-ocean-fraction level, m) at each
    /// checkpoint and the branch head: the eustatic anomaly the history carried.
    pub sea_anomaly: Vec<(f64, f64)>,
}

fn is_continental(crust: u8, thick_km: f64) -> bool {
    match CrustType::from_u8(crust) {
        CrustType::Oceanic => false,
        CrustType::VolcanicArc => thick_km >= 25.0,
        _ => true,
    }
}

impl HistoryTrace {
    /// Samples at most `max_frames` evenly spaced frames (always including the last).
    pub fn of(history: &History, branch: u32, max_frames: usize) -> Self {
        let frames = history.frames(branch);
        let mesh = &history.mesh;
        let n = mesh.len();
        let r = history
            .branch(branch)
            .map(|b| b.config.planet.radius_km())
            .unwrap_or(crate::config::EARTH_RADIUS_KM);
        let km2 = r * r;
        let frag_min_km2 = 1e5 * radius_scale(r) * radius_scale(r);
        let total: f64 = mesh.area.iter().sum();
        let step = frames.len().div_ceil(max_frames.max(1)).max(1);
        let mut picks: Vec<usize> = (0..frames.len()).step_by(step).collect();
        if let Some(&last) = picks.last()
            && last + 1 != frames.len()
        {
            picks.push(frames.len() - 1);
        }
        let mut out = Vec::new();
        let mut kinematics = Vec::new();
        for i in picks {
            let f = frames[i];
            kinematics.push(KinematicsFrame::of(mesh, f, r));
            let cont: Vec<bool> = (0..n)
                .map(|c| is_continental(f.crust[c], f64::from(f.thick[c])))
                .collect();
            let ca: f64 = (0..n).filter(|&c| cont[c]).map(|c| mesh.area[c]).sum();
            // Fragments.
            let mut seen = vec![false; n];
            let mut areas = Vec::new();
            let mut stack = Vec::new();
            for s in 0..n {
                if !cont[s] || seen[s] {
                    continue;
                }
                seen[s] = true;
                stack.push(s);
                let mut a = 0.0;
                while let Some(c) = stack.pop() {
                    a += mesh.area[c] * km2;
                    for &nb in mesh.neighbors(c) {
                        let nb = nb as usize;
                        if cont[nb] && !seen[nb] {
                            seen[nb] = true;
                            stack.push(nb);
                        }
                    }
                }
                areas.push(a);
            }
            let largest = areas.iter().copied().fold(0.0, f64::max);
            let d = dijkstra(mesh, &|c| !cont[c]);
            let pairs: Vec<(f64, f64)> = (0..n)
                .filter(|&c| cont[c])
                .map(|c| (d[c] * r, mesh.area[c]))
                .collect();
            let (mut la, mut le, mut hi) = (0.0, 0.0, 0.0);
            for c in 0..n {
                let e = f64::from(f.elevation[c]);
                if e >= 0.0 {
                    la += mesh.area[c];
                    le += e * mesh.area[c];
                    if e >= 1000.0 {
                        hi += mesh.area[c];
                    }
                }
            }
            out.push(CrustFrame {
                budget: f.budget,
                land_mean_m: le / la.max(1e-12),
                land_1km_frac: hi / la.max(1e-12),
                time_myr: f.time_myr,
                crust_pct: 100.0 * ca / total,
                fragments: areas.iter().filter(|&&a| a >= frag_min_km2).count() as u32,
                largest_share: if ca > 0.0 { largest / (ca * km2) } else { 0.0 },
                median_km: weighted_quantile(&pairs, 0.5),
                p90_km: weighted_quantile(&pairs, 0.9),
            });
        }
        let mut sea_anomaly = Vec::new();
        if let Some(b) = history.branch(branch) {
            let of = b.config.planet.ocean_fraction;
            for st in b.checkpoints.iter().chain(std::iter::once(&b.head)) {
                if st.surf.len() != n {
                    continue;
                }
                let sl = crate::sealevel::solve(&st.surf, &mesh.area, of);
                let point = (st.time_myr, f64::from(st.sea_level - sl));
                if sea_anomaly
                    .last()
                    .is_none_or(|p: &(f64, f64)| p.0 < point.0)
                {
                    sea_anomaly.push(point);
                }
            }
        }
        Self {
            frames: out,
            radius_km: r,
            kinematics,
            sea_anomaly,
        }
    }

    /// Markdown table of the continental mass budget every ≈ `every_myr` (rates over the
    /// preceding interval, km³/Myr; denudation in m/Myr).
    pub fn budget_markdown(&self, every_myr: f64) -> String {
        use std::fmt::Write as _;
        let mut s = String::from(
            "#### Continental mass budget (history mesh)\n\n| t (Myr) | land mean (m) | land ≥ 1 km | crust (km) | sediment (m) | < 100 m cover | rock eroded | sed deposited | sed to ocean | relax + | relax − | buried | land den. | craton den. | active den. |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
        );
        let mut prev: Option<&CrustFrame> = None;
        let last = self.frames.len().saturating_sub(1);
        for (i, f) in self.frames.iter().enumerate() {
            if let Some(p) = prev
                && f.time_myr - p.time_myr < every_myr - 1e-6
                && i != last
            {
                continue;
            }
            let r = prev.map_or_else(Default::default, |p| {
                crate::tectonics::ledger::Rates::between(
                    &p.budget.ledger,
                    &f.budget.ledger,
                    f.time_myr - p.time_myr,
                    self.radius_km,
                )
            });
            let b = &f.budget;
            let _ = writeln!(
                s,
                "| {:.0} | {:.0} | {:.1} % | {:.2} | {:.0} | {:.1} % | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} | {:.1} | {:.1} | {:.0} |",
                f.time_myr,
                f.land_mean_m,
                100.0 * f.land_1km_frac,
                b.mean_thick_km,
                b.mean_sed_m,
                100.0 * b.bare_frac,
                r.rock_eroded,
                r.sed_deposited,
                r.sed_to_ocean,
                r.relax_added,
                r.relax_removed,
                r.buried,
                r.land_denudation,
                r.craton_denudation,
                r.active_denudation
            );
            prev = Some(f);
        }
        s
    }

    /// Range (max − min, m) and largest magnitude (m) of the eustatic anomaly after
    /// [`SETTLE_MYR`].
    pub fn sea_anomaly_range(&self) -> (f64, f64) {
        let v: Vec<f64> = self
            .sea_anomaly
            .iter()
            .filter(|p| p.0 >= SETTLE_MYR)
            .map(|p| p.1)
            .collect();
        if v.is_empty() {
            return (f64::NAN, f64::NAN);
        }
        let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (hi - lo, lo.abs().max(hi.abs()))
    }

    /// OLS trend of continental area, relative to its mean, in % per Gyr. Frames before
    /// [`SETTLE_MYR`] are skipped (initial continents are still assembling), as for the
    /// history-minimum distance metric.
    pub fn drift_pct_per_gyr(&self) -> f64 {
        let pts: Vec<(f64, f64)> = self
            .frames
            .iter()
            .filter(|f| f.time_myr >= SETTLE_MYR)
            .map(|f| (f.time_myr / 1000.0, f.crust_pct))
            .collect();
        if pts.len() < 3 {
            return f64::NAN;
        }
        let mean = pts.iter().map(|p| p.1).sum::<f64>() / pts.len() as f64;
        100.0 * ols_slope(&pts) / mean.max(1e-9)
    }
}

// ---------------------------------------------------------------------------------------
// Evaluation
// ---------------------------------------------------------------------------------------

const ETOPO: &str = "ETOPO1 on mesh";
/// Fallback label for references taken from the 0.5° ETOPO1 grid (validation-stats.md).
const GRID: &str = "ETOPO1 0.5° grid";
/// Label of an ETOPO-only metric scored without the DEM fixture (reported n/a).
const NEEDS_DEM: &str = "needs ETOPO1 fixture";

/// Scores `world`. `earth` is [`Shape::of`] the ETOPO world on the same mesh (literature
/// fallbacks are used without it, and metrics that only have an ETOPO reference are n/a);
/// `history` adds the continent-health group.
pub fn evaluate(world: &World, earth: Option<&Shape>, history: Option<&HistoryTrace>) -> Report {
    let s = Shape::of(world);
    let mut m = Vec::new();
    // Distances in literature fallbacks and gates are Earth values scaled to this radius.
    let k = radius_scale(world.radius_km());
    let mask = land_mask(world);
    let e = |f: fn(&Shape) -> f64, fallback: f64| earth.map_or(fallback, f);
    let src = |lit: &'static str| if earth.is_some() { ETOPO } else { lit };
    let etopo_only = src(NEEDS_DEM);

    // Hypsometry.
    const H: &str = "Hypsometry";
    let r = e(|x| x.land_pct, lit::LAND_FRACTION_PCT);
    let (g, f) = offset(r, 4.0, 12.0);
    m.push(Metric::new(
        "land_pct",
        H,
        "Land fraction",
        "%",
        s.land_pct,
        r,
        src(GRID),
        g,
        f,
        1.0,
        true,
    ));
    let r = e(|x| x.mean_land_m, lit::MEAN_LAND_M);
    let (g, f) = factor(r, 1.5, 3.5);
    m.push(Metric::new(
        "mean_land_m",
        H,
        "Mean land elevation",
        " m",
        s.mean_land_m,
        r,
        src(GRID),
        g,
        f,
        1.0,
        false,
    ));
    let r = e(|x| x.mean_ocean_depth_m, lit::MEAN_OCEAN_DEPTH_M);
    let (g, f) = factor(r, 1.12, 1.6);
    m.push(Metric::new(
        "mean_ocean_depth_m",
        H,
        "Mean ocean depth",
        " m",
        s.mean_ocean_depth_m,
        r,
        src("Charette & Smith 2010"),
        g,
        f,
        1.0,
        true,
    ));
    for (i, (id, name)) in [
        ("land_above_1km_pct", "Land ≥ 1 km"),
        ("land_above_2km_pct", "Land ≥ 2 km"),
        ("land_above_3km_pct", "Land ≥ 3 km"),
    ]
    .into_iter()
    .enumerate()
    {
        let r = earth.map_or(lit::LAND_ABOVE_PCT[i], |x| x.land_above_pct[i]);
        let (g, f) = factor(r, 1.6, 4.0);
        m.push(Metric::new(
            id,
            H,
            name,
            "%",
            s.land_above_pct[i],
            r,
            src(GRID),
            g,
            f,
            1.0,
            false,
        ));
    }
    let (wl, wo) = match earth {
        Some(x) => (w1(&s.land_q, &x.land_q), w1(&s.ocean_q, &x.ocean_q)),
        None => (f64::NAN, f64::NAN),
    };
    m.push(Metric::new(
        "w1_land_m",
        H,
        "W₁ land hypsometry vs Earth",
        " m",
        wl,
        0.0,
        etopo_only,
        (NEG, 150.0),
        (NEG, 600.0),
        2.0,
        false,
    ));
    m.push(Metric::new(
        "w1_ocean_m",
        H,
        "W₁ ocean hypsometry vs Earth",
        " m",
        wo,
        0.0,
        etopo_only,
        (NEG, 250.0),
        (NEG, 1000.0),
        1.0,
        false,
    ));
    let r = e(|x| x.shelf_pct, lit::SHELF_PCT);
    let (g, f) = factor(r, 1.6, 4.0);
    m.push(Metric::new(
        "shelf_pct",
        H,
        "Shelf (0 to −200 m) share of surface",
        "%",
        s.shelf_pct,
        r,
        src(GRID),
        g,
        f,
        1.0,
        false,
    ));
    let r = e(|x| x.shelf_width_km, f64::NAN);
    let (g, f) = factor(r, 1.6, 4.0);
    m.push(Metric::new(
        "shelf_width_km",
        H,
        "Mean shelf width (shelf area / coastline)",
        " km",
        s.shelf_width_km,
        r,
        etopo_only,
        g,
        f,
        1.0,
        false,
    ));
    let r = e(|x| x.break_shelf_pct, f64::NAN);
    m.push(Metric::new(
        "break_shelf_pct",
        H,
        "Shelf to the shelf break, share of ocean",
        "%",
        s.break_shelf_pct,
        r,
        etopo_only,
        (NEG, POS),
        (NEG, POS),
        0.0,
        false,
    ));
    let r = e(|x| x.shelf_break_m, f64::NAN);
    m.push(Metric::new(
        "shelf_break_m",
        H,
        "Shelf-break depth (median)",
        " m",
        s.shelf_break_m,
        r,
        etopo_only,
        (NEG, POS),
        (NEG, POS),
        0.0,
        false,
    ));

    ocean_metrics(world, &mask, k, &mut m);

    // Continents.
    const C: &str = "Continents";
    // Hard only against fragmentation (≤ 0.12); a supercontinent holding nearly all land
    // is legitimate, so the upper side ramps to 1.01 and can never reach a hard failure.
    m.push(Metric::new(
        "largest_share",
        C,
        "Largest landmass share of land",
        "",
        s.largest_share,
        e(|x| x.largest_share, lit::LARGEST_SHARE),
        src(GRID),
        (0.3, 0.8),
        (0.12, 1.01),
        1.0,
        true,
    ));
    m.push(Metric::new(
        "top3_share",
        C,
        "Top-3 landmass share of land",
        "",
        s.top3_share,
        e(|x| x.top3_share, lit::TOP3_SHARE),
        src(GRID),
        (0.7, 1.01),
        (0.45, 1.01),
        1.0,
        false,
    ));
    let r = e(|x| x.n_landmasses, lit::N_LANDMASSES);
    m.push(Metric::new(
        "n_landmasses",
        C,
        "Landmasses ≥ 10⁴ km²",
        "",
        s.n_landmasses,
        r,
        src(GRID),
        (r / 3.0, r * 2.0),
        (r / 9.0, r * 5.0),
        1.0,
        false,
    ));
    m.push(Metric::new(
        "korcak",
        C,
        "Korčák slope (10⁴–10⁶ km²)",
        "",
        s.korcak,
        e(|x| x.korcak, lit::KORCAK),
        src(GRID),
        (-0.75, -0.3),
        (-1.1, -0.12),
        1.0,
        false,
    ));
    let r = e(|x| x.coast_median_km, lit::COAST_MEDIAN_KM * k);
    m.push(Metric::new(
        "coast_median_km",
        C,
        "Median distance to coast",
        " km",
        s.coast_median_km,
        r,
        src(GRID),
        (0.74 * r, 2.0 * r),
        (0.4 * r, 4.0 * r),
        3.0,
        true,
    ));
    let r = e(|x| x.coast_p90_km, lit::COAST_P90_KM * k);
    m.push(Metric::new(
        "coast_p90_km",
        C,
        "90th pct distance to coast",
        " km",
        s.coast_p90_km,
        r,
        src(GRID),
        (0.74 * r, 2.0 * r),
        (0.37 * r, 4.0 * r),
        2.0,
        true,
    ));
    let r = e(|x| x.interior_pct, lit::INTERIOR_PCT);
    let (g, f) = factor(r, 1.5, 3.0);
    m.push(Metric::new(
        "interior_pct",
        C,
        "Land > 500 km from coast",
        "%",
        s.interior_pct,
        r,
        src(GRID),
        g,
        f,
        1.0,
        false,
    ));
    let r = e(|x| x.coast_dim, f64::NAN);
    let (g, f) = offset(r, 0.08, 0.25);
    m.push(Metric::new(
        "coast_dim",
        C,
        "Coastline box-counting dimension",
        "",
        s.coast_dim,
        r,
        etopo_only,
        g,
        f,
        1.0,
        false,
    ));
    let r = e(|x| x.shore_dev, f64::NAN);
    let (g, f) = factor(r, 1.5, 3.0);
    m.push(Metric::new(
        "shore_dev",
        C,
        "Shoreline development (coast / circle of land area)",
        "",
        s.shore_dev,
        r,
        etopo_only,
        g,
        f,
        1.0,
        false,
    ));

    // Relief.
    const R: &str = "Relief";
    for (i, (id, name)) in [
        (
            "elev_coast_0_150_m",
            "Mean land elevation 0–150 km from coast",
        ),
        (
            "elev_coast_150_500_m",
            "Mean land elevation 150–500 km from coast",
        ),
        (
            "elev_coast_500_m",
            "Mean land elevation > 500 km from coast",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let r = earth.map_or(f64::NAN, |x| x.band_elev_m[i]);
        let (g, f) = factor(r, 1.6, 4.0);
        m.push(Metric::new(
            id,
            R,
            name,
            " m",
            s.band_elev_m[i],
            r,
            etopo_only,
            g,
            f,
            1.0,
            false,
        ));
    }
    let r = e(|x| x.relief_1km_pct, f64::NAN);
    let (g, f) = factor(r, 1.8, 5.0);
    m.push(Metric::new(
        "relief_1km_pct",
        R,
        "Land with neighbour relief > 1 km",
        "%",
        s.relief_1km_pct,
        r,
        etopo_only,
        g,
        f,
        1.0,
        false,
    ));

    // Rivers & lakes (literature).
    const V: &str = "Rivers & lakes";
    let rs = RiverStats::of(world).unwrap_or(RiverStats {
        hack: f64::NAN,
        horton_rb: f64::NAN,
        sinuosity: f64::NAN,
        sinuosity_raw: f64::NAN,
        path_inflation: f64::NAN,
        lake_pct: f64::NAN,
        endorheic_pct: f64::NAN,
        largest_basin_pct: f64::NAN,
    });
    m.push(Metric::new(
        "hack",
        V,
        "Hack's law exponent h (L ∝ Aʰ)",
        "",
        rs.hack,
        lit::HACK,
        "Hack 1957; Dodds & Rothman 2000",
        (0.5, 0.65),
        (0.4, 0.8),
        1.0,
        false,
    ));
    m.push(Metric::new(
        "horton_rb",
        V,
        "Horton bifurcation ratio R_B",
        "",
        rs.horton_rb,
        lit::HORTON_RB,
        "Horton 1945; Tarboton 1996",
        (3.0, 5.0),
        (2.0, 7.0),
        0.5,
        false,
    ));
    m.push(Metric::new(
        "sinuosity",
        V,
        "Main-stem sinuosity ÷ mesh path inflation (basins ≥ 10⁵ km², median)",
        "",
        rs.sinuosity,
        f64::NAN,
        "Schumm 1963; coarse-mesh target",
        (1.15, 2.2),
        (1.0, 3.5),
        0.5,
        false,
    ));
    m.push(Metric::new(
        "lake_pct",
        V,
        "Lake share of land",
        "%",
        rs.lake_pct,
        lit::LAKE_PCT,
        "HydroLAKES, Messager 2016",
        (0.5, 3.0),
        (0.1, 8.0),
        0.5,
        false,
    ));
    m.push(Metric::new(
        "endorheic_pct",
        V,
        "Endorheic share of land",
        "%",
        rs.endorheic_pct,
        lit::ENDORHEIC_PCT,
        "Wang et al. 2018",
        (10.0, 30.0),
        (2.0, 50.0),
        0.5,
        false,
    ));
    m.push(Metric::new(
        "largest_basin_pct",
        V,
        "Largest drainage basin share of land",
        "%",
        rs.largest_basin_pct,
        4.5,
        "Amazon ≈ 6.1 M km²",
        (2.0, 10.0),
        (0.5, 25.0),
        0.5,
        false,
    ));

    // Climate (literature).
    const K: &str = "Climate";
    let mut kshare = [f64::NAN; 5];
    let (mut bw, mut arid, mut dry, mut ice) = (f64::NAN, f64::NAN, f64::NAN, f64::NAN);
    let land_area: f64 = (0..world.mesh.len())
        .filter(|&c| mask[c])
        .map(|c| world.mesh.area[c])
        .sum();
    if let Some(life) = &world.life {
        let mut acc = [0.0f64; 5];
        let (mut tot, mut bwa) = (0.0, 0.0);
        for (c, &kc) in life.koppen.iter().enumerate() {
            if (kc as usize) >= koppen::KOPPEN_COUNT {
                continue;
            }
            let a = world.mesh.area[c];
            let code = koppen::koppen_code(kc);
            if let Some(i) = "ABCDE".find(&code[..1]) {
                acc[i] += a;
            }
            if kc == koppen::BWH || kc == koppen::BWK {
                bwa += a;
            }
            tot += a;
        }
        if tot > 0.0 {
            kshare = acc.map(|x| 100.0 * x / tot);
            bw = 100.0 * bwa / tot;
        }
    }
    if let Some(ep) = &world.epoch
        && land_area > 0.0
    {
        let (mut a2, mut a65, mut ia) = (0.0, 0.0, 0.0);
        for c in 0..world.mesh.len() {
            if !mask[c] {
                continue;
            }
            let a = world.mesh.area[c];
            let ai = ep.aridity[c];
            if ai < 0.2 {
                a2 += a;
            }
            if ai < 0.65 {
                a65 += a;
            }
            ia += a * f64::from(ep.ice[c].clamp(0.0, 1.0));
        }
        arid = 100.0 * a2 / land_area;
        dry = 100.0 * a65 / land_area;
        ice = 100.0 * ia / land_area;
    }
    let l1: f64 = kshare
        .iter()
        .zip(lit::KOPPEN)
        .map(|(a, b)| (a - b).abs())
        .sum();
    m.push(Metric::new(
        "koppen_l1",
        K,
        "Köppen A–E shares, L1 distance",
        " pts",
        l1,
        0.0,
        "Peel 2007 + Antarctica as E",
        (NEG, 20.0),
        (NEG, 55.0),
        1.0,
        false,
    ));
    for (i, (id, name)) in [
        ("koppen_a_pct", "Köppen A (tropical)"),
        ("koppen_b_pct", "Köppen B (arid)"),
        ("koppen_c_pct", "Köppen C (temperate)"),
        ("koppen_d_pct", "Köppen D (continental)"),
        ("koppen_e_pct", "Köppen E (polar)"),
    ]
    .into_iter()
    .enumerate()
    {
        let r = lit::KOPPEN[i];
        let (g, f) = offset(r, 8.0, 20.0);
        m.push(Metric::new(
            id,
            K,
            name,
            "%",
            kshare[i],
            r,
            "Peel 2007 + Antarctica as E",
            g,
            f,
            0.25,
            false,
        ));
    }
    m.push(Metric::new(
        "desert_bw_pct",
        K,
        "Desert (BWh + BWk) share of land",
        "%",
        bw,
        lit::BW_PCT,
        "Peel 2007; SPEC §6.9",
        (12.0, 22.0),
        (4.0, 35.0),
        1.0,
        false,
    ));
    m.push(Metric::new(
        "arid_pct",
        K,
        "Hyper-arid + arid land (P/PET < 0.2)",
        "%",
        arid,
        lit::ARID_PCT,
        "MEA 2005",
        (10.0, 25.0),
        (3.0, 40.0),
        0.5,
        false,
    ));
    m.push(Metric::new(
        "dryland_pct",
        K,
        "Drylands (P/PET < 0.65)",
        "%",
        dry,
        lit::DRYLAND_PCT,
        "MEA 2005",
        (30.0, 52.0),
        (15.0, 70.0),
        0.5,
        false,
    ));
    m.push(Metric::new(
        "ice_pct",
        K,
        "Ice-covered land",
        "%",
        ice,
        lit::ICE_PCT,
        "NSIDC",
        (3.0, 20.0),
        (-1.0, 35.0),
        0.5,
        false,
    ));

    // People & landforms.
    const P: &str = "People & landforms";
    let (mut top10, mut coastal) = (f64::NAN, f64::NAN);
    if let Some(pp) = &world.people {
        let mut cells: Vec<(f64, f64)> = (0..world.mesh.len())
            .filter(|&c| mask[c])
            .map(|c| (f64::from(pp.density[c]), world.cell_area_km2(c)))
            .collect();
        let pop: f64 = cells.iter().map(|p| p.0 * p.1).sum();
        if pop > 0.0 {
            cells.sort_by(|a, b| b.0.total_cmp(&a.0));
            let la: f64 = cells.iter().map(|p| p.1).sum();
            let target = 0.1 * la;
            let (mut acc_a, mut acc_p) = (0.0, 0.0);
            for &(d, a) in &cells {
                // Take only the part of the threshold-crossing cell that fits in 10 %.
                let take = a.min(target - acc_a);
                if take <= 0.0 {
                    break;
                }
                acc_a += take;
                acc_p += d * take;
            }
            top10 = 100.0 * acc_p / pop;
            let near: f64 = (0..world.mesh.len())
                .filter(|&c| mask[c] && s.coast_km[c] <= 100.0 * k)
                .map(|c| f64::from(pp.density[c]) * world.cell_area_km2(c))
                .sum();
            coastal = 100.0 * near / pop;
        }
    }
    m.push(Metric::new(
        "pop_top10_pct",
        P,
        "People on the densest 10 % of land",
        "%",
        top10,
        f64::NAN,
        "clumping target, cf. Small & Cohen 2004",
        (60.0, 97.0),
        (30.0, 100.5),
        0.5,
        false,
    ));
    m.push(Metric::new(
        "pop_coastal_pct",
        P,
        "People within 100 km of the coast",
        "%",
        coastal,
        lit::COASTAL_POP_PCT,
        "UN Atlas of the Oceans",
        (25.0, 60.0),
        (10.0, 85.0),
        0.5,
        false,
    ));
    let lf = world
        .landforms
        .as_ref()
        .map_or(f64::NAN, |l| l.labelled().len() as f64);
    m.push(Metric::new(
        "landforms_labelled",
        P,
        "Labelled landforms",
        "",
        lf,
        f64::NAN,
        "project target 20–32",
        (15.0, 40.0),
        (3.0, 80.0),
        0.5,
        false,
    ));

    // Continent health over the history (R1).
    const T: &str = "Continent health";
    let (mut cp, mut drift, mut frag, mut lsh, mut med, mut p90, mut min_med) = (
        f64::NAN,
        f64::NAN,
        f64::NAN,
        f64::NAN,
        f64::NAN,
        f64::NAN,
        f64::NAN,
    );
    if let Some(tr) = history
        && let Some(last) = tr.frames.last()
    {
        cp = last.crust_pct;
        drift = tr.drift_pct_per_gyr().abs();
        frag = f64::from(last.fragments);
        lsh = last.largest_share;
        med = last.median_km;
        p90 = last.p90_km;
        // Skip the first SETTLE_MYR (initial continents are still assembling).
        min_med = tr
            .frames
            .iter()
            .filter(|f| f.time_myr >= SETTLE_MYR)
            .map(|f| f.median_km)
            .fold(f64::INFINITY, f64::min);
        if !min_med.is_finite() {
            min_med = med;
        }
    }
    m.push(Metric::new(
        "crust_pct",
        T,
        "Continental crust share of surface (end)",
        "%",
        cp,
        lit::CONT_CRUST_PCT,
        "Cogley 1984",
        (33.0, 48.0),
        (20.0, 62.0),
        1.0,
        true,
    ));
    m.push(Metric::new(
        "crust_drift",
        T,
        "Continental area trend (abs. OLS slope)",
        " %/Gyr",
        drift,
        0.0,
        "validation-stats §2",
        (NEG, 5.0),
        (NEG, 25.0),
        3.0,
        true,
    ));
    m.push(Metric::new(
        "crust_fragments",
        T,
        "Continental fragments ≥ 10⁵ km² × (r/R⊕)² (end)",
        "",
        frag,
        lit::CONT_BLOCKS,
        "Cogley 1984",
        (4.0, 25.0),
        (1.0, 60.0),
        1.0,
        false,
    ));
    m.push(Metric::new(
        "crust_largest_share",
        T,
        "Largest continental block share (end)",
        "",
        lsh,
        f64::NAN,
        "cf. land 0.54",
        (0.3, 0.95),
        (0.12, 1.01),
        0.5,
        false,
    ));
    m.push(Metric::new(
        "crust_median_km",
        T,
        "Crust median distance to ocean crust (end)",
        " km",
        med,
        f64::NAN,
        "R1 gate ≥ 300 km × r/R⊕",
        (300.0 * k, POS),
        (180.0 * k, POS),
        3.0,
        true,
    ));
    m.push(Metric::new(
        "crust_p90_km",
        T,
        "Crust 90th pct distance to ocean crust (end)",
        " km",
        p90,
        f64::NAN,
        "R1 gate ≥ 800 km × r/R⊕",
        (800.0 * k, POS),
        (450.0 * k, POS),
        2.0,
        false,
    ));
    m.push(Metric::new(
        "crust_min_median_km",
        T,
        "Crust median distance, minimum over history (≥ 100 Myr)",
        " km",
        min_med,
        f64::NAN,
        "R1 gate ≥ 300 km × r/R⊕",
        (300.0 * k, POS),
        (150.0 * k, POS),
        2.0,
        false,
    ));

    kinematics::push_metrics(&mut m, history.map_or(&[], |h| &h.kinematics[..]));
    let (sea_range, sea_max) = history.map_or((f64::NAN, f64::NAN), |t| t.sea_anomaly_range());
    for (id, name, value) in [
        (
            "sea_level_range_m",
            "History eustatic sea-level range (≥ 100 Myr)",
            sea_range,
        ),
        (
            "sea_level_max_abs_m",
            "History largest eustatic anomaly (from the configured-fraction level)",
            sea_max,
        ),
    ] {
        m.push(Metric::new(
            id,
            T,
            name,
            " m",
            value,
            f64::NAN,
            "diagnostic",
            (NEG, POS),
            (NEG, POS),
            0.0,
            false,
        ));
    }

    Report {
        seed: world.config.seed.clone(),
        cells: world.mesh.len(),
        time_myr: world.time_myr,
        metrics: m,
        budget: history.map_or_else(String::new, |h| h.budget_markdown(250.0)),
    }
}

/// Ocean depth budget, seafloor age and sediment, and shelf width by margin type (R8,
/// R16). Diagnostics without an Earth value carry weight 0 (reported, never scored).
fn ocean_metrics(world: &World, mask: &[bool], k: f64, m: &mut Vec<Metric>) {
    const O: &str = "Ocean";
    let mesh = &world.mesh;
    let n = mesh.len();
    let r = world.radius_km();
    let nan = f64::NAN;
    let (mut on_cont, mut d_ocean, mut d_cont) = (nan, nan, nan);
    let (mut age_mean, mut age_p50, mut age_p99, mut sed_mean) = (nan, nan, nan, nan);
    let mut ridge_depth = nan;
    let (mut w_passive, mut w_active) = (nan, nan);
    let mut margin = MarginProfile::empty();
    if let Some(g) = world.geology.as_ref().filter(|g| g.crust.len() == n) {
        let cont = |c: usize| crate::tectonics::is_cont(g.crust[c]);
        let (mut oa, mut ca, mut od, mut cd, mut sa) = (0.0, 0.0, 0.0, 0.0, 0.0);
        let mut ages = Vec::new();
        for c in 0..n {
            if mask[c] {
                continue;
            }
            let a = mesh.area[c];
            let depth = -f64::from(world.elevation[c]);
            if cont(c) {
                ca += a;
                cd += a * depth;
            } else {
                oa += a;
                od += a * depth;
                ages.push((f64::from(g.crust_age.get(c).copied().unwrap_or(0.0)), a));
                sa += a * f64::from(g.sediment_m.get(c).copied().unwrap_or(0.0));
            }
        }
        if oa + ca > 0.0 {
            on_cont = 100.0 * ca / (oa + ca);
        }
        if oa > 0.0 {
            d_ocean = od / oa;
            sed_mean = if g.sediment_m.len() == n {
                sa / oa
            } else {
                nan
            };
            age_mean = ages.iter().map(|p| p.0 * p.1).sum::<f64>() / oa;
            let young: Vec<(f64, f64)> = (0..n)
                .filter(|&c| {
                    !mask[c]
                        && !cont(c)
                        && g.crust_age.get(c).is_some_and(|&age| age < RIDGE_AGE_MYR)
                })
                .map(|c| (-f64::from(world.elevation[c]), mesh.area[c]))
                .collect();
            if !young.is_empty() {
                ridge_depth = weighted_quantile(&young, 0.5);
            }
            age_p50 = weighted_quantile(&ages, 0.5);
            age_p99 = weighted_quantile(&ages, 0.99);
        }
        if ca > 0.0 {
            d_cont = cd / ca;
        }
        if g.boundary.len() == n {
            let convergent = |c: usize| {
                g.boundary[c] == crate::tectonics::Boundary::Convergent as u8
                    || g.boundary[c] == crate::tectonics::Boundary::Subduction as u8
            };
            let to_conv = dijkstra(mesh, &convergent);
            let active = |c: usize| to_conv[c] * r <= lit::ACTIVE_MARGIN_KM * k;
            // [passive, active]: shelf area (unit sphere) and coastline length (km).
            let mut shelf = [0.0f64; 2];
            let mut coast = [0.0f64; 2];
            for c in 0..n {
                if !mask[c] && world.elevation[c] >= -200.0 {
                    shelf[usize::from(active(c))] += mesh.area[c];
                }
                if !mask[c] {
                    continue;
                }
                let nb = mesh.neighbors(c);
                let tr = mesh.cell_tris(c);
                let len = nb.len();
                for i in 0..len {
                    let b = nb[i] as usize;
                    if mask[b] {
                        continue;
                    }
                    let t0 = tr[(i + len - 1) % len] as usize;
                    let t1 = tr[i] as usize;
                    let edge = math::angle(mesh.circumcenters[t0], mesh.circumcenters[t1]) * r;
                    coast[usize::from(active(c) || active(b))] += edge;
                }
            }
            let width = |i: usize| {
                if coast[i] > 0.0 {
                    shelf[i] * r * r / coast[i]
                } else {
                    nan
                }
            };
            w_passive = width(0);
            w_active = width(1);
            if g.thickness.len() == n {
                margin = MarginProfile::of(world, &|c| active(c), k);
            }
        }
    }
    let info = |id, name, unit, value| {
        Metric::new(
            id,
            O,
            name,
            unit,
            value,
            nan,
            "diagnostic",
            (NEG, POS),
            (NEG, POS),
            0.0,
            false,
        )
    };
    m.push(Metric::new(
        "ocean_on_cont_pct",
        O,
        "Ocean on continental crust, share of ocean",
        "%",
        on_cont,
        lit::OCEAN_ON_CONT_PCT,
        "Cogley 1984",
        (12.0, 22.0),
        (4.0, 35.0),
        0.5,
        false,
    ));
    m.push(info(
        "ocean_depth_oceanic_m",
        "Mean ocean depth over oceanic crust",
        " m",
        d_ocean,
    ));
    m.push(info(
        "ocean_depth_cont_m",
        "Mean ocean depth over continental crust",
        " m",
        d_cont,
    ));
    m.push(Metric::new(
        "ridge_depth_m",
        O,
        "Median depth of ocean floor younger than 5 Myr (ridge datum)",
        " m",
        ridge_depth,
        lit::RIDGE_DEPTH_M,
        "Parsons & Sclater 1977",
        (NEG, POS),
        (NEG, POS),
        0.0,
        false,
    ));
    m.push(info(
        "seafloor_age_mean_myr",
        "Mean seafloor age",
        " Myr",
        age_mean,
    ));
    m.push(info(
        "seafloor_age_p50_myr",
        "Median seafloor age",
        " Myr",
        age_p50,
    ));
    m.push(info(
        "seafloor_age_p99_myr",
        "99th percentile seafloor age",
        " Myr",
        age_p99,
    ));
    m.push(info(
        "ocean_sed_mean_m",
        "Mean sediment on oceanic crust",
        " m",
        sed_mean,
    ));
    for b in 0..MARGIN_BANDS_KM.len() {
        m.push(Metric::new(
            MARGIN_THICK_IDS[b],
            O,
            MARGIN_THICK_NAMES[b],
            " km",
            margin.thick_km[b],
            nan,
            "Péron-Pinvidic et al. 2013",
            (NEG, POS),
            (NEG, POS),
            0.0,
            false,
        ));
        m.push(Metric::new(
            MARGIN_ELEV_IDS[b],
            O,
            MARGIN_ELEV_NAMES[b],
            " m",
            margin.elev_m[b],
            nan,
            "diagnostic",
            (NEG, POS),
            (NEG, POS),
            0.0,
            false,
        ));
    }
    for (id, name, value) in [
        (
            "margin_thinned_width_km",
            "Passive-margin width of crust thinner than 30 km",
            margin.thinned_width_km,
        ),
        (
            "margin_hyper_width_km",
            "Passive-margin width of crust thinner than 20 km",
            margin.hyper_width_km,
        ),
    ] {
        m.push(Metric::new(
            id,
            O,
            name,
            " km",
            value,
            nan,
            "Péron-Pinvidic et al. 2013",
            (NEG, POS),
            (NEG, POS),
            0.0,
            false,
        ));
    }
    let (g, f) = factor(lit::SHELF_WIDTH_PASSIVE_KM * k, 1.8, 4.0);
    m.push(Metric::new(
        "shelf_width_passive_km",
        O,
        "Mean shelf width, passive margins",
        " km",
        w_passive,
        lit::SHELF_WIDTH_PASSIVE_KM * k,
        "Harris et al. 2014",
        g,
        f,
        0.5,
        false,
    ));
    let (g, f) = factor(lit::SHELF_WIDTH_ACTIVE_KM * k, 2.5, 6.0);
    m.push(Metric::new(
        "shelf_width_active_km",
        O,
        "Mean shelf width, active margins (≤ 300 km × r/R⊕ from convergence)",
        " km",
        w_active,
        lit::SHELF_WIDTH_ACTIVE_KM * k,
        "Harris et al. 2014",
        g,
        f,
        0.5,
        false,
    ));
}

/// Distance bands (km × r/R⊕) inboard of the continent–ocean boundary for the margin profile.
const MARGIN_BANDS_KM: [(f64, f64); 4] =
    [(0.0, 100.0), (100.0, 200.0), (200.0, 400.0), (400.0, 800.0)];
const MARGIN_THICK_IDS: [&str; 4] = [
    "margin_thick_0_100_km",
    "margin_thick_100_200_km",
    "margin_thick_200_400_km",
    "margin_thick_400_800_km",
];
const MARGIN_THICK_NAMES: [&str; 4] = [
    "Passive-margin crust thickness, 0–100 km inboard of ocean crust",
    "Passive-margin crust thickness, 100–200 km inboard",
    "Passive-margin crust thickness, 200–400 km inboard",
    "Passive-margin crust thickness, 400–800 km inboard",
];
const MARGIN_ELEV_NAMES: [&str; 4] = [
    "Passive-margin surface, 0–100 km inboard of ocean crust",
    "Passive-margin surface, 100–200 km inboard",
    "Passive-margin surface, 200–400 km inboard",
    "Passive-margin surface, 400–800 km inboard",
];
const MARGIN_ELEV_IDS: [&str; 4] = [
    "margin_elev_0_100_m",
    "margin_elev_100_200_m",
    "margin_elev_200_400_m",
    "margin_elev_400_800_m",
];

/// Passive-margin crust: mean thickness and surface by distance inboard of the
/// continent–ocean boundary (the edge of continental crust), and the width of stretched
/// crust (area thinner than a threshold within 800 km of the boundary, per boundary length).
struct MarginProfile {
    thick_km: [f64; 4],
    elev_m: [f64; 4],
    thinned_width_km: f64,
    hyper_width_km: f64,
}

impl MarginProfile {
    fn empty() -> Self {
        Self {
            thick_km: [f64::NAN; 4],
            elev_m: [f64::NAN; 4],
            thinned_width_km: f64::NAN,
            hyper_width_km: f64::NAN,
        }
    }

    fn of(world: &World, active: &dyn Fn(usize) -> bool, k: f64) -> Self {
        let Some(g) = world.geology.as_ref() else {
            return Self::empty();
        };
        let mesh = &world.mesh;
        let r = world.radius_km();
        let cont = |c: usize| crate::tectonics::is_cont(g.crust[c]);
        let inboard = dijkstra(mesh, &|c| !cont(c));
        let mut sums = [(0.0f64, 0.0f64, 0.0f64); 4];
        let (mut thinned, mut hyper, mut boundary) = (0.0f64, 0.0f64, 0.0f64);
        for c in 0..mesh.len() {
            if !cont(c) || active(c) {
                continue;
            }
            let distance = inboard[c] * r;
            let a = mesh.area[c];
            let thickness = f64::from(g.thickness[c]);
            for (b, (lo, hi)) in MARGIN_BANDS_KM.iter().enumerate() {
                if distance >= lo * k && distance < hi * k {
                    sums[b].0 += a * thickness;
                    sums[b].1 += a * f64::from(world.elevation[c]);
                    sums[b].2 += a;
                }
            }
            if distance < MARGIN_BANDS_KM[3].1 * k {
                if thickness < 30.0 {
                    thinned += a;
                }
                if thickness < 20.0 {
                    hyper += a;
                }
            }
            let nb = mesh.neighbors(c);
            let tr = mesh.cell_tris(c);
            let len = nb.len();
            for i in 0..len {
                let o = nb[i] as usize;
                if cont(o) || active(o) {
                    continue;
                }
                let t0 = tr[(i + len - 1) % len] as usize;
                let t1 = tr[i] as usize;
                boundary += math::angle(mesh.circumcenters[t0], mesh.circumcenters[t1]) * r;
            }
        }
        let width = |area: f64| {
            if boundary > 0.0 {
                area * r * r / boundary
            } else {
                f64::NAN
            }
        };
        let mean = |x: f64, a: f64| if a > 0.0 { x / a } else { f64::NAN };
        Self {
            thick_km: sums.map(|(t, _, a)| mean(t, a)),
            elev_m: sums.map(|(_, e, a)| mean(e, a)),
            thinned_width_km: width(thinned),
            hyper_width_km: width(hyper),
        }
    }
}

/// Ocean floor younger than this (Myr) samples the ridge datum.
const RIDGE_AGE_MYR: f32 = 5.0;

/// Parses the raw ETOPO1 fixture bytes (little-endian i16).
pub fn parse_dem(bytes: &[u8]) -> Vec<i16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect()
}

/// Builds the full world for `config` (history to `duration_myr`, then Phase F) and scores
/// it against ETOPO1 (`dem`) on the same mesh. `Err(Cancelled)` if `ctx` is cancelled.
pub fn run(
    config: &WorldConfig,
    dem: Option<&[i16]>,
    ctx: &crate::progress::Ctx,
) -> crate::progress::StageResult<Report> {
    let mut h = History::new(config);
    h.run(0, config.timeline.duration_myr, ctx)?;
    let mut w = h.finish_terrain(0, config.timeline.duration_myr, config);
    crate::pipeline::finish(&mut w, ctx)?;
    let trace = HistoryTrace::of(&h, 0, 80);
    let earth = dem.map(|d| Shape::of(&earth_on_mesh(d, w.mesh.clone(), config)));
    Ok(evaluate(&w, earth.as_ref(), Some(&trace)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_bands() {
        assert_eq!(score(5.0, (4.0, 6.0), (2.0, 8.0)).1, Status::Pass);
        let (s, st) = score(3.0, (4.0, 6.0), (2.0, 8.0));
        assert!((s - 0.5).abs() < 1e-12 && st == Status::Warn);
        assert_eq!(score(9.0, (4.0, 6.0), (2.0, 8.0)).1, Status::Fail);
        assert_eq!(
            score(f64::NAN, (4.0, 6.0), (2.0, 8.0)).1,
            Status::NotAvailable
        );
    }

    #[test]
    fn quantiles_and_w1() {
        let q = quantiles((0..1000).map(|i| (f64::from(i), 1.0)));
        assert_eq!(q.len(), NQ);
        assert!((q[50] - 505.0).abs() < 1.5);
        assert!(w1(&q, &q).abs() < 1e-12);
        let pairs: Vec<(f64, f64)> = (0..101).map(|i| (f64::from(i), 1.0)).collect();
        assert_eq!(weighted_quantile(&pairs, 0.5), 50.0);
    }

    #[test]
    fn nan_reference_is_not_available() {
        // An ETOPO-only metric without the DEM: value finite, bands NaN → n/a, not FAIL.
        let (g, f) = factor(f64::NAN, 1.6, 4.0);
        let (s, st) = score(50.0, g, f);
        assert!(s.is_nan() && st == Status::NotAvailable);
    }

    #[test]
    fn true_median() {
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&mut [4.0, 1.0, 3.0, 2.0]), 2.5);
        assert!(median(&mut []).is_nan());
    }

    #[test]
    fn bilinear_dem_interpolates_and_wraps() {
        // Value = column index: linear in longitude, with a seam at the date line.
        let dem: Vec<i16> = (0..DEM_W * DEM_H).map(|i| (i % DEM_W) as i16).collect();
        // Halfway between the centres of columns 10 and 11.
        let lon = -179.75 + 0.5 * 10.5;
        assert!((dem_bilinear(&dem, 0.0, lon) - 10.5).abs() < 1e-9);
        // Exactly on a centre.
        assert!((dem_bilinear(&dem, 45.25, -179.75 + 0.5 * 300.0) - 300.0).abs() < 1e-9);
        // Across the seam: between column 719 (lon 179.75) and column 0 (lon −179.75).
        let v = dem_bilinear(&dem, 0.0, 180.0);
        assert!((v - 0.5 * (719.0 + 0.0)).abs() < 1e-9, "{v}");
        // Poles clamp to the first / last row.
        assert!(dem_bilinear(&dem, 90.0, 0.0).is_finite());
        assert!(dem_bilinear(&dem, -90.0, 0.0).is_finite());
    }

    /// Tilted off the cube-map axes so a great-circle coast does not run along box edges.
    fn cap_axis() -> Vec3 {
        math::normalize([0.31, 0.47, 0.83])
    }

    /// Land is a spherical cap of angular radius `theta` around [`cap_axis`] (θ = π/2: a
    /// hemisphere).
    fn cap_world(n: usize, theta: f64, radius_earths: f64) -> World {
        let mesh = Arc::new(SphereMesh::build(n, crate::rng::Key(7), 0.5, 1));
        let elev: Vec<f32> = mesh
            .points
            .iter()
            .map(|&p| {
                if math::angle(p, cap_axis()) < theta {
                    500.0
                } else {
                    -4000.0
                }
            })
            .collect();
        let mut cfg = WorldConfig::default();
        cfg.planet.radius_earths = radius_earths;
        World::new(cfg, mesh, elev)
    }

    #[test]
    fn spherical_cap_continent() {
        let theta = 0.5;
        let w = cap_world(20_000, theta, 1.0);
        let s = Shape::of(&w);
        let r = w.radius_km();
        // Area-weighted median depth below the coast: the cap within α_m holds half the area.
        let alpha_m = math::acos(1.0 - 0.5 * (1.0 - math::cos(theta)));
        let expect = r * (theta - alpha_m);
        // Distances run from ocean-cell centres (≈ half a spacing beyond the true coast) along
        // mesh paths, so allow ~half a spacing plus a few % of path inflation.
        let half_sp = 0.5 * w.mesh.spacing * r;
        println!(
            "cap: median {:.0} km (analytic {expect:.0}), shore_dev {:.3}, dim {:.3}",
            s.coast_median_km, s.shore_dev, s.coast_dim
        );
        assert!(
            s.coast_median_km > expect - 0.05 * expect
                && s.coast_median_km < expect + half_sp + 0.1 * expect,
            "median {} vs {expect} (half spacing {half_sp})",
            s.coast_median_km
        );
        assert_eq!(s.n_landmasses, 1.0);
        assert!((s.largest_share - 1.0).abs() < 1e-12);
        // A circle: shoreline development ≈ cos(θ/2) ≈ 0.97 analytically; the Voronoi
        // staircase coast adds a stencil factor, cancelled in real use by scoring against
        // ETOPO on the same mesh.
        assert!(
            s.shore_dev > 0.9 && s.shore_dev < 1.35,
            "shore_dev {}",
            s.shore_dev
        );

        // Radius scaling: the same shape on a 2 R⊕ planet doubles every distance and keeps
        // the area-thresholded counts.
        let w2 = cap_world(20_000, theta, 2.0);
        let s2 = Shape::of(&w2);
        assert!((s2.coast_median_km / s.coast_median_km - 2.0).abs() < 1e-9);
        assert!((s2.interior_pct - s.interior_pct).abs() < 1e-9);
        assert_eq!(s2.n_landmasses, s.n_landmasses);
    }

    #[test]
    fn straight_coast_has_dimension_one() {
        // Hemisphere: the coast is a (tilted) great circle.
        let w = cap_world(20_000, math::PI / 2.0, 1.0);
        let s = Shape::of(&w);
        assert!((s.coast_dim - 1.0).abs() < 0.1, "dimension {}", s.coast_dim);
    }

    #[test]
    fn sub_sea_level_lake_counts_as_land() {
        let mut w = cap_world(5_000, 0.6, 1.0);
        let n = w.mesh.len();
        // A cell well inside the cap, lowered below sea level and marked as a lake.
        let c = (0..n)
            .min_by(|&a, &b| {
                let da = math::angle(w.mesh.points[a], cap_axis());
                let db = math::angle(w.mesh.points[b], cap_axis());
                da.total_cmp(&db)
            })
            .unwrap();
        let before = Shape::of(&w).land_pct;
        w.elevation[c] = -50.0;
        let mut lake = vec![0u32; n];
        lake[c] = 1;
        w.hydro = Some(crate::hydro::Hydrology {
            lake,
            ..Default::default()
        });
        assert!(land_mask(&w)[c]);
        let s = Shape::of(&w);
        assert!((s.land_pct - before).abs() < 1e-12);
        assert_eq!(s.n_landmasses, 1.0);
    }

    #[test]
    fn path_inflation_is_modest() {
        let mesh = SphereMesh::build(10_000, crate::rng::Key(3), 0.5, 1);
        let f = mesh_path_inflation(&mesh);
        assert!(f > 1.0 && f < 1.25, "inflation {f}");
    }

    #[test]
    fn cube_boxes_cover_faces() {
        let mut k: Vec<u64> = crate::mesh::fibonacci(20_000, crate::rng::Key(1), 0.0)
            .into_iter()
            .map(|p| cube_box(p, 4))
            .collect();
        k.sort_unstable();
        k.dedup();
        assert_eq!(k.len(), 6 * 16);
    }
}
