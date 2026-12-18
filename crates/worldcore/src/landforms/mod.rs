//! Landforms: sparse, distinctive geological features sculpted into the finished terrain
//! (runs after the recent epoch, before biomes).
//!
//! Each feature kind has a strict suitability test built from the upstream stages and a
//! per-world cap, so a world typically gets zero to three of each kind, only where the
//! conditions justify them:
//!
//! * **Glacial** (`glacial`): terminal/recessional moraines with outwash plains at the
//!   last-glacial-maximum ice margin; moraine islands and forelands where that margin
//!   crosses a shallow shelf (Long Island, Cape Cod); fjords; finger lakes in overdeepened
//!   troughs; megaflood scablands below glacial lakes; drumlin fields and eskers.
//! * **Fluvial** (`fluvial`): canyons where a large river crosses a dry uplifted plateau
//!   (Grand Canyon, with side canyons); gorges where an antecedent river cuts a range;
//!   meander belts and oxbow lakes; deltas; braided outwash rivers.
//! * **Coastal** (`coastal`): barrier islands with lagoons, tombolos, rias, sea cliffs.
//! * **Volcanic / karst / arid** (`volcanic`): calderas and crater lakes, mesas and buttes,
//!   tower karst.
//!
//! Sculpting edits `world.elevation` with smooth falloffs and keeps `world.hydro`
//! consistent (`edit`): carving follows existing flow paths monotonically, new lakes are
//! registered with levels and outlets, new land is routed to the sea, and any receiver
//! that ends up higher than its donor is re-routed (or the donor filled), with discharge,
//! Strahler order and basins updated. Everything is a pure function of the world and the
//! seed (`Key::derive("landforms")`).

mod coastal;
mod edit;
mod fluvial;
mod glacial;
mod volcanic;

#[cfg(test)]
mod tests;

use crate::math;
use crate::mesh::SphereMesh;
use crate::progress::{Ctx, StageResult};
use crate::rng::Key;
use crate::world::World;

pub use edit::{uphill_count, validate_hydro};

/// Kinds of sculpted landform.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LandformKind {
    TerminalMoraine,
    MoraineIsland,
    MoraineForeland,
    OutwashPlain,
    Fjord,
    FingerLake,
    Scabland,
    DrumlinField,
    Esker,
    Canyon,
    Gorge,
    MeanderBelt,
    OxbowLake,
    Delta,
    BraidedRiver,
    BarrierIsland,
    Tombolo,
    Ria,
    SeaCliff,
    Caldera,
    Mesa,
    Karst,
}

impl LandformKind {
    pub const ALL: [LandformKind; 22] = [
        Self::TerminalMoraine,
        Self::MoraineIsland,
        Self::MoraineForeland,
        Self::OutwashPlain,
        Self::Fjord,
        Self::FingerLake,
        Self::Scabland,
        Self::DrumlinField,
        Self::Esker,
        Self::Canyon,
        Self::Gorge,
        Self::MeanderBelt,
        Self::OxbowLake,
        Self::Delta,
        Self::BraidedRiver,
        Self::BarrierIsland,
        Self::Tombolo,
        Self::Ria,
        Self::SeaCliff,
        Self::Caldera,
        Self::Mesa,
        Self::Karst,
    ];

    /// Human-readable name for labels and the inspector.
    pub fn label(self) -> &'static str {
        match self {
            Self::TerminalMoraine => "terminal moraine",
            Self::MoraineIsland => "moraine island",
            Self::MoraineForeland => "moraine foreland",
            Self::OutwashPlain => "outwash plain",
            Self::Fjord => "fjord",
            Self::FingerLake => "finger lake",
            Self::Scabland => "scablands",
            Self::DrumlinField => "drumlin field",
            Self::Esker => "esker",
            Self::Canyon => "canyon",
            Self::Gorge => "gorge",
            Self::MeanderBelt => "meander belt",
            Self::OxbowLake => "oxbow lake",
            Self::Delta => "delta",
            Self::BraidedRiver => "braided river",
            Self::BarrierIsland => "barrier island",
            Self::Tombolo => "tombolo",
            Self::Ria => "ria",
            Self::SeaCliff => "sea cliffs",
            Self::Caldera => "caldera",
            Self::Mesa => "mesas and buttes",
            Self::Karst => "tower karst",
        }
    }

    /// Stable machine id (exports, label styles).
    pub fn id(self) -> &'static str {
        match self {
            Self::TerminalMoraine => "terminal_moraine",
            Self::MoraineIsland => "moraine_island",
            Self::MoraineForeland => "moraine_foreland",
            Self::OutwashPlain => "outwash_plain",
            Self::Fjord => "fjord",
            Self::FingerLake => "finger_lake",
            Self::Scabland => "scabland",
            Self::DrumlinField => "drumlin_field",
            Self::Esker => "esker",
            Self::Canyon => "canyon",
            Self::Gorge => "gorge",
            Self::MeanderBelt => "meander_belt",
            Self::OxbowLake => "oxbow_lake",
            Self::Delta => "delta",
            Self::BraidedRiver => "braided_river",
            Self::BarrierIsland => "barrier_island",
            Self::Tombolo => "tombolo",
            Self::Ria => "ria",
            Self::SeaCliff => "sea_cliff",
            Self::Caldera => "caldera",
            Self::Mesa => "mesa",
            Self::Karst => "karst",
        }
    }

    /// Maximum number of features of this kind per world.
    pub fn cap(self) -> usize {
        match self {
            // ~20–30 features per world: rare, but present (user feedback).
            Self::FingerLake => 4,
            Self::TerminalMoraine
            | Self::OutwashPlain
            | Self::MoraineIsland
            | Self::Fjord
            | Self::Canyon
            | Self::Delta => 3,
            Self::Tombolo | Self::Karst | Self::DrumlinField | Self::Esker => 1,
            _ => 2,
        }
    }
}

/// One sculpted feature.
#[derive(Clone, Debug, PartialEq)]
pub struct Landform {
    pub kind: LandformKind,
    /// Best cell to anchor a label or inspector pin.
    pub name_hint_cell: u32,
    /// Label anchor (degrees).
    pub lat: f64,
    pub lon: f64,
    /// Cells shaped by (or belonging to) the feature, most characteristic first.
    pub cells: Vec<u32>,
    /// Largest absolute elevation change applied (m).
    pub relief_m: f32,
    /// Extent along the feature (km).
    pub length_km: f64,
    /// Suitability score that selected the feature (higher = more typical).
    pub score: f32,
}

/// Output of the landforms stage.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Landforms {
    pub features: Vec<Landform>,
    /// Feature index + 1 per cell (0 = none); the first feature to claim a cell wins.
    pub cell_feature: Vec<u32>,
    /// Engine time spent (ms), for diagnostics only (not part of the fingerprint).
    pub elapsed_ms: f64,
}

impl Landforms {
    /// The feature covering `cell`, if any.
    pub fn at(&self, cell: usize) -> Option<&Landform> {
        match self.cell_feature.get(cell) {
            Some(&i) if i > 0 => self.features.get(i as usize - 1),
            _ => None,
        }
    }

    pub fn count(&self, kind: LandformKind) -> usize {
        self.features.iter().filter(|f| f.kind == kind).count()
    }

    pub fn of_kind(&self, kind: LandformKind) -> impl Iterator<Item = &Landform> {
        self.features.iter().filter(move |f| f.kind == kind)
    }

    /// `(kind, count)` for every kind present, in `LandformKind::ALL` order.
    pub fn summary(&self) -> Vec<(LandformKind, usize)> {
        LandformKind::ALL
            .iter()
            .map(|&k| (k, self.count(k)))
            .filter(|&(_, n)| n > 0)
            .collect()
    }
}

/// Runs the landforms stage: detects suitable sites, sculpts `world.elevation`, keeps
/// `world.hydro` valid and returns the feature list. Kinds whose inputs are missing
/// (no epoch → no glacial features, no hydrology → no river features, …) are skipped.
pub fn apply(world: &mut World, ctx: &Ctx) -> StageResult<Landforms> {
    // `Instant` panics on wasm32-unknown-unknown; timing is native-only diagnostics.
    #[cfg(not(target_arch = "wasm32"))]
    let t0 = std::time::Instant::now();
    ctx.report("landforms", 0.0);
    let hydro = world.hydro.take();
    let elevation = world.elevation.clone();
    let mut s = Sculpt::new(world, elevation, hydro);
    glacial::run(&mut s);
    ctx.check()?;
    ctx.report("landforms", 0.3);
    fluvial::run(&mut s);
    ctx.check()?;
    ctx.report("landforms", 0.55);
    coastal::run(&mut s);
    ctx.check()?;
    ctx.report("landforms", 0.7);
    volcanic::run(&mut s);
    ctx.check()?;
    ctx.report("landforms", 0.85);
    s.finish();
    let Sculpt {
        e, hy, features, ..
    } = s;
    world.elevation = e;
    world.hydro = hy;
    world.elevation_changed();
    let mut cell_feature = vec![0u32; world.mesh.len()];
    for (i, f) in features.iter().enumerate() {
        for &c in &f.cells {
            if cell_feature[c as usize] == 0 {
                cell_feature[c as usize] = i as u32 + 1;
            }
        }
    }
    ctx.report("landforms", 1.0);
    Ok(Landforms {
        features,
        cell_feature,
        #[cfg(not(target_arch = "wasm32"))]
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        #[cfg(target_arch = "wasm32")]
        elapsed_ms: 0.0,
    })
}

// ---------------------------------------------------------------------------------------
// Shared sculpting state.

/// Working state shared by the feature detectors.
pub(crate) struct Sculpt<'w> {
    pub w: &'w World,
    pub mesh: &'w SphereMesh,
    /// Working elevation (m).
    pub e: Vec<f32>,
    /// Elevation before the stage (m).
    pub e0: Vec<f32>,
    pub hy: Option<crate::hydro::Hydrology>,
    pub key: Key,
    pub spacing_km: f64,
    /// Cell → feature index + 1 claimed by a sculpt (prevents overlaps).
    pub claim: Vec<u32>,
    pub features: Vec<Landform>,
    /// Donor lists of the original flow graph (CSR).
    pub don_off: Vec<u32>,
    pub don: Vec<u32>,
    pub relief0: Vec<f32>,
}

impl<'w> Sculpt<'w> {
    fn new(w: &'w World, e: Vec<f32>, hy: Option<crate::hydro::Hydrology>) -> Self {
        let mesh = &*w.mesh;
        let n = mesh.len();
        let (don_off, don) = match &hy {
            Some(h) => edit::donors(&h.flow_to),
            None => (vec![0; n + 1], Vec::new()),
        };
        let relief0 = (0..n)
            .map(|c| {
                mesh.neighbors(c)
                    .iter()
                    .map(|&j| (e[j as usize] - e[c]).abs())
                    .fold(0.0, f32::max)
            })
            .collect();
        Self {
            w,
            mesh,
            e0: e.clone(),
            e,
            hy,
            key: Key::from_seed(&w.config.seed).derive("landforms"),
            spacing_km: mesh.spacing * w.radius_km(),
            claim: vec![0; n],
            features: Vec::new(),
            don_off,
            don,
            relief0,
        }
    }

    pub fn n(&self) -> usize {
        self.mesh.len()
    }

    /// Donors of `c` in the original flow graph.
    pub fn donors_of(&self, c: usize) -> &[u32] {
        &self.don[self.don_off[c] as usize..self.don_off[c + 1] as usize]
    }

    pub fn free(&self, c: usize) -> bool {
        self.claim[c] == 0
    }

    pub fn lake(&self, c: usize) -> u32 {
        self.hy.as_ref().map_or(0, |h| h.lake[c])
    }

    pub fn rcv(&self, c: usize) -> Option<usize> {
        let h = self.hy.as_ref()?;
        let r = h.flow_to[c];
        (r != crate::hydro::NO_FLOW).then_some(r as usize)
    }

    pub fn q(&self, c: usize) -> f32 {
        self.hy.as_ref().map_or(0.0, |h| h.discharge[c])
    }

    pub fn order(&self, c: usize) -> u8 {
        self.hy.as_ref().map_or(0, |h| h.order[c])
    }

    /// Aridity index P/PET (epoch), else a precipitation proxy, else `None`.
    pub fn aridity(&self, c: usize) -> Option<f32> {
        if let Some(ep) = &self.w.epoch
            && ep.aridity.len() == self.n()
        {
            return Some(ep.aridity[c]);
        }
        let cl = self.w.climate.as_ref()?;
        (cl.precip.len() == self.n()).then(|| cl.precip[c].iter().sum::<f32>() / 1000.0)
    }

    /// Annual mean temperature (°C): epoch cache, climate, or a latitude fallback.
    pub fn t_ann(&self, c: usize) -> f32 {
        if let Some(ep) = &self.w.epoch
            && ep.t_ann.len() == self.n()
        {
            return ep.t_ann[c];
        }
        if let Some(cl) = &self.w.climate
            && cl.temp.len() == self.n()
        {
            return cl.temp[c].iter().sum::<f32>() / 12.0;
        }
        28.0 - 0.55 * self.lat(c).abs() as f32 - 0.0065 * self.e0[c].max(0.0)
    }

    /// Latitude (degrees) of a cell.
    pub fn lat(&self, c: usize) -> f64 {
        math::to_lat_lon(self.mesh.points[c]).0
    }

    /// Deterministic value noise at a cell, in [-1, 1], at `freq` cycles per cell spacing.
    pub fn noise(&self, c: usize, channel: u64, freq: f64) -> f64 {
        let p = math::scale(self.mesh.points[c], freq / self.mesh.spacing);
        crate::noise::fbm(self.key.hash(channel, 0, 0), p, 3, 2.0, 0.5)
    }

    /// Distance in km between cells.
    pub fn dist_km(&self, a: usize, b: usize) -> f64 {
        self.mesh.dist(a, b) * self.w.radius_km()
    }

    /// Follows the flow graph downstream from `c` for at most `max` steps (stops at the
    /// sea, a lake or a sink). Includes `c`.
    pub fn path_down(&self, c: usize, max: usize) -> Vec<usize> {
        let mut p = vec![c];
        let mut cur = c;
        while p.len() < max {
            match self.rcv(cur) {
                Some(r) if self.e[r] >= 0.0 && self.lake(r) == 0 && !p.contains(&r) => {
                    p.push(r);
                    cur = r;
                }
                _ => break,
            }
        }
        p
    }

    /// Whether any cell within `hops` of `c` is claimed by an existing feature.
    pub fn near_claimed(&self, c: usize, hops: usize) -> bool {
        let mut front = vec![c];
        let mut seen = vec![c];
        for _ in 0..=hops {
            if front.iter().any(|&x| self.claim[x] != 0) {
                return true;
            }
            let mut next = Vec::new();
            for &x in &front {
                for &j in self.mesh.neighbors(x) {
                    let j = j as usize;
                    if !seen.contains(&j) {
                        seen.push(j);
                        next.push(j);
                    }
                }
            }
            front = next;
        }
        false
    }

    /// Cells within `hops` neighbourhood rings of `seeds` (BFS, deterministic order), with
    /// their ring index.
    pub fn rings(
        &self,
        seeds: &[usize],
        hops: usize,
        pass: impl Fn(usize) -> bool,
    ) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = seeds.iter().map(|&c| (c, 0)).collect();
        let mut mark = std::collections::BTreeSet::new();
        mark.extend(seeds.iter().copied());
        let mut i = 0;
        while i < out.len() {
            let (c, d) = out[i];
            i += 1;
            if d >= hops {
                continue;
            }
            for &j in self.mesh.neighbors(c) {
                let j = j as usize;
                if pass(j) && mark.insert(j) {
                    out.push((j, d + 1));
                }
            }
        }
        out
    }

    /// Records a feature and claims its cells. Returns false (and records nothing) when
    /// the kind's cap is reached.
    pub fn record(
        &mut self,
        kind: LandformKind,
        cells: Vec<u32>,
        anchor: usize,
        score: f32,
    ) -> bool {
        if cells.is_empty() || self.features.iter().filter(|f| f.kind == kind).count() >= kind.cap()
        {
            return false;
        }
        // The anchor must belong to the feature so `Landforms::at` resolves it.
        let anchor = if cells.contains(&(anchor as u32)) {
            anchor
        } else {
            cells[0] as usize
        };
        let idx = self.features.len() as u32 + 1;
        let mut relief: f32 = 0.0;
        let (mut a, mut b) = (anchor, anchor);
        let mut best = 0.0;
        for &c in &cells {
            let c = c as usize;
            relief = relief.max((self.e[c] - self.e0[c]).abs());
            if self.claim[c] == 0 {
                self.claim[c] = idx;
            }
            let d = self.mesh.dist(anchor, c);
            if d > best {
                best = d;
                b = c;
            }
        }
        let mut best = 0.0;
        for &c in &cells {
            let d = self.mesh.dist(b, c as usize);
            if d > best {
                best = d;
                a = c as usize;
            }
        }
        let length_km = (self.dist_km(a, b)).max(self.spacing_km);
        let (lat, lon) = math::to_lat_lon(self.mesh.points[anchor]);
        self.features.push(Landform {
            kind,
            name_hint_cell: anchor as u32,
            lat,
            lon,
            cells,
            relief_m: relief,
            length_km,
            score,
        });
        true
    }

    /// Lowers path cells (upstream → downstream) towards `target(i, current)`, keeping the
    /// profile non-increasing downstream; cells below the path end are lowered as needed
    /// so the river never runs uphill out of the carved reach.
    pub fn carve_path(&mut self, path: &[usize], target: impl Fn(usize, f32) -> f32) {
        let mut prev = f32::INFINITY;
        for (i, &c) in path.iter().enumerate() {
            let t = target(i, self.e[c]).min(prev);
            self.lower(c, t);
            prev = self.e[c];
        }
        let Some(&last) = path.last() else { return };
        let mut cur = self.rcv(last);
        for _ in 0..64 {
            let Some(c) = cur else { break };
            if self.e[c] < 0.0 || self.lake(c) != 0 || self.e[c] <= prev {
                break;
            }
            self.lower(c, prev);
            prev = self.e[c];
            cur = self.rcv(c);
        }
    }

    /// Mainstem upstream of `c`: repeatedly the donor with the largest discharge.
    pub fn path_up(&self, c: usize, max: usize, keep: impl Fn(usize) -> bool) -> Vec<usize> {
        let mut p = vec![c];
        let mut cur = c;
        while p.len() < max {
            let best = self
                .donors_of(cur)
                .iter()
                .map(|&d| d as usize)
                .filter(|&d| self.e0[d] >= 0.0 && self.lake(d) == 0)
                .max_by(|&a, &b| self.q(a).total_cmp(&self.q(b)).then(b.cmp(&a)));
            match best {
                Some(d) if keep(d) && !p.contains(&d) => {
                    p.push(d);
                    cur = d;
                }
                _ => break,
            }
        }
        p.reverse();
        p
    }

    pub fn at_cap(&self, kind: LandformKind) -> bool {
        self.features.iter().filter(|f| f.kind == kind).count() >= kind.cap()
    }

    fn finish(&mut self) {
        edit::finalize(self);
    }
}

/// Sorts candidates by descending score (ties by cell id) for deterministic picking.
pub(crate) fn sort_desc(v: &mut [(f32, usize)]) {
    v.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
}

/// Test fixture: a noise world with a tilted, dry-latitude plateau raised on its most
/// continental land, then hydrology. Exercises canyon carving where the base terrain has
/// no plateaus (used by the tests and the preview example).
#[doc(hidden)]
pub fn plateau_test_world(config: &crate::config::WorldConfig) -> World {
    let mut w = crate::terrain::noise_world(config);
    let n = w.mesh.len();
    let coast: Vec<usize> = (0..n)
        .filter(|&c| {
            w.elevation[c] >= 0.0
                && w.mesh
                    .neighbors(c)
                    .iter()
                    .any(|&j| w.elevation[j as usize] < 0.0)
        })
        .collect();
    let is_land: Vec<bool> = w.elevation.iter().map(|&e| e >= 0.0).collect();
    let land = |c: usize| is_land[c];
    let d = crate::graph::distance_field(&w.mesh, coast, land, f64::INFINITY);
    let center = (0..n)
        .filter(|&c| land(c) && (15.0..45.0).contains(&math::to_lat_lon(w.mesh.points[c]).0.abs()))
        .max_by(|&a, &b| d[a].total_cmp(&d[b]).then(b.cmp(&a)))
        .unwrap_or(0);
    let pc = w.mesh.points[center];
    let r = f64::from(d[center]).clamp(0.08, 0.2);
    let (east, _) = math::tangent_basis(pc);
    for c in 0..n {
        if !land(c) {
            continue;
        }
        let dc = math::angle(pc, w.mesh.points[c]);
        if dc >= r {
            continue;
        }
        let top = 1.0 - math::smoothstep(0.6 * r, r, dc);
        let tilt = math::dot(math::sub(w.mesh.points[c], pc), east) / r;
        let flat = 0.35 * f64::from(w.elevation[c]);
        w.elevation[c] = (flat + top * (1900.0 + 350.0 * tilt)) as f32
            + 0.65 * w.elevation[c] * (1.0 - top as f32);
    }
    w.elevation_changed();
    crate::hydro::simulate(&mut w, &Ctx::silent()).expect("not cancelled");
    w
}
