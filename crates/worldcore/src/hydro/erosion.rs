//! Landscape evolution: FastScape implicit stream power (Braun & Willett 2013) with
//! uplift, hillslope diffusion, talus erosion, glacial carving and sediment deposition.

use rayon::prelude::*;

use super::flood;
use super::flow;
use super::water::Water;
use crate::progress::{Ctx, StageResult};
use crate::world::World;

/// Time step (Myr).
const DT_MYR: f64 = 0.1;
/// Simulated time at `erosion_strength = 1` (Myr). Landscape evolution runs once per
/// generation (the final hydrology pass only routes, SPEC §6.7.6), so this is the whole
/// Phase F erosion time: 4 Myr, what two 2 Myr passes used to give (relief targets: coast
/// 0–100 km mean 250–350 m, ≥ 2000 m ≤ 15 %, peaks 6–9 km).
const BASE_MYR: f64 = 4.0;
const MAX_MYR: f64 = 12.0;
/// Stream-power erodibility K (yr⁻¹, area in m², m = 0.5, n = 1).
const K_F: f64 = 4.0e-8;
/// Glaciated cells erode this much faster.
const GLACIAL_MULT: f64 = 3.0;
/// Annual mean temperature below which a cell is glaciated (°C).
const GLACIAL_T: f64 = -2.0;
/// Annual mean temperature (°C) around which glacier ice turns cold-based (frozen to
/// its bed) and stops scouring faster than rivers.
const COLD_BASED_T: f64 = -12.0;
/// Maximum fjord depth below sea level (m).
const FJORD_DEPTH: f64 = 300.0;
/// Hillslope diffusion, dimensionless per neighbour per Myr.
const KD_PER_MYR: f64 = 0.01;
/// Talus transfer fraction per step and critical slope (tan) at mesh scale.
const KT: f64 = 0.1;
const TALUS: f64 = 0.08;
/// Transport capacity coefficient: capacity (m³/step) = KCAP · A · S · dt(Myr).
const KCAP: f64 = 3.0e4;
/// Maximum deposition thickness per cell and step (m).
const MAX_DEP: f64 = 30.0;
/// Glacial valley widening rate per step.
const WG: f64 = 0.008;
/// Shelf depth: marine deposition happens on shelves shallower than this.
const SHELF: f64 = crate::consts::SHELF_BREAK_M;
/// River mouths shallower than this build subaerial deltas up to `DELTA_TOP`; deeper
/// shelf mouths only shoal (to half their depth), so wide shelves do not silt up into
/// new coastal land everywhere.
const DELTA_DEPTH: f64 = crate::consts::WAVE_BASE_M;
const DELTA_TOP: f64 = 2.0;
/// Epsilon for Priority-Flood filling (m).
const EPS: f64 = 1e-4;
const LAPSE: f64 = 0.0065;

/// Evolves `h` in place; returns sediment thickness (m).
pub(super) fn run(
    world: &World,
    h: &mut [f64],
    water: &Water,
    nd: &[f64],
    ctx: &Ctx,
) -> StageResult<Vec<f64>> {
    let mesh = &*world.mesh;
    let n = mesh.len();
    let mut sediment = vec![0.0f64; n];
    let strength = world.config.hydrology.erosion_strength.max(0.0);
    let total = (BASE_MYR * strength).min(MAX_MYR);
    let steps = (total / DT_MYR).round() as usize;
    if steps == 0 {
        return Ok(sediment);
    }
    let dt_yr = DT_MYR * 1e6;
    let area: Vec<f64> = (0..n).map(|c| world.cell_area_km2(c) * 1e6).collect();
    let weight: Vec<f64> = water
        .runoff_mm
        .iter()
        .map(|&r| (f64::from(r).max(0.0) + 50.0) / 700.0)
        .collect();
    let h_init = h.to_vec();
    let coastal0: Vec<bool> = (0..n)
        .map(|c| h[c] >= 0.0 && mesh.neighbors(c).iter().any(|&j| h[j as usize] < 0.0))
        .collect();
    let uplift: Vec<f64> = match world.geology.as_ref().filter(|g| g.uplift.len() == n) {
        Some(g) => g
            .uplift
            .iter()
            .map(|&u| f64::from(u).clamp(-500.0, 2000.0))
            .collect(),
        None => vec![0.0; n],
    };
    let valley_a = 6.0 * area.iter().sum::<f64>() / n as f64;

    // Per-step work runs in flood-order position space: `p` indexes `fl.order` (land
    // cells, downstream first), so the serial tree passes walk their inputs sequentially
    // and only touch the receiver's slot at random. Every value is computed with exactly
    // the same operations, in the same order, as the plain cell-space formulation.
    let mut pos = vec![u32::MAX; n];
    for step in 0..steps {
        let fl = flood::priority_flood(mesh, h, EPS);
        let hs: &[f64] = h;
        let (rcv, rdist) = flow::steepest_dist(mesh, nd, &fl.filled, |c| hs[c] < 0.0);
        let glacial: Vec<bool> = (0..n)
            .into_par_iter()
            .map(|c| {
                let t = f64::from(water.temp_ann[c]) - LAPSE * (h[c].max(0.0) - h_init[c].max(0.0));
                h[c] >= 0.0 && t < GLACIAL_T
            })
            .collect();
        let ord = &fl.order;
        let m = ord.len();
        for (p, &c) in ord.iter().enumerate() {
            pos[c as usize] = p as u32;
        }
        let pos_r: &[u32] = &pos;
        // Receiver slot: `SELF` (sink), `OUT` (a cell outside the order: sea), else its
        // position.
        const SELF: u32 = u32::MAX;
        const OUT: u32 = u32::MAX - 1;
        let rp: Vec<u32> = ord
            .par_iter()
            .map(|&c| {
                let r = rcv[c as usize];
                if r == c {
                    SELF
                } else if hs[r as usize] < 0.0 {
                    OUT
                } else {
                    pos_r[r as usize]
                }
            })
            .collect();
        // Receiver distance and cell area per position (gathered once, read sequentially).
        let dp: Vec<[f64; 2]> = ord
            .par_iter()
            .map(|&c| [rdist[c as usize], area[c as usize]])
            .collect();

        // Runoff-weighted drainage area (m²), upstream first.
        let mut a: Vec<f64> = (0..n)
            .into_par_iter()
            .map(|c| area[c] * weight[c])
            .collect();
        let mut ap: Vec<f64> = ord.par_iter().map(|&c| a[c as usize]).collect();
        for p in (0..m).rev() {
            let v = ap[p];
            match rp[p] {
                SELF => {}
                OUT => a[rcv[ord[p] as usize] as usize] += v,
                q => ap[q as usize] += v,
            }
        }
        {
            let ap = &ap;
            a.par_iter_mut().enumerate().for_each(|(c, v)| {
                if pos_r[c] != u32::MAX && hs[c] >= 0.0 {
                    *v = ap[pos_r[c] as usize];
                }
            });
        }

        // Implicit stream power, downstream first. Per-cell inputs first (parallel):
        // uplifted height, base-level floor and the implicit coefficient.
        struct Sp {
            h0: f64,
            f: f64,
            floor: f64,
        }
        let sp: Vec<Sp> = ord
            .par_iter()
            .enumerate()
            .map(|(p, &c)| {
                let c = c as usize;
                let h0 = h[c] + uplift[c] * DT_MYR;
                if rp[p] == SELF {
                    return Sp {
                        h0,
                        f: 0.0,
                        floor: 0.0,
                    };
                }
                let floor = if glacial[c] && coastal0[c] {
                    -FJORD_DEPTH
                } else {
                    0.0
                };
                let k = if glacial[c] {
                    // Warm-based ice near the snowline slides and scours (the glacial
                    // buzzsaw); far colder summit ice is frozen to its bed and protects the
                    // highest peaks.
                    let t =
                        f64::from(water.temp_ann[c]) - LAPSE * (h[c].max(0.0) - h_init[c].max(0.0));
                    let warm =
                        1.0 - crate::math::smoothstep(COLD_BASED_T + 3.0, COLD_BASED_T - 3.0, t);
                    K_F * (1.0 + (GLACIAL_MULT - 1.0) * warm)
                } else {
                    K_F
                };
                let f = k * dt_yr * ap[p].sqrt() / dp[p][0];
                Sp { h0, f, floor }
            })
            .collect();
        // Position-space state: [height, sediment flux, lowest donor height, pad].
        let mut st: Vec<[f64; 4]> = vec![[0.0, 0.0, f64::INFINITY, 0.0]; m];
        for p in 0..m {
            let s = &sp[p];
            let h0 = s.h0;
            let base_src = match rp[p] {
                SELF => {
                    st[p][0] = h0;
                    continue;
                }
                OUT => h[rcv[ord[p] as usize] as usize],
                q => st[q as usize][0],
            };
            let base = base_src.max(s.floor);
            st[p][0] = if h0 > base {
                (h0 + s.f * base) / (1.0 + s.f)
            } else {
                h0
            };
        }
        // Erosion volume and sediment stripping (parallel; `sediment` is updated in
        // position space and written back below).
        let mut sed_p: Vec<f64> = ord.par_iter().map(|&c| sediment[c as usize]).collect();
        let ero_p: Vec<f64> = sed_p
            .par_iter_mut()
            .zip(st.par_iter())
            .zip(sp.par_iter())
            .zip(dp.par_iter())
            .zip(rp.par_iter())
            .map(|((((sd, s), spv), d), &r)| {
                if r == SELF {
                    return 0.0;
                }
                let e = (spv.h0 - s[0]).max(0.0);
                *sd = (*sd - e).max(0.0);
                e * d[1]
            })
            .collect();
        drop(sp);

        // Sediment transport, upstream first: deposit where the slope falls below the
        // equilibrium slope for the incoming flux (fans, floodplains, pit filling).
        let mut ocean_in = vec![0.0f64; n];
        for p in (0..m).rev() {
            st[p][1] += ero_p[p];
            let q = match rp[p] {
                SELF => continue,
                OUT => {
                    ocean_in[rcv[ord[p] as usize] as usize] += st[p][1];
                    continue;
                }
                q => q as usize,
            };
            let hr = st[q][0];
            if hr < 0.0 {
                ocean_in[rcv[ord[p] as usize] as usize] += st[p][1];
                continue;
            }
            let [hc, mut qs, dmin, _] = st[p];
            let mut hc = hc;
            if qs > 0.0 {
                let s_eq = qs / (KCAP * ap[p] * DT_MYR);
                let target = (hr + s_eq * dp[p][0]).min(dmin - 0.01).min(hc + MAX_DEP);
                if target > hc {
                    let ar = dp[p][1];
                    let dep = qs.min((target - hc) * ar);
                    hc += dep / ar;
                    sed_p[p] += dep / ar;
                    qs -= dep;
                    st[p][0] = hc;
                    st[p][1] = qs;
                }
            }
            st[q][1] += qs;
            st[q][2] = st[q][2].min(hc);
        }
        drop(ero_p);
        // Back to cell space (sea cells keep their height).
        let mut hn = h.to_vec();
        {
            let (st, sed_p) = (&st, &sed_p);
            hn.par_iter_mut()
                .zip(sediment.par_iter_mut())
                .enumerate()
                .for_each(|(c, (hv, sd))| {
                    if hs[c] >= 0.0 {
                        let p = pos_r[c] as usize;
                        *hv = st[p][0];
                        *sd = sed_p[p];
                    }
                });
        }
        drop(st);
        drop(sed_p);

        // Marine deposition at river mouths: deltas on shallow shelves, fill elsewhere.
        for c in 0..n {
            let mut vol = ocean_in[c];
            if vol <= 0.0 {
                continue;
            }
            let top = if h_init[c] > -DELTA_DEPTH {
                DELTA_TOP
            } else if h_init[c] > -SHELF {
                h_init[c] * 0.5
            } else {
                -SHELF * 0.5
            };
            let room = ((top - hn[c]).max(0.0) * area[c]).min(MAX_DEP * area[c]);
            let dep = vol.min(room);
            hn[c] += dep / area[c];
            sediment[c] += dep / area[c];
            vol -= dep;
            if vol <= 0.0 {
                continue;
            }
            let shelf: Vec<usize> = mesh
                .neighbors(c)
                .iter()
                .map(|&j| j as usize)
                .filter(|&j| hn[j] < 0.0 && hn[j] > -SHELF)
                .collect();
            if shelf.is_empty() {
                continue;
            }
            let share = vol / shelf.len() as f64;
            for j in shelf {
                let room = ((-5.0 - hn[j]).max(0.0) * area[j]).min(MAX_DEP * area[j]);
                let dep = share.min(room);
                hn[j] += dep / area[j];
                sediment[j] += dep / area[j];
            }
        }

        // Hillslope diffusion, talus failure and glacial valley widening (land only,
        // pairwise-symmetric exchange so material is conserved).
        let kd = KD_PER_MYR * DT_MYR;
        let hn_ref = &hn;
        let new: Vec<f64> = (0..n)
            .into_par_iter()
            .map(|c| {
                let hc = hn_ref[c];
                if hc < 0.0 {
                    return hc;
                }
                let off = mesh.off[c] as usize;
                let mut d = 0.0;
                let mut widen = 0.0f64;
                for (k, &j) in mesh.neighbors(c).iter().enumerate() {
                    let j = j as usize;
                    let hj = hn_ref[j];
                    if hj < 0.0 {
                        continue;
                    }
                    let diff = hj - hc;
                    d += kd * diff;
                    let crit = TALUS * nd[off + k];
                    if diff > crit {
                        d += KT * (diff - crit);
                    } else if -diff > crit {
                        d -= KT * (-diff - crit);
                    }
                    if glacial[c] && glacial[j] && a[j] > valley_a && hj < hc {
                        widen = widen.max(WG * (hc - hj));
                    }
                }
                hc + d - widen
            })
            .collect();
        for c in 0..n {
            let mut v = new[c];
            if h[c] >= 0.0 && hn[c] >= 0.0 {
                let floor = if glacial[c] && coastal0[c] {
                    -FJORD_DEPTH
                } else {
                    0.0
                };
                v = v.max(floor);
            }
            h[c] = v;
        }
        ctx.check()?;
        ctx.report("hydrology", 0.05 + 0.75 * (step + 1) as f64 / steps as f64);
    }
    Ok(sediment)
}
