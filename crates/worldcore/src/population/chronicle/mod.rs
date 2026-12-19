//! The chronicle (SPEC §6.10.1): a written history of the human era told by an in-world
//! historian, opened by a geological backdrop from the plate history, and the data the
//! chronicle panel, the era snapshots and the exports need (eras, events, migrations,
//! places and book chapters grouped by region / civilization).
//!
//! The prose is generated deterministically from the simulated data with phrase templates
//! (no language model, no network): every choice among phrasings is a pure function of the
//! seed and the sentence's position. Names in the prose are tokens (`[[s:12]]`,
//! `[[s:12@2]]` for the form used in era 2), resolved at display time so the user's renames
//! ([`ChronicleEdits`]) reach every rendering without regenerating anything.
//!
//! Depth follows `People::chronicle_detail`:
//! * **Low**: preface, backdrop and one paragraph per global era; era snapshots.
//! * **Medium**: + settlement founding and abandonment, ruins, major routes, climate and
//!   geology events tied to them (droughts near towns, land bridges, the ice maximum).
//! * **High**: + regional chapters, named migrations with paths, route rise and fall, the
//!   full event log.
//! * **Extreme**: + colony lineages, cause chains between events, culture splits and
//!   mergers, and older name forms in older eras (language drift).

pub mod annals;
pub mod backdrop;
pub mod edits;
pub mod markdown;
pub mod namegen;
pub mod prose;

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::config::PopulationDetail;
use crate::graph;
use crate::math;
use crate::rng::Key;
use crate::world::World;

use super::eras::{self, Cause, EraKind};
use super::{
    CultureEventKind, DisturbanceKind, Migration, People, RouteKind, SettlementTier, SiteKind,
    dequantize,
};
use prose::{ago, cap, duration, km, list_and, pick, souls};

pub use backdrop::{Backdrop, BackdropEvent, BackdropInput};
pub use edits::{ChronicleEdits, NameOverrides, Span};

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chronicle {
    pub detail: PopulationDetail,
    pub title: String,
    /// The in-world author ("Ilmaro of [[s:3]]").
    pub historian: String,
    pub world_name: String,
    pub start_kyr_bp: f32,
    pub population: f64,
    /// The historian's foreword.
    pub preface: Vec<String>,
    pub backdrop: Backdrop,
    pub eras: Vec<ChronEra>,
    /// Oldest first.
    pub events: Vec<ChronEvent>,
    /// Book grouping: civilizations (High+) or lands, each with region / land chapters.
    pub parts: Vec<Part>,
    pub places: Vec<Place>,
    pub migrations: Vec<ChronMigration>,
    /// Generated name of every key (renames are applied on top, see [`ChronicleEdits`]).
    pub names: BTreeMap<String, String>,
    /// Name forms per global era (Extreme; empty string = not yet founded).
    pub forms: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChronEra {
    pub key: String,
    pub index: u32,
    pub kind: &'static str,
    pub start_kyr_bp: f32,
    pub end_kyr_bp: f32,
    /// Time the era snapshot shows (the era's end).
    pub snapshot_kyr_bp: f32,
    /// Sea level relative to the present at the snapshot (m).
    pub sea_level_m: f32,
    /// Ice-covered land at the snapshot (km²).
    pub ice_km2: f64,
    pub population_start: f64,
    pub population_end: f64,
    pub paragraphs: Vec<String>,
    /// The era's lesser events told in a few sentences (token text).
    pub summary: Vec<String>,
    /// Keys of its notable events (shown as a list; the full log is `events`).
    pub notable: Vec<String>,
    /// Keys of the events in this era.
    pub events: Vec<String>,
    /// Keys of the migrations under way in this era.
    pub migrations: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChronEvent {
    pub key: String,
    pub kyr_bp: f32,
    /// climate | geology | founding | abandonment | route | landfall | expansion | decline |
    /// collapse | migration | culture
    pub kind: &'static str,
    /// Token text ("[[s:4]] is founded where two rivers meet").
    pub text: String,
    pub lat: Option<f32>,
    pub lon: Option<f32>,
    pub era: u32,
    pub region: Option<u16>,
    /// Keys of the places, regions and peoples it involves.
    pub refs: Vec<String>,
    /// Keys of the events that led to it (Extreme).
    pub causes: Vec<String>,
    /// The causes as a phrase ("in the wake of the great drought").
    pub after: Option<String>,
    pub migration: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub key: String,
    pub title: String,
    pub intro: Vec<String>,
    pub chapters: Vec<Chapter>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub key: String,
    pub title: String,
    pub intro: Vec<String>,
    /// `[lat_min, lon_min, lat_max, lon_max]`; `lon_max` may exceed 180 across the
    /// antimeridian.
    pub bbox: [f32; 4],
    pub sections: Vec<ChapterEra>,
    pub places: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterEra {
    pub era: u32,
    pub population: f64,
    pub paragraphs: Vec<String>,
    pub summary: Vec<String>,
    pub notable: Vec<String>,
    pub events: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub key: String,
    /// city | town | village | ruin
    pub kind: &'static str,
    pub lat: f32,
    pub lon: f32,
    pub founded_kyr_bp: f32,
    pub abandoned_kyr_bp: Option<f32>,
    pub population: f32,
    pub region: Option<String>,
    pub colony_of: Option<String>,
    pub chapter: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChronMigration {
    pub key: String,
    pub culture: Option<String>,
    pub start_kyr_bp: f32,
    pub end_kyr_bp: f32,
    /// `[lat, lon, kyr_bp]` waypoints.
    pub path: Vec<[f32; 3]>,
    pub distance_km: f32,
    pub sea_crossing: bool,
    /// Global eras at its start and end.
    pub eras: [u32; 2],
}

// ---------------------------------------------------------------------------------------

fn skey(id: u32) -> String {
    format!("s:{id}")
}
fn rkey(id: u16) -> String {
    format!("r:{id}")
}
fn ckey(id: u16) -> String {
    format!("c:{id}")
}
fn tok(key: &str) -> String {
    format!("[[{key}]]")
}
fn tok_era(key: &str, era: usize) -> String {
    format!("[[{key}@{era}]]")
}

fn dist_km(world: &World, a: [f32; 2], b: [f32; 2]) -> f32 {
    let pa = math::from_lat_lon(f64::from(a[0]), f64::from(a[1]));
    let pb = math::from_lat_lon(f64::from(b[0]), f64::from(b[1]));
    (math::angle(pa, pb) * world.radius_km()) as f32
}

fn site_phrase(site: &[SiteKind], port: bool) -> &'static str {
    match site.first() {
        Some(SiteKind::Confluence) => "where two rivers meet",
        Some(SiteKind::RiverMouth) => "at the mouth of a great river",
        Some(SiteKind::Bay) => "on a sheltered bay",
        Some(SiteKind::Pass) => "below a mountain pass",
        Some(SiteKind::Oasis) => "at an oasis in the dry country",
        Some(SiteKind::River) => "on a river bank",
        Some(SiteKind::Coast) if port => "where ships could put in",
        Some(SiteKind::Coast) => "by the sea",
        None => "on good land",
    }
}

fn disturbance_words(k: DisturbanceKind) -> &'static str {
    match k {
        DisturbanceKind::Cooling => "the cold that came down upon the world",
        DisturbanceKind::Warming => "the warming of the world",
        DisturbanceKind::SeaRise => "the rising of the seas",
        DisturbanceKind::SeaFall => "the falling of the seas",
        DisturbanceKind::Drought => "a great drought",
        DisturbanceKind::Epidemic => "a pestilence",
        DisturbanceKind::FarmingSpread => "the coming of the plough",
    }
}

fn cause_noun(k: DisturbanceKind) -> &'static str {
    match k {
        DisturbanceKind::Cooling => "Cold",
        DisturbanceKind::Warming => "Warmth",
        DisturbanceKind::SeaRise => "The rising sea",
        DisturbanceKind::SeaFall => "The falling sea",
        DisturbanceKind::Drought => "Drought",
        DisturbanceKind::Epidemic => "Plague",
        DisturbanceKind::FarmingSpread => "The plough",
    }
}

/// Series index nearest to `kyr`.
fn series_at(people: &People, kyr: f32) -> usize {
    let s = &people.series.kyr_bp;
    if s.is_empty() {
        return 0;
    }
    let mut best = 0;
    for (i, &k) in s.iter().enumerate() {
        if (k - kyr).abs() < (s[best] - kyr).abs() {
            best = i;
        }
    }
    best
}

fn sea_level(world: &World, people: &People, kyr: f32) -> f32 {
    match &world.epoch {
        Some(e) => e.sample_at(kyr).sea_level_m,
        None => people
            .series
            .sea_level_m
            .get(series_at(people, kyr))
            .copied()
            .unwrap_or(0.0),
    }
}

/// Ice-covered land at `kyr` (km²).
fn ice_area(world: &World, kyr: f32) -> f64 {
    let Some(ep) = &world.epoch else {
        return 0.0;
    };
    let gi = ep.sample_at(kyr).glacial_index;
    (0..world.mesh.len())
        .filter(|&c| {
            world.elevation[c] >= ep.sample_at(kyr).sea_level_m.min(0.0)
                && (ep.ice[c] >= 0.5 || gi >= ep.ice_onset[c])
        })
        .map(|c| world.cell_area_km2(c))
        .sum()
}

/// Lat/lon box of points, unwrapped around their mean longitude, padded and with a minimum
/// size.
fn bbox_of(pts: &[[f32; 2]]) -> [f32; 4] {
    if pts.is_empty() {
        return [-60.0, -180.0, 75.0, 180.0];
    }
    let mut v = [0.0f64; 3];
    for p in pts {
        v = math::add(v, math::from_lat_lon(f64::from(p[0]), f64::from(p[1])));
    }
    let lon0 = if math::len(v) > 1e-9 {
        math::to_lat_lon(math::normalize(v)).1 as f32
    } else {
        0.0
    };
    let (mut la0, mut la1, mut lo0, mut lo1) = (90.0f32, -90.0f32, f32::MAX, f32::MIN);
    for p in pts {
        let mut lo = p[1] - lon0;
        while lo > 180.0 {
            lo -= 360.0;
        }
        while lo < -180.0 {
            lo += 360.0;
        }
        la0 = la0.min(p[0]);
        la1 = la1.max(p[0]);
        lo0 = lo0.min(lo);
        lo1 = lo1.max(lo);
    }
    let pad_la = ((la1 - la0) * 0.12).max(1.5);
    let pad_lo = ((lo1 - lo0) * 0.12).max(1.5);
    let (mut la0, mut la1) = ((la0 - pad_la).max(-85.0), (la1 + pad_la).min(85.0));
    let (mut lo0, mut lo1) = (lo0 - pad_lo + lon0, lo1 + pad_lo + lon0);
    // Minimum 10° × 6°, and at most 3:1 either way.
    if lo1 - lo0 < 10.0 {
        let m = 0.5 * (lo0 + lo1);
        lo0 = m - 5.0;
        lo1 = m + 5.0;
    }
    if la1 - la0 < 6.0 {
        let m = (0.5 * (la0 + la1)).clamp(-82.0, 82.0);
        la0 = m - 3.0;
        la1 = m + 3.0;
    }
    if lo1 - lo0 > 3.0 * (la1 - la0) {
        let m = 0.5 * (la0 + la1);
        let h = (lo1 - lo0) / 6.0;
        la0 = (m - h).max(-85.0);
        la1 = (m + h).min(85.0);
    }
    if lo1 - lo0 > 360.0 {
        lo0 = -180.0;
        lo1 = 180.0;
    }
    if lo0 < -180.0 {
        lo0 += 360.0;
        lo1 += 360.0;
    }
    [la0, lo0, la1, lo1]
}

struct RawEvent {
    kyr: f32,
    kind: &'static str,
    text: String,
    at: Option<[f32; 2]>,
    region: Option<u16>,
    refs: Vec<String>,
    migration: Option<String>,
    /// Radius (km) of a located climate event (cause linking).
    radius_km: f32,
}

fn kind_rank(k: &str) -> u8 {
    match k {
        "geology" => 0,
        "climate" => 1,
        "landfall" => 2,
        "culture" => 3,
        "migration" => 4,
        "expansion" => 5,
        "decline" => 6,
        "collapse" => 7,
        "founding" => 8,
        "route" => 9,
        _ => 10,
    }
}

/// Builds the chronicle of a world's people. `backdrop` carries the plate history (frames'
/// metrics and markers) for the geological preface; without it the preface describes only
/// the present geography and the latest ice age.
pub fn build(world: &World, people: &People, backdrop: Option<&BackdropInput>) -> Chronicle {
    Builder::new(world, people).run(backdrop)
}

struct Builder<'a> {
    world: &'a World,
    people: &'a People,
    tier: PopulationDetail,
    key: Key,
    labels: Vec<crate::labels::AutoLabel>,
    era_bounds: Vec<(f32, f32)>,
    doc: Chronicle,
}

impl<'a> Builder<'a> {
    fn new(world: &'a World, people: &'a People) -> Self {
        let labels = crate::labels::auto_labels(world);
        let era_bounds = people.eras.as_ref().map_or_else(Vec::new, |e| {
            e.global
                .iter()
                .map(|g| (g.start_kyr_bp, g.end_kyr_bp))
                .collect()
        });
        Builder {
            world,
            people,
            tier: people.chronicle_detail,
            key: Key::from_seed(&world.config.seed).derive("chronicle"),
            labels,
            era_bounds,
            doc: Chronicle::default(),
        }
    }

    fn at_least(&self, t: PopulationDetail) -> bool {
        self.tier >= t
    }

    /// Global era containing `kyr` (start ≥ kyr ≥ end).
    fn era_of(&self, kyr: f32) -> usize {
        self.era_bounds
            .iter()
            .position(|&(s, e)| kyr <= s + 1e-4 && kyr >= e - 1e-4)
            .unwrap_or_else(|| {
                if self.era_bounds.first().is_some_and(|b| kyr > b.0) {
                    0
                } else {
                    self.era_bounds.len().saturating_sub(1)
                }
            })
    }

    fn nearest_label(&self, kinds: &[&str], at: [f32; 2], max_km: f32) -> Option<&str> {
        self.labels
            .iter()
            .filter(|l| kinds.contains(&l.kind))
            .map(|l| (dist_km(self.world, at, [l.lat as f32, l.lon as f32]), l))
            .filter(|(d, _)| *d <= max_km * (self.world.radius_km() / 6371.0) as f32)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, l)| l.text.as_str())
    }

    fn settlement_alive(&self, id: u32, kyr: f32) -> bool {
        self.people
            .settlements
            .get(id as usize)
            .is_some_and(|s| s.occupied.iter().any(|sp| sp[0] >= kyr && sp[1] <= kyr))
    }

    fn folk_of_region(&self, r: u16) -> Option<u16> {
        self.people
            .regions
            .get(usize::from(r))
            .map(|g| g.culture)
            .filter(|&c| usize::from(c) < self.people.cultures.len())
    }

    fn region_at_cell(&self, c: u32) -> Option<u16> {
        self.people
            .region
            .get(c as usize)
            .copied()
            .filter(|&r| r != u16::MAX && usize::from(r) < self.people.regions.len())
    }

    fn run(mut self, backdrop: Option<&BackdropInput>) -> Chronicle {
        let p = self.people;
        self.doc.detail = self.tier;
        self.doc.start_kyr_bp = p.start_kyr_bp;
        self.doc.population = p.total_population;
        self.names();
        self.title();
        self.doc.backdrop = backdrop::build(self.world, &self.labels, backdrop);
        self.migrations();
        let events = self.events();
        self.finish_events(events);
        self.eras();
        self.parts();
        self.places();
        self.digests();
        self.preface();
        self.doc
    }

    fn names(&mut self) {
        let p = self.people;
        let names = &mut self.doc.names;
        for s in &p.settlements {
            names.insert(skey(s.id), s.name.clone());
        }
        for r in &p.regions {
            names.insert(rkey(r.id), r.name.clone());
        }
        for c in &p.cultures {
            names.insert(ckey(c.id), c.name.clone());
        }
        if let Some(e) = &p.eras {
            for (i, g) in e.global.iter().enumerate() {
                names.insert(format!("era:{i}"), g.name.clone());
            }
        }
        if self.tier == PopulationDetail::Extreme {
            for s in &p.settlements {
                if s.names_by_era.iter().any(|n| !n.is_empty() && *n != s.name) {
                    self.doc.forms.insert(skey(s.id), s.names_by_era.clone());
                }
            }
        }
    }

    fn title(&mut self) {
        let p = self.people;
        let world_name = self
            .labels
            .iter()
            .filter(|l| l.kind == "continent")
            .max_by(|a, b| a.rank.total_cmp(&b.rank))
            .or_else(|| {
                self.labels
                    .iter()
                    .filter(|l| l.kind == "island")
                    .max_by(|a, b| a.rank.total_cmp(&b.rank))
            })
            .map_or_else(|| "the World".to_string(), |l| l.text.clone());
        let culture = p
            .cultures
            .iter()
            .max_by(|a, b| a.population.total_cmp(&b.population).then(b.id.cmp(&a.id)))
            .map_or(0, |c| c.id);
        let given = super::names::capitalize(&p.naming.stem(culture, 0xC4_0000_0001));
        let seat = p
            .settlements
            .iter()
            .filter(|s| !s.ruin && s.rank > 0)
            .min_by_key(|s| s.rank)
            .map(|s| tok(&skey(s.id)));
        let titles = [
            "keeper of the records",
            "teller of the old songs",
            "master of the archive",
        ];
        let role = pick(self.key, 0, 1, &titles);
        self.doc.historian = match seat {
            Some(s) => format!("{given} of {s}, {role}"),
            None => format!("{given}, {role}"),
        };
        self.doc.title = format!("The Chronicle of {world_name}");
        self.doc.world_name = world_name;
    }

    fn migrations(&mut self) {
        if !self.at_least(PopulationDetail::High) {
            return;
        }
        let p = self.people;
        let list: &[Migration] = if !p.migrations.is_empty() {
            &p.migrations
        } else {
            p.eras.as_ref().map_or(&[], |e| e.migrations.as_slice())
        };
        for (i, m) in list.iter().enumerate() {
            if m.path.len() < 2 {
                continue;
            }
            let key = format!("m:{i}");
            self.doc.names.insert(key.clone(), m.name.clone());
            let eras = [
                self.era_of(m.start_kyr_bp) as u32,
                self.era_of(m.end_kyr_bp) as u32,
            ];
            self.doc.migrations.push(ChronMigration {
                key,
                culture: (usize::from(m.culture) < p.cultures.len()).then(|| ckey(m.culture)),
                start_kyr_bp: m.start_kyr_bp,
                end_kyr_bp: m.end_kyr_bp,
                path: m.path.clone(),
                distance_km: m.distance_km,
                sea_crossing: m.sea_crossing,
                eras,
            });
        }
    }

    /// Major routes (not tracks), busiest first.
    fn major_routes(&self, cap_n: usize) -> Vec<usize> {
        let p = self.people;
        let mut v: Vec<usize> = (0..p.routes.len())
            .filter(|&i| p.routes[i].kind != RouteKind::Track)
            .collect();
        v.sort_by(|&a, &b| {
            p.routes[b]
                .traffic
                .total_cmp(&p.routes[a].traffic)
                .then(a.cmp(&b))
        });
        v.truncate(cap_n);
        v
    }

    fn events(&self) -> Vec<RawEvent> {
        let p = self.people;
        let w = self.world;
        let scale = (w.radius_km() / 6371.0) as f32;
        let mut out: Vec<RawEvent> = Vec::new();
        let medium = self.at_least(PopulationDetail::Medium);
        let high = self.at_least(PopulationDetail::High);
        let extreme = self.tier == PopulationDetail::Extreme;
        if !medium {
            return out;
        }
        // Foundings and abandonments of towns and cities.
        for s in &p.settlements {
            if s.tier == SettlementTier::Village {
                continue;
            }
            let k = skey(s.id);
            if !s.ruin && s.founded_kyr_bp < p.start_kyr_bp - 0.05 {
                let mut text = format!("{} is founded {}", tok(&k), site_phrase(&s.site, s.port));
                let mut refs = vec![k.clone()];
                if extreme && let Some(c) = s.colony_of {
                    text.push_str(&format!(", a colony of {}", tok(&skey(c))));
                    refs.push(skey(c));
                }
                out.push(RawEvent {
                    kyr: s.founded_kyr_bp,
                    kind: "founding",
                    text,
                    at: Some([s.lat, s.lon]),
                    region: (s.region != u16::MAX).then_some(s.region),
                    refs,
                    migration: None,
                    radius_km: 0.0,
                });
            }
            if let Some(t) = s.abandoned_kyr_bp {
                out.push(RawEvent {
                    kyr: t,
                    kind: "abandonment",
                    text: format!("{} is abandoned and falls to ruin", tok(&k)),
                    at: Some([s.lat, s.lon]),
                    region: (s.region != u16::MAX).then_some(s.region),
                    refs: vec![k],
                    migration: None,
                    radius_km: 0.0,
                });
            }
        }
        // Major routes rise and fall.
        for i in self.major_routes(if high { 24 } else { 12 }) {
            let r = &p.routes[i];
            let (a, b) = (tok(&skey(r.a)), tok(&skey(r.b)));
            let mid = r.path[r.path.len() / 2];
            let refs = vec![skey(r.a), skey(r.b)];
            if r.active_from_kyr_bp < p.start_kyr_bp - 0.05 {
                let text = match r.kind {
                    RouteKind::SeaLane => {
                        format!("Ships begin to ply the sea lane from {a} to {b}")
                    }
                    RouteKind::TradeRoute => format!("Traders open the great road from {a} to {b}"),
                    _ => format!("A road is laid between {a} and {b}"),
                };
                out.push(RawEvent {
                    kyr: r.active_from_kyr_bp,
                    kind: "route",
                    text,
                    at: Some(mid),
                    region: None,
                    refs: refs.clone(),
                    migration: None,
                    radius_km: 0.0,
                });
            }
            if let Some(t) = r.active_to_kyr_bp.filter(|&t| t > 0.0) {
                out.push(RawEvent {
                    kyr: t,
                    kind: "route",
                    text: format!("The road between {a} and {b} falls silent"),
                    at: Some(mid),
                    region: None,
                    refs,
                    migration: None,
                    radius_km: 0.0,
                });
            }
        }
        // Climate events: global shifts, and local ones where people lived (Medium: only
        // those that struck a town; High+: all).
        for d in &p.disturbances {
            match d.center {
                None => {
                    let text = match d.kind {
                        DisturbanceKind::Cooling => "The climate turns cold".to_string(),
                        DisturbanceKind::Warming => "A long thaw begins".into(),
                        DisturbanceKind::SeaRise => "The seas begin to rise".into(),
                        DisturbanceKind::SeaFall => "The seas fall, laying bare new land".into(),
                        DisturbanceKind::FarmingSpread => {
                            "Farming spreads among the peoples".into()
                        }
                        DisturbanceKind::Drought => "Drought grips the world".into(),
                        DisturbanceKind::Epidemic => "A pestilence spreads".into(),
                    };
                    out.push(RawEvent {
                        kyr: d.start_kyr_bp,
                        kind: "climate",
                        text,
                        at: None,
                        region: None,
                        refs: Vec::new(),
                        migration: None,
                        radius_km: 0.0,
                    });
                }
                Some(c) => {
                    let town = p
                        .settlements
                        .iter()
                        .filter(|s| {
                            s.tier != SettlementTier::Village
                                && self.settlement_alive(s.id, d.start_kyr_bp)
                        })
                        .map(|s| (dist_km(w, c, [s.lat, s.lon]), s))
                        .filter(|(dd, _)| *dd <= d.radius_km)
                        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
                    if town.is_none() && !high {
                        continue;
                    }
                    let cell = w
                        .mesh
                        .nearest(math::from_lat_lon(f64::from(c[0]), f64::from(c[1])), None);
                    let region = self.region_at_cell(cell);
                    let (place, refs) = match (town, region) {
                        (Some((_, s)), _) => (
                            format!("the lands around {}", tok(&skey(s.id))),
                            vec![skey(s.id)],
                        ),
                        (None, Some(r)) => (tok(&rkey(r)), vec![rkey(r)]),
                        (None, None) => (
                            format!("a land {} across", km(2.0 * d.radius_km)),
                            Vec::new(),
                        ),
                    };
                    let text = match d.kind {
                        DisturbanceKind::Epidemic => format!("A pestilence sweeps through {place}"),
                        DisturbanceKind::Drought => format!("A great drought parches {place}"),
                        k => format!("{} strikes {place}", cause_noun(k)),
                    };
                    out.push(RawEvent {
                        kyr: d.start_kyr_bp,
                        kind: "climate",
                        text,
                        at: Some(c),
                        region,
                        refs,
                        migration: None,
                        radius_km: d.radius_km,
                    });
                }
            }
        }
        // Geology and climate tied to people: land bridges drowned or laid bare, the ice
        // maximum.
        if let Some(ep) = &w.epoch {
            let times = &p.series.kyr_bp;
            for (bi, b) in ep.land_bridges.iter().enumerate().take(12) {
                let mut prev: Option<bool> = None;
                for &t in times.iter().step_by(5) {
                    let open = b.open_at(ep.sample_at(t).sea_level_m);
                    if let Some(was) = prev
                        && was != open
                    {
                        let at = [b.lat as f32, b.lon as f32];
                        let near = self
                            .nearest_label(&["continent", "island"], at, 2500.0)
                            .map(|n| format!(" by {n}"))
                            .unwrap_or_default();
                        out.push(RawEvent {
                            kyr: t,
                            kind: "geology",
                            text: if open {
                                format!("Falling seas lay bare a land bridge{near}")
                            } else {
                                format!("Rising seas drown the land bridge{near}")
                            },
                            at: Some(at),
                            region: None,
                            refs: Vec::new(),
                            migration: None,
                            radius_km: 600.0 * scale,
                        });
                        let _ = bi;
                    }
                    prev = Some(open);
                }
            }
            let gm = ep.glacial_max_kyr;
            if gm <= p.start_kyr_bp && gm > 0.5 {
                out.push(RawEvent {
                    kyr: gm,
                    kind: "climate",
                    text: format!(
                        "The ice reaches its greatest extent; the seas stand {:.0} m below today's shores",
                        -ep.sample_at(gm).sea_level_m
                    ),
                    at: None,
                    region: None,
                    refs: Vec::new(),
                    migration: None,
                    radius_km: 0.0,
                });
            }
        }
        // First landfalls.
        for c in p.crossings.iter().filter(|c| c.first_landfall) {
            let folk = self
                .region_at_cell(c.from_cell)
                .and_then(|r| self.folk_of_region(r));
            let (who, refs) = match folk {
                Some(f) if high => (format!("Seafarers of the {}", tok(&ckey(f))), vec![ckey(f)]),
                _ => ("Seafarers".to_string(), Vec::new()),
            };
            out.push(RawEvent {
                kyr: c.kyr_bp,
                kind: "landfall",
                text: format!(
                    "{who} cross {} of open sea and make landfall on new shores",
                    km(c.distance_km)
                ),
                at: Some(c.to),
                region: self.region_at_cell(c.to_cell),
                refs,
                migration: None,
                radius_km: 0.0,
            });
        }
        if !high {
            return out;
        }
        // Regional rise and fall.
        if let Some(e) = &p.eras {
            for re in &e.regional {
                let r = re.region;
                let Some(reg) = p.regions.get(usize::from(r)) else {
                    continue;
                };
                let folk = self.folk_of_region(r);
                let ft = folk.map_or_else(|| "people".to_string(), |f| tok(&ckey(f)));
                let rt = tok(&rkey(r));
                for (i, sg) in re.eras.iter().enumerate() {
                    let cause = sg.causes.iter().find_map(|c| match c {
                        Cause::Disturbance { kind, .. } => Some(*kind),
                        _ => None,
                    });
                    let (kind, text) = match sg.kind {
                        EraKind::Collapse => (
                            "collapse",
                            match cause {
                                Some(k) => {
                                    format!("{} breaks {rt}: the {ft} dwindle", cause_noun(k))
                                }
                                None => format!("{rt} falls into ruin: the {ft} dwindle"),
                            },
                        ),
                        EraKind::Contraction => (
                            "decline",
                            match cause {
                                Some(k) => format!("{} thins the {ft} of {rt}", cause_noun(k)),
                                None => format!("The {ft} of {rt} grow fewer"),
                            },
                        ),
                        EraKind::Expansion if i > 0 || sg.population_start > 0.0 => {
                            ("expansion", format!("The {ft} spread across {rt}"))
                        }
                        EraKind::Resettlement => {
                            ("expansion", format!("The {ft} return to resettle {rt}"))
                        }
                        EraKind::Migration => (
                            "migration",
                            match cause {
                                Some(k) => format!(
                                    "{} drives the {ft} of {rt} to new lands",
                                    cause_noun(k)
                                ),
                                None => format!("The {ft} of {rt} take to the roads"),
                            },
                        ),
                        _ => continue,
                    };
                    let mut refs = vec![rkey(r)];
                    if let Some(f) = folk {
                        refs.push(ckey(f));
                    }
                    let migration = (sg.kind == EraKind::Migration)
                        .then(|| {
                            self.doc.migrations.iter().find(|m| {
                                folk.is_some_and(|f| m.culture.as_deref() == Some(ckey(f).as_str()))
                                    && (m.start_kyr_bp - sg.start_kyr_bp).abs() < 0.3
                            })
                        })
                        .flatten()
                        .map(|m| m.key.clone());
                    out.push(RawEvent {
                        kyr: sg.start_kyr_bp,
                        kind,
                        text,
                        at: Some(reg.centroid),
                        region: Some(r),
                        refs,
                        migration,
                        radius_km: 0.0,
                    });
                }
            }
        }
        // Named migrations.
        for m in &self.doc.migrations {
            let a = [m.path[0][0], m.path[0][1]];
            let b = [m.path[m.path.len() - 1][0], m.path[m.path.len() - 1][1]];
            let dir = eras::bearing_word(a, b);
            let mut refs = Vec::new();
            if let Some(c) = &m.culture {
                refs.push(c.clone());
            }
            out.push(RawEvent {
                kyr: m.start_kyr_bp,
                kind: "migration",
                text: format!(
                    "{} begins: the wanderers set out {dir}{}",
                    tok(&m.key),
                    if m.sea_crossing {
                        " across the sea"
                    } else {
                        ""
                    }
                ),
                at: Some(a),
                region: None,
                refs,
                migration: Some(m.key.clone()),
                radius_km: 0.0,
            });
        }
        if extreme {
            for ev in &p.culture_events {
                let (text, refs) = match (ev.kind, ev.other) {
                    (CultureEventKind::Founded, _) => continue,
                    (CultureEventKind::Split, Some(o)) => (
                        format!(
                            "The {} break away from the {}",
                            tok(&ckey(ev.culture)),
                            tok(&ckey(o))
                        ),
                        vec![ckey(ev.culture), ckey(o)],
                    ),
                    (CultureEventKind::Split, None) => (
                        format!(
                            "The {} become a people of their own",
                            tok(&ckey(ev.culture))
                        ),
                        vec![ckey(ev.culture)],
                    ),
                    (CultureEventKind::Merged, Some(o)) => (
                        format!(
                            "The {} are absorbed into the {}",
                            tok(&ckey(ev.culture)),
                            tok(&ckey(o))
                        ),
                        vec![ckey(ev.culture), ckey(o)],
                    ),
                    (CultureEventKind::Merged, None) => (
                        format!("The {} merge with their neighbours", tok(&ckey(ev.culture))),
                        vec![ckey(ev.culture)],
                    ),
                    (CultureEventKind::Extinct, _) => (
                        format!("The last of the {} vanish", tok(&ckey(ev.culture))),
                        vec![ckey(ev.culture)],
                    ),
                };
                if usize::from(ev.culture) >= p.cultures.len() {
                    continue;
                }
                out.push(RawEvent {
                    kyr: ev.kyr_bp,
                    kind: "culture",
                    text,
                    at: Some([ev.lat, ev.lon]),
                    region: None,
                    refs,
                    migration: None,
                    radius_km: 0.0,
                });
            }
        }
        out
    }

    /// Sorts the events, assigns keys and (Extreme) links causes.
    fn finish_events(&mut self, mut raw: Vec<RawEvent>) {
        raw.retain(|e| e.kyr.is_finite());
        raw.sort_by(|a, b| {
            b.kyr
                .total_cmp(&a.kyr)
                .then(kind_rank(a.kind).cmp(&kind_rank(b.kind)))
                .then(a.text.cmp(&b.text))
        });
        raw.dedup_by(|a, b| a.text == b.text && (a.kyr - b.kyr).abs() < 1e-4);
        let scale = (self.world.radius_km() / 6371.0) as f32;
        let extreme = self.tier == PopulationDetail::Extreme;
        let mut causes: Vec<Vec<String>> = vec![Vec::new(); raw.len()];
        if extreme {
            for i in 0..raw.len() {
                let e = &raw[i];
                let wants = matches!(
                    e.kind,
                    "abandonment" | "collapse" | "decline" | "migration" | "route" | "climate"
                );
                if !wants {
                    continue;
                }
                // Climate events are explained by earlier global shifts; human ones by
                // climate events near them shortly before.
                let window = if e.kind == "climate" { 2.0 } else { 1.2 };
                let mut best: Option<(f32, usize)> = None;
                for (j, c) in raw.iter().enumerate().take(i) {
                    if c.kind != "climate" && c.kind != "geology" {
                        continue;
                    }
                    let dt = c.kyr - e.kyr;
                    if !(0.0..=window).contains(&dt) {
                        continue;
                    }
                    if e.kind == "climate" && (c.at.is_some() || e.at.is_none()) {
                        continue;
                    }
                    let near = match (c.at, e.at) {
                        (None, _) => true,
                        (Some(ca), Some(ea)) => {
                            dist_km(self.world, ca, ea) <= c.radius_km + 400.0 * scale
                        }
                        (Some(_), None) => false,
                    };
                    if near && best.is_none_or(|(bd, _)| dt < bd) {
                        best = Some((dt, j));
                    }
                }
                if let Some((_, j)) = best {
                    causes[i].push(format!("ev:{j}"));
                }
            }
        }
        for (i, (e, c)) in raw.into_iter().zip(causes).enumerate() {
            let era = self.era_of(e.kyr) as u32;
            self.doc.events.push(ChronEvent {
                key: format!("ev:{i}"),
                kyr_bp: e.kyr,
                kind: e.kind,
                text: e.text,
                lat: e.at.map(|a| a[0]),
                lon: e.at.map(|a| a[1]),
                era,
                region: e.region,
                refs: e.refs,
                causes: c,
                after: None,
                migration: e.migration,
            });
        }
        for i in 0..self.doc.events.len() {
            let after = self.doc.events[i]
                .causes
                .first()
                .and_then(|c| c.strip_prefix("ev:"))
                .and_then(|j| j.parse::<usize>().ok())
                .and_then(|j| self.doc.events.get(j))
                .and_then(annals::after_phrase);
            self.doc.events[i].after = after;
        }
    }

    /// Summaries and notable events of every era and chapter section.
    fn digests(&mut self) {
        for i in 0..self.doc.eras.len() {
            let (s, n) = annals::digest(&self.doc, &self.doc.eras[i].events, 10, false);
            self.doc.eras[i].summary = s;
            self.doc.eras[i].notable = n;
        }
        for pi in 0..self.doc.parts.len() {
            for ci in 0..self.doc.parts[pi].chapters.len() {
                for si in 0..self.doc.parts[pi].chapters[ci].sections.len() {
                    let keys = self.doc.parts[pi].chapters[ci].sections[si].events.clone();
                    let (s, n) = annals::digest(&self.doc, &keys, 5, true);
                    let sec = &mut self.doc.parts[pi].chapters[ci].sections[si];
                    sec.summary = s;
                    sec.notable = n;
                }
            }
        }
    }

    fn eras(&mut self) {
        let p = self.people;
        let Some(eras) = &p.eras else {
            return;
        };
        let w = self.world;
        for (i, g) in eras.global.iter().enumerate() {
            let key = format!("era:{i}");
            let t = g.end_kyr_bp;
            let mut era = ChronEra {
                key: key.clone(),
                index: i as u32,
                kind: g.kind.label(),
                start_kyr_bp: g.start_kyr_bp,
                end_kyr_bp: g.end_kyr_bp,
                snapshot_kyr_bp: t,
                sea_level_m: sea_level(w, p, t),
                ice_km2: ice_area(w, t),
                population_start: g.population_start,
                population_end: g.population_end,
                paragraphs: Vec::new(),
                summary: Vec::new(),
                notable: Vec::new(),
                events: self
                    .doc
                    .events
                    .iter()
                    .filter(|e| e.era == i as u32)
                    .map(|e| e.key.clone())
                    .collect(),
                migrations: self
                    .doc
                    .migrations
                    .iter()
                    .filter(|m| m.eras[0] as usize <= i && m.eras[1] as usize >= i)
                    .map(|m| m.key.clone())
                    .collect(),
            };
            era.paragraphs.push(self.era_opening(i, g));
            if self.at_least(PopulationDetail::Medium)
                && let Some(s) = self.era_settlements(i, None)
            {
                era.paragraphs.push(s);
            }
            if self.at_least(PopulationDetail::High)
                && let Some(s) = self.era_regions(i)
            {
                era.paragraphs.push(s);
            }
            if self.tier == PopulationDetail::Extreme
                && let Some(s) = self.era_lineages(i)
            {
                era.paragraphs.push(s);
            }
            self.doc.eras.push(era);
        }
    }

    fn era_opening(&self, i: usize, g: &super::Era) -> String {
        let p = self.people;
        let w = self.world;
        let k = self.key.child(i as u64 + 1);
        let name = tok(&format!("era:{i}"));
        let (s, e) = (g.start_kyr_bp, g.end_kyr_bp);
        let span = format!("from {} {}", ago(s), prose::until(e));
        let dur = duration(s - e);
        let (p0, p1) = (souls(g.population_start), souls(g.population_end));
        let mut out = match g.kind {
            EraKind::Unsettled => format!(
                "{} {name}, {span}, there is little to tell: no people yet walked these lands.",
                pick(k, 0, 0, &["Of", "Of the years we call"])
            ),
            EraKind::Expansion => format!(
                "{name}, {span}, was {} Over {dur} the people multiplied from {p0} to {p1}, and spread into lands where none had lived before.",
                pick(
                    k,
                    0,
                    0,
                    &[
                        "an age of growth.",
                        "a time of spreading.",
                        "the age of the first going-out."
                    ]
                ),
            ),
            EraKind::Flourishing => format!(
                "{name}, {span}, is remembered as {} For {dur} the people lived well, and their number went from {p0} to {p1}.",
                pick(
                    k,
                    0,
                    0,
                    &[
                        "a time of plenty.",
                        "the good years.",
                        "an age of quiet abundance."
                    ]
                )
            ),
            EraKind::Contraction => format!(
                "In {name}, {span}, the people grew fewer: {} {p0} they dwindled to {p1} over {dur}.",
                pick(k, 0, 0, &["from", "once"])
            ),
            EraKind::Collapse => format!(
                "{name} brought ruin. {} the people fell from {p0} to {p1}, and much that had been built was lost.",
                cap(&format!("within {dur}"))
            ),
            EraKind::Migration => {
                let a = p
                    .series
                    .centroid
                    .get(series_at(p, s))
                    .copied()
                    .unwrap_or([0.0, 0.0]);
                let b = p.series.centroid.get(series_at(p, e)).copied().unwrap_or(a);
                format!(
                    "{name}, {span}, was an age of wandering. Over {dur} the heart of the peoples moved {} to the {}, and their number went from {p0} to {p1}.",
                    km(g.centroid_shift_km.max(dist_km(w, a, b))),
                    eras::bearing_word(a, b)
                )
            }
            EraKind::Resettlement => format!(
                "After the hard years came {name}, {span}, when the people returned to the lands they had left, growing from {p0} to {p1}."
            ),
        };
        // Causes.
        let phrases: Vec<String> = g
            .causes
            .iter()
            .filter_map(|c| match c {
                Cause::Disturbance { kind, .. } => Some(disturbance_words(*kind).to_string()),
                _ => None,
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .take(3)
            .collect();
        if !phrases.is_empty() && g.kind != EraKind::Unsettled {
            out.push(' ');
            out.push_str(&match pick(k, 0, 2, &["a", "b", "c"]) {
                "a" => format!("The chroniclers lay it to {}.", list_and(&phrases)),
                "b" => format!("It began, the old songs say, with {}.", list_and(&phrases)),
                _ => format!("Its cause was {}.", list_and(&phrases)),
            });
        }
        if g.causes.iter().any(|c| matches!(c, Cause::Landfall { .. })) {
            out.push_str(" Seafarers crossed the open sea and found new shores.");
        }
        // Sea, ice and fields.
        let (sl0, sl1) = (sea_level(w, p, s), sea_level(w, p, e));
        let d = sl1 - sl0;
        if d > 8.0 {
            out.push_str(&format!(
                " In those years the seas rose by {:.0} m and drowned the low coastal plains.",
                d
            ));
        } else if d < -8.0 {
            out.push_str(&format!(
                " The seas fell by {:.0} m, laying bare broad plains along the coasts.",
                -d
            ));
        }
        let (i0, i1) = (ice_area(w, s), ice_area(w, e));
        if i1 > 1.3 * i0 && i1 > 1e5 {
            out.push_str(&format!(
                " Ice spread over the cold lands until it covered {} km².",
                prose::grouped((i1 / 1e4).round() as u64 * 10_000)
            ));
        } else if i0 > 1.3 * i1 && i0 > 1e5 {
            out.push_str(" The great ice sheets melted back, and the meltwater ran in new rivers.");
        }
        let fa = p
            .series
            .farming
            .get(series_at(p, s))
            .copied()
            .unwrap_or(0.0);
        let fb = p
            .series
            .farming
            .get(series_at(p, e))
            .copied()
            .unwrap_or(0.0);
        if fa < 0.05 && fb >= 0.05 {
            out.push_str(" In these years the first fields were sown and the first herds kept.");
        } else if fa < 0.5 && fb >= 0.5 {
            out.push_str(" By its close most people lived by the plough.");
        }
        out
    }

    /// Foundings, ruins, routes and climate in era `i`, optionally within a chapter's cells
    /// (`within(settlement) -> bool`).
    fn era_settlements(&self, i: usize, within: Option<&dyn Fn(u32) -> bool>) -> Option<String> {
        let p = self.people;
        let k = self.key.child(0x5E7 + i as u64);
        let (s, e) = self.era_bounds[i];
        let inside = |id: u32| within.is_none_or(|f| f(id));
        let in_era = |t: f32| t <= s + 1e-4 && t > e + 1e-4;
        let mut founded: Vec<&super::Settlement> = p
            .settlements
            .iter()
            .filter(|x| {
                x.tier != SettlementTier::Village
                    && in_era(x.founded_kyr_bp)
                    && x.founded_kyr_bp < p.start_kyr_bp - 0.05
                    && inside(x.id)
            })
            .collect();
        founded.sort_by(|a, b| {
            let pa = a.size_history.iter().copied().fold(a.population, f32::max);
            let pb = b.size_history.iter().copied().fold(b.population, f32::max);
            pb.total_cmp(&pa).then(a.id.cmp(&b.id))
        });
        let mut parts: Vec<String> = Vec::new();
        if !founded.is_empty() {
            let named: Vec<String> = founded
                .iter()
                .take(3)
                .map(|x| {
                    let site = self
                        .site_feature(x)
                        .unwrap_or_else(|| site_phrase(&x.site, x.port).to_string());
                    format!("{} {site}", tok_era(&skey(x.id), i))
                })
                .collect();
            let rest = founded.len().saturating_sub(3);
            let more = if rest > 0 {
                format!(
                    ", and {} {} besides",
                    prose::number(rest as u64),
                    if rest == 1 {
                        "lesser town"
                    } else {
                        "lesser towns"
                    }
                )
            } else {
                String::new()
            };
            parts.push(format!(
                "{} {} founded{more}.",
                pick(
                    k,
                    0,
                    0,
                    &["In these years", "It was then that", "In that age"]
                ),
                if named.len() == 1 {
                    format!("{} was", named[0])
                } else {
                    format!("{} were", list_and(&named))
                },
            ));
        }
        let mut ruined: Vec<&super::Settlement> = p
            .settlements
            .iter()
            .filter(|x| {
                x.tier != SettlementTier::Village
                    && x.abandoned_kyr_bp.is_some_and(in_era)
                    && inside(x.id)
            })
            .collect();
        ruined.sort_by(|a, b| {
            let pa = a.size_history.iter().copied().fold(0.0, f32::max);
            let pb = b.size_history.iter().copied().fold(0.0, f32::max);
            pb.total_cmp(&pa).then(a.id.cmp(&b.id))
        });
        if let Some(x) = ruined.first() {
            let t = x.abandoned_kyr_bp.unwrap_or(e);
            let why = p
                .disturbances
                .iter()
                .filter(|d| {
                    d.start_kyr_bp >= t
                        && d.start_kyr_bp <= t + 1.0
                        && d.center.is_none_or(|c| {
                            dist_km(self.world, c, [x.lat, x.lon]) <= d.radius_km + 300.0
                        })
                        && matches!(
                            d.kind,
                            DisturbanceKind::Drought
                                | DisturbanceKind::Epidemic
                                | DisturbanceKind::Cooling
                                | DisturbanceKind::SeaRise
                        )
                })
                .min_by(|a, b| a.start_kyr_bp.total_cmp(&b.start_kyr_bp))
                .map(|d| format!(" after {}", disturbance_words(d.kind)))
                .unwrap_or_default();
            let others = ruined.len() - 1;
            parts.push(format!(
                "{} was abandoned{why}, and its walls fell to ruin{}.",
                tok_era(&skey(x.id), i),
                if others > 0 {
                    format!(
                        "; {} other {} shared its fate",
                        prose::number(others as u64),
                        if others == 1 { "town" } else { "towns" }
                    )
                } else {
                    String::new()
                }
            ));
        }
        let routes: Vec<usize> = self
            .major_routes(24)
            .into_iter()
            .filter(|&ri| {
                let r = &p.routes[ri];
                in_era(r.active_from_kyr_bp)
                    && r.active_from_kyr_bp < p.start_kyr_bp - 0.05
                    && (inside(r.a) || inside(r.b))
            })
            .take(2)
            .collect();
        for ri in routes {
            let r = &p.routes[ri];
            let (a, b) = (tok_era(&skey(r.a), i), tok_era(&skey(r.b), i));
            parts.push(match r.kind {
                RouteKind::SeaLane => format!("Ships first sailed between {a} and {b}."),
                RouteKind::TradeRoute => format!("Merchants opened the long road from {a} to {b}."),
                _ => format!("A road was laid between {a} and {b}."),
            });
        }
        // A local climate event that struck a town.
        let hit = p
            .disturbances
            .iter()
            .filter(|d| in_era(d.start_kyr_bp))
            .find_map(|d| {
                let c = d.center?;
                p.settlements
                    .iter()
                    .filter(|x| {
                        x.tier != SettlementTier::Village
                            && inside(x.id)
                            && self.settlement_alive(x.id, d.start_kyr_bp)
                            && dist_km(self.world, c, [x.lat, x.lon]) <= d.radius_km
                    })
                    .min_by_key(|x| x.id)
                    .map(|x| (d, x))
            });
        if let Some((d, x)) = hit {
            parts.push(format!(
                "{} struck the lands around {} {}.",
                cap(disturbance_words(d.kind)),
                tok_era(&skey(x.id), i),
                ago(d.start_kyr_bp)
            ));
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    /// "on the banks of the Avon River", "in a pass of the Tor Mountains" …
    fn site_feature(&self, s: &super::Settlement) -> Option<String> {
        let at = [s.lat, s.lon];
        match s.site.first()? {
            SiteKind::Confluence | SiteKind::River | SiteKind::RiverMouth => self
                .nearest_label(&["river"], at, 350.0)
                .map(|n| format!("on the {n}")),
            SiteKind::Pass => self
                .nearest_label(&["range"], at, 450.0)
                .map(|n| format!("in a pass of the {n}")),
            SiteKind::Coast | SiteKind::Bay => self
                .nearest_label(&["sea", "ocean"], at, 1800.0)
                .map(|n| format!("on the shores of the {n}")),
            SiteKind::Oasis => self
                .nearest_label(&["desert"], at, 900.0)
                .map(|n| format!("at an oasis of the {n}")),
        }
    }

    fn era_regions(&self, i: usize) -> Option<String> {
        let p = self.people;
        let (s, e) = self.era_bounds[i];
        let in_era = |t: f32| t <= s + 1e-4 && t > e + 1e-4;
        let mut parts: Vec<String> = Vec::new();
        // Regional turns of fortune, most populous regions first.
        let mut ev: Vec<&ChronEvent> = self
            .doc
            .events
            .iter()
            .filter(|x| {
                x.era == i as u32
                    && matches!(x.kind, "expansion" | "decline" | "collapse")
                    && x.region.is_some()
            })
            .collect();
        ev.sort_by(|a, b| {
            let pa = a
                .region
                .and_then(|r| p.regions.get(usize::from(r)))
                .map_or(0.0, |r| r.population);
            let pb = b
                .region
                .and_then(|r| p.regions.get(usize::from(r)))
                .map_or(0.0, |r| r.population);
            pb.total_cmp(&pa).then(a.key.cmp(&b.key))
        });
        let lines: Vec<String> = ev
            .iter()
            .take(3)
            .map(|x| x.text.replace("]]", &format!("@{i}]]")))
            .collect();
        if !lines.is_empty() {
            parts.push(format!("Across the lands: {}.", lines.join("; ")));
        }
        for m in self
            .doc
            .migrations
            .iter()
            .filter(|m| in_era(m.start_kyr_bp))
            .take(3)
        {
            let a = [m.path[0][0], m.path[0][1]];
            let b = [m.path[m.path.len() - 1][0], m.path[m.path.len() - 1][1]];
            let who = m
                .culture
                .as_ref()
                .map_or_else(|| "a people".to_string(), |c| format!("the {}", tok(c)));
            parts.push(format!(
                "{} began in these years: {who} travelled {} to the {}{}.",
                tok(&m.key),
                km(m.distance_km),
                eras::bearing_word(a, b),
                if m.sea_crossing {
                    ", crossing the sea"
                } else {
                    ""
                }
            ));
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    fn era_lineages(&self, i: usize) -> Option<String> {
        let p = self.people;
        let (s, e) = self.era_bounds[i];
        let in_era = |t: f32| t <= s + 1e-4 && t > e + 1e-4;
        let mut parts: Vec<String> = Vec::new();
        let colonies: Vec<String> = p
            .settlements
            .iter()
            .filter(|x| {
                x.tier != SettlementTier::Village
                    && in_era(x.founded_kyr_bp)
                    && x.colony_of.is_some()
            })
            .take(3)
            .map(|x| {
                format!(
                    "{} was settled from {}",
                    tok_era(&skey(x.id), i),
                    tok_era(&skey(x.colony_of.unwrap_or(0)), i)
                )
            })
            .collect();
        if !colonies.is_empty() {
            parts.push(format!("{}.", cap(&list_and(&colonies))));
        }
        let splits: Vec<String> = self
            .doc
            .events
            .iter()
            .filter(|x| x.era == i as u32 && x.kind == "culture")
            .take(3)
            .map(|x| x.text.clone())
            .collect();
        if !splits.is_empty() {
            parts.push(format!("{}.", splits.join("; ")));
        }
        // Language drift: places then known by older names.
        let old: Vec<String> = self
            .doc
            .forms
            .iter()
            .filter(|(_, f)| f.get(i).is_some_and(|n| !n.is_empty()))
            .filter(|(k, f)| {
                self.doc
                    .names
                    .get(*k)
                    .is_some_and(|now| Some(now) != f.get(i))
            })
            .take(2)
            .map(|(k, _)| format!("{} was then called {}", tok(k), tok_era(k, i)))
            .collect();
        if !old.is_empty() {
            parts.push(format!(
                "The tongues of that age were not ours: {}.",
                list_and(&old)
            ));
        }
        // Cause chains.
        let chained: Vec<String> = self
            .doc
            .events
            .iter()
            .filter(|x| x.era == i as u32 && !x.causes.is_empty() && x.kind != "climate")
            .take(2)
            .filter_map(|x| {
                let a = x.after.as_ref()?;
                Some(format!("{}, {}", cap(a), lower_first(&x.text)))
            })
            .collect();
        if !chained.is_empty() {
            parts.push(format!("{}.", chained.join(". ")));
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    /// Population of `cells` at the end of era `i` from the era density snapshot.
    fn era_population(&self, i: usize, cells: &[u32]) -> f64 {
        let Some(q) = self.people.eras.as_ref().and_then(|e| e.density.get(i)) else {
            return 0.0;
        };
        cells
            .iter()
            .map(|&c| {
                f64::from(dequantize(q.density[c as usize])) * self.world.cell_area_km2(c as usize)
            })
            .sum()
    }

    fn parts(&mut self) {
        let p = self.people;
        let w = self.world;
        let n = w.mesh.len();
        let neras = self.era_bounds.len();
        if self.at_least(PopulationDetail::High) && !p.regions.is_empty() && p.region.len() == n {
            // Civilizations: root cultures, most populous first.
            let mut cells: Vec<Vec<u32>> = vec![Vec::new(); p.regions.len()];
            for (c, &r) in p.region.iter().enumerate() {
                if usize::from(r) < cells.len() {
                    cells[usize::from(r)].push(c as u32);
                }
            }
            let root_of = |r: &super::Region| {
                p.cultures
                    .get(usize::from(r.culture))
                    .map_or(r.culture, |c| c.root)
            };
            let mut roots: BTreeMap<u16, Vec<u16>> = BTreeMap::new();
            for r in &p.regions {
                roots.entry(root_of(r)).or_default().push(r.id);
            }
            let mut order: Vec<(u16, Vec<u16>)> = roots.into_iter().collect();
            let pop = |ids: &[u16]| -> f64 {
                ids.iter()
                    .map(|&i| p.regions[usize::from(i)].population)
                    .sum()
            };
            order.sort_by(|a, b| pop(&b.1).total_cmp(&pop(&a.1)).then(a.0.cmp(&b.0)));
            for (root, mut regions) in order {
                regions.sort_by(|&a, &b| {
                    p.regions[usize::from(b)]
                        .population
                        .total_cmp(&p.regions[usize::from(a)].population)
                        .then(a.cmp(&b))
                });
                let ck = ckey(root);
                let has_culture = usize::from(root) < p.cultures.len();
                let title = if has_culture {
                    format!("The {}", tok(&ck))
                } else {
                    "The Peoples".to_string()
                };
                let intro = vec![self.civilization_intro(root, &regions)];
                let chapters = regions
                    .iter()
                    .map(|&r| self.region_chapter(r, &cells[usize::from(r)], neras))
                    .collect();
                self.doc.parts.push(Part {
                    key: if has_culture { ck } else { "peoples".into() },
                    title,
                    intro,
                    chapters,
                });
            }
        } else {
            // Lands (landmasses with people).
            let (_, lands) = graph::components(&w.mesh, |c| w.is_land(c));
            let mut keep: Vec<(f64, Vec<u32>)> = lands
                .into_iter()
                .filter_map(|cells| {
                    let pop: f64 = cells
                        .iter()
                        .map(|&c| {
                            f64::from(p.density.get(c as usize).copied().unwrap_or(0.0))
                                * w.cell_area_km2(c as usize)
                        })
                        .sum();
                    let area: f64 = cells.iter().map(|&c| w.cell_area_km2(c as usize)).sum();
                    (pop > 1000.0 && area > 20_000.0).then_some((pop, cells))
                })
                .collect();
            keep.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1[0].cmp(&b.1[0])));
            keep.truncate(12);
            let mut chapters = Vec::new();
            for (li, (_, cells)) in keep.iter().enumerate() {
                let key = format!("l:{li}");
                let inside: BTreeSet<u32> = cells.iter().copied().collect();
                let label = self
                    .labels
                    .iter()
                    .filter(|l| l.kind == "continent" || l.kind == "island")
                    .find(|l| {
                        let c = w.mesh.nearest(math::from_lat_lon(l.lat, l.lon), None);
                        inside.contains(&c)
                    })
                    .map(|l| l.text.clone())
                    .unwrap_or_else(|| {
                        let lang_land = p
                            .naming
                            .language(0)
                            .map(|lg| lg.land(&p.naming.stem(0, 0x1A_0000 + u64::from(cells[0]))))
                            .unwrap_or_else(|| format!("Land {}", li + 1));
                        super::names::capitalize(&lang_land)
                    });
                self.doc.names.insert(key.clone(), label);
                chapters.push(self.land_chapter(&key, cells, &inside, neras));
            }
            if !chapters.is_empty() {
                self.doc.parts.push(Part {
                    key: "lands".into(),
                    title: "The Lands of the World".into(),
                    intro: vec![format!(
                        "People came to dwell in {} {}. Of each the chronicle tells in turn.",
                        prose::number(chapters.len() as u64),
                        if chapters.len() == 1 { "land" } else { "lands" }
                    )],
                    chapters,
                });
            }
        }
    }

    fn civilization_intro(&self, root: u16, regions: &[u16]) -> String {
        let p = self.people;
        let names: Vec<String> = regions.iter().take(5).map(|&r| tok(&rkey(r))).collect();
        let pop: f64 = regions
            .iter()
            .map(|&r| p.regions[usize::from(r)].population)
            .sum();
        let founded = p
            .cultures
            .get(usize::from(root))
            .map(|c| c.founded_kyr_bp)
            .unwrap_or(p.start_kyr_bp);
        let who = if usize::from(root) < p.cultures.len() {
            format!("the {}", tok(&ckey(root)))
        } else {
            "these peoples".into()
        };
        format!(
            "Of {who}, whose line began {}, there are {} today, dwelling in {}.",
            ago(founded),
            souls(pop),
            list_and(&names)
        )
    }

    fn region_chapter(&self, r: u16, cells: &[u32], neras: usize) -> Chapter {
        let p = self.people;
        let w = self.world;
        let reg = &p.regions[usize::from(r)];
        let rk = rkey(r);
        let places: Vec<String> = p
            .settlements
            .iter()
            .filter(|s| s.region == r && (s.tier != SettlementTier::Village || s.ruin))
            .map(|s| skey(s.id))
            .collect();
        let folk = self.folk_of_region(r);
        let capital = p.settlements.get(reg.capital as usize);
        let mut intro = format!(
            "{} is the home of {}.",
            tok(&rk),
            folk.map_or_else(|| "its people".into(), |f| format!("the {}", tok(&ckey(f))))
        );
        if let Some(c) = capital {
            intro.push_str(&format!(
                " Its chief city is {}, founded {}.",
                tok(&skey(c.id)),
                ago(c.founded_kyr_bp)
            ));
        }
        let towns = p
            .settlements
            .iter()
            .filter(|s| s.region == r && !s.ruin && s.tier != SettlementTier::Village)
            .count();
        intro.push_str(&format!(
            " {} live there today{}.",
            cap(&souls(reg.population)),
            if towns > 1 {
                format!(", in {} towns and cities", prose::number(towns as u64))
            } else {
                String::new()
            }
        ));
        if let Some(rv) = self.nearest_label(&["river"], reg.centroid, 600.0) {
            intro.push_str(&format!(" The {rv} waters its heart."));
        } else if let Some(rg) = self.nearest_label(&["range"], reg.centroid, 700.0) {
            intro.push_str(&format!(" The {rg} rise above it."));
        }
        let pts: Vec<[f32; 2]> = cells
            .iter()
            .step_by((cells.len() / 400).max(1))
            .map(|&c| super::latlon(w, c as usize))
            .collect();
        let region_eras = p
            .eras
            .as_ref()
            .and_then(|e| e.regional.iter().find(|x| x.region == r));
        let mut sections = Vec::new();
        for i in 0..neras {
            let pop = self.era_population(i, cells);
            let (s, e) = self.era_bounds[i];
            let mut paras = Vec::new();
            if let Some(re) = region_eras {
                let segs: Vec<String> = re
                    .eras
                    .iter()
                    .filter(|x| {
                        x.start_kyr_bp > e && x.end_kyr_bp < s && x.kind != EraKind::Unsettled
                    })
                    .map(|x| {
                        format!(
                            "{} (an age of {}, {} {})",
                            x.name,
                            x.kind.label(),
                            ago(x.start_kyr_bp),
                            prose::until(x.end_kyr_bp)
                        )
                    })
                    .collect();
                if !segs.is_empty() {
                    paras.push(format!(
                        "In {} the people of {} knew {}. By its end {} lived there.",
                        tok(&format!("era:{i}")),
                        tok_era(&rk, i),
                        list_and(&segs),
                        souls(pop)
                    ));
                }
            }
            let inside = |id: u32| {
                p.settlements
                    .get(id as usize)
                    .is_some_and(|s| s.region == r)
            };
            if let Some(t) = self.era_settlements(i, Some(&inside)) {
                paras.push(t);
            }
            let events: Vec<String> = self
                .doc
                .events
                .iter()
                .filter(|x| {
                    x.era == i as u32
                        && (x.region == Some(r)
                            || x.refs.iter().any(|k| places.contains(k) || *k == rk))
                })
                .map(|x| x.key.clone())
                .collect();
            if paras.is_empty() && events.is_empty() && pop < 1.0 {
                continue;
            }
            if paras.is_empty() {
                paras.push(format!(
                    "In {}, {} lived in these lands.",
                    tok(&format!("era:{i}")),
                    souls(pop)
                ));
            }
            sections.push(ChapterEra {
                summary: Vec::new(),
                notable: Vec::new(),
                era: i as u32,
                population: pop,
                paragraphs: paras,
                events,
            });
        }
        Chapter {
            key: rk.clone(),
            title: tok(&rk),
            intro: vec![intro],
            bbox: bbox_of(&pts),
            sections,
            places,
        }
    }

    fn land_chapter(
        &self,
        key: &str,
        cells: &[u32],
        inside: &BTreeSet<u32>,
        neras: usize,
    ) -> Chapter {
        let p = self.people;
        let w = self.world;
        let places: Vec<String> = p
            .settlements
            .iter()
            .filter(|s| inside.contains(&s.cell) && (s.tier != SettlementTier::Village || s.ruin))
            .map(|s| skey(s.id))
            .collect();
        let pop_now: f64 = cells
            .iter()
            .map(|&c| {
                f64::from(p.density.get(c as usize).copied().unwrap_or(0.0))
                    * w.cell_area_km2(c as usize)
            })
            .sum();
        let area: f64 = cells.iter().map(|&c| w.cell_area_km2(c as usize)).sum();
        let mut intro = format!(
            "{} stretches over {} km². {} live there today.",
            tok(key),
            prose::grouped(((area / 1e3).round() as u64) * 1000),
            cap(&souls(pop_now))
        );
        if let Some(rg) = self
            .labels
            .iter()
            .filter(|l| l.kind == "range")
            .find(|l| inside.contains(&w.mesh.nearest(math::from_lat_lon(l.lat, l.lon), None)))
        {
            intro.push_str(&format!(" The {} run through it.", rg.text));
        }
        let pts: Vec<[f32; 2]> = cells
            .iter()
            .step_by((cells.len() / 400).max(1))
            .map(|&c| super::latlon(w, c as usize))
            .collect();
        let mut sections = Vec::new();
        let mut prev = 0.0;
        for i in 0..neras {
            let pop = self.era_population(i, cells);
            let mut paras = Vec::new();
            let trend = if pop < 1.0 {
                "no people yet dwelt there".to_string()
            } else if prev < 1.0 {
                format!(
                    "the first people came, and by its end {} lived there",
                    souls(pop)
                )
            } else if pop > prev * 1.3 {
                format!("its people grew to {}", souls(pop))
            } else if pop < prev * 0.75 {
                format!("its people dwindled to {}", souls(pop))
            } else {
                format!(
                    "some {} lived there",
                    souls(pop).trim_start_matches("some ")
                )
            };
            paras.push(format!("In {}, {trend}.", tok(&format!("era:{i}"))));
            prev = pop;
            let ins = |id: u32| {
                p.settlements
                    .get(id as usize)
                    .is_some_and(|s| inside.contains(&s.cell))
            };
            if self.at_least(PopulationDetail::Medium)
                && let Some(t) = self.era_settlements(i, Some(&ins))
            {
                paras.push(t);
            }
            let events: Vec<String> = self
                .doc
                .events
                .iter()
                .filter(|x| x.era == i as u32 && x.refs.iter().any(|k| places.contains(k)))
                .map(|x| x.key.clone())
                .collect();
            if pop < 1.0 && events.is_empty() && paras.len() == 1 {
                continue;
            }
            sections.push(ChapterEra {
                summary: Vec::new(),
                notable: Vec::new(),
                era: i as u32,
                population: pop,
                paragraphs: paras,
                events,
            });
        }
        Chapter {
            key: key.to_string(),
            title: tok(key),
            intro: vec![intro],
            bbox: bbox_of(&pts),
            sections,
            places,
        }
    }

    fn places(&mut self) {
        let p = self.people;
        // Mentioned keys.
        let mut mentioned: BTreeSet<String> = BTreeSet::new();
        let mut scan = |t: &str| {
            let mut rest = t;
            while let Some(i) = rest.find("[[s:") {
                let r = &rest[i + 2..];
                let end = r.find("]]").unwrap_or(r.len());
                let k = r[..end].split('@').next().unwrap_or("");
                mentioned.insert(k.to_string());
                rest = &r[end..];
            }
        };
        for e in &self.doc.eras {
            e.paragraphs.iter().for_each(|t| scan(t));
        }
        for e in &self.doc.events {
            scan(&e.text);
        }
        for part in &self.doc.parts {
            for ch in &part.chapters {
                ch.intro.iter().for_each(|t| scan(t));
                for s in &ch.sections {
                    s.paragraphs.iter().for_each(|t| scan(t));
                }
            }
        }
        let mut chapter_of: BTreeMap<String, String> = BTreeMap::new();
        for part in &self.doc.parts {
            for ch in &part.chapters {
                for k in &ch.places {
                    chapter_of
                        .entry(k.clone())
                        .or_insert_with(|| ch.key.clone());
                }
            }
        }
        scan(&self.doc.historian);
        for s in &p.settlements {
            let k = skey(s.id);
            if s.tier == SettlementTier::Village && !s.ruin && !mentioned.contains(&k) {
                continue;
            }
            if s.ruin && s.tier == SettlementTier::Village && !mentioned.contains(&k) {
                continue;
            }
            let kind = if s.ruin {
                "ruin"
            } else {
                match s.tier {
                    SettlementTier::City => "city",
                    SettlementTier::Town => "town",
                    SettlementTier::Village => "village",
                }
            };
            self.doc.places.push(Place {
                key: k.clone(),
                kind,
                lat: s.lat,
                lon: s.lon,
                founded_kyr_bp: s.founded_kyr_bp,
                abandoned_kyr_bp: s.abandoned_kyr_bp,
                population: s.population,
                region: (usize::from(s.region) < p.regions.len()).then(|| rkey(s.region)),
                colony_of: s.colony_of.map(skey),
                chapter: chapter_of.get(&k).cloned(),
            });
        }
    }

    fn preface(&mut self) {
        let p = self.people;
        let k = self.key.child(0xF0);
        let years = prose::grouped(((p.start_kyr_bp * 1000.0).round() as u64 / 100) * 100);
        let mut out = vec![format!(
            "Here begins the chronicle of {}, set down by {}, who has gathered what the songs, the ruins and the old roads remember. It tells of {years} years, from the first {} {} to our own day, when {} live upon the land.",
            self.doc.world_name,
            self.doc.historian,
            pick(k, 0, 0, &["footsteps", "campfires", "wanderers"]),
            ago(p.start_kyr_bp),
            souls(p.total_population)
        )];
        let n = self.doc.eras.len();
        let mut second = format!(
            "The wise divide those years into {} ages",
            prose::number(n as u64)
        );
        let named: Vec<String> = (0..n).map(|i| tok(&format!("era:{i}"))).collect();
        if !named.is_empty() {
            second.push_str(&format!(": {}", list_and(&named)));
        }
        second.push('.');
        match self.tier {
            PopulationDetail::Medium => second.push_str(
                " Of each I tell what towns were raised and which were lost, which roads were laid, and what the sky and the sea did to them.",
            ),
            PopulationDetail::High => second.push_str(
                " Of each I tell the fortunes of the lands and peoples, their towns, their roads and their wanderings.",
            ),
            PopulationDetail::Extreme => second.push_str(
                " Of each I tell the fortunes of the lands and peoples, which towns were daughters of which, why things fell out as they did, and by what names places were known in their own day.",
            ),
            _ => {}
        }
        out.push(second);
        self.doc.preface = out;
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) if !s.starts_with("[[") => f.to_lowercase().collect::<String>() + c.as_str(),
        _ => s.to_string(),
    }
}

#[cfg(test)]
mod tests;
