//! Population, settlements, routes, regions, cultures, names and historical eras
//! (SPEC §6.10, §6.10.1).
//!
//! Pipeline (`simulate`), by tier:
//! * **Low**: carrying capacity K ([`capacity`]: heavy-tailed, with alluvial lowlands and
//!   transport access), spawns, anisotropic Fisher–KPP reaction–diffusion on the mesh graph
//!   with century steps and `techMobility`-gated sea hops ([`spread`]); after farming,
//!   capacity-seeking migration and increasing-returns agglomeration ([`agglomeration`]) make
//!   population clump into cores (river valleys, deltas, coastal plains, cities).
//! * **Medium**: decadal steps, central-place settlements scaled to population ([`settlements`]),
//!   two-level least-cost routes (cluster networks + trunk routes) and sea lanes ([`routes`]).
//! * **High**: cost-distance regions/cultures ([`regions`]), Markov naming per culture
//!   ([`names`]), density snapshots every 500 years (superset of the 1-kyr migration
//!   snapshots), climate-driven migration pulses through [`ClimateHistory`].
//! * **Extreme**: band agents on a coarse graph with a drifting culture tree ([`bands`]),
//!   language-drift naming, settlement timelines, route evolution, migration paths.
//! * **Eras** (`population.eras`): PELT change points over the recorded series ([`eras`]),
//!   and a Markdown chronicle ([`chronicle`]).
//!
//! All geometry is reported as `[lat, lon]` degrees. Everything is a pure function of the
//! world, the config and the history hook (SPEC §4); randomness comes only from
//! `Key::from_seed(seed).derive("population")`.

pub mod agglomeration;
pub mod bands;
pub mod capacity;
pub mod chronicle;
pub mod coarse;
pub mod eras;
pub mod names;
pub mod regions;
pub mod routes;
pub mod settlements;
pub mod spread;

#[cfg(test)]
mod tests;

use serde::Serialize;

use crate::config::PopulationDetail;
use crate::math;
use crate::progress::{Ctx, StageResult};
use crate::rng::Key;
use crate::world::World;

pub use eras::{Era, EraKind, EraMap, EraSnapshot, Eras, EventKind, HistoryEvent, RegionEras};
pub use names::{FeatureKind, Language, SoundChange};

/// Climate history the population model responds to (SPEC §6.8 recent epoch). The lead
/// wires `epoch::RecentEpoch` in through this trait; [`FlatHistory`] is the neutral default.
pub trait ClimateHistory: Sync {
    /// Multiplier on carrying capacity of `cell` at `kyr_bp` (1 = present-day climate).
    fn k_modifier(&self, _cell: usize, _kyr_bp: f32) -> f32 {
        1.0
    }
    /// Global sea level relative to present (m) at `kyr_bp`.
    fn sea_level_m(&self, _kyr_bp: f32) -> f32 {
        0.0
    }
}

/// Present-day climate throughout.
#[derive(Clone, Copy, Debug, Default)]
pub struct FlatHistory;
impl ClimateHistory for FlatHistory {}

/// A synthetic last-glacial-cycle history (LGM, deglaciation, a Younger-Dryas-like cold
/// snap, a mid-Holocene optimum and a late aridification event). Useful for previews and
/// tests until the recent-epoch series is wired in.
#[derive(Clone, Debug)]
pub struct GlacialHistory {
    sin2_lat: Vec<f32>,
}

impl GlacialHistory {
    pub fn new(world: &World) -> Self {
        Self {
            sin2_lat: world
                .mesh
                .points
                .iter()
                .map(|p| (p[2] * p[2]) as f32)
                .collect(),
        }
    }

    /// Global temperature anomaly (°C) at `kyr_bp`.
    pub fn anomaly(kyr: f32) -> f32 {
        let lerp = |a: f32, b: f32, t0: f32, t1: f32| a + (b - a) * ((t0 - kyr) / (t0 - t1));
        match kyr {
            k if k >= 21.0 => -5.5,
            k if k >= 14.7 => lerp(-6.0, -2.0, 21.0, 14.7),
            k if k >= 12.9 => -1.5,
            k if k >= 11.7 => -4.0,
            k if k >= 9.0 => lerp(-1.5, 0.4, 11.7, 9.0),
            k if k >= 5.0 => 0.5,
            k if k >= 4.3 => 0.3,
            k if k >= 3.9 => -0.8,
            _ => lerp(0.2, 0.0, 3.9, 0.0),
        }
    }
}

impl ClimateHistory for GlacialHistory {
    fn k_modifier(&self, cell: usize, kyr_bp: f32) -> f32 {
        let a = Self::anomaly(kyr_bp);
        (1.0 + a * (0.03 + 0.15 * self.sin2_lat[cell])).clamp(0.05, 1.3)
    }
    fn sea_level_m(&self, kyr_bp: f32) -> f32 {
        -120.0 * (-Self::anomaly(kyr_bp) / 6.0).clamp(0.0, 1.0)
    }
}

/// A spawn as resolved on the mesh.
#[derive(Clone, Debug, Serialize)]
pub struct SpawnPoint {
    pub cell: u32,
    pub lat: f32,
    pub lon: f32,
    pub start_kyr_bp: f32,
    pub initial_size: f32,
    /// Present-day carrying capacity at the spawn (people/km²).
    pub capacity: f32,
    /// False when K ≈ 0 (ocean, ice, desert): flagged in the UI.
    pub habitable: bool,
    pub auto: bool,
    /// Root culture founded by this spawn.
    pub culture: u16,
}

/// Global time series sampled every century from the start of the run to the present.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Series {
    pub kyr_bp: Vec<f32>,
    /// Total people.
    pub population: Vec<f64>,
    /// Total carrying capacity (people) of the land at that time.
    pub capacity: Vec<f64>,
    /// Area with density ≥ 0.01/km².
    pub settled_km2: Vec<f64>,
    /// Population centroid `[lat, lon]`.
    pub centroid: Vec<[f32; 2]>,
    /// Land-mean climate K modifier from the history hook.
    pub k_modifier: Vec<f32>,
    pub sea_level_m: Vec<f32>,
    /// Mean agricultural development 0–1.
    pub farming: Vec<f32>,
}

/// Log-quantised density snapshot (see [`dequantize`]).
#[derive(Clone, Debug, Serialize)]
pub struct DensitySnapshot {
    pub kyr_bp: f32,
    pub density: Vec<u8>,
}

/// u8 → people/km² (0 = empty, 1..=255 spans 1e-3 .. 1e5 logarithmically, so dense urban
/// cores do not saturate).
pub fn dequantize(q: u8) -> f32 {
    if q == 0 {
        0.0
    } else {
        math::pow(10.0, f64::from(q - 1) / 254.0 * 8.0 - 3.0) as f32
    }
}

pub fn quantize(d: f32) -> u8 {
    if d < 1e-3 {
        0
    } else {
        let v = (math::log10(f64::from(d)) + 3.0) / 8.0 * 254.0;
        (1.0 + v.round()).clamp(1.0, 255.0) as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum SettlementTier {
    City,
    Town,
    Village,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum SiteKind {
    Confluence,
    RiverMouth,
    Bay,
    Pass,
    Oasis,
    River,
    Coast,
}

#[derive(Clone, Debug, Serialize)]
pub struct Settlement {
    pub id: u32,
    pub cell: u32,
    pub lat: f32,
    pub lon: f32,
    pub tier: SettlementTier,
    /// Present population (0 for ruins).
    pub population: f32,
    /// Zipf rank among living settlements (1 = largest; 0 = ruin).
    pub rank: u32,
    pub site: Vec<SiteKind>,
    pub port: bool,
    pub name: String,
    pub culture: u16,
    pub region: u16,
    pub founded_kyr_bp: f32,
    /// Last abandonment if the site is no longer occupied.
    pub abandoned_kyr_bp: Option<f32>,
    pub ruin: bool,
    /// Occupation spans `[from, to]` kyr BP.
    pub occupied: Vec<[f32; 2]>,
    /// Settlement this one was founded from (colony lineage).
    pub colony_of: Option<u32>,
    /// Estimated population at each snapshot time (`People::snapshot_kyr`).
    pub size_history: Vec<f32>,
    /// Name form in each global era (Extreme: language drift; older eras use older forms).
    pub names_by_era: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum RouteKind {
    Track,
    Road,
    TradeRoute,
    SeaLane,
}

#[derive(Clone, Debug, Serialize)]
pub struct Route {
    pub id: u32,
    pub a: u32,
    pub b: u32,
    pub kind: RouteKind,
    pub cells: Vec<u32>,
    /// Polyline `[lat, lon]`.
    pub path: Vec<[f32; 2]>,
    pub length_km: f32,
    /// Gravity-model traffic at the present (or at its peak, for abandoned routes).
    pub traffic: f32,
    pub active_from_kyr_bp: f32,
    pub active_to_kyr_bp: Option<f32>,
    pub abandoned: bool,
    /// Traffic at each snapshot time (Extreme; empty otherwise).
    pub traffic_history: Vec<f32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Region {
    pub id: u16,
    pub name: String,
    /// Capital settlement id.
    pub capital: u32,
    pub culture: u16,
    pub cells: u32,
    pub area_km2: f64,
    pub population: f64,
    pub centroid: [f32; 2],
}

#[derive(Clone, Debug, Serialize)]
pub struct Culture {
    pub id: u16,
    /// Name of the people ("the Velani").
    pub name: String,
    pub parent: Option<u16>,
    pub root: u16,
    pub depth: u16,
    pub founded_kyr_bp: f32,
    pub origin: [f32; 2],
    pub extinct_kyr_bp: Option<f32>,
    pub absorbed_into: Option<u16>,
    /// Sound changes added by this culture relative to its parent.
    pub changes: Vec<SoundChange>,
    /// People at the present (band totals at Extreme, region totals at High).
    pub population: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum CultureEventKind {
    Founded,
    Split,
    Merged,
    Extinct,
}

#[derive(Clone, Debug, Serialize)]
pub struct CultureEvent {
    pub kyr_bp: f32,
    pub kind: CultureEventKind,
    pub culture: u16,
    /// Parent (split) or absorbing culture (merge).
    pub other: Option<u16>,
    pub lat: f32,
    pub lon: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Migration {
    pub id: u32,
    pub name: String,
    pub culture: u16,
    pub start_kyr_bp: f32,
    pub end_kyr_bp: f32,
    /// `[lat, lon, kyr_bp]` waypoints.
    pub path: Vec<[f32; 3]>,
    pub distance_km: f32,
    pub sea_crossing: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct SeaCrossing {
    pub kyr_bp: f32,
    pub from_cell: u32,
    pub to_cell: u32,
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub distance_km: f32,
    /// First people to reach that landmass.
    pub first_landfall: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum DisturbanceKind {
    Cooling,
    Warming,
    SeaRise,
    SeaFall,
    Drought,
    Epidemic,
    FarmingSpread,
}

/// A climate / environmental / demographic event that may explain an era boundary.
#[derive(Clone, Debug, Serialize)]
pub struct Disturbance {
    pub kind: DisturbanceKind,
    pub start_kyr_bp: f32,
    pub end_kyr_bp: f32,
    /// Centre `[lat, lon]`; `None` for global events.
    pub center: Option<[f32; 2]>,
    pub radius_km: f32,
    pub severity: f32,
}

/// Internal naming state: languages per root culture and drift chains per culture.
#[derive(Clone, Debug, Default)]
pub struct Naming {
    pub languages: Vec<Language>,
    /// Language index per culture.
    pub culture_lang: Vec<u32>,
    /// Full sound-change chain (root → culture) per culture.
    pub culture_changes: Vec<Vec<SoundChange>>,
    /// Culture per cell with full coverage (oceans and empty land take the nearest).
    pub cover: Vec<u16>,
    /// Settlement names in use (unique world-wide), which feature names avoid.
    pub settlement_names: std::collections::BTreeSet<String>,
}

/// Redraws tried before a settlement or feature name falls back to a qualified form.
const NAME_REDRAWS: u64 = 24;

/// Makes settlement names unique world-wide: living settlements keep their names largest
/// first, then ruins; a taken name is redrawn from the same culture's language (and, as a
/// last resort, qualified: "New Avos", "Upper Avos" …). Records the names in
/// `Naming::settlement_names` so map features avoid them.
fn unique_settlement_names(people: &mut People) {
    const QUALIFIERS: [&str; 8] = [
        "New", "Old", "Upper", "Lower", "East", "West", "North", "South",
    ];
    let mut order: Vec<usize> = (0..people.settlements.len()).collect();
    order.sort_by_key(|&i| {
        let s = &people.settlements[i];
        (s.ruin, if s.ruin { s.id } else { s.rank }, s.id)
    });
    let mut used = std::collections::BTreeSet::new();
    for i in order {
        let (culture, cell, name) = {
            let s = &people.settlements[i];
            (s.culture, u64::from(s.cell), s.name.clone())
        };
        let mut pick = (!used.contains(&name)).then_some(name.clone());
        for k in 1..=NAME_REDRAWS {
            if pick.is_some() {
                break;
            }
            let n = names::capitalize(&people.naming.stem(culture, cell ^ (k << 40)));
            if !used.contains(&n) {
                pick = Some(n);
            }
        }
        let pick = pick.unwrap_or_else(|| {
            QUALIFIERS
                .iter()
                .map(|q| format!("{q} {name}"))
                .find(|n| !used.contains(n))
                .unwrap_or_else(|| format!("{name} {}", people.settlements[i].id))
        });
        used.insert(pick.clone());
        people.settlements[i].name = pick;
    }
    people.naming.settlement_names = used;
}

impl Naming {
    fn culture_count(&self) -> usize {
        self.culture_lang.len()
    }

    /// Name stem of a place `seed` in culture `c` (lowercase).
    pub fn stem(&self, c: u16, seed: u64) -> String {
        let c = if usize::from(c) < self.culture_count() {
            c
        } else {
            0
        };
        let Some(&li) = self.culture_lang.get(usize::from(c)) else {
            return "ana".into();
        };
        let lang = &self.languages[li as usize];
        names::evolve(&lang.place(seed), &self.culture_changes[usize::from(c)])
    }

    pub fn language(&self, c: u16) -> Option<&Language> {
        let li = *self.culture_lang.get(usize::from(c))?;
        self.languages.get(li as usize)
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct People {
    /// People per km² at the present.
    pub density: Vec<f32>,
    /// Region / culture id per cell (u16::MAX = none).
    pub region: Vec<u16>,
    pub detail: PopulationDetail,
    /// Effective chronicle tier (`population.chronicleDetail`, else `detail`): gates the
    /// depth of the eras and the chronicle (SPEC §6.10.1).
    pub chronicle_detail: PopulationDetail,
    /// Tier of the structural bookkeeping (settlements, routes, regions, band agents): the
    /// higher of `detail` and `chronicle_detail`.
    pub structure_detail: PopulationDetail,
    /// Present-day carrying capacity at full development (people/km²).
    pub capacity: Vec<f32>,
    /// Culture per cell (High+; u16::MAX = none).
    pub culture: Vec<u16>,
    pub start_kyr_bp: f32,
    pub total_population: f64,
    pub spawns: Vec<SpawnPoint>,
    /// Problems the UI should surface (uninhabitable spawns, clamped start times, …).
    pub warnings: Vec<String>,
    pub series: Series,
    /// Times (kyr BP) of the internal snapshots used by `size_history` / `traffic_history`.
    pub snapshot_kyr: Vec<f32>,
    /// Density snapshots (High+): every 500 years, a superset of the 1-kyr migration frames.
    pub snapshots: Vec<DensitySnapshot>,
    pub settlements: Vec<Settlement>,
    pub routes: Vec<Route>,
    pub regions: Vec<Region>,
    pub cultures: Vec<Culture>,
    pub culture_events: Vec<CultureEvent>,
    pub migrations: Vec<Migration>,
    pub crossings: Vec<SeaCrossing>,
    pub disturbances: Vec<Disturbance>,
    /// Peak number of band agents (Extreme).
    pub band_peak: u32,
    pub eras: Option<Eras>,
    #[serde(skip)]
    pub naming: Naming,
}

impl People {
    fn empty(n: usize, detail: PopulationDetail) -> People {
        People {
            density: vec![0.0; n],
            region: vec![u16::MAX; n],
            culture: vec![u16::MAX; n],
            detail,
            chronicle_detail: detail,
            structure_detail: detail,
            ..Default::default()
        }
    }

    /// Deterministic name for a map feature whose representative cell is `cell` (e.g. a
    /// river mouth, a range's highest cell, a sea's centre). The language is that of the
    /// culture nearest to `cell`. Stems already used by a settlement are redrawn, so a
    /// town and the gorge beside it don't share a name by accident.
    pub fn name_feature(&self, kind: FeatureKind, cell: usize) -> String {
        let c = self.naming.cover.get(cell).copied().unwrap_or(0);
        let base = kind.code() * 0x1_0000_0000 + cell as u64;
        let mut stem = self.naming.stem(c, base);
        for k in 1..=NAME_REDRAWS {
            if !self
                .naming
                .settlement_names
                .contains(&names::capitalize(&stem))
            {
                break;
            }
            stem = self.naming.stem(c, base ^ (k << 44));
        }
        let name = names::capitalize(&stem);
        let land = || {
            let l = self
                .naming
                .language(c)
                .map_or_else(|| stem.clone(), |l| l.land(&stem));
            names::capitalize(&l)
        };
        match kind {
            FeatureKind::River => format!("{name} River"),
            FeatureKind::Range => format!("{name} Mountains"),
            FeatureKind::Sea => format!("Sea of {name}"),
            FeatureKind::Ocean => format!("{name} Ocean"),
            FeatureKind::Continent | FeatureKind::Region => land(),
            FeatureKind::Island => format!("{name} Isle"),
            FeatureKind::Lake => format!("Lake {name}"),
            FeatureKind::Desert => format!("{name} Desert"),
            FeatureKind::Bay => format!("{name} Bay"),
            FeatureKind::Settlement => name,
        }
    }

    /// Markdown chronicle (depth follows `chronicle_detail`), without the plate-history
    /// backdrop or user edits.
    pub fn chronicle_markdown(&self, world: &World) -> String {
        chronicle::markdown::render(
            &chronicle::build(world, self, None),
            &chronicle::ChronicleEdits::default(),
        )
    }
}

pub(crate) fn latlon(world: &World, c: usize) -> [f32; 2] {
    let (la, lo) = math::to_lat_lon(world.mesh.points[c]);
    [la as f32, lo as f32]
}

/// Runs the population stage (SPEC §6.10) at the configured tier.
pub fn simulate(world: &World, history: &dyn ClimateHistory, ctx: &Ctx) -> StageResult<People> {
    let cfg = &world.config.population;
    let n = world.mesh.len();
    let tier = cfg.detail;
    if tier == PopulationDetail::Off {
        return Ok(People::empty(n, tier));
    }
    // The density core keeps the population tier's time step; a deeper chronicle adds the
    // bookkeeping of its tier (settlements, routes, regions, band agents) on top.
    let structure = cfg.structure_tier();
    ctx.report("population", 0.0);
    let key = Key::from_seed(&world.config.seed).derive("population");
    // Century-aligned run length.
    let years = ((sanitize_years(cfg.sim_years) / 100.0).round() * 100.0) as f32;
    let start_kyr = years / 1000.0;
    let mut warnings = Vec::new();

    let env = capacity::Env::build(world, history, start_kyr);
    ctx.check()?;
    let spawns = spread::resolve_spawns(world, &env, key, start_kyr, &mut warnings);
    let coarse = (structure >= PopulationDetail::High).then(|| coarse::Coarse::build(world, key));
    let mut band_sim = (structure == PopulationDetail::Extreme)
        .then(|| bands::BandSim::new(world, &env, coarse.as_ref().expect("coarse"), &spawns, key));

    let rec = spread::run(
        world,
        &env,
        history,
        &spawns,
        tier,
        key,
        coarse.as_ref(),
        band_sim.as_mut(),
        start_kyr,
        ctx,
    )?;
    ctx.report("population", 0.7);

    let mut people = People::empty(n, tier);
    people.chronicle_detail = cfg.chronicle_tier();
    people.structure_detail = structure;
    people.capacity = env.k0.clone();
    people.start_kyr_bp = start_kyr;
    people.spawns = spawns;
    people.total_population = *rec.series.population.last().unwrap_or(&0.0);
    people.snapshot_kyr = rec.snapshots.iter().map(|s| s.0).collect();
    people.crossings = rec.crossings.clone();
    people.disturbances = rec.disturbances.clone();

    // Cultures from bands (Extreme) are known before settlements; at High they follow regions.
    let band_out = band_sim.map(|b| b.finish());

    if structure >= PopulationDetail::Medium {
        people.settlements = settlements::place(world, &env, &rec, key, structure);
        ctx.check()?;
        people.routes = routes::build(world, &env, &people.settlements, key, structure);
        ctx.check()?;
    }
    ctx.report("population", 0.85);
    if structure >= PopulationDetail::High {
        regions::assign(
            world,
            &env,
            &rec,
            key,
            coarse.as_ref().expect("coarse"),
            band_out.as_ref(),
            &mut people,
        );
    } else {
        people.naming = Naming {
            languages: vec![Language::new(key, 0)],
            culture_lang: vec![0],
            culture_changes: vec![Vec::new()],
            cover: Vec::new(),
            settlement_names: Default::default(),
        };
        for s in &mut people.settlements {
            s.name = names::capitalize(&people.naming.stem(0, u64::from(s.cell)));
        }
    }
    unique_settlement_names(&mut people);
    if let Some(b) = &band_out {
        people.culture_events = b.events.clone();
        people.band_peak = b.band_peak;
    }
    people.density = rec.density.clone();
    if structure >= PopulationDetail::High {
        people.snapshots = rec
            .snapshots
            .iter()
            .map(|(t, d)| DensitySnapshot {
                kyr_bp: *t,
                density: d.clone(),
            })
            .collect();
    }
    people.series = rec.series.clone();
    ctx.check()?;
    if cfg.eras {
        people.eras = Some(eras::detect(
            world,
            &env,
            &rec,
            coarse.as_ref(),
            band_out.as_ref(),
            key,
            &mut people,
        ));
    }
    people.warnings.extend(warnings);
    ctx.report("population", 1.0);
    Ok(people)
}

/// Simulated span (years), kept within 200 yr – 200 kyr (the UI range): memory and run
/// time grow linearly with it (audit M6). Non-finite input falls back to the default.
fn sanitize_years(y: f64) -> f64 {
    if y.is_finite() {
        y.clamp(200.0, 200_000.0)
    } else {
        20_000.0
    }
}
