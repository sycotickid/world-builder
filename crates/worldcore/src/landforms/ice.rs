//! Glacial surface processes of the last glacial cycle (requires the recent epoch).
//!
//! 1. **Ice sheet reconstruction.** The LGM ice extent comes from the epoch stage. Its
//!    surface is a perfectly plastic profile over the bed (Nye; Benn & Hulton 2010),
//!    integrated inward from the margin with a Dijkstra-ordered eikonal solve, so the
//!    surface dips over troughs and ice converges into them.
//! 2. **Flow.** Balance flux: accumulation routed down the ice surface; the depth-averaged
//!    velocity is flux / (thickness × width). Thicker ice in troughs slides faster (basal
//!    drag ∝ thickness), and the bed slides only where the basal temperature (surface
//!    temperature plus geothermal warming through the ice) reaches the melting point.
//! 3. **Erosion** ∝ sliding velocity (Hallet 1979) × rock erodibility × time under ice,
//!    accumulated over the Quaternary cycles and saturating at a maximum trough depth.
//!    Fast, convergent, temperate ice overdeepens troughs: fjords where they reach the
//!    sea, lakes inland (resolved later by the depression pass).
//! 4. **Debris** eroded under the ice is carried along the ice flow to the margin. The
//!    margin position through time comes from the epoch's glacial-index history (a cell
//!    is ice covered while `g(t) ≥ ice_onset`), so deposition is ∝ how long the margin
//!    stood at a cell: terminal moraines at the maximum, recessional moraines at
//!    stillstands, and only deposits that no later advance overrode survive. Meltwater
//!    carries outwash downstream of the margin; on the then-exposed shelf the ridges and
//!    fans become islands and forelands where they outbuild today's sea level.
//! 5. **Proglacial lakes** ponded against the ice (priority-flood of bed + ice) drain
//!    catastrophically when the dam fails; the flood's stream power carves scablands along
//!    the downstream path.
//! 6. **Eskers** follow subglacial meltwater routed by the Shreve hydraulic potential and
//!    are left as low ridges where the ice retreated; **drumlins** form under fast,
//!    temperate ice on soft beds behind the margin.

use rayon::prelude::*;

use super::basins::priority_flood;
use super::{Sculpt, Trace, geo};
use crate::epoch::RecentEpoch;
use crate::hydro::NO_FLOW;
use crate::math;

/// Yield stress of the plastic ice profile (Pa) and ice density, gravity.
const TAU0: f64 = 60_000.0;
const RHO_I: f64 = 917.0;
const G: f64 = 9.81;
/// Maximum ice thickness (m).
const H_MAX: f64 = 4200.0;
/// Erosion law ė = K · u_b · (u_b / U_REF) (m/yr; l = 2, Herman et al. 2015, normalised
/// to Hallet's linear law at U_REF).
const K_G: f64 = 1.0e-4;
const U_REF: f64 = 100.0;
/// Mass-balance gradient (m/yr per m) and maximum ablation (m/yr).
const BETA: f64 = 0.006;
const ABL_MAX: f64 = 5.0;
/// Glacial cycles of the Quaternary that carved the troughs (the last cycle is simulated
/// in detail; earlier cycles repeat its erosion).
const CYCLES: f64 = 4.0;
/// Maximum glacial erosion depth (m): trough deepening saturates.
const E_MAX: f64 = 1100.0;
/// Share of the trough erosion that areal scouring removes off the ice streams.
const AREAL: f64 = 0.25;
/// Fractions of the delivered debris left as moraine and carried off as outwash.
const F_MORAINE: f64 = 0.4;
const F_OUTWASH: f64 = 0.4;
/// Moraine / outwash thickness caps (m).
const MORAINE_MAX: f32 = 220.0;
const OUTWASH_MAX: f32 = 70.0;
/// Megaflood: minimum lake volume (m³) and peak-discharge law Q = 75 · V(1e6 m³)^0.67
/// (Clague & Mathews 1973).
const FLOOD_MIN_V: f64 = 2.0e11;

pub(super) fn run(s: &mut Sculpt<'_>, t: &mut Trace) {
    let Some(ep) = s.w.epoch.as_ref() else { return };
    let n = s.n();
    if ep.ice_lgm.len() != n || ep.ice_onset.len() != n || ep.series.is_empty() {
        return;
    }
    let sl = ep.sea_level_min_m;
    let iced: Vec<bool> = (0..n)
        .map(|c| ep.ice_lgm[c] >= 0.5 && s.e0[c] >= sl)
        .collect();
    if !iced.iter().any(|&b| b) {
        return;
    }
    let sheet = reconstruct(s, ep, &iced);
    for c in 0..n {
        t.lgm_ice[c] = iced[c];
        t.ice_h[c] = sheet.h[c] as f32;
        t.u_b[c] = sheet.u_b[c] as f32;
    }
    erode(s, ep, &iced, &sheet, t);
    for c in (0..n).filter(|&c| s.e0[c] >= 0.0 && s.e[c] >= 0.0) {
        t.preglacial_bed[c] = s.e[c];
    }
    deposit(s, ep, &iced, &sheet, t);
    eskers_and_drumlins(s, ep, &iced, &sheet, t);
    megafloods(s, ep, &iced, t);
    for c in 0..n {
        let laid = t.moraine[c] + t.outwash[c];
        t.preglacial_bed[c] = t.preglacial_bed[c].min(s.e[c]);
        let left = s.e[c] - t.preglacial_bed[c];
        if t.flood[c] > 0.0 && left < laid {
            t.moraine[c] *= left / laid;
            t.outwash[c] *= left / laid;
        }
    }
}

/// Reconstructed LGM ice sheet.
struct Sheet {
    /// Ice thickness (m).
    h: Vec<f64>,
    /// Ice-flow receiver (`NO_FLOW` outside the ice); margin cells flow off the ice.
    rcv: Vec<u32>,
    /// Ice-stream (trough) cells.
    trough: Vec<bool>,
    /// Ice cells, highest surface first.
    order: Vec<u32>,
    /// Sliding velocity (m/yr).
    u_b: Vec<f64>,
    /// Glacial erosion rate during the last cycle (m/yr).
    rate: Vec<f64>,
    /// Years under ice during the last cycle.
    t_ice: Vec<f64>,
}

fn reconstruct(s: &Sculpt<'_>, ep: &RecentEpoch, iced: &[bool]) -> Sheet {
    let n = s.n();
    let mesh = s.mesh;
    let r_m = s.w.radius_km() * 1000.0;
    let bed: Vec<f64> = s.e0.iter().map(|&e| f64::from(e)).collect();
    let k_per_m = TAU0 / (RHO_I * G);
    // Plastic surface: s_c solves (s_c − s_j)(s_c − b_c) = k·dx from the margin inward.
    let mut surf: Vec<f64> = (0..n)
        .map(|c| if iced[c] { f64::INFINITY } else { bed[c] })
        .collect();
    let mut done = vec![false; n];
    let mut heap = std::collections::BinaryHeap::new();
    let half = 0.5 * mesh.spacing * r_m;
    for c in 0..n {
        if !iced[c] {
            continue;
        }
        let margin = mesh.neighbors(c).iter().any(|&j| !iced[j as usize]);
        if margin {
            // Half a cell of ice at the edge, thinner for partly glaciated cells.
            let frac = f64::from(ep.ice_lgm[c]).clamp(0.5, 1.0);
            surf[c] = bed[c] + frac * math::sqrt(2.0 * k_per_m * half);
            heap.push(Item {
                key: surf[c],
                cell: c as u32,
            });
        }
    }
    let mut order = Vec::new();
    while let Some(Item { key, cell }) = heap.pop() {
        let c = cell as usize;
        if done[c] || key > surf[c] + 1e-9 {
            continue;
        }
        done[c] = true;
        order.push(cell);
        for &j in mesh.neighbors(c) {
            let j = j as usize;
            if !iced[j] || done[j] {
                continue;
            }
            let k = k_per_m * mesh.dist(c, j) * r_m;
            let (sj, bc) = (surf[c], bed[j]);
            let x = 0.5 * ((sj + bc) + math::sqrt((sj - bc) * (sj - bc) + 4.0 * k));
            let x = x.min(bed[j] + H_MAX);

            if x < surf[j] {
                surf[j] = x;
                heap.push(Item {
                    key: x,
                    cell: j as u32,
                });
            }
        }
    }
    order.reverse();
    for c in 0..n {
        if !surf[c].is_finite() {
            surf[c] = bed[c];
        }
    }
    let h: Vec<f64> = (0..n)
        .map(|c| {
            if iced[c] {
                (surf[c] - bed[c]).max(0.0)
            } else {
                0.0
            }
        })
        .collect();

    // Flow: steepest descent of the ice surface; margin cells spill to the lowest
    // ice-free neighbour.
    let rcv: Vec<u32> = (0..n)
        .map(|c| {
            if !iced[c] {
                return NO_FLOW;
            }
            let mut best = NO_FLOW;
            let mut best_s = 0.0;
            for &j in mesh.neighbors(c) {
                let ju = j as usize;
                let sj = if iced[ju] {
                    surf[ju]
                } else {
                    bed[ju].max(-1e4)
                };
                let slope = (surf[c] - sj) / mesh.dist(c, ju);
                if slope > best_s || (slope == best_s && best != NO_FLOW && j < best) {
                    best_s = slope;
                    best = j;
                }
            }
            best
        })
        .collect();

    // Surface mass balance (m/yr ice): b = β·(s − ELA), at most a third of the
    // glacial-age precipitation, with the equilibrium-line altitude of each ice mass set
    // so that it is in balance (accumulation above the ELA, ablation towards the margin).
    let p_ann = |c: usize| {
        if ep.p_ann.len() == n {
            f64::from(ep.p_ann[c])
        } else {
            600.0
        }
    };
    let area: Vec<f64> = (0..n).map(|c| s.w.cell_area_km2(c) * 1e6).collect();
    let acc: Vec<f64> = (0..n)
        .map(|c| (0.33 * 0.75 * p_ann(c) / 1000.0).clamp(0.04, 1.2))
        .collect();
    let balance = |c: usize, ela: f64| (BETA * (surf[c] - ela)).clamp(-ABL_MAX, acc[c]);
    let (_, masses) = crate::graph::components(mesh, |c| iced[c]);
    let mut b = vec![0.0f64; n];
    for cells in &masses {
        let (mut lo, mut hi) = cells
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |m, &c| {
                (m.0.min(surf[c as usize]), m.1.max(surf[c as usize]))
            });
        hi += 1.0;
        lo -= 1.0;
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            let net: f64 = cells
                .iter()
                .map(|&c| balance(c as usize, mid) * area[c as usize])
                .sum();
            if net > 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let ela = 0.5 * (lo + hi);
        for &c in cells {
            b[c as usize] = balance(c as usize, ela);
        }
    }
    let mut q: Vec<f64> = (0..n).map(|c| b[c] * area[c]).collect();
    for &c in &order {
        let c = c as usize;
        q[c] = q[c].max(0.0);
        let r = rcv[c];
        if r != NO_FLOW && iced[r as usize] {
            q[r as usize] += q[c];
        }
    }
    let width = mesh.spacing * r_m;
    let g_lgm = ep
        .series
        .iter()
        .map(|x| x.glacial_index)
        .fold(0.0f32, f32::max);
    let u_b: Vec<f64> = (0..n)
        .map(|c| {
            if !iced[c] || h[c] < 1.0 {
                return 0.0;
            }
            let u = (q[c] / (h[c].max(80.0) * width)).min(3000.0);
            // Thick ice in troughs: basal drag ∝ H, so sliding concentrates in lows.
            let nb: Vec<f64> = mesh
                .neighbors(c)
                .iter()
                .filter(|&&j| iced[j as usize])
                .map(|&j| h[j as usize])
                .collect();
            let mean = (h[c] + nb.iter().sum::<f64>()) / (1 + nb.len()) as f64;
            let low = (h[c] / mean.max(50.0)).clamp(0.4, 2.2);
            // Basal temperature: LGM surface temperature plus warming through the ice.
            let t_now = f64::from(s.t_ann(c));
            let dts = ep.dt_scale.get(c).map_or(1.0, |&d| f64::from(d));
            let t_s = t_now - 6.0 * f64::from(g_lgm) * dts - 0.0065 * (surf[c] - bed[c].max(0.0));
            let t_b = t_s + 0.03 * h[c];
            let temperate = math::smoothstep(-6.0, 0.0, t_b);
            temperate * u * low * low
        })
        .collect();

    // Time under ice during the last cycle (kyr steps).
    let step_yr = 1000.0;
    let t_ice: Vec<f64> = (0..n)
        .map(|c| {
            if !iced[c] {
                return 0.0;
            }
            let o = ep.ice_onset[c];
            ep.series.iter().filter(|x| x.glacial_index >= o).count() as f64 * step_yr
        })
        .collect();
    let rate: Vec<f64> = (0..n)
        .map(|c| K_G * u_b[c] * (u_b[c] / U_REF).min(8.0) * f64::from(geo::erodibility(s, c)) / 0.5)
        .collect();
    // Ice streams: cells whose flux stands well above their neighbours' (convergent flow
    // in troughs). They carry the full trough erosion; the rest of the bed is scoured
    // areally.
    let trough: Vec<bool> = (0..n)
        .map(|c| {
            if !iced[c] || q[c] < 3.0 * 0.3 * area[c] {
                return false;
            }
            let mut nb: Vec<f64> = mesh
                .neighbors(c)
                .iter()
                .filter(|&&j| iced[j as usize])
                .map(|&j| q[j as usize])
                .collect();
            if nb.is_empty() {
                return false;
            }
            nb.sort_by(f64::total_cmp);
            q[c] >= 2.0 * nb[nb.len() / 2]
        })
        .collect();
    Sheet {
        h,
        rcv,
        trough,
        order,
        u_b,
        rate,
        t_ice,
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Item {
    key: f64,
    cell: u32,
}
impl Eq for Item {}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        o.key
            .total_cmp(&self.key)
            .then_with(|| o.cell.cmp(&self.cell))
    }
}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}

/// Still glaciated today: edits there would show through the ice.
fn ice_now(ep: &RecentEpoch, c: usize) -> bool {
    ep.ice[c] >= 0.5
}

/// Applies the multi-cycle glacial erosion. Cells carved below sea level become sea only
/// where they connect to the ocean (fjords); inland overdeepenings stay land for the
/// depression pass to fill with lakes.
fn erode(s: &mut Sculpt<'_>, ep: &RecentEpoch, iced: &[bool], sh: &Sheet, t: &mut Trace) {
    let n = s.n();
    let depth: Vec<f32> = (0..n)
        .map(|c| {
            if !iced[c] || ice_now(ep, c) || s.lake(c) != 0 {
                return 0.0;
            }
            let raw = sh.rate[c] * sh.t_ice[c] * CYCLES;
            let full = E_MAX * (1.0 - math::exp(-raw / E_MAX));
            (if sh.trough[c] { full } else { AREAL * full }) as f32
        })
        .collect();
    let target: Vec<f32> = (0..n).map(|c| s.e[c] - depth[c]).collect();
    // Sea reaches carved cells through other carved-below-sea-level cells.
    let below = |c: usize| sh.trough[c] && depth[c] > 0.0 && target[c] < 0.0;
    let mut sea = vec![false; n];
    let mut stack: Vec<usize> = (0..n)
        .filter(|&c| s.e[c] < 0.0)
        .flat_map(|c| {
            s.mesh
                .neighbors(c)
                .iter()
                .map(|&j| j as usize)
                .collect::<Vec<_>>()
        })
        .filter(|&j| s.e[j] >= 0.0 && below(j))
        .collect();
    while let Some(c) = stack.pop() {
        if sea[c] {
            continue;
        }
        sea[c] = true;
        for &j in s.mesh.neighbors(c) {
            let j = j as usize;
            if !sea[j] && s.e[j] >= 0.0 && below(j) {
                stack.push(j);
            }
        }
    }
    for c in 0..n {
        if depth[c] <= 0.0 {
            continue;
        }
        let before = s.e[c];
        if s.e[c] < 0.0 {
            // Shelf troughs (land at the lowstand).
            s.e[c] = target[c];
        } else if sea[c] {
            if !s.drown(c, target[c]) {
                s.lower(c, target[c]);
            }
        } else {
            s.lower(c, target[c]);
        }
        t.glacial_ero[c] = before - s.e[c];
    }
}

/// Moraines and outwash from the debris delivered to the margin through time.
fn deposit(s: &mut Sculpt<'_>, ep: &RecentEpoch, iced: &[bool], sh: &Sheet, t: &mut Trace) {
    let n = s.n();
    let mesh = s.mesh;
    // Debris flux (m³/yr) along the ice flow, from the last cycle's erosion rate.
    let mut flux: Vec<f64> = (0..n)
        .map(|c| sh.rate[c] * s.w.cell_area_km2(c) * 1e6)
        .collect();
    for &c in &sh.order {
        let c = c as usize;
        let r = sh.rcv[c];
        if r != NO_FLOW && iced[r as usize] {
            flux[r as usize] += flux[c];
        }
    }
    let g: Vec<f32> = ep.series.iter().map(|x| x.glacial_index).collect();
    let steps = g.len();
    // Highest glacial index reached after each step (towards the present).
    let mut after = vec![0.0f32; steps];
    let mut m = f32::NEG_INFINITY;
    for k in (0..steps).rev() {
        after[k] = m;
        m = m.max(g[k]);
    }
    let step_yr = 1000.0;
    let mut moraine_v = vec![0.0f64; n];
    let mut outwash_v = vec![0.0f64; n];
    for c in 0..n {
        if !iced[c] {
            continue;
        }
        let o = ep.ice_onset[c];
        // The margin stands at `c` while c is covered but a neighbour is not.
        let out = mesh
            .neighbors(c)
            .iter()
            .map(|&j| {
                let j = j as usize;
                if iced[j] {
                    ep.ice_onset[j]
                } else {
                    f32::INFINITY
                }
            })
            .fold(f32::NEG_INFINITY, f32::max);
        let mut dwell_keep = 0.0;
        let mut dwell = 0.0;
        for k in 0..steps {
            if g[k] >= o && g[k] < out {
                dwell += step_yr;
                if after[k] < out {
                    dwell_keep += step_yr;
                }
            }
        }
        moraine_v[c] = F_MORAINE * flux[c] * dwell_keep;
        outwash_v[c] = F_OUTWASH * flux[c] * dwell;
    }
    // Moraine ridges.
    for c in 0..n {
        if moraine_v[c] <= 0.0 || ice_now(ep, c) {
            continue;
        }
        let th = ((moraine_v[c] / (s.w.cell_area_km2(c) * 1e6)) as f32).min(MORAINE_MAX);
        if th < 1.0 {
            continue;
        }
        build(s, c, th);
        t.moraine[c] += th;
    }
    // Outwash: meltwater leaves the margin into the lowest ice-free neighbour and drops
    // its load downstream, most on gentle ground.
    let mut out_th = vec![0.0f32; n];
    for c in 0..n {
        let mut v = outwash_v[c];
        if v <= 0.0 {
            continue;
        }
        let o = ep.ice_onset[c];
        let Some(first) = mesh
            .neighbors(c)
            .iter()
            .map(|&j| j as usize)
            .filter(|&j| !iced[j] || ep.ice_onset[j] > o)
            .filter(|&j| s.e0[j] >= ep.sea_level_min_m)
            .min_by(|&a, &b| s.e0[a].total_cmp(&s.e0[b]).then(a.cmp(&b)))
        else {
            continue;
        };
        let mut cur = first;
        for _ in 0..8 {
            if iced[cur] && ep.ice_onset[cur] <= o || ice_now(ep, cur) || s.lake(cur) != 0 {
                break;
            }
            let area = s.w.cell_area_km2(cur) * 1e6;
            let next = if s.e[cur] >= 0.0 { s.rcv(cur) } else { None };
            let slope = next.map_or(0.0, |r| {
                f64::from((s.e0[cur] - s.e0[r]).max(0.0)) / (s.dist_km(cur, r) * 1000.0)
            });
            let frac = 0.55 - 0.35 * math::smoothstep(5e-4, 4e-3, slope);
            let dep = (v * frac).min((f64::from(OUTWASH_MAX - out_th[cur])).max(0.0) * area);
            out_th[cur] += (dep / area) as f32;
            v -= dep;
            match next {
                Some(r) if v > 0.0 => cur = r,
                _ => break,
            }
        }
    }
    for c in 0..n {
        if out_th[c] < 1.0 {
            continue;
        }
        if s.e[c] < 0.0 {
            // Meltwater fans spread out under water: they shoal the shelf but only the
            // moraine ridges themselves build land.
            let v = (s.e[c] + 0.5 * out_th[c]).min(-2.0).max(s.e[c]);
            t.outwash[c] += v - s.e[c];
            s.e[c] = v;
        } else {
            build(s, c, out_th[c]);
            t.outwash[c] += out_th[c];
        }
    }
}

/// Raises a cell by `th` metres of deposit (sea cells may emerge as new land).
fn build(s: &mut Sculpt<'_>, c: usize, th: f32) {
    if s.e[c] < 0.0 {
        if s.may_emerge(c) && s.e0[c] < 0.0 {
            s.e[c] += th;
            if s.e[c] >= 0.0 {
                s.e[c] = s.e[c].max(1.0);
            }
        } else {
            s.e[c] = (s.e[c] + th).min(-1.0);
        }
    } else {
        let v = s.e[c] + th;
        s.raise(c, v);
    }
}

/// Eskers along subglacial meltwater channels and drumlins under fast temperate ice.
fn eskers_and_drumlins(
    s: &mut Sculpt<'_>,
    ep: &RecentEpoch,
    iced: &[bool],
    sh: &Sheet,
    t: &mut Trace,
) {
    let n = s.n();
    let mesh = s.mesh;
    // Shreve potential (m of water): bed + 0.917 · ice thickness.
    let phi: Vec<f64> = (0..n)
        .map(|c| f64::from(s.e0[c]) + 0.917 * sh.h[c])
        .collect();
    let mut idx: Vec<u32> = (0..n as u32).filter(|&c| iced[c as usize]).collect();
    idx.sort_by(|&a, &b| phi[b as usize].total_cmp(&phi[a as usize]).then(a.cmp(&b)));
    // Meltwater: basal melt under sliding ice plus surface melt near the margin.
    let mut w: Vec<f64> = (0..n)
        .map(|c| {
            if !iced[c] {
                return 0.0;
            }
            let thin = 1.0 - math::smoothstep(300.0, 1500.0, sh.h[c]);
            let basal = if sh.u_b[c] > 1.0 { 0.01 } else { 0.0 };
            (basal + 0.5 * thin) * s.w.cell_area_km2(c)
        })
        .collect();
    let mut rcv = vec![NO_FLOW; n];
    for &c in &idx {
        let c = c as usize;
        let best = mesh
            .neighbors(c)
            .iter()
            .map(|&j| j as usize)
            .filter(|&j| phi[j] < phi[c])
            .min_by(|&a, &b| phi[a].total_cmp(&phi[b]).then(a.cmp(&b)));
        if let Some(r) = best {
            rcv[c] = r as u32;
            if iced[r] {
                w[r] += w[c];
            }
        }
    }
    let mean_area = s.w.cell_area_km2(0);
    let g_lgm = ep
        .series
        .iter()
        .map(|x| x.glacial_index)
        .fold(0.0f32, f32::max);
    for c in 0..n {
        if !iced[c] || ice_now(ep, c) || s.lake(c) != 0 || s.e[c] < 0.0 {
            continue;
        }
        // Deglaciated during the retreat, on low relief, off the present river network.
        let retreat = ep.ice_onset[c] > 0.15 * g_lgm;
        if !retreat || s.relief0[c] > 400.0 {
            continue;
        }
        let channel = w[c] > 25.0 * mean_area && sh.u_b[c] > 1.0 && s.order(c) == 0;
        if channel {
            let v = s.e[c] + 18.0 + 10.0 * (0.5 + 0.5 * s.noise(c, 61, 1.0) as f32);
            s.raise(c, v);
            t.esker[c] = true;
        }
        // Drumlins: fast sliding on soft beds within the outer zone of the sheet.
        let outer = ep.ice_onset[c] > 0.55 * g_lgm;
        let soft = geo::erodibility(s, c) >= 0.45;
        if outer && soft && !channel && s.order(c) == 0 && sh.u_b[c] > 40.0 && s.relief0[c] < 250.0
        {
            let v = s.e[c] + 6.0 + 8.0 * (0.5 + 0.5 * s.noise(c, 51, 2.0) as f32);
            s.raise(c, v);
            t.drumlin[c] = true;
        }
    }
}

/// Ice-dammed lakes and the megafloods released when their dams fail.
fn megafloods(s: &mut Sculpt<'_>, ep: &RecentEpoch, iced: &[bool], t: &mut Trace) {
    if s.hy.is_none() {
        return;
    }
    let n = s.n();
    let mesh = s.mesh;
    let g_lgm = ep
        .series
        .iter()
        .map(|x| x.glacial_index)
        .fold(0.0f32, f32::max);
    if g_lgm <= 0.0 {
        return;
    }
    // The ice-dammed and ice-free spill surfaces of each stage are independent: flood
    // them all in parallel, then pick lakes stage by stage as before.
    let e0: &[f32] = &s.e0;
    let stages: Vec<(f32, f32, Vec<f32>, Vec<f32>)> = [1.0f32, 0.8, 0.6, 0.4]
        .par_iter()
        .map(|&frac| {
            let g = frac * g_lgm;
            let sea = crate::epoch::LGM_SEA_LEVEL_M * g;
            let cover = |c: usize| iced[c] && ep.ice_onset[c] <= g;
            // Ice thickness from the distance behind the margin at that time.
            let surf: Vec<f32> = (0..n)
                .into_par_iter()
                .map(|c| {
                    if cover(c) {
                        let d_m = f64::from(g - ep.ice_onset[c]).max(0.0) * 3.0e6;
                        let hh = math::sqrt(2.0 * TAU0 / (RHO_I * G) * d_m).clamp(300.0, H_MAX);
                        e0[c] + hh as f32
                    } else {
                        e0[c]
                    }
                })
                .collect();
            let seed = |c: usize| (e0[c] < sea).then_some(sea);
            let (with_ice, no_ice) = rayon::join(
                || priority_flood(mesh, &surf, seed, 0.0).filled,
                || priority_flood(mesh, e0, seed, 0.0).filled,
            );
            (g, sea, with_ice, no_ice)
        })
        .collect();
    let mut used = vec![false; n];
    let mut lakes: Vec<(f64, Vec<u32>)> = Vec::new();
    for (g, sea, with_ice, no_ice) in stages {
        let cover = |c: usize| iced[c] && ep.ice_onset[c] <= g;
        let dam = |c: usize| {
            if cover(c) || s.e0[c] < sea {
                return 0.0;
            }
            with_ice[c] - with_ice[c].min(no_ice[c].max(s.e0[c]))
        };
        let (_, list) = crate::graph::components(mesh, |c| dam(c) > 5.0 && !used[c]);
        for cells in list {
            let v: f64 = cells
                .iter()
                .map(|&c| f64::from(dam(c as usize)) * s.w.cell_area_km2(c as usize) * 1e6)
                .sum();
            if v >= FLOOD_MIN_V {
                for &c in &cells {
                    used[c as usize] = true;
                }
                lakes.push((v, cells));
            }
        }
    }
    lakes.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1[0].cmp(&b.1[0])));
    for (v, cells) in lakes.into_iter().take(6) {
        // The flood leaves through the lake's present outlet: follow today's drainage
        // from the deepest point of the former lake.
        let start = *cells
            .iter()
            .filter(|&&c| s.e[c as usize] >= 0.0 && s.lake(c as usize) == 0)
            .min_by(|&&a, &&b| {
                s.e0[a as usize]
                    .total_cmp(&s.e0[b as usize])
                    .then(a.cmp(&b))
            })
            .unwrap_or(&cells[0]) as usize;
        let path = s.path_down(start, 40);
        if path.len() < 4 {
            continue;
        }
        let q_peak = 75.0 * math::pow(v / 1e6, 0.67);
        let mut along = 0.0;
        let mut cut = Vec::with_capacity(path.len());
        for (i, &c) in path.iter().enumerate() {
            if i > 0 {
                along += s.dist_km(path[i - 1], c);
            }
            let q = q_peak * math::exp(-along / 900.0);
            let next = path.get(i + 1).copied().or_else(|| s.rcv(c));
            let slope = next.map_or(2e-4, |r| {
                f64::from((s.e0[c] - s.e0[r]).max(0.0)) / (s.dist_km(c, r) * 1000.0)
            });
            // Unit stream power of the flood relative to a 1e6 m³/s, 1 m/km reference.
            let power = (q / 1.0e6) * (slope / 1.0e-3).clamp(0.2, 4.0);
            cut.push((140.0 * math::sqrt(power)).min(260.0) as f32);
        }
        let before: Vec<f32> = path.iter().map(|&c| s.e[c]).collect();
        let k = path.len();
        s.carve_path(&path, |i, e| {
            let ramp = math::smoothstep(0.0, 2.0, i as f64) as f32;
            e - cut[i.min(k - 1)] * ramp
        });
        let mut ero: Vec<f32> = Vec::new();
        for (i, &c) in path.iter().enumerate() {
            let d = before[i] - s.e[c];
            ero.push(d);
            t.flood[c] = t.flood[c].max(d);
        }
        // Anastomosing channels: bank cells below the flood stage are stripped too.
        for (i, &c) in path.iter().enumerate() {
            let stage = s.e[c] + 0.6 * cut[i];
            for &j in mesh.neighbors(c) {
                let j = j as usize;
                if path.contains(&j) || s.e[j] < 0.0 || s.lake(j) != 0 || s.e[j] > stage {
                    continue;
                }
                let nz = 0.5 + 0.5 * s.noise(j, 41, 1.6) as f32;
                let v = (s.e[j] - 0.5 * cut[i] * nz).max(s.e[c] + 8.0);
                let b = s.e[j];
                s.lower(j, v);
                t.flood[j] = t.flood[j].max(b - s.e[j]);
            }
        }
        t.flood_paths.push(path.iter().map(|&c| c as u32).collect());
    }
}
