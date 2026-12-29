//! Spawns and the anisotropic Fisher–KPP reaction–diffusion on the mesh graph
//! (SPEC §6.10 Low and the density core of every tier).
//!
//! `∂u/∂t = ∇·(D ∇u) + r u (1 − u/K(t))` on potential-land cells. The graph Laplacian uses
//! the hexagonal-lattice weight `4 / (deg · d²)` per edge with an edge diffusivity that is
//! high along rivers and coasts and low across mountains, deserts and dense forest (see
//! [`capacity::Env`]). Diffusion is explicit with sub-steps chosen for stability; the
//! logistic term is integrated exactly, so century steps are stable. Over-capacity cells
//! (climate-driven K drops) diffuse faster: migration pulses. Open sea is crossed only by
//! probabilistic, `techMobility`-gated hops along precomputed coast-to-coast links.
//!
//! Once farming spreads, movement shifts from plain diffusion to capacity-seeking migration
//! (flux follows the crowding u/K, an ideal-free distribution), and K is multiplied every
//! century by the increasing-returns agglomeration of [`super::agglomeration`], so cores
//! grow by positive feedback on well-connected sites instead of being smoothed away.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use rayon::prelude::*;

use crate::config::PopulationDetail;
use crate::math;
use crate::noise;
use crate::progress::{Ctx, StageResult};
use crate::rng::Key;
use crate::world::World;

use super::agglomeration::Agglomeration;
use super::bands::BandSim;
use super::capacity::Env;
use super::coarse::Coarse;
use super::{
    ClimateHistory, Disturbance, DisturbanceKind, SeaCrossing, Series, SpawnPoint, latlon, quantize,
};

/// Logistic growth rate (1/yr).
pub const GROWTH_R: f64 = 0.02;
/// Forager fraction of full (present-day) capacity K₀: hunter-gatherer densities of
/// ≈ 0.01–0.1 people/km² …
pub const FORAGER_K: f32 = 0.006;
/// … capped at this density (people/km²) on the richest coasts and floodplains, below the
/// settlement threshold (`settlements::OCCUPIED`): foragers found no settlements.
pub const FORAGER_MAX_DENSITY: f32 = 0.5;
/// Share of present-day capacity early farmers reach (Neolithic villages: ≈ 1–3 people/km²
/// on good land); the rest comes with intensification over the last few kyr.
pub const EARLY_FARM_K: f32 = 0.025;
/// e-folding time (kyr) of agricultural intensification toward present-day capacity
/// (irrigation, ploughs, trade, cities): ≈ 10 % of present at 2 kyr BP, 30 % at 1 kyr BP.
const INTENSIFY_KYR: f64 = 0.8;
/// Farming takes hold only where the climate is close to present (K modifier at least
/// this): glacial and cold-snap climates stall the Neolithic transition.
const FARM_CLIMATE_MIN: f32 = 0.93;
/// Median onset of farming (years BP, Earth ≈ 11.5–7 kyr): regional centres scatter around
/// it, earlier on rich land (more domesticates, higher NPP).
const FARM_ONSET_YEARS: f32 = 9000.0;

/// Technology-dependent carrying capacity (people/km², before climate and shocks) at
/// `kyr_bp` for present-day capacity `k0` and farming share `f` (SPEC §6.10): foragers,
/// then early farming, then intensification toward `k0` at the present.
pub fn tech_capacity(k0: f32, f: f32, kyr_bp: f32) -> f32 {
    let intensify = EARLY_FARM_K
        + (1.0 - EARLY_FARM_K) * math::exp(-f64::from(kyr_bp.max(0.0)) / INTENSIFY_KYR) as f32;
    (FORAGER_K * k0).min(FORAGER_MAX_DENSITY) + (1.0 - FORAGER_K) * k0 * f * intensify
}
/// Densities below this (people/km²) are cut to zero (stops lattice tail artefacts).
const CUTOFF: f32 = 1e-4;
/// Samples every century.
pub const SAMPLE_YEARS: i64 = 100;

/// Everything the later stages read from the run.
#[derive(Clone, Debug, Default)]
pub struct SimRecord {
    pub years: i64,
    pub density: Vec<f32>,
    /// Highest density each cell ever reached.
    pub peak: Vec<f32>,
    /// Effective K at the end (people/km²).
    pub k_final: Vec<f32>,
    pub series: Series,
    /// `(kyr_bp, quantised density)` snapshots, oldest first.
    pub snapshots: Vec<(f32, Vec<u8>)>,
    pub crossings: Vec<SeaCrossing>,
    pub disturbances: Vec<Disturbance>,
    /// Per-sample, per-coarse-unit population and capacity (people), when a coarse graph is used.
    pub unit_pop: Vec<Vec<f32>>,
    pub unit_k: Vec<Vec<f32>>,
}

/// Resolves configured spawns to cells, or picks the top-K cells with spacing.
pub fn resolve_spawns(
    world: &World,
    env: &Env,
    key: Key,
    start_kyr: f32,
    warnings: &mut Vec<String>,
) -> Vec<SpawnPoint> {
    let cfg = &world.config.population;
    let mesh = &*world.mesh;
    let mut out = Vec::new();
    if cfg.spawns.is_empty() {
        // Spawn quality: saturating K smoothed over a few hundred km, so the first people
        // start in a broad fertile region rather than in an enclosed alluvial hot spot.
        let n = mesh.len();
        let mut q: Vec<f32> = (0..n)
            .map(|c| {
                if world.is_land(c) {
                    env.k0[c].min(30.0)
                } else {
                    0.0
                }
            })
            .collect();
        let iters = (crate::math::sq(300.0 / env.spacing_km.max(1.0)).ceil() as usize).clamp(2, 40);
        for _ in 0..iters {
            q = (0..n)
                .into_par_iter()
                .map(|c| {
                    if !world.is_land(c) {
                        return 0.0;
                    }
                    let nb = mesh.neighbors(c);
                    let s: f32 = nb.iter().map(|&j| q[j as usize]).sum::<f32>() + q[c];
                    s / (nb.len() + 1) as f32
                })
                .collect();
        }
        let mut cand: Vec<u32> = env
            .land_cells
            .iter()
            .copied()
            .filter(|&c| world.is_land(c as usize) && env.k0[c as usize] > 0.0)
            .collect();
        cand.sort_by(|&a, &b| {
            let sa = q[a as usize] * env.k0[a as usize].min(30.0);
            let sb = q[b as usize] * env.k0[b as usize].min(30.0);
            sb.total_cmp(&sa).then(a.cmp(&b))
        });
        let k = 3 + (key.unit(0xA11, 0, 0) * 3.0) as usize;
        let min_sep = 0.35; // radians (~2200 km on Earth)
        let mut chosen: Vec<u32> = Vec::new();
        // First the best cell of each of the k most productive large landmasses, so people
        // start on separate continents; then fill by spacing alone.
        let mut lm_k: Vec<(f64, u32)> = vec![(0.0, 0); env.landmass_cells.len()];
        for &c in &cand {
            let l = env.landmass[c as usize];
            if l != u32::MAX && env.landmass_cells[l as usize] >= 50 {
                // Saturating: a landmass ranks by its extent of decent land, not hot spots.
                let k = env.k0[c as usize].min(30.0);
                lm_k[l as usize].0 += f64::from(k * env.area_km2[c as usize]);
                lm_k[l as usize].1 = l;
            }
        }
        lm_k.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        for &(w, l) in lm_k.iter().take(k) {
            if w <= 0.0 {
                break;
            }
            if let Some(&c) = cand.iter().find(|&&c| env.landmass[c as usize] == l)
                && chosen
                    .iter()
                    .all(|&o| mesh.dist(o as usize, c as usize) >= min_sep)
            {
                chosen.push(c);
            }
        }
        for &c in &cand {
            if chosen.len() >= k {
                break;
            }
            if chosen
                .iter()
                .all(|&o| mesh.dist(o as usize, c as usize) >= min_sep)
            {
                chosen.push(c);
            }
        }
        if chosen.is_empty() {
            warnings.push("no habitable land for automatic spawns".into());
        }
        for (i, &c) in chosen.iter().enumerate() {
            let ll = latlon(world, c as usize);
            out.push(SpawnPoint {
                cell: c,
                lat: ll[0],
                lon: ll[1],
                start_kyr_bp: start_kyr * (1.0 - 0.06 * i as f32),
                initial_size: 500.0,
                capacity: env.k0[c as usize],
                habitable: true,
                auto: true,
                culture: i as u16,
            });
        }
    } else {
        for (i, s) in cfg.spawns.iter().enumerate() {
            let p = math::from_lat_lon(s.lat, s.lon);
            let c = mesh.nearest(p, None);
            let k = env.k0[c as usize];
            let habitable = env.potential_land[c as usize] && k >= 0.05;
            let mut start = s.start_kyr_bp as f32;
            if start > start_kyr || start < 0.0 {
                warnings.push(format!(
                    "spawn {} ({:.1}, {:.1}): start {:.1} kyr BP clamped to the simulated period (0–{:.1} kyr BP)",
                    i + 1,
                    s.lat,
                    s.lon,
                    start,
                    start_kyr
                ));
                start = start.clamp(0.0, start_kyr);
            }
            if !habitable {
                warnings.push(format!(
                    "spawn {} ({:.1}, {:.1}) is in an uninhabitable cell (K ≈ {:.3}/km²)",
                    i + 1,
                    s.lat,
                    s.lon,
                    k
                ));
            }
            out.push(SpawnPoint {
                cell: c,
                lat: s.lat as f32,
                lon: s.lon as f32,
                start_kyr_bp: start,
                initial_size: s.initial_size.max(1.0) as f32,
                capacity: k,
                habitable,
                auto: false,
                culture: i as u16,
            });
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
struct Lab {
    cost: f32,
    cell: u32,
    label: u32,
}
impl Eq for Lab {}
impl Ord for Lab {
    fn cmp(&self, o: &Self) -> Ordering {
        o.cost
            .total_cmp(&self.cost)
            .then_with(|| o.cell.cmp(&self.cell))
            .then_with(|| o.label.cmp(&self.label))
    }
}
impl PartialOrd for Lab {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// A directed coast-to-coast sea link between different landmasses.
#[derive(Clone, Copy, Debug)]
pub struct HopLink {
    pub src: u32,
    pub dst: u32,
    pub dist_km: f32,
}

/// Maximum sea-crossing distance (km) for a tech-mobility value.
pub fn sea_cap_km(tm: f64) -> f32 {
    if tm <= 0.0 {
        0.0
    } else {
        (60.0
            + 900.0 * {
                let x = tm.clamp(0.0, 2.0);
                (x * x * x).sqrt()
            }) as f32
    }
}

/// Coast-to-coast links across the sea of at most `cap_km`, thinned to ≤ 6 per landmass pair.
pub fn hop_links(world: &World, env: &Env, cap_km: f32) -> Vec<HopLink> {
    if cap_km <= 0.0 {
        return Vec::new();
    }
    let mesh = &*world.mesh;
    let n = mesh.len();
    let mut dist = vec![f32::INFINITY; n];
    let mut label = vec![u32::MAX; n];
    let mut heap = BinaryHeap::new();
    for c in 0..n {
        if env.coastal[c] {
            dist[c] = 0.0;
            label[c] = c as u32;
            heap.push(Lab {
                cost: 0.0,
                cell: c as u32,
                label: c as u32,
            });
        }
    }
    while let Some(Lab {
        cost,
        cell,
        label: l,
    }) = heap.pop()
    {
        let c = cell as usize;
        if cost > dist[c] || label[c] != l {
            continue;
        }
        let o = mesh.off[c] as usize;
        for (k, &j) in mesh.neighbors(c).iter().enumerate() {
            let j = j as usize;
            if world.is_land(j) {
                continue;
            }
            let nc = cost + env.edge_km[o + k];
            if nc < dist[j] && nc <= cap_km {
                dist[j] = nc;
                label[j] = l;
                heap.push(Lab {
                    cost: nc,
                    cell: j as u32,
                    label: l,
                });
            }
        }
    }
    let lm = |c: u32| env.landmass[c as usize];
    let mut cand: BTreeMap<(u32, u32), f32> = BTreeMap::new();
    let mut add = |a: u32, b: u32, d: f32| {
        let k = (a.min(b), a.max(b));
        let e = cand.entry(k).or_insert(f32::INFINITY);
        if d < *e {
            *e = d;
        }
    };
    for o in 0..n {
        if world.is_land(o) || label[o] == u32::MAX {
            continue;
        }
        let off = mesh.off[o] as usize;
        for (k, &q) in mesh.neighbors(o).iter().enumerate() {
            let qd = q as usize;
            if world.is_land(qd) {
                if env.coastal[qd] && lm(q) != lm(label[o]) {
                    let d = dist[o] + env.edge_km[off + k];
                    if d <= cap_km {
                        add(label[o], q, d);
                    }
                }
            } else if label[qd] != u32::MAX && lm(label[qd]) != lm(label[o]) {
                let d = dist[o] + env.edge_km[off + k] + dist[qd];
                if d <= cap_km {
                    add(label[o], label[qd], d);
                }
            }
        }
    }
    // Thin per landmass pair: shortest first, spaced ≥ 400 km apart.
    type Candidates = Vec<(f32, u32, u32)>;
    let mut by_pair: BTreeMap<(u32, u32), Candidates> = BTreeMap::new();
    for (&(a, b), &d) in &cand {
        let (la, lb) = (lm(a), lm(b));
        by_pair
            .entry((la.min(lb), la.max(lb)))
            .or_default()
            .push((d, a, b));
    }
    let r = env.radius_km as f32;
    let mut out = Vec::new();
    for v in by_pair.values_mut() {
        v.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
        let mut picked: Vec<(u32, u32)> = Vec::new();
        for &(d, a, b) in v.iter() {
            if picked.len() >= 6 {
                break;
            }
            let far = picked
                .iter()
                .all(|&(pa, _)| mesh.dist(pa as usize, a as usize) as f32 * r >= 400.0);
            if far {
                picked.push((a, b));
                out.push(HopLink {
                    src: a,
                    dst: b,
                    dist_km: d,
                });
                out.push(HopLink {
                    src: b,
                    dst: a,
                    dist_km: d,
                });
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
struct Shock {
    kind: DisturbanceKind,
    start: i64,
    end: i64,
    center: u32,
    radius_km: f32,
    severity: f32,
    /// (compact cell, falloff 0–1)
    cells: Vec<(u32, f32)>,
    recorded: bool,
}

fn schedule_shocks(env: &Env, key: Key, years: i64) -> Vec<Shock> {
    let k = key.derive("shocks");
    let mut out = Vec::new();
    let land: Vec<u32> = env
        .land_cells
        .iter()
        .copied()
        .filter(|&c| env.k0[c as usize] > 0.5)
        .collect();
    if land.is_empty() {
        return out;
    }
    let ncent = years / 100;
    for i in 0..ncent {
        let iu = i as u64;
        if k.unit(iu, 0, 0) >= 0.3 {
            continue;
        }
        let drought = k.unit(iu, 1, 0) < 0.6;
        let center = land[(k.unit(iu, 2, 0) * land.len() as f64) as usize];
        let radius_km =
            (600.0 + 1900.0 * k.unit(iu, 3, 0)) as f32 * (env.radius_km / 6371.0) as f32;
        let start = years - i * 100;
        let (kind, end, severity) = if drought {
            let dur = 100 * (1 + (k.unit(iu, 4, 0) * 4.0) as i64);
            (
                DisturbanceKind::Drought,
                start - dur,
                (0.4 + 0.4 * k.unit(iu, 5, 0)) as f32,
            )
        } else {
            let off = 10 * (k.unit(iu, 6, 0) * 9.0) as i64;
            (
                DisturbanceKind::Epidemic,
                start - off - 50,
                (0.3 + 0.4 * k.unit(iu, 5, 0)) as f32,
            )
        };
        let start = if drought { start } else { end + 50 };
        out.push(Shock {
            kind,
            start,
            end,
            center,
            radius_km,
            severity,
            cells: Vec::new(),
            recorded: false,
        });
    }
    out
}

fn shock_cells(world: &World, env: &Env, s: &Shock) -> Vec<(u32, f32)> {
    let pc = world.mesh.points[s.center as usize];
    let ang = f64::from(s.radius_km) / env.radius_km;
    let cos_r = math::cos(ang);
    let denom = 1.0 - cos_r;
    env.land_cells
        .iter()
        .enumerate()
        .filter_map(|(i, &c)| {
            let d = math::dot(pc, world.mesh.points[c as usize]);
            (d > cos_r).then_some((i as u32, (1.0 - (1.0 - d) / denom) as f32))
        })
        .collect()
}

/// Cells per block for skipping empty regions in the diffusion step.
const DIFF_BLOCK: usize = 512;

#[allow(clippy::too_many_arguments)]
pub fn run(
    world: &World,
    env: &Env,
    history: &dyn ClimateHistory,
    spawns: &[SpawnPoint],
    tier: PopulationDetail,
    key: Key,
    coarse: Option<&Coarse>,
    mut bands: Option<&mut BandSim>,
    start_kyr: f32,
    ctx: &Ctx,
) -> StageResult<SimRecord> {
    let mesh = &*world.mesh;
    let n = mesh.len();
    let years = (start_kyr * 1000.0).round() as i64;
    let dt: i64 = if tier == PopulationDetail::Low {
        100
    } else {
        10
    };
    let nsteps = years / dt;
    let land = &env.land_cells;
    let m = land.len();
    let mut cidx = vec![u32::MAX; n];
    for (i, &c) in land.iter().enumerate() {
        cidx[c as usize] = i as u32;
    }
    // Compact CSR of land-land edges with Laplacian weights (per year).
    let mut coff = Vec::with_capacity(m + 1);
    let mut cnbr: Vec<u32> = Vec::new();
    let mut ccoef: Vec<f32> = Vec::new();
    coff.push(0u32);
    for &c in land {
        let c = c as usize;
        let o = mesh.off[c] as usize;
        let deg_c = mesh.neighbors(c).len() as f32;
        for (k, &j) in mesh.neighbors(c).iter().enumerate() {
            let d = env.edge_d[o + k];
            let ci = cidx[j as usize];
            if d <= 0.0 || ci == u32::MAX {
                continue;
            }
            let deg_j = mesh.neighbors(j as usize).len() as f32;
            let dk = env.edge_km[o + k].max(1.0);
            cnbr.push(ci);
            ccoef.push(d * 4.0 / ((deg_c + deg_j) * 0.5 * dk * dk));
        }
        coff.push(cnbr.len() as u32);
    }
    // Sub-steps from the 99th-percentile row sum; the few outlier edges (short river/coast
    // links) are clamped so every row stays positivity-preserving (Σ c·dt·1.8 ≤ 0.95).
    let mut sums: Vec<f32> = (0..m)
        .map(|i| {
            ccoef[coff[i] as usize..coff[i + 1] as usize]
                .iter()
                .sum::<f32>()
        })
        .collect();
    sums.sort_by(f32::total_cmp);
    let p99 = sums.get(m * 99 / 100).copied().unwrap_or(0.0);
    let nsub = ((p99 * dt as f32 * 1.8 / 0.95).ceil() as i64).max(1);
    let dts = dt as f32 / nsub as f32;
    let max_deg = (0..m)
        .map(|i| coff[i + 1] - coff[i])
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let limit = 0.95 / (1.8 * dts * max_deg);
    for i in 0..m {
        let row = coff[i] as usize..coff[i + 1] as usize;
        let s: f32 = ccoef[row.clone()].iter().sum();
        if s * dts * 1.8 > 0.95 {
            // Clamp per edge (symmetric: the same value is used from both ends).
            for e in row {
                ccoef[e] = ccoef[e].min(limit);
            }
        }
    }
    // Clamping must be symmetric: apply the minimum of both directions.
    for i in 0..m {
        for e in coff[i] as usize..coff[i + 1] as usize {
            let j = cnbr[e] as usize;
            if let Some(back) =
                (coff[j] as usize..coff[j + 1] as usize).find(|&f| cnbr[f] as usize == i)
            {
                let v = ccoef[e].min(ccoef[back]);
                ccoef[e] = v;
                ccoef[back] = v;
            }
        }
    }
    let e_growth = math::exp(GROWTH_R * dt as f64) as f32;
    let decay = math::exp(-(dt as f64) / 40.0) as f32;

    // Agricultural (Neolithic) transition: regional centres scattered around
    // `FARM_ONSET_YEARS` BP, earlier on rich land; short runs farm in their second half.
    let fseed = key.derive("farming").0;
    let yf = years as f32;
    let onset = FARM_ONSET_YEARS.min(yf * 0.6);
    let farm_center: Vec<f32> = land
        .iter()
        .map(|&c| {
            let p = math::scale(mesh.points[c as usize], 1.5);
            let rich = (env.k0[c as usize] / super::capacity::K_MAX)
                .clamp(0.0, 1.0)
                .sqrt();
            let jitter = 2400.0 * noise::fbm(fseed, p, 3, 2.0, 0.5) as f32 + 1200.0 * (rich - 0.4);
            (onset + jitter * onset / FARM_ONSET_YEARS).clamp(onset * 0.3, (onset * 1.4).min(yf))
        })
        .collect();
    let farm_w = onset * 0.07;
    let area: Vec<f32> = land.iter().map(|&c| env.area_km2[c as usize]).collect();
    let k0: Vec<f32> = land.iter().map(|&c| env.k0[c as usize]).collect();
    let elev: Vec<f32> = land.iter().map(|&c| world.elevation[c as usize]).collect();

    let mut shocks = schedule_shocks(env, key, years);
    let cap = sea_cap_km(world.config.population.tech_mobility);
    let links: Vec<HopLink> = hop_links(world, env, cap)
        .into_iter()
        .filter(|l| cidx[l.src as usize] != u32::MAX && cidx[l.dst as usize] != u32::MAX)
        .collect();
    let tm = world.config.population.tech_mobility.clamp(0.0, 2.0);
    let hop_key = key.derive("hops");
    let mut reached = vec![false; env.landmass_cells.len()];

    let mut u = vec![0.0f32; m];
    let mut next = vec![0.0f32; m];
    let mut keff = vec![0.0f32; m];
    let mut land_now = vec![true; m];
    let mut farm = vec![0.0f32; m];
    let mut shock_mult = vec![1.0f32; m];
    let mut agglo = Agglomeration::new(env, land, key);
    let mut amult = vec![1.0f32; m];
    let mut inv_k = vec![0.0f32; m];
    // Edge stream for the diffusion kernel: (neighbour, Laplacian coefficient).
    let edges: Vec<(u32, f32)> = cnbr.iter().copied().zip(ccoef.iter().copied()).collect();
    // Per-cell terms gathered by the kernel, rebuilt every step: pressure, farming share,
    // clamped capacity and 1/K.
    let mut cell_terms: Vec<[f32; 4]> = Vec::with_capacity(m);
    // Other blocks of `DIFF_BLOCK` cells that each block exchanges people with (CSR).
    let blocks: Vec<Vec<u32>> = (0..m.div_ceil(DIFF_BLOCK))
        .into_par_iter()
        .map(|b| {
            let rows = b * DIFF_BLOCK..((b + 1) * DIFF_BLOCK).min(m);
            let mut v: Vec<u32> = cnbr[coff[rows.start] as usize..coff[rows.end] as usize]
                .iter()
                .map(|&j| j / DIFF_BLOCK as u32)
                .filter(|&o| o as usize != b)
                .collect();
            v.sort_unstable();
            v.dedup();
            v
        })
        .collect();
    let mut block_off = Vec::with_capacity(blocks.len() + 1);
    block_off.push(0u32);
    for v in &blocks {
        block_off.push(block_off.last().copied().unwrap_or(0) + v.len() as u32);
    }
    let block_nbr: Vec<u32> = blocks.concat();
    let mut block_nz: Vec<bool> = Vec::with_capacity(blocks.len());
    let mut peak = vec![0.0f32; m];
    let mut kmod_mean = 1.0f32;
    let mut sl_now = 0.0f32;
    let mut farm_mean = 0.0f32;

    let mut rec = SimRecord {
        years,
        ..Default::default()
    };
    // At most about 64 full-mesh snapshots (500-yr spacing up to 32 kyr, then stretched in
    // 500-yr multiples) so long runs do not grow memory linearly (audit M6).
    let snap_every: i64 = if years >= 5000 {
        500 * ((years + 64 * 500 - 1) / (64 * 500)).max(1)
    } else {
        ((years / 10 / 100) * 100).max(100)
    };
    let mut spawned = vec![false; spawns.len()];
    let mut unit_k_now: Vec<f32> = coarse.map_or_else(Vec::new, |c| vec![0.0; c.mesh.len()]);

    let refresh = |t: i64,
                   keff: &mut [f32],
                   land_now: &mut [bool],
                   farm: &mut [f32],
                   shock_mult: &[f32]|
     -> (f32, f32, f32) {
        let kyr = t as f32 / 1000.0;
        let sl = history.sea_level_m(kyr);
        let tf = t as f32;
        let vals: Vec<(f32, bool, f32, f32)> = (0..m)
            .into_par_iter()
            .map(|i| {
                let c = land[i] as usize;
                let km = history.k_modifier(c, kyr).max(0.0);
                let raw = math::smoothstep(
                    f64::from(farm_center[i] + 2.0 * farm_w),
                    f64::from(farm_center[i] - 2.0 * farm_w),
                    f64::from(tf),
                ) as f32;
                // Farming never recedes, and advances only in a near-present climate.
                let f = if km >= FARM_CLIMATE_MIN {
                    raw.max(farm[i])
                } else {
                    farm[i]
                };
                let ln = elev[i] >= sl;
                let k = if ln {
                    tech_capacity(k0[i], f, kyr) * km * shock_mult[i]
                } else {
                    0.0
                };
                (k, ln, f, km)
            })
            .collect();
        let mut kmsum = 0.0f64;
        let mut fsum = 0.0f64;
        let mut wsum = 0.0f64;
        for (i, v) in vals.into_iter().enumerate() {
            keff[i] = v.0;
            land_now[i] = v.1;
            farm[i] = v.2;
            let w = f64::from(k0[i] * area[i]);
            kmsum += f64::from(v.3) * w;
            fsum += f64::from(v.2) * w;
            wsum += w;
        }
        let wsum = wsum.max(1e-9);
        ((kmsum / wsum) as f32, sl, (fsum / wsum) as f32)
    };

    let mut t = years;
    for step in 0..=nsteps {
        // Environment refresh every century.
        if t % 100 == 0 {
            // Active droughts.
            shock_mult.iter_mut().for_each(|v| *v = 1.0);
            for s in shocks.iter_mut() {
                if s.kind == DisturbanceKind::Drought && t <= s.start && t > s.end {
                    if s.cells.is_empty() {
                        s.cells = shock_cells(world, env, s);
                    }
                    for &(i, f) in &s.cells {
                        shock_mult[i as usize] *= 1.0 - s.severity * f;
                    }
                }
            }
            let (km, sl, fm) = refresh(t, &mut keff, &mut land_now, &mut farm, &shock_mult);
            // Increasing returns: markets concentrate people on well-connected sites. Cores
            // change slowly, so the multipliers are refreshed every other century.
            if (t / 100) % 2 == 0 {
                agglo.multipliers(&u, &area, &farm, &land_now, &coff, &cnbr, &mut amult);
            }
            keff.par_iter_mut()
                .zip(inv_k.par_iter_mut())
                .zip(amult.par_iter())
                .for_each(|((k, ik), &a)| {
                    *k *= a;
                    *ik = 1.0 / k.max(0.01);
                });
            kmod_mean = km;
            sl_now = sl;
            farm_mean = fm;
            for i in 0..m {
                if !land_now[i] {
                    u[i] = 0.0;
                }
            }
            if let (Some(b), Some(co)) = (bands.as_deref_mut(), coarse) {
                unit_k_now.iter_mut().for_each(|v| *v = 0.0);
                for i in 0..m {
                    unit_k_now[co.of_fine[land[i] as usize] as usize] += keff[i] * area[i];
                }
                b.set_capacity(&unit_k_now);
            }
        }
        // Spawns.
        for (si, s) in spawns.iter().enumerate() {
            let st = (f64::from(s.start_kyr_bp) * 1000.0).round() as i64;
            if !spawned[si] && st >= t {
                spawned[si] = true;
                let ci = cidx[s.cell as usize];
                if ci != u32::MAX {
                    u[ci as usize] += s.initial_size / area[ci as usize];
                    let lmi = env.landmass[s.cell as usize];
                    if lmi != u32::MAX {
                        reached[lmi as usize] = true;
                    }
                }
            }
        }
        // Shocks starting now: epidemics strike, record disturbances that hit people.
        for s in shocks.iter_mut() {
            if s.recorded || s.start < t || s.start >= t + dt {
                continue;
            }
            if s.cells.is_empty() {
                s.cells = shock_cells(world, env, s);
            }
            let people: f64 = s
                .cells
                .iter()
                .map(|&(i, _)| f64::from(u[i as usize] * area[i as usize]))
                .sum();
            if s.kind == DisturbanceKind::Epidemic {
                for &(i, f) in &s.cells {
                    u[i as usize] *= 1.0 - s.severity * f;
                }
            }
            s.recorded = true;
            if people > 1000.0 {
                let c = latlon(world, s.center as usize);
                rec.disturbances.push(Disturbance {
                    kind: s.kind,
                    start_kyr_bp: s.start as f32 / 1000.0,
                    end_kyr_bp: s.end.max(0) as f32 / 1000.0,
                    center: Some(c),
                    radius_km: s.radius_km,
                    severity: s.severity,
                });
            }
        }
        // Recording at the state of time t.
        if t % SAMPLE_YEARS == 0 {
            record_sample(
                world, env, &mut rec, coarse, t, &u, &keff, &area, kmod_mean, sl_now, farm_mean,
            );
            for i in 0..m {
                if u[i] > peak[i] {
                    peak[i] = u[i];
                }
            }
            // Landmasses reached by diffusion (e.g. over exposed shelves).
            for i in 0..m {
                if u[i] > 0.0 {
                    let lmi = env.landmass[land[i] as usize];
                    if lmi != u32::MAX {
                        reached[lmi as usize] = true;
                    }
                }
            }
        }
        if t % snap_every == 0 {
            let mut q = vec![0u8; n];
            for i in 0..m {
                q[land[i] as usize] = quantize(u[i]);
            }
            rec.snapshots.push((t as f32 / 1000.0, q));
            if let Some(b) = bands.as_deref_mut() {
                b.snapshot(t);
            }
        }
        if step == nsteps {
            break;
        }

        // Pressure (u/K − 1) speeds up diffusion out of degraded cells.
        (0..m)
            .into_par_iter()
            .with_min_len(DIFF_BLOCK)
            .map(|i| {
                let p = if u[i] <= 0.0 {
                    0.0
                } else if keff[i] <= 1e-6 {
                    1.0
                } else {
                    (u[i] / keff[i] - 1.0).clamp(0.0, 1.0)
                };
                [p, farm[i], keff[i].max(0.01), inv_k[i]]
            })
            .collect_into_vec(&mut cell_terms);
        // Movement blends plain diffusion (foragers spreading down the density gradient)
        // with capacity-seeking migration once farming takes hold: the flux follows the
        // crowding u/K (ideal-free distribution), so dense cores in high-K places are not
        // smoothed away. Edge weights: plain diffusion share (1 − β) and capacity-seeking
        // share β × 0.9 × harmonic-mean K (β = 0.9 × mean farming), which keeps every row
        // within the stability bound used for `nsub`. They are evaluated per edge from the
        // gathered cell terms rather than streamed from per-edge arrays (memory-bound).
        //
        // Blocks where the density and every neighbour's density are zero stay exactly
        // +0.0 (all edges are skipped as `uj == ui`), so they are filled without reading
        // their edges: before people arrive most of the land is such empty blocks.
        for _ in 0..nsub {
            u.par_chunks(DIFF_BLOCK)
                .map(|c| c.iter().any(|&x| x != 0.0))
                .collect_into_vec(&mut block_nz);
            next.par_chunks_mut(DIFF_BLOCK)
                .enumerate()
                .for_each(|(b, out)| {
                    let live = block_nz[b]
                        || block_nbr[block_off[b] as usize..block_off[b + 1] as usize]
                            .iter()
                            .any(|&o| block_nz[o as usize]);
                    if !live {
                        out.fill(0.0);
                        return;
                    }
                    for (k, out) in out.iter_mut().enumerate() {
                        let i = b * DIFF_BLOCK + k;
                        if !land_now[i] {
                            *out = 0.0;
                            continue;
                        }
                        let ui = u[i];
                        let [pi, fi, ki, ik_i] = cell_terms[i];
                        let ri = ui * ik_i;
                        let mut acc = 0.0f32;
                        for &(j, cc) in &edges[coff[i] as usize..coff[i + 1] as usize] {
                            let j = j as usize;
                            if !land_now[j] {
                                continue;
                            }
                            let uj = u[j];
                            if uj == ui {
                                continue;
                            }
                            let [pj, fj, kj, ik_j] = cell_terms[j];
                            let mult = 1.0 + 0.8 * pi.max(pj);
                            let beta = 0.45 * (fi + fj);
                            let wplain = 1.0 - beta;
                            let wseek = beta * 1.8 * ki * kj / (ki + kj);
                            acc += cc * (wplain * mult * (uj - ui) + wseek * (uj * ik_j - ri));
                        }
                        *out = (ui + acc * dts).max(0.0);
                    }
                });
            std::mem::swap(&mut u, &mut next);
        }
        // Exact logistic reaction.
        u.par_iter_mut().enumerate().for_each(|(i, v)| {
            let k = keff[i];
            let x = *v;
            let y = if x <= 0.0 {
                0.0
            } else if k <= 1e-6 {
                x * decay
            } else {
                k * x * e_growth / (k + x * (e_growth - 1.0))
            };
            *v = if y < CUTOFF { 0.0 } else { y };
        });
        // Sea hops.
        if tm > 0.0 {
            for (li, l) in links.iter().enumerate() {
                let (s, d) = (cidx[l.src as usize] as usize, cidx[l.dst as usize] as usize);
                if !land_now[s] || !land_now[d] || keff[s] <= 0.0 || keff[d] < 0.05 {
                    continue;
                }
                if u[s] < 0.3 * keff[s] || u[d] > 0.01 {
                    continue;
                }
                let p =
                    tm * (dt as f64 / 100.0) * 0.5 * math::exp(-2.0 * f64::from(l.dist_km / cap));
                if hop_key.unit(step as u64, li as u64, 0) < p {
                    u[d] = u[d].max(300.0 / area[d]);
                    let lmi = env.landmass[l.dst as usize];
                    let first = lmi != u32::MAX && !reached[lmi as usize];
                    if lmi != u32::MAX {
                        reached[lmi as usize] = true;
                    }
                    rec.crossings.push(SeaCrossing {
                        kyr_bp: (t - dt) as f32 / 1000.0,
                        from_cell: l.src,
                        to_cell: l.dst,
                        from: latlon(world, l.src as usize),
                        to: latlon(world, l.dst as usize),
                        distance_km: l.dist_km,
                        first_landfall: first,
                    });
                    if let Some(b) = bands.as_deref_mut() {
                        b.sea_hop(l.src, l.dst, t - dt);
                    }
                }
            }
        }
        // Band agents: yearly steps in the final 2 kyr, decadal before.
        if let Some(b) = bands.as_deref_mut() {
            let yearly = t <= 2000;
            if yearly {
                for y in 0..dt {
                    b.step(t - y, 1.0, if y == dt - 1 { dt as f32 } else { 0.0 });
                }
            } else {
                b.step(t, dt as f32, dt as f32);
            }
        }
        t -= dt;
        if step % 20 == 0 {
            ctx.check()?;
            ctx.report(
                "population",
                0.05 + 0.65 * step as f64 / nsteps.max(1) as f64,
            );
        }
    }

    rec.disturbances.extend(history_disturbances(&rec.series));
    rec.disturbances.sort_by(|a, b| {
        b.start_kyr_bp
            .total_cmp(&a.start_kyr_bp)
            .then(a.kind.cmp(&b.kind))
    });
    rec.density = vec![0.0; n];
    rec.peak = vec![0.0; n];
    rec.k_final = vec![0.0; n];
    for i in 0..m {
        let c = land[i] as usize;
        rec.density[c] = u[i];
        rec.peak[c] = peak[i];
        rec.k_final[c] = keff[i];
    }
    Ok(rec)
}

#[allow(clippy::too_many_arguments)]
fn record_sample(
    world: &World,
    env: &Env,
    rec: &mut SimRecord,
    coarse: Option<&Coarse>,
    t: i64,
    u: &[f32],
    keff: &[f32],
    area: &[f32],
    kmod: f32,
    sl: f32,
    farm: f32,
) {
    let land = &env.land_cells;
    let mut pop = 0.0f64;
    let mut cap = 0.0f64;
    let mut settled = 0.0f64;
    let mut cen = [0.0f64; 3];
    for i in 0..u.len() {
        let p = f64::from(u[i] * area[i]);
        pop += p;
        cap += f64::from(keff[i] * area[i]);
        if u[i] >= 0.01 {
            settled += f64::from(area[i]);
        }
        let q = world.mesh.points[land[i] as usize];
        cen = math::add(cen, math::scale(q, p));
    }
    let centroid = if math::len(cen) > 1e-12 {
        let (la, lo) = math::to_lat_lon(math::normalize(cen));
        [la as f32, lo as f32]
    } else {
        [0.0, 0.0]
    };
    let s = &mut rec.series;
    s.kyr_bp.push(t as f32 / 1000.0);
    s.population.push(pop);
    s.capacity.push(cap);
    s.settled_km2.push(settled);
    s.centroid.push(centroid);
    s.k_modifier.push(kmod);
    s.sea_level_m.push(sl);
    s.farming.push(farm);
    if let Some(co) = coarse {
        let mut up = vec![0.0f32; co.mesh.len()];
        let mut uk = vec![0.0f32; co.mesh.len()];
        for i in 0..u.len() {
            let un = co.of_fine[land[i] as usize] as usize;
            up[un] += u[i] * area[i];
            uk[un] += keff[i] * area[i];
        }
        rec.unit_pop.push(up);
        rec.unit_k.push(uk);
    }
}

/// Global climate disturbances read off the history hook's sampled series.
fn history_disturbances(s: &Series) -> Vec<Disturbance> {
    let mut out = Vec::new();
    let n = s.kyr_bp.len();
    let w = 5; // 500-year windows
    let mut push = |kind: DisturbanceKind, a: usize, b: usize, sev: f32| {
        if let Some(last) = out.last_mut().filter(|d: &&mut Disturbance| {
            d.kind == kind && (d.end_kyr_bp - s.kyr_bp[a]).abs() < 0.51
        }) {
            last.end_kyr_bp = s.kyr_bp[b];
            last.severity = last.severity.max(sev);
        } else {
            out.push(Disturbance {
                kind,
                start_kyr_bp: s.kyr_bp[a],
                end_kyr_bp: s.kyr_bp[b],
                center: None,
                radius_km: 0.0,
                severity: sev,
            });
        }
    };
    if n > w {
        for a in (0..n - w).step_by(w) {
            let b = a + w;
            let dk = s.k_modifier[b] - s.k_modifier[a];
            if dk < -0.05 {
                push(DisturbanceKind::Cooling, a, b, -dk);
            } else if dk > 0.05 {
                push(DisturbanceKind::Warming, a, b, dk);
            }
        }
        for a in (0..n - w).step_by(w) {
            let b = a + w;
            let ds = s.sea_level_m[b] - s.sea_level_m[a];
            if ds > 8.0 {
                push(DisturbanceKind::SeaRise, a, b, ds);
            } else if ds < -8.0 {
                push(DisturbanceKind::SeaFall, a, b, -ds);
            }
        }
    }
    // Farming spread: from 15 % to 60 % mean development.
    let a = s.farming.iter().position(|&f| f >= 0.15);
    let b = s.farming.iter().position(|&f| f >= 0.6);
    if let (Some(a), Some(b)) = (a, b) {
        out.push(Disturbance {
            kind: DisturbanceKind::FarmingSpread,
            start_kyr_bp: s.kyr_bp[a],
            end_kyr_bp: s.kyr_bp[b],
            center: None,
            radius_km: 0.0,
            severity: 1.0,
        });
    }
    out
}
