//! Landforms: distinctive geological features that emerge from surface-process
//! simulations of the finished terrain (runs after the recent epoch, before biomes;
//! SPEC §6.8b).
//!
//! The stage runs process models at full mesh resolution, in the order they acted:
//!
//! 1. **Fluvial incision** (`rivers::incise`): knickpoints from recent uplift travel
//!    upstream at stream-power celerity through layered rock: canyons and gorges.
//! 2. **Scarp retreat** (`layered::scarps`): where the history left a resistant cap
//!    (sandstone, limestone, basalt) over weak strata on dry ground, cliffs retreat from
//!    every river cut through the cap; ground the fronts did not reach stays capped:
//!    mesas and buttes.
//! 3. **Glaciation** (`ice`): a plastic / balance-flux reconstruction of the LGM ice
//!    sheets, sliding-law erosion that overdeepens troughs (fjords, finger lakes), debris
//!    carried to the margin through the epoch's ice-extent history (terminal and
//!    recessional moraines, outwash, moraine islands on the drowned shelf), ice-dammed
//!    lakes whose failure carves scablands, eskers and drumlins.
//! 4. **Lowstand incision** (`rivers::lowstand`): rivers cut towards the −120 m shoreline;
//!    the transgression drowns the valleys (rias).
//! 5. **Sediment budget** (`rivers::sediment`): supply vs transport capacity builds fans,
//!    floodplains and deltas (against wave reworking).
//! 6. **Coast** (`coast`): fetch-limited waves and CERC longshore drift build spits,
//!    barriers and tombolos; strong waves on high coasts cut cliffs.
//! 7. **Karst** (`layered::karst`): exposed limestone dissolves with runoff, warmth and
//!    CO₂ over its exposure time: tower karst in the wet tropics, sinkhole plains
//!    elsewhere; small streams on karst sink underground (losing streams).
//!
//! A detection pass (`detect`) then classifies the simulated changes (incision depth,
//! overdeepenings, deposits, new land) into `Landform` records: candidates of notable
//! physical size that are not mostly covered by a stronger feature. Every one is
//! recorded (no per-kind limit unless `landforms.perKindCap` is set); the map labels only
//! the `landforms.maxLabelled` most notable (default 30, range 10–150): the largest of
//! each kind first, then the second largest, and so on (`Landform::label_rank`).
//! Volcanic landforms (`magma`) are detected from the magmatism of the plate history:
//! calderas collapse where silicic magma supply under thick crust (or a mature basaltic
//! shield) is high and recent, sized by the magma volume; volcanic arcs, shield volcanoes,
//! island and seamount chains, traps and oceanic plateaus are classified from the volcanic
//! piles, their source and eruption age. Mesas, buttes and karst emerge from the layered
//! cover (`layered`). No landform is placed by rule any more.
//!
//! Hydrology stays consistent (`edit`, `basins`): incision lowers cells along the flow
//! graph monotonically, small closed basins left by the processes are filled, and the
//! finished surface is routed again (`hydro::reroute`), so a dammed lake rises to its new
//! spill point and every river and lake follows the ground. Everything is a pure function of the world and the seed
//! (`Key::derive("landforms")`).

mod basins;
mod coast;
mod detect;
mod edit;
mod geo;
mod ice;
mod layered;
mod magma;
mod rivers;

#[cfg(test)]
mod tests;

pub use basins::BasinFill;
use rayon::prelude::*;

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
    AlluvialFan,
    BraidedRiver,
    BarrierIsland,
    Spit,
    Tombolo,
    Ria,
    SeaCliff,
    Caldera,
    VolcanicArc,
    ShieldVolcano,
    IslandChain,
    SeamountChain,
    FloodBasalt,
    OceanicPlateau,
    Mesa,
    Karst,
    SinkholePlain,
}

impl LandformKind {
    pub const ALL: [LandformKind; 31] = [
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
        Self::AlluvialFan,
        Self::BraidedRiver,
        Self::BarrierIsland,
        Self::Spit,
        Self::Tombolo,
        Self::Ria,
        Self::SeaCliff,
        Self::Caldera,
        Self::VolcanicArc,
        Self::ShieldVolcano,
        Self::IslandChain,
        Self::SeamountChain,
        Self::FloodBasalt,
        Self::OceanicPlateau,
        Self::Mesa,
        Self::Karst,
        Self::SinkholePlain,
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
            Self::AlluvialFan => "alluvial fan",
            Self::BraidedRiver => "braided river",
            Self::BarrierIsland => "barrier island",
            Self::Spit => "spit",
            Self::Tombolo => "tombolo",
            Self::Ria => "ria",
            Self::SeaCliff => "sea cliffs",
            Self::Caldera => "caldera",
            Self::VolcanicArc => "volcanic arc",
            Self::ShieldVolcano => "shield volcano",
            Self::IslandChain => "volcanic islands",
            Self::SeamountChain => "seamounts",
            Self::FloodBasalt => "traps",
            Self::OceanicPlateau => "oceanic plateau",
            Self::Mesa => "mesas and buttes",
            Self::Karst => "tower karst",
            Self::SinkholePlain => "sinkhole plain",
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
            Self::AlluvialFan => "alluvial_fan",
            Self::BraidedRiver => "braided_river",
            Self::BarrierIsland => "barrier_island",
            Self::Spit => "spit",
            Self::Tombolo => "tombolo",
            Self::Ria => "ria",
            Self::SeaCliff => "sea_cliff",
            Self::Caldera => "caldera",
            Self::VolcanicArc => "volcanic_arc",
            Self::ShieldVolcano => "shield_volcano",
            Self::IslandChain => "island_chain",
            Self::SeamountChain => "seamount_chain",
            Self::FloodBasalt => "flood_basalt",
            Self::OceanicPlateau => "oceanic_plateau",
            Self::Mesa => "mesa",
            Self::Karst => "karst",
            Self::SinkholePlain => "sinkhole_plain",
        }
    }

    /// Rule-placed kinds (not detected from the process simulation).
    pub fn placed(self) -> bool {
        false
    }

    /// Limit on features of this kind per world for the optional `per_kind_cap` setting:
    /// `None` → unlimited for detected kinds; `Some(n)` → the classic cap scaled by
    /// `n / 4` (at least 1). Rule-placed kinds always keep their classic cap (they are
    /// placed by suitability rules, not detected).
    pub fn cap_for(self, per_kind_cap: Option<u32>) -> usize {
        let base = self.cap();
        if self.placed() {
            return base;
        }
        match per_kind_cap {
            None => usize::MAX,
            Some(n) => (base * n as usize).div_ceil(4).max(1),
        }
    }

    /// Classic per-kind cap (`per_kind_cap = Some(4)`).
    pub fn cap(self) -> usize {
        match self {
            Self::Caldera | Self::FloodBasalt | Self::OceanicPlateau | Self::ShieldVolcano => 2,
            Self::Mesa | Self::Karst | Self::SinkholePlain => 3,
            Self::DrumlinField | Self::Esker | Self::Scabland => 3,
            _ => 4,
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
    /// Position in the map-label order (0 = most notable) when the feature is among the
    /// `landforms.maxLabelled` labelled ones; `None` = recorded but not labelled.
    pub label_rank: Option<u32>,
}

/// Output of the landforms stage.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Landforms {
    pub features: Vec<Landform>,
    /// Feature index + 1 per cell (0 = none); the first feature to claim a cell wins.
    pub cell_feature: Vec<u32>,
    /// Cells the depression pass filled behind their spill outlets.
    pub basin_fills: Vec<BasinFill>,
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

    /// Features labelled on the map, in label order (most notable first).
    pub fn labelled(&self) -> Vec<&Landform> {
        let mut v: Vec<&Landform> = self
            .features
            .iter()
            .filter(|f| f.label_rank.is_some())
            .collect();
        v.sort_by_key(|f| f.label_rank);
        v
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

/// Runs the landforms stage: simulates the surface processes, sculpting `world.elevation`
/// while keeping `world.hydro` valid, and returns the detected features. Processes whose
/// inputs are missing (no epoch → no ice, no hydrology → no rivers, …) are skipped.
pub fn apply(world: &mut World, ctx: &Ctx) -> StageResult<Landforms> {
    // `Instant` panics on wasm32-unknown-unknown; timing is native-only diagnostics.
    #[cfg(not(target_arch = "wasm32"))]
    let t0 = std::time::Instant::now();
    ctx.report("landforms", 0.0);
    let hydro = world.hydro.take();
    let elevation = world.elevation.clone();
    let mut s = Sculpt::new(world, elevation, hydro);
    let mut t = Trace::new(s.n());
    rivers::incise(&mut s, &mut t);
    layered::scarps(&mut s, &mut t);
    ctx.check()?;
    ctx.report("landforms", 0.15);
    ice::run(&mut s, &mut t);
    ctx.check()?;
    ctx.report("landforms", 0.4);
    // Cut before rivers lay down sediment, so none settles behind a dam that will go.
    rivers::cut_dams(&mut s, &mut t);
    rivers::lowstand(&mut s, &mut t);
    coast::waves(&s, &mut t);
    rivers::sediment(&mut s, &mut t);
    ctx.check()?;
    ctx.report("landforms", 0.55);
    coast::drift(&mut s, &mut t);
    ctx.check()?;
    ctx.report("landforms", 0.65);
    magma::calderas(&mut s);
    layered::karst(&mut s, &mut t);
    let depressions = route_finished_ground(&mut s, &mut t, ctx)?;
    layered::sink_streams(&mut s, &mut t);
    detect::run(&mut s, &t, &depressions.lakes);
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
        basin_fills: depressions.fills,
        #[cfg(not(target_arch = "wasm32"))]
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        #[cfg(target_arch = "wasm32")]
        elapsed_ms: 0.0,
    })
}

/// Cuts the glacial dams that rivers had time for, fills or keeps the closed basins that
/// are left, and routes the result.
fn route_finished_ground(
    s: &mut Sculpt<'_>,
    t: &mut Trace,
    ctx: &Ctx,
) -> StageResult<basins::Depressions> {
    // Dams that rivers cut leave no pits: fill only what is still closed afterwards.
    let before = s.hy.clone();
    rivers::settle(s, t, ctx)?;
    let settled = std::mem::replace(&mut s.hy, before);
    let depressions = basins::resolve(s, |_, cells, depth| {
        // Closed basins become lakes on former ice-sheet beds (overdeepenings, moraine
        // dams); elsewhere small process pits are filled, as hydrology breaches them.
        depth >= 15.0 && cells.iter().any(|&c| t.lgm_ice[c as usize])
    });
    ctx.check()?;
    ctx.report("landforms", 0.8);
    if let Some(steering) = settled {
        s.hy = Some(crate::hydro::reroute_over_sills(
            s.w, &mut s.e, steering, ctx,
        )?);
    }
    Ok(depressions)
}

/// Per-cell record of what each surface process did (input to detection).
pub(crate) struct Trace {
    /// Glaciated at the last glacial maximum; reconstructed ice thickness (m).
    pub lgm_ice: Vec<bool>,
    pub ice_h: Vec<f32>,
    pub u_b: Vec<f32>,
    /// Glacial erosion applied (m); moraine and outwash deposits (m).
    pub glacial_ero: Vec<f32>,
    /// Glacial deposits (m) beside the rivers that cut through them.
    pub moraine: Vec<f32>,
    pub outwash: Vec<f32>,
    /// Ground or sea floor (m) under the glacial deposits; the sky where there was no ice age.
    pub preglacial_bed: Vec<f32>,
    /// Depth (m) of the river cuts through glacial deposits.
    pub cut_dam: Vec<f32>,
    /// Megaflood erosion (m) and flood paths.
    pub flood: Vec<f32>,
    pub flood_paths: Vec<Vec<u32>>,
    pub esker: Vec<bool>,
    pub drumlin: Vec<bool>,
    /// Knickpoint incision (m) and lowstand incision (m).
    pub incision: Vec<f32>,
    pub lowstand: Vec<f32>,
    /// River sediment that lies on land (m) and delta deposits in the sea (m).
    pub fluvial_dep: Vec<f32>,
    pub delta_dep: Vec<f32>,
    /// Slope on which each river cell carries its whole load on.
    pub graded_slope: Vec<f32>,
    /// River load handed to the littoral drift at a coastal sea cell (m³/yr).
    pub river_to_coast: Vec<f32>,
    /// Coastal sea cells: significant wave height (m), direction (unit), onshore power.
    pub wave: Vec<f32>,
    pub wave_dir: Vec<[f32; 3]>,
    pub wave_power: Vec<f32>,
    /// Cliff retreat index on coastal land cells.
    pub cliff: Vec<f32>,
    /// Littoral deposits (m), breaker-zone barrier sites and spit tips.
    pub coast_dep: Vec<f32>,
    pub barrier_site: Vec<bool>,
    pub spit_tip: Vec<bool>,
    /// Scarp retreat: cover stripped (m) and caprock surviving on top (mesas, buttes).
    pub stripped: Vec<f32>,
    pub caprock: Vec<bool>,
    /// Karst: limestone dissolution depth (m), residual towers, sunk streams.
    pub karst: Vec<f32>,
    pub tower: Vec<bool>,
    pub sunk: Vec<bool>,
}

impl Trace {
    fn new(n: usize) -> Self {
        Self {
            lgm_ice: vec![false; n],
            ice_h: vec![0.0; n],
            u_b: vec![0.0; n],
            glacial_ero: vec![0.0; n],
            moraine: vec![0.0; n],
            outwash: vec![0.0; n],
            preglacial_bed: vec![f32::INFINITY; n],
            cut_dam: vec![0.0; n],
            flood: vec![0.0; n],
            flood_paths: Vec::new(),
            esker: vec![false; n],
            drumlin: vec![false; n],
            incision: vec![0.0; n],
            lowstand: vec![0.0; n],
            fluvial_dep: vec![0.0; n],
            delta_dep: vec![0.0; n],
            graded_slope: vec![0.0; n],
            river_to_coast: vec![0.0; n],
            wave: vec![0.0; n],
            wave_dir: vec![[0.0; 3]; n],
            wave_power: vec![0.0; n],
            cliff: vec![0.0; n],
            coast_dep: vec![0.0; n],
            barrier_site: vec![false; n],
            spit_tip: vec![false; n],
            stripped: vec![0.0; n],
            caprock: vec![false; n],
            karst: vec![0.0; n],
            tower: vec![false; n],
            sunk: vec![false; n],
        }
    }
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
    /// Mean land elevation over two neighbour rings (m), and roughness 0–1 (mean ring
    /// neighbour gradient over 15 m/km, so it does not depend on the mesh spacing).
    pub e_smooth: Vec<f32>,
    pub rough: Vec<f32>,
}

impl<'w> Sculpt<'w> {
    fn new(w: &'w World, e: Vec<f32>, hy: Option<crate::hydro::Hydrology>) -> Self {
        let mesh = &*w.mesh;
        let n = mesh.len();
        let (don_off, don) = match &hy {
            Some(h) => edit::donors(&h.flow_to),
            None => (vec![0; n + 1], Vec::new()),
        };
        let relief0: Vec<f32> = (0..n)
            .map(|c| {
                mesh.neighbors(c)
                    .iter()
                    .map(|&j| (e[j as usize] - e[c]).abs())
                    .fold(0.0, f32::max)
            })
            .collect::<Vec<f32>>();
        let ring2 = |c: usize| {
            let mut v = vec![c];
            for &j in mesh.neighbors(c) {
                v.push(j as usize);
                v.extend(mesh.neighbors(j as usize).iter().map(|&x| x as usize));
            }
            v.sort_unstable();
            v.dedup();
            v
        };
        let spacing_km = (mesh.spacing * w.radius_km()) as f32;
        let (e_smooth, rough): (Vec<f32>, Vec<f32>) = (0..n)
            .into_par_iter()
            .map(|c| {
                let r = ring2(c);
                let land: Vec<usize> = r.iter().copied().filter(|&j| e[j] >= 0.0).collect();
                let k = land.len().max(1) as f32;
                let es = land.iter().map(|&j| e[j]).sum::<f32>() / k;
                let rr = land.iter().map(|&j| relief0[j]).sum::<f32>() / k;
                (es, (rr / spacing_km / 15.0).clamp(0.0, 1.0))
            })
            .unzip();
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
            e_smooth,
            rough,
        }
    }

    /// Whether a sea cell may be built up into land: it must keep a sea neighbour, so new
    /// land never seals an enclosed pool it could not drain out of.
    pub fn may_emerge(&self, c: usize) -> bool {
        self.mesh
            .neighbors(c)
            .iter()
            .any(|&j| self.e[j as usize] < 0.0)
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

    /// Lake surface or ground (m).
    pub fn water_surface(&self, c: usize) -> f32 {
        match (&self.hy, self.lake(c)) {
            (Some(h), 1..) => h.lake_level[c],
            _ => self.e[c],
        }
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
        if cells.is_empty() || self.at_cap(kind) {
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
            label_rank: None,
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

    pub fn at_cap(&self, kind: LandformKind) -> bool {
        self.features.iter().filter(|f| f.kind == kind).count() >= self.cap(kind)
    }

    /// Most landforms labelled on this world (config, clamped to 10–150).
    pub fn max_labelled(&self) -> usize {
        self.w.config.landforms.max_labelled()
    }

    /// Per-kind limit for this world's `per_kind_cap` setting.
    pub fn cap(&self, kind: LandformKind) -> usize {
        kind.cap_for(self.w.config.landforms.per_kind_cap)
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
        let old = w.elevation[c];
        w.elevation[c] = (flat + top * (1900.0 + 350.0 * tilt)) as f32
            + 0.65 * w.elevation[c] * (1.0 - top as f32);
        // Record the block uplift (and its layered cover) in the deep-time fields, as the
        // plate history would for a recently raised sedimentary plateau.
        if let Some(g) = w.geology.as_mut() {
            let raised = (w.elevation[c] - old).max(0.0);
            if g.uplift_recent_m.len() == n {
                g.uplift_recent_m[c] = g.uplift_recent_m[c].max(raised);
            }
            // Thick, soft layered strata over the whole raised block.
            if g.sediment_m.len() == n {
                g.sediment_m[c] = g.sediment_m[c].max(2000.0);
            }
            if g.erodibility.len() == n {
                g.erodibility[c] = g.erodibility[c].max(0.95);
            }
        }
    }
    w.elevation_changed();
    crate::hydro::simulate(&mut w, &Ctx::silent()).expect("not cancelled");
    w
}
