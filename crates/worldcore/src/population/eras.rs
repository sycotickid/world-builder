//! Historical eras (SPEC §6.10.1): a post-processing layer over the recorded series.
//!
//! * PELT change-point detection (piecewise-linear cost on normalised log-population and
//!   log-K) splits the global series, and per-region series at High+.
//! * Segments are labelled expansion / flourishing / contraction / collapse / migration /
//!   resettlement and linked to likely causes: disturbances in their window (climate-hook
//!   events, droughts, epidemics, farming spread, sea-level change), first landfalls and
//!   neighbouring regions' expansion.
//! * Global eras get deterministic names from built-in word lists; depth follows the tier
//!   (settlement lifecycles and snapshots at Medium; regional eras, era maps and an event
//!   log at High; culture, migration, colony and route chronicle plus era name forms at
//!   Extreme).

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::config::PopulationDetail;
use crate::math;
use crate::rng::Key;
use crate::world::World;

use super::bands::BandOutcome;
use super::capacity::Env;
use super::coarse::Coarse;
use super::names;
use super::regions;
use super::spread::SimRecord;
use super::{
    CultureEventKind, DensitySnapshot, Disturbance, DisturbanceKind, Migration, People, RouteKind,
    SettlementTier, dequantize,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum EraKind {
    Expansion,
    Flourishing,
    Contraction,
    Collapse,
    Migration,
    Resettlement,
    /// No people yet (before the first spawn, or a region before settlement).
    Unsettled,
}

impl EraKind {
    pub fn label(self) -> &'static str {
        match self {
            EraKind::Expansion => "expansion",
            EraKind::Flourishing => "flourishing",
            EraKind::Contraction => "contraction",
            EraKind::Collapse => "collapse",
            EraKind::Migration => "migration",
            EraKind::Resettlement => "resettlement",
            EraKind::Unsettled => "unsettled",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Cause {
    /// Index into `People::disturbances`.
    Disturbance {
        index: u32,
        kind: DisturbanceKind,
    },
    NeighbourExpansion {
        region: u16,
    },
    /// First landfall on a new landmass (index into `People::crossings`).
    Landfall {
        index: u32,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct Era {
    pub id: u32,
    pub name: String,
    pub kind: EraKind,
    pub start_kyr_bp: f32,
    pub end_kyr_bp: f32,
    pub population_start: f64,
    pub population_end: f64,
    pub population_peak: f64,
    pub centroid_shift_km: f32,
    pub causes: Vec<Cause>,
    /// Fraction of the population whose regional series changes regime near this era's
    /// start (High+; 1 at lower tiers).
    pub alignment: f32,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct RegionEras {
    pub region: u16,
    pub name: String,
    pub eras: Vec<Era>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum EventKind {
    Climate,
    Expansion,
    Decline,
    Collapse,
    Migration,
    Landfall,
    Founding,
    Abandonment,
    CultureSplit,
    CultureMerge,
    CultureExtinct,
    RouteRise,
    RouteFall,
}

#[derive(Clone, Debug, Serialize)]
pub struct HistoryEvent {
    pub kyr_bp: f32,
    pub kind: EventKind,
    pub text: String,
    pub lat: f32,
    pub lon: f32,
    pub region: u16,
}

/// Region borders and era-scoped names at the end of a global era (High+).
#[derive(Clone, Debug, Serialize)]
pub struct EraMap {
    pub era: u32,
    pub kyr_bp: f32,
    pub region: Vec<u16>,
    /// Region names as spoken in that era (index = region id).
    pub names: Vec<String>,
}

/// Settlements, ruins and routes at the end of a global era (Medium+).
#[derive(Clone, Debug, Serialize)]
pub struct EraSnapshot {
    pub era: u32,
    pub kyr_bp: f32,
    pub settlements: Vec<u32>,
    pub ruins: Vec<u32>,
    pub routes: Vec<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Eras {
    pub global: Vec<Era>,
    pub regional: Vec<RegionEras>,
    /// Notable shifts, newest last.
    pub events: Vec<HistoryEvent>,
    pub maps: Vec<EraMap>,
    pub snapshots: Vec<EraSnapshot>,
    /// Population density at the end of each global era (every tier; the nearest of the
    /// 500-year density samples), for era snapshots and the chronicle's heat maps.
    pub density: Vec<DensitySnapshot>,
    /// Regional migrations (High: from the regional eras' centroid tracks; Extreme uses the
    /// band agents' `People::migrations` instead).
    pub migrations: Vec<Migration>,
}

// ---------------------------------------------------------------------------------------
// Change points.

/// Prefix sums for O(1) piecewise-linear segment costs over several series.
struct Costs {
    dims: usize,
    s_t: Vec<f64>,
    s_tt: Vec<f64>,
    s_y: Vec<Vec<f64>>,
    s_ty: Vec<Vec<f64>>,
    s_yy: Vec<Vec<f64>>,
}

impl Costs {
    fn new(series: &[Vec<f64>]) -> Costs {
        let n = series[0].len();
        let dims = series.len();
        let mut c = Costs {
            dims,
            s_t: vec![0.0; n + 1],
            s_tt: vec![0.0; n + 1],
            s_y: vec![vec![0.0; n + 1]; dims],
            s_ty: vec![vec![0.0; n + 1]; dims],
            s_yy: vec![vec![0.0; n + 1]; dims],
        };
        for i in 0..n {
            let t = i as f64;
            c.s_t[i + 1] = c.s_t[i] + t;
            c.s_tt[i + 1] = c.s_tt[i] + t * t;
            for d in 0..dims {
                let y = series[d][i];
                c.s_y[d][i + 1] = c.s_y[d][i] + y;
                c.s_ty[d][i + 1] = c.s_ty[d][i] + t * y;
                c.s_yy[d][i + 1] = c.s_yy[d][i] + y * y;
            }
        }
        c
    }

    /// Residual SSE of a least-squares line over `[a, b)`, summed over dimensions.
    fn cost(&self, a: usize, b: usize) -> f64 {
        let l = (b - a) as f64;
        if b - a < 2 {
            return 0.0;
        }
        let st = self.s_t[b] - self.s_t[a];
        let stt = self.s_tt[b] - self.s_tt[a];
        let sxx = stt - st * st / l;
        let mut total = 0.0;
        for d in 0..self.dims {
            let sy = self.s_y[d][b] - self.s_y[d][a];
            let sty = self.s_ty[d][b] - self.s_ty[d][a];
            let syy = self.s_yy[d][b] - self.s_yy[d][a];
            let sxy = sty - st * sy / l;
            let syy_c = syy - sy * sy / l;
            let sse = if sxx > 0.0 {
                syy_c - sxy * sxy / sxx
            } else {
                syy_c
            };
            total += sse.max(0.0);
        }
        total
    }
}

/// PELT (Killick et al. 2012) with penalty `beta` and minimum segment length. Returns the
/// segment boundaries `[0, b1, …, n]`.
fn pelt(costs: &Costs, n: usize, beta: f64, min_len: usize) -> Vec<usize> {
    let mut f = vec![f64::INFINITY; n + 1];
    let mut last = vec![0usize; n + 1];
    f[0] = -beta;
    let mut cand: Vec<usize> = vec![0];
    for t in 1..=n {
        let mut best = f64::INFINITY;
        let mut arg = 0;
        for &s in &cand {
            if t - s >= min_len && f[s].is_finite() {
                let v = f[s] + costs.cost(s, t) + beta;
                if v < best {
                    best = v;
                    arg = s;
                }
            }
        }
        f[t] = best;
        last[t] = arg;
        if best.is_finite() {
            cand.retain(|&s| {
                t - s < min_len || !f[s].is_finite() || f[s] + costs.cost(s, t) <= best
            });
        }
        cand.push(t);
    }
    backtrack(&last, n)
}

fn backtrack(last: &[usize], n: usize) -> Vec<usize> {
    let mut b = vec![n];
    let mut t = n;
    while t > 0 {
        t = last[t];
        b.push(t);
    }
    b.reverse();
    b
}

/// Optimal partition into exactly `k` segments (dynamic programming).
fn exact_k(costs: &Costs, n: usize, k: usize, min_len: usize) -> Vec<usize> {
    let k = k.clamp(1, (n / min_len).max(1));
    let mut dp = vec![vec![f64::INFINITY; n + 1]; k + 1];
    let mut arg = vec![vec![0usize; n + 1]; k + 1];
    dp[0][0] = 0.0;
    for j in 1..=k {
        for t in (j * min_len)..=n {
            for s in ((j - 1) * min_len)..=(t - min_len) {
                if dp[j - 1][s].is_finite() {
                    let v = dp[j - 1][s] + costs.cost(s, t);
                    if v < dp[j][t] {
                        dp[j][t] = v;
                        arg[j][t] = s;
                    }
                }
            }
        }
    }
    let mut b = vec![n];
    let mut t = n;
    for j in (1..=k).rev() {
        t = arg[j][t];
        b.push(t);
    }
    b.reverse();
    b.dedup();
    b
}

/// Normalises a series to unit range (constant series → zeros).
fn normalise(v: &[f64]) -> Vec<f64> {
    let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let r = hi - lo;
    if r < 1e-9 {
        vec![0.0; v.len()]
    } else {
        v.iter().map(|x| (x - lo) / r).collect()
    }
}

/// Segments the (log-pop, log-K) series into between `kmin` and `kmax` segments.
fn segment(pop: &[f64], cap: &[f64], kmin: usize, kmax: usize, min_len: usize) -> Vec<usize> {
    let n = pop.len();
    if n < 2 {
        return vec![0, n];
    }
    let floor = pop.iter().copied().fold(0.0, f64::max) * 1e-4 + 1.0;
    let lp: Vec<f64> = pop.iter().map(|p| math::ln(p + floor)).collect();
    let lk: Vec<f64> = cap.iter().map(|k| math::ln(k + floor)).collect();
    let mut lk_n = normalise(&lk);
    lk_n.iter_mut().for_each(|x| *x *= 0.5);
    let costs = Costs::new(&[normalise(&lp), lk_n]);
    let min_len = min_len.clamp(1, (n / kmin.max(1)).max(1));
    let kmax = kmax.min((n / min_len).max(1));
    let kmin = kmin.min(kmax);
    let mut beta = 0.25;
    for _ in 0..14 {
        let b = pelt(&costs, n, beta, min_len);
        let k = b.len() - 1;
        if k >= kmin {
            return if k <= kmax {
                b
            } else {
                exact_k(&costs, n, kmax, min_len)
            };
        }
        beta *= 0.4;
    }
    exact_k(&costs, n, kmin, min_len)
}

// ---------------------------------------------------------------------------------------
// Labelling, causes and names.

#[allow(clippy::too_many_arguments)]
fn classify(
    p0: f64,
    p1: f64,
    dur_kyr: f32,
    peak_all: f64,
    shift_km: f32,
    shift_thr: f32,
    prev: Option<EraKind>,
) -> EraKind {
    let floor = (peak_all * 1e-3).max(1.0);
    if p0 < floor && p1 < floor {
        return EraKind::Unsettled;
    }
    let r = math::ln((p1 + floor) / (p0 + floor));
    // Slow growth (< 0.12 e-folds per kyr) reads as a flourishing plateau.
    let rate = r / f64::from(dur_kyr.max(0.1));
    if r > math::ln(1.4) && rate > 0.12 {
        if matches!(prev, Some(EraKind::Contraction | EraKind::Collapse)) {
            EraKind::Resettlement
        } else {
            EraKind::Expansion
        }
    } else if r < math::ln(0.5) {
        EraKind::Collapse
    } else if r < math::ln(0.8) {
        EraKind::Contraction
    } else if shift_km >= shift_thr {
        EraKind::Migration
    } else {
        EraKind::Flourishing
    }
}

fn relevant(kind: EraKind, d: DisturbanceKind) -> bool {
    use DisturbanceKind as D;
    match kind {
        EraKind::Contraction | EraKind::Collapse | EraKind::Migration => {
            matches!(d, D::Cooling | D::Drought | D::Epidemic | D::SeaRise)
        }
        EraKind::Expansion | EraKind::Resettlement => {
            matches!(d, D::Warming | D::FarmingSpread | D::SeaFall)
        }
        EraKind::Flourishing => matches!(d, D::Warming | D::FarmingSpread),
        EraKind::Unsettled => false,
    }
}

fn overlaps(d: &Disturbance, start: f32, end: f32) -> bool {
    // Times in kyr BP (start > end). A trigger is under way at the segment start, or begins
    // up to 0.5 kyr before it or within its first 40 %.
    let spans_start = d.start_kyr_bp >= start && d.end_kyr_bp <= start;
    let begins = d.start_kyr_bp <= start + 0.5 && d.start_kyr_bp >= start - 0.4 * (start - end);
    spans_start || begins
}

fn people_count(p: f64) -> String {
    if p >= 1e9 {
        format!("{:.2} billion", p / 1e9)
    } else if p >= 1e6 {
        format!("{:.1} million", p / 1e6)
    } else if p >= 1e3 {
        format!("{:.1} thousand", p / 1e3)
    } else {
        format!("{p:.0}")
    }
}

pub fn disturbance_phrase(k: DisturbanceKind) -> &'static str {
    match k {
        DisturbanceKind::Cooling => "a cooling of the climate",
        DisturbanceKind::Warming => "a warming thaw",
        DisturbanceKind::SeaRise => "rising seas",
        DisturbanceKind::SeaFall => "falling seas opening land bridges",
        DisturbanceKind::Drought => "a great drought",
        DisturbanceKind::Epidemic => "an epidemic",
        DisturbanceKind::FarmingSpread => "the spread of farming",
    }
}

fn cause_noun(k: DisturbanceKind) -> &'static str {
    match k {
        DisturbanceKind::Cooling => "Cold",
        DisturbanceKind::Warming => "Warmth",
        DisturbanceKind::SeaRise => "Rising seas",
        DisturbanceKind::SeaFall => "Falling seas",
        DisturbanceKind::Drought => "Drought",
        DisturbanceKind::Epidemic => "Plague",
        DisturbanceKind::FarmingSpread => "Farming",
    }
}

fn pick<'a>(key: Key, a: u64, b: u64, list: &[&'a str]) -> &'a str {
    list[(key.unit(a, b, 0xE4A) * list.len() as f64) as usize % list.len()]
}

/// Deterministic era name from its kind, dominant cause, duration and (optionally) the
/// dominant people.
fn era_name(
    key: Key,
    idx: u64,
    kind: EraKind,
    cause: Option<DisturbanceKind>,
    dur_kyr: f32,
    folk: Option<&str>,
    used: &BTreeSet<String>,
) -> String {
    let span = if dur_kyr < 1.2 {
        pick(key, idx, 1, &["Years", "Generations", "Seasons"])
    } else if dur_kyr < 4.0 {
        pick(key, idx, 1, &["Centuries", "Age", "Era"])
    } else {
        pick(key, idx, 1, &["Millennia", "Ages", "Eons"])
    };
    let mut cands: Vec<String> = Vec::new();
    if let Some(c) = cause {
        use DisturbanceKind as D;
        match c {
            D::Warming => {
                let a = pick(key, idx, 2, &["Long", "Great", "Slow", "Bright"]);
                let n = pick(key, idx, 3, &["Thaw", "Greening", "Melt", "Warming"]);
                cands.push(format!("The {a} {n}"));
            }
            D::Cooling => {
                let a = pick(key, idx, 2, &["Long", "Bitter", "Grey", "Deep"]);
                let n = pick(key, idx, 3, &["Winter", "Frost", "Chill", "Ice"]);
                cands.push(format!("The {a} {n}"));
            }
            D::Drought => {
                let a = pick(key, idx, 2, &["Dry", "Dust", "Thirsting", "Burning"]);
                cands.push(format!("The {a} {span}"));
            }
            D::Epidemic => {
                let a = pick(key, idx, 2, &["Fever", "Wasting", "Pale", "Silent"]);
                cands.push(format!("The {a} {span}"));
            }
            D::SeaRise => {
                let n = pick(
                    key,
                    idx,
                    2,
                    &[
                        "Rising Waters",
                        "Drowned Shores",
                        "Flood Tide",
                        "Sinking Coasts",
                    ],
                );
                cands.push(format!("The Age of {n}"));
            }
            D::SeaFall => {
                let n = pick(
                    key,
                    idx,
                    2,
                    &["Land Bridges", "Dry Straits", "Open Shelves"],
                );
                cands.push(format!("The Age of {n}"));
            }
            D::FarmingSpread => {
                let n = pick(
                    key,
                    idx,
                    2,
                    &["First Harvests", "the Furrow", "the Plough", "Sowing"],
                );
                cands.push(format!("The Age of {n}"));
                cands.push("The Great Sowing".into());
            }
        }
    }
    if let Some(f) = folk
        && matches!(kind, EraKind::Expansion | EraKind::Flourishing)
        && key.unit(idx, 9, 0xF0) < 0.4
    {
        cands.insert(0, format!("The Age of the {f}"));
    }
    let k = match kind {
        EraKind::Expansion => {
            let a = pick(
                key,
                idx,
                4,
                &["Wandering", "Restless", "Spreading", "Far-Walking"],
            );
            format!("The {a} {span}")
        }
        EraKind::Flourishing => {
            let a = pick(
                key,
                idx,
                4,
                &["Golden", "Bountiful", "Quiet", "Bright", "Full"],
            );
            format!("The {a} {span}")
        }
        EraKind::Contraction => {
            let a = pick(key, idx, 4, &["Lean", "Waning", "Thinning", "Hungry"]);
            format!("The {a} {span}")
        }
        EraKind::Collapse => {
            let a = pick(key, idx, 4, &["Broken", "Fallen", "Ashen", "Emptied"]);
            format!("The {a} {span}")
        }
        EraKind::Migration => pick(
            key,
            idx,
            4,
            &[
                "The Long Road",
                "The Great Trek",
                "The Shifting",
                "The Exodus",
            ],
        )
        .to_string(),
        EraKind::Resettlement => pick(
            key,
            idx,
            4,
            &[
                "The Return",
                "The Rebuilding",
                "The Second Dawn",
                "The Regathering",
            ],
        )
        .to_string(),
        EraKind::Unsettled => pick(
            key,
            idx,
            4,
            &["The Empty World", "The Silent Ages", "The Unpeopled Lands"],
        )
        .to_string(),
    };
    cands.push(k);
    for c in &cands {
        if !used.contains(c) {
            return c.clone();
        }
    }
    for pre in ["Second", "Third", "Later", "Last"] {
        let c = cands[cands.len() - 1].replacen("The ", &format!("The {pre} "), 1);
        if !used.contains(&c) {
            return c;
        }
    }
    format!("{} {}", cands[0], idx + 1)
}

pub fn bearing_word(from: [f32; 2], to: [f32; 2]) -> &'static str {
    let a = math::from_lat_lon(f64::from(from[0]), f64::from(from[1]));
    let b = math::from_lat_lon(f64::from(to[0]), f64::from(to[1]));
    let (e, n) = math::tangent_basis(a);
    let d = math::sub(b, a);
    let ang = math::atan2(math::dot(d, n), math::dot(d, e)).to_degrees();
    let dirs = [
        "east",
        "northeast",
        "north",
        "northwest",
        "west",
        "southwest",
        "south",
        "southeast",
    ];
    let i = (((ang + 360.0 + 22.5) % 360.0) / 45.0) as usize % 8;
    dirs[i]
}

fn dist_km(world: &World, a: [f32; 2], b: [f32; 2]) -> f32 {
    let pa = math::from_lat_lon(f64::from(a[0]), f64::from(a[1]));
    let pb = math::from_lat_lon(f64::from(b[0]), f64::from(b[1]));
    (math::angle(pa, pb) * world.radius_km()) as f32
}

struct SegInfo {
    a: usize,
    b: usize,
    kind: EraKind,
    causes: Vec<Cause>,
    shift: f32,
}

#[allow(clippy::too_many_arguments)]
fn build_segments(
    world: &World,
    kyr_s: &[f32],
    pop: &[f64],
    cap: &[f64],
    centroid: &[[f32; 2]],
    bounds: &[usize],
    shift_thr: f32,
    disturbances: &[Disturbance],
    local: Option<([f32; 2], f32)>,
) -> Vec<SegInfo> {
    let peak_all = pop.iter().copied().fold(0.0, f64::max);
    let _ = cap;
    let mut out: Vec<SegInfo> = Vec::new();
    for w in bounds.windows(2) {
        let (a, b) = (w[0], w[1]);
        let last = (b - 1).max(a);
        let shift = dist_km(world, centroid[a], centroid[last]);
        let prev = out.last().map(|s| s.kind);
        let kind = classify(
            pop[a],
            pop[last],
            kyr_s[a] - kyr_s[last],
            peak_all,
            shift,
            shift_thr,
            prev,
        );
        let (start, end) = (kyr_s[a], kyr_s[last]);
        let mut causes = Vec::new();
        for (i, d) in disturbances.iter().enumerate() {
            if !relevant(kind, d.kind) || !overlaps(d, start, end) {
                continue;
            }
            let near = match (d.center, local) {
                (None, _) => true,
                (Some(c), Some((rc, rr))) => dist_km(world, c, rc) <= d.radius_km + rr,
                (Some(_), None) => d.severity * d.radius_km > 400.0,
            };
            if near {
                causes.push(Cause::Disturbance {
                    index: i as u32,
                    kind: d.kind,
                });
            }
        }
        out.push(SegInfo {
            a,
            b: last,
            kind,
            causes,
            shift,
        });
    }
    out
}

fn summary(kind: EraKind, p0: f64, p1: f64, causes: &[Cause], dist: &[Disturbance]) -> String {
    let mut s = match kind {
        EraKind::Unsettled => "No people yet.".to_string(),
        _ => format!(
            "Population {} from {} to {} ({}).",
            if p1 >= p0 { "rose" } else { "fell" },
            people_count(p0),
            people_count(p1),
            kind.label()
        ),
    };
    let phrases: Vec<String> = causes
        .iter()
        .map(|c| match c {
            Cause::Disturbance { index, .. } => {
                let d = &dist[*index as usize];
                format!(
                    "{} ({}–{} kyr BP)",
                    disturbance_phrase(d.kind),
                    fmt1(d.start_kyr_bp),
                    fmt1(d.end_kyr_bp)
                )
            }
            Cause::NeighbourExpansion { .. } => "pressure from an expanding neighbour".into(),
            Cause::Landfall { .. } => "landfall on new shores".into(),
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(4)
        .collect();
    if !phrases.is_empty() {
        s.push_str(" Linked to ");
        s.push_str(&phrases.join(", "));
        s.push('.');
    }
    s
}

fn fmt1(x: f32) -> String {
    format!("{x:.1}")
}

fn main_cause(causes: &[Cause]) -> Option<DisturbanceKind> {
    // Global climate shifts first, then local events, by enum order.
    causes
        .iter()
        .filter_map(|c| match c {
            Cause::Disturbance { kind, .. } => Some(*kind),
            _ => None,
        })
        .min_by_key(|k| match k {
            DisturbanceKind::FarmingSpread => 0,
            DisturbanceKind::Cooling | DisturbanceKind::Warming => 1,
            DisturbanceKind::SeaRise | DisturbanceKind::SeaFall => 2,
            DisturbanceKind::Drought => 3,
            DisturbanceKind::Epidemic => 4,
        })
}

// ---------------------------------------------------------------------------------------

/// Runs era detection and fills `names_by_era` on settlements.
pub fn detect(
    world: &World,
    env: &Env,
    rec: &SimRecord,
    coarse: Option<&Coarse>,
    bands: Option<&BandOutcome>,
    key: Key,
    people: &mut People,
) -> Eras {
    let tier = people.chronicle_detail;
    let key = key.derive("eras");
    let s = &rec.series;
    let ns = s.kyr_bp.len();
    let mut eras = Eras::default();
    if ns < 2 {
        return eras;
    }
    let shift_thr = 1000.0 * (env.radius_km / 6371.0) as f32;
    // ----- Global eras (3–6).
    let min_len = (ns / 20).max(3);
    let bounds = segment(&s.population, &s.capacity, 3, 6, min_len);
    let mut segs = build_segments(
        world,
        &s.kyr_bp,
        &s.population,
        &s.capacity,
        &s.centroid,
        &bounds,
        shift_thr,
        &people.disturbances,
        None,
    );
    // First landfalls as causes of expansion.
    for seg in &mut segs {
        if matches!(seg.kind, EraKind::Expansion | EraKind::Resettlement) {
            let (st, en) = (s.kyr_bp[seg.a], s.kyr_bp[seg.b]);
            for (i, c) in people.crossings.iter().enumerate() {
                if c.first_landfall && c.kyr_bp <= st && c.kyr_bp >= en {
                    seg.causes.push(Cause::Landfall { index: i as u32 });
                    break;
                }
            }
        }
    }
    let dominant_folk = people
        .cultures
        .iter()
        .max_by(|a, b| a.population.total_cmp(&b.population).then(b.id.cmp(&a.id)))
        .filter(|c| c.population > 0.4 * people.total_population)
        .map(|c| c.name.clone());
    let mut used = BTreeSet::new();
    let nseg = segs.len();
    for (i, seg) in segs.iter().enumerate() {
        // Eras tile the run: each starts where the previous ended.
        let start = if i == 0 { s.kyr_bp[0] } else { s.kyr_bp[seg.a] };
        let end = if i + 1 == nseg {
            s.kyr_bp[ns - 1]
        } else {
            s.kyr_bp[segs[i + 1].a]
        };
        let name = era_name(
            key,
            i as u64,
            seg.kind,
            main_cause(&seg.causes),
            start - end,
            dominant_folk.as_deref(),
            &used,
        );
        used.insert(name.clone());
        let peak = s.population[seg.a..=seg.b]
            .iter()
            .copied()
            .fold(0.0, f64::max);
        eras.global.push(Era {
            id: i as u32,
            name,
            kind: seg.kind,
            start_kyr_bp: start,
            end_kyr_bp: end,
            population_start: s.population[seg.a],
            population_end: s.population[seg.b],
            population_peak: peak,
            centroid_shift_km: seg.shift,
            summary: summary(
                seg.kind,
                s.population[seg.a],
                s.population[seg.b],
                &seg.causes,
                &people.disturbances,
            ),
            causes: seg.causes.clone(),
            alignment: 1.0,
        });
    }

    // ----- Era-end density (all tiers): nearest recorded snapshot.
    for e in &eras.global {
        let t = e.end_kyr_bp;
        if let Some((st, q)) = rec
            .snapshots
            .iter()
            .min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs()))
        {
            eras.density.push(DensitySnapshot {
                kyr_bp: *st,
                density: q.clone(),
            });
        }
    }

    // ----- Medium: era-boundary snapshots of settlements and routes.
    if tier >= PopulationDetail::Medium {
        for e in &eras.global {
            let t = e.end_kyr_bp;
            let alive = |sid: usize| {
                people.settlements[sid]
                    .occupied
                    .iter()
                    .any(|sp| sp[0] >= t && sp[1] <= t)
            };
            let mut settlements = Vec::new();
            let mut ruins = Vec::new();
            for (i, st) in people.settlements.iter().enumerate() {
                if st.founded_kyr_bp < t {
                    continue;
                }
                if alive(i) {
                    settlements.push(st.id);
                } else {
                    ruins.push(st.id);
                }
            }
            let routes = people
                .routes
                .iter()
                .filter(|r| r.active_from_kyr_bp >= t && r.active_to_kyr_bp.unwrap_or(0.0) <= t)
                .map(|r| r.id)
                .collect();
            eras.snapshots.push(EraSnapshot {
                era: e.id,
                kyr_bp: t,
                settlements,
                ruins,
                routes,
            });
        }
        // Lifecycle events: founding of towns/cities, abandonment of former towns.
        for st in &people.settlements {
            if st.tier != SettlementTier::Village && !st.ruin {
                eras.events.push(HistoryEvent {
                    kyr_bp: st.founded_kyr_bp,
                    kind: EventKind::Founding,
                    text: format!("{} is founded", or_unnamed(&st.name)),
                    lat: st.lat,
                    lon: st.lon,
                    region: st.region,
                });
            }
            if let Some(t) = st.abandoned_kyr_bp
                && st.tier != SettlementTier::Village
            {
                eras.events.push(HistoryEvent {
                    kyr_bp: t,
                    kind: EventKind::Abandonment,
                    text: format!("{} is abandoned and falls to ruin", or_unnamed(&st.name)),
                    lat: st.lat,
                    lon: st.lon,
                    region: st.region,
                });
            }
        }
    }

    // ----- High: regional eras, era maps, event log.
    if tier >= PopulationDetail::High
        && let Some(co) = coarse
        && !rec.unit_pop.is_empty()
    {
        regional(world, env, rec, co, bands, key, people, &mut eras);
    }

    // ----- Climate and landfall events (all tiers that keep a log: Medium+).
    if tier >= PopulationDetail::High {
        for d in &people.disturbances {
            let (lat, lon) = d.center.map_or((f32::NAN, f32::NAN), |c| (c[0], c[1]));
            let text = match d.center {
                None => format!("{} begins", capitalize_phrase(disturbance_phrase(d.kind))),
                Some(_) => format!(
                    "{} strikes a land {:.0} km across",
                    capitalize_phrase(disturbance_phrase(d.kind)),
                    2.0 * d.radius_km
                ),
            };
            eras.events.push(HistoryEvent {
                kyr_bp: d.start_kyr_bp,
                kind: EventKind::Climate,
                text,
                lat,
                lon,
                region: u16::MAX,
            });
        }
        for c in people.crossings.iter().filter(|c| c.first_landfall) {
            let from_region = cell_region(people, c.from_cell);
            let who = folk_of_region(people, from_region).unwrap_or_else(|| "Seafarers".into());
            eras.events.push(HistoryEvent {
                kyr_bp: c.kyr_bp,
                kind: EventKind::Landfall,
                text: format!(
                    "{who} cross {:.0} km of open sea and make landfall on new shores",
                    c.distance_km
                ),
                lat: c.to[0],
                lon: c.to[1],
                region: cell_region(people, c.to_cell),
            });
        }
    }

    // ----- Extreme: chronicle extras and era name forms.
    if tier == PopulationDetail::Extreme {
        extreme(people, bands, coarse, &mut eras);
    } else if tier == PopulationDetail::High {
        let ends: Vec<f32> = eras.global.iter().map(|e| e.end_kyr_bp).collect();
        for st in &mut people.settlements {
            st.names_by_era = ends
                .iter()
                .map(|&t| {
                    if st.founded_kyr_bp >= t {
                        st.name.clone()
                    } else {
                        String::new()
                    }
                })
                .collect();
        }
    }
    eras.events.sort_by(|a, b| {
        b.kyr_bp
            .total_cmp(&a.kyr_bp)
            .then(a.kind.cmp(&b.kind))
            .then(a.text.cmp(&b.text))
    });
    eras
}

/// "north" → "Northern", "southeast" → "Southeastern".
pub fn direction_adjective(dir: &str) -> &'static str {
    match dir {
        "north" => "Northern",
        "northeast" => "Northeastern",
        "east" => "Eastern",
        "southeast" => "Southeastern",
        "south" => "Southern",
        "southwest" => "Southwestern",
        "west" => "Western",
        _ => "Northwestern",
    }
}

pub fn ordinal_word(n: u32) -> String {
    match n {
        1 => "First".into(),
        2 => "Second".into(),
        3 => "Third".into(),
        4 => "Fourth".into(),
        5 => "Fifth".into(),
        6 => "Sixth".into(),
        7 => "Seventh".into(),
        8 => "Eighth".into(),
        9 => "Ninth".into(),
        10 => "Tenth".into(),
        _ => format!("{n}th"),
    }
}

fn or_unnamed(s: &str) -> &str {
    if s.is_empty() { "A settlement" } else { s }
}

fn capitalize_phrase(s: &str) -> String {
    let s = s
        .strip_prefix("a ")
        .or_else(|| s.strip_prefix("an "))
        .unwrap_or(s);
    let s = s.strip_prefix("the ").unwrap_or(s);
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn cell_region(people: &People, c: u32) -> u16 {
    people.region.get(c as usize).copied().unwrap_or(u16::MAX)
}

fn folk_of_region(people: &People, r: u16) -> Option<String> {
    let reg = people.regions.get(usize::from(r))?;
    people
        .cultures
        .get(usize::from(reg.culture))
        .map(|c| format!("The {}", c.name))
}

#[allow(clippy::too_many_arguments)]
fn regional(
    world: &World,
    env: &Env,
    rec: &SimRecord,
    co: &Coarse,
    bands: Option<&BandOutcome>,
    key: Key,
    people: &People,
    eras: &mut Eras,
) {
    let n = world.mesh.len();
    let nr = people.regions.len();
    if nr == 0 {
        return;
    }
    let nu = co.mesh.len();
    // Unit → region weights by present capacity × area.
    let mut unit_total = vec![0.0f64; nu];
    let mut w: BTreeMap<(u32, u16), f64> = BTreeMap::new();
    for c in 0..n {
        let u = co.of_fine[c];
        let wt = f64::from(env.k0[c] * env.area_km2[c]);
        unit_total[u as usize] += wt;
        let r = people.region[c];
        if r != u16::MAX {
            *w.entry((u, r)).or_default() += wt;
        }
    }
    let weights: Vec<(u32, u16, f64)> = w
        .into_iter()
        .filter(|&((u, _), v)| unit_total[u as usize] > 0.0 && v > 0.0)
        .map(|((u, r), v)| (u, r, v / unit_total[u as usize]))
        .collect();
    let s = &rec.series;
    let ns = s.kyr_bp.len();
    let mut pop = vec![vec![0.0f64; ns]; nr];
    let mut cap = vec![vec![0.0f64; ns]; nr];
    let mut cen = vec![vec![[0.0f64; 3]; ns]; nr];
    for t in 0..ns {
        for &(u, r, f) in &weights {
            let p = f64::from(rec.unit_pop[t][u as usize]) * f;
            pop[r as usize][t] += p;
            cap[r as usize][t] += f64::from(rec.unit_k[t][u as usize]) * f;
            cen[r as usize][t] = math::add(
                cen[r as usize][t],
                math::scale(co.mesh.points[u as usize], p),
            );
        }
    }
    let shift_thr = 300.0 * (env.radius_km / 6371.0) as f32;
    let radius_of = |r: usize| (people.regions[r].area_km2 / std::f64::consts::PI).sqrt() as f32;
    let mut segs_all: Vec<Vec<SegInfo>> = Vec::with_capacity(nr);
    for r in 0..nr {
        let centroid: Vec<[f32; 2]> = cen[r]
            .iter()
            .map(|v| {
                if math::len(*v) > 1e-12 {
                    let (la, lo) = math::to_lat_lon(math::normalize(*v));
                    [la as f32, lo as f32]
                } else {
                    people.regions[r].centroid
                }
            })
            .collect();
        let bounds = segment(&pop[r], &cap[r], 1, 8, (ns / 25).max(3));
        let segs = build_segments(
            world,
            &s.kyr_bp,
            &pop[r],
            &cap[r],
            &centroid,
            &bounds,
            shift_thr,
            &people.disturbances,
            Some((people.regions[r].centroid, radius_of(r))),
        );
        segs_all.push(segs);
    }
    // Neighbour adjacency from the region map.
    let mut adj: BTreeSet<(u16, u16)> = BTreeSet::new();
    for c in 0..n {
        let a = people.region[c];
        if a == u16::MAX {
            continue;
        }
        for &j in world.mesh.neighbors(c) {
            let b = people.region[j as usize];
            if b != u16::MAX && b != a {
                adj.insert((a, b));
            }
        }
    }
    // Neighbour expansion as a cause of contraction / migration.
    for r in 0..nr {
        for si in 0..segs_all[r].len() {
            let kind = segs_all[r][si].kind;
            if !matches!(
                kind,
                EraKind::Contraction | EraKind::Collapse | EraKind::Migration
            ) {
                continue;
            }
            let (a, b) = (segs_all[r][si].a, segs_all[r][si].b);
            let mut found = None;
            for &(_, y) in adj.range((r as u16, 0)..=(r as u16, u16::MAX)) {
                if segs_all[y as usize].iter().any(|o| {
                    matches!(o.kind, EraKind::Expansion | EraKind::Resettlement)
                        && o.a <= b
                        && o.b >= a
                }) {
                    found = Some(y);
                    break;
                }
            }
            if let Some(y) = found {
                let seg = &mut segs_all[r][si];
                seg.causes.push(Cause::NeighbourExpansion { region: y });
                if seg.kind == EraKind::Contraction {
                    seg.kind = EraKind::Migration;
                }
            }
        }
    }
    // Alignment of global boundaries with regional ones (population-weighted).
    let total_now: f64 = pop.iter().map(|p| p[ns - 1]).sum::<f64>().max(1.0);
    let tol = (ns / 20).max(2);
    let global_starts: Vec<usize> = eras
        .global
        .iter()
        .map(|e| {
            s.kyr_bp
                .iter()
                .position(|&k| k <= e.start_kyr_bp + 1e-4)
                .unwrap_or(0)
        })
        .collect();
    for (e, &gi) in eras.global.iter_mut().zip(&global_starts) {
        if gi == 0 {
            continue;
        }
        let mut aligned = 0.0;
        for r in 0..nr {
            if segs_all[r]
                .iter()
                .skip(1)
                .any(|sg| sg.a.abs_diff(gi) <= tol)
            {
                aligned += pop[r][ns - 1];
            }
        }
        e.alignment = (aligned / total_now) as f32;
    }
    // Regional eras + event log.
    for r in 0..nr {
        let reg = &people.regions[r];
        let folk = people
            .cultures
            .get(usize::from(reg.culture))
            .map_or_else(|| reg.name.clone(), |c| c.name.clone());
        let mut used = BTreeSet::new();
        let mut list = Vec::new();
        let nseg = segs_all[r].len();
        for (i, sg) in segs_all[r].iter().enumerate() {
            let start = if i == 0 { s.kyr_bp[0] } else { s.kyr_bp[sg.a] };
            let end = if i + 1 == nseg {
                s.kyr_bp[ns - 1]
            } else {
                s.kyr_bp[segs_all[r][i + 1].a]
            };
            let name = era_name(
                key.child(r as u64 + 1),
                i as u64,
                sg.kind,
                main_cause(&sg.causes),
                start - end,
                Some(&folk),
                &used,
            );
            used.insert(name.clone());
            let peak = pop[r][sg.a..=sg.b].iter().copied().fold(0.0, f64::max);
            list.push(super::Era {
                id: i as u32,
                name,
                kind: sg.kind,
                start_kyr_bp: start,
                end_kyr_bp: end,
                population_start: pop[r][sg.a],
                population_end: pop[r][sg.b],
                population_peak: peak,
                centroid_shift_km: sg.shift,
                summary: summary(
                    sg.kind,
                    pop[r][sg.a],
                    pop[r][sg.b],
                    &sg.causes,
                    &people.disturbances,
                ),
                causes: sg.causes.clone(),
                alignment: 1.0,
            });
            // Notable shifts for the event log.
            let c0 = cen[r][sg.a];
            let c1 = cen[r][sg.b];
            let to_ll = |v: [f64; 3]| {
                if math::len(v) > 1e-12 {
                    let (la, lo) = math::to_lat_lon(math::normalize(v));
                    [la as f32, lo as f32]
                } else {
                    reg.centroid
                }
            };
            let cause = main_cause(&sg.causes);
            let text = match sg.kind {
                EraKind::Migration => {
                    let dir = bearing_word(to_ll(c0), to_ll(c1));
                    match cause {
                        Some(k) => format!("{} drives the {folk} {dir}", cause_noun(k)),
                        None => format!("The {folk} move {dir}"),
                    }
                }
                EraKind::Collapse => match cause {
                    Some(k) => format!("{} breaks {}: the {folk} dwindle", cause_noun(k), reg.name),
                    None => format!("{} collapses: the {folk} dwindle", reg.name),
                },
                EraKind::Contraction if cause.is_some() => format!(
                    "{} thins the {folk} of {}",
                    cause_noun(cause.unwrap_or(DisturbanceKind::Drought)),
                    reg.name
                ),
                EraKind::Expansion if i > 0 || pop[r][sg.a] > 0.0 => {
                    format!("The {folk} spread across {}", reg.name)
                }
                EraKind::Resettlement => format!("The {folk} return to resettle {}", reg.name),
                _ => String::new(),
            };
            // Regional migrations with their centroid track (High; Extreme has band paths).
            if sg.kind == EraKind::Migration && people.migrations.is_empty() {
                let step = ((sg.b - sg.a) / 12).max(1);
                let mut path: Vec<[f32; 3]> = Vec::new();
                let mut k = sg.a;
                loop {
                    let ll = to_ll(cen[r][k]);
                    path.push([ll[0], ll[1], s.kyr_bp[k]]);
                    if k >= sg.b {
                        break;
                    }
                    k = (k + step).min(sg.b);
                }
                let dist: f32 = path
                    .windows(2)
                    .map(|w| dist_km(world, [w[0][0], w[0][1]], [w[1][0], w[1][1]]))
                    .sum();
                if path.len() >= 2 && dist > 0.25 * shift_thr {
                    let adj = direction_adjective(bearing_word(to_ll(c0), to_ll(c1)));
                    let base = format!("The {adj} Wandering of the {folk}");
                    let mut name = base.clone();
                    let mut ord = 2;
                    while eras.migrations.iter().any(|m| m.name == name) {
                        name = format!("{base} ({})", ordinal_word(ord));
                        ord += 1;
                    }
                    eras.migrations.push(Migration {
                        id: eras.migrations.len() as u32,
                        name,
                        culture: reg.culture,
                        start_kyr_bp: path[0][2],
                        end_kyr_bp: path[path.len() - 1][2],
                        path,
                        distance_km: dist,
                        sea_crossing: false,
                    });
                }
            }
            if !text.is_empty() {
                let kind = match sg.kind {
                    EraKind::Migration => EventKind::Migration,
                    EraKind::Collapse => EventKind::Collapse,
                    EraKind::Contraction => EventKind::Decline,
                    _ => EventKind::Expansion,
                };
                let ll = to_ll(c1);
                eras.events.push(HistoryEvent {
                    kyr_bp: start,
                    kind,
                    text,
                    lat: ll[0],
                    lon: ll[1],
                    region: r as u16,
                });
            }
        }
        eras.regional.push(RegionEras {
            region: r as u16,
            name: reg.name.clone(),
            eras: list,
        });
    }
    // Era maps: borders from the snapshot nearest each global era's end.
    let capitals: Vec<(usize, u32, u32)> = people
        .regions
        .iter()
        .map(|g| {
            let st = &people.settlements[g.capital as usize];
            (st.cell as usize, u32::from(g.id), st.id)
        })
        .collect();
    for e in &eras.global {
        let t = e.end_kyr_bp;
        let Some((snap_t, q)) = rec
            .snapshots
            .iter()
            .min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs()))
        else {
            continue;
        };
        let seeds: Vec<(usize, u32)> = capitals
            .iter()
            .filter(|&&(c, _, sid)| {
                let st = &people.settlements[sid as usize];
                st.occupied
                    .iter()
                    .any(|sp| sp[0] >= *snap_t && sp[1] <= *snap_t)
                    || dequantize(q[c]) >= regions::SETTLED
            })
            .map(|&(c, r, _)| (c, r))
            .collect();
        let region = if seeds.is_empty() {
            vec![u16::MAX; n]
        } else {
            regions::grow(world, env, &seeds, |c| dequantize(q[c]))
        };
        let names: Vec<String> = people
            .regions
            .iter()
            .map(|g| {
                let culture = culture_at(
                    bands,
                    co,
                    people.settlements[g.capital as usize].cell,
                    *snap_t,
                )
                .unwrap_or(g.culture);
                if culture == g.culture {
                    g.name.clone()
                } else {
                    let st = &people.settlements[g.capital as usize];
                    let stem = people.naming.stem(culture, 0xA0_0000 + u64::from(st.cell));
                    let land = people
                        .naming
                        .language(culture)
                        .map_or_else(|| stem.clone(), |l| l.land(&stem));
                    names::capitalize(&land)
                }
            })
            .collect();
        eras.maps.push(EraMap {
            era: e.id,
            kyr_bp: *snap_t,
            region,
            names,
        });
    }
}

/// Dominant band culture at a fine cell around time `kyr_bp` (Extreme).
fn culture_at(bands: Option<&BandOutcome>, co: &Coarse, cell: u32, kyr_bp: f32) -> Option<u16> {
    let b = bands?;
    let t = (kyr_bp * 1000.0).round() as i64;
    let snap = b
        .unit_culture_snapshots
        .iter()
        .min_by_key(|(st, _)| (st - t).abs())?;
    let c = snap.1[co.of_fine[cell as usize] as usize];
    (c != u16::MAX).then_some(c)
}

fn extreme(
    people: &mut People,
    bands: Option<&BandOutcome>,
    coarse: Option<&Coarse>,
    eras: &mut Eras,
) {
    // Culture splits / mergers / extinctions.
    for ev in &people.culture_events {
        let name = |c: u16| {
            people
                .cultures
                .get(usize::from(c))
                .map_or_else(|| format!("culture {c}"), |x| x.name.clone())
        };
        let (kind, text) = match ev.kind {
            CultureEventKind::Founded => continue,
            CultureEventKind::Split => (
                EventKind::CultureSplit,
                format!(
                    "The {} break away from the {}",
                    name(ev.culture),
                    ev.other.map_or_else(|| "old ways".into(), name)
                ),
            ),
            CultureEventKind::Merged => (
                EventKind::CultureMerge,
                format!(
                    "The {} are absorbed into the {}",
                    name(ev.culture),
                    ev.other.map_or_else(|| "their neighbours".into(), name)
                ),
            ),
            CultureEventKind::Extinct => (
                EventKind::CultureExtinct,
                format!("The last of the {} vanish", name(ev.culture)),
            ),
        };
        eras.events.push(HistoryEvent {
            kyr_bp: ev.kyr_bp,
            kind,
            text,
            lat: ev.lat,
            lon: ev.lon,
            region: u16::MAX,
        });
    }
    for m in &people.migrations {
        let p0 = m.path[0];
        eras.events.push(HistoryEvent {
            kyr_bp: m.start_kyr_bp,
            kind: EventKind::Migration,
            text: format!("{} begins ({:.0} km)", m.name, m.distance_km),
            lat: p0[0],
            lon: p0[1],
            region: u16::MAX,
        });
    }
    // Route rise and fall from traffic histories (busiest 30 land routes).
    let times = people.snapshot_kyr.clone();
    let mut busiest: Vec<usize> = (0..people.routes.len())
        .filter(|&i| people.routes[i].kind != RouteKind::Track)
        .collect();
    busiest.sort_by(|&a, &b| {
        people.routes[b]
            .traffic
            .total_cmp(&people.routes[a].traffic)
            .then(a.cmp(&b))
    });
    busiest.truncate(30);
    for &i in &busiest {
        let r = &people.routes[i];
        let h = &r.traffic_history;
        let peak = h.iter().copied().fold(0.0, f32::max);
        if peak <= 0.0 || h.len() != times.len() {
            continue;
        }
        let a = &people.settlements[r.a as usize].name;
        let b = &people.settlements[r.b as usize].name;
        let mid = r.path[r.path.len() / 2];
        if let Some(rise) = h.iter().position(|&x| x >= 0.5 * peak) {
            eras.events.push(HistoryEvent {
                kyr_bp: times[rise],
                kind: EventKind::RouteRise,
                text: format!("The road between {a} and {b} becomes a busy trade route"),
                lat: mid[0],
                lon: mid[1],
                region: u16::MAX,
            });
            let pk = h
                .iter()
                .enumerate()
                .max_by(|x, y| x.1.total_cmp(y.1).then(y.0.cmp(&x.0)))
                .map_or(0, |x| x.0);
            if let Some(fall) = (pk..h.len()).find(|&k| h[k] < 0.2 * peak) {
                eras.events.push(HistoryEvent {
                    kyr_bp: times[fall],
                    kind: EventKind::RouteFall,
                    text: format!("Trade between {a} and {b} withers"),
                    lat: mid[0],
                    lon: mid[1],
                    region: u16::MAX,
                });
            }
        }
    }
    // Era-dependent name forms: the culture holding the site at each era's end.
    let ends: Vec<f32> = eras.global.iter().map(|e| e.end_kyr_bp).collect();
    let naming = people.naming.clone();
    for st in &mut people.settlements {
        st.names_by_era = ends
            .iter()
            .map(|&t| {
                if st.founded_kyr_bp < t {
                    return String::new();
                }
                match coarse.and_then(|co| culture_at(bands, co, st.cell, t)) {
                    Some(c) if c != st.culture => {
                        names::capitalize(&naming.stem(c, u64::from(st.cell)))
                    }
                    _ => st.name.clone(),
                }
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pelt_finds_planted_change_points() {
        // Flat, rising ramp, flat, sharp drop: boundaries near 40, 80 and 120.
        let y: Vec<f64> = (0..160)
            .map(|i| match i {
                0..40 => 1.0,
                40..80 => 1.0 + (i - 40) as f64 * 0.05,
                80..120 => 3.0,
                _ => 0.5,
            })
            .collect();
        let costs = Costs::new(std::slice::from_ref(&y));
        let b = pelt(&costs, y.len(), 0.05, 5);
        for target in [40usize, 80, 120] {
            assert!(b.iter().any(|&x| x.abs_diff(target) <= 2), "{b:?}");
        }
        let k = exact_k(&costs, y.len(), 4, 5);
        assert_eq!(k.len(), 5);
        assert_eq!((k[0], k[4]), (0, 160));
        let seg = segment(&y, &y, 3, 6, 5);
        assert!((4..=7).contains(&seg.len()));
    }

    #[test]
    fn era_names_are_unique_and_deterministic() {
        let key = Key::from_seed("eras");
        let mut used = BTreeSet::new();
        for i in 0..12 {
            let n = era_name(
                key,
                i,
                EraKind::Flourishing,
                Some(DisturbanceKind::Warming),
                3.0,
                None,
                &used,
            );
            assert!(!used.contains(&n), "{n}");
            assert_eq!(
                n,
                era_name(
                    key,
                    i,
                    EraKind::Flourishing,
                    Some(DisturbanceKind::Warming),
                    3.0,
                    None,
                    &used
                )
            );
            used.insert(n);
        }
    }
}
