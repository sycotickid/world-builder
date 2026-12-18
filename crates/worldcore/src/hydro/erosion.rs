//! Landscape evolution: FastScape implicit stream power (Braun & Willett 2013) with
//! uplift, hillslope diffusion, talus erosion, glacial carving and sediment deposition.

use rayon::prelude::*;

use super::flood;
use super::flow;
use super::water::Water;
use crate::mesh::SphereMesh;
use crate::progress::{Ctx, StageResult};
use crate::world::World;

/// Time step (Myr).
const DT_MYR: f64 = 0.1;
/// Simulated time at `erosion_strength = 1` (Myr).
const BASE_MYR: f64 = 2.0;
const MAX_MYR: f64 = 6.0;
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
const SHELF: f64 = 300.0;
/// River mouths shallower than this build subaerial deltas up to `DELTA_TOP`; deeper
/// shelf mouths only shoal (to half their depth), so wide shelves do not silt up into
/// new coastal land everywhere.
const DELTA_DEPTH: f64 = 80.0;
const DELTA_TOP: f64 = 2.0;
/// Epsilon for Priority-Flood filling (m).
const EPS: f64 = 1e-4;
const LAPSE: f64 = 0.0065;

/// Distance (m) between neighbouring cells `c` and `r`.
fn ndist(mesh: &SphereMesh, nd: &[f64], c: usize, r: usize) -> f64 {
    let off = mesh.off[c] as usize;
    let k = mesh
        .neighbors(c)
        .iter()
        .position(|&j| j as usize == r)
        .expect("receiver is a neighbour");
    nd[off + k]
}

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

    for step in 0..steps {
        let fl = flood::priority_flood(mesh, h, EPS);
        let hs: &[f64] = h;
        let rcv = flow::steepest(mesh, nd, &fl.filled, |c| hs[c] < 0.0);
        let glacial: Vec<bool> = (0..n)
            .map(|c| {
                let t = f64::from(water.temp_ann[c]) - LAPSE * (h[c].max(0.0) - h_init[c].max(0.0));
                h[c] >= 0.0 && t < GLACIAL_T
            })
            .collect();

        // Runoff-weighted drainage area (m²), upstream first.
        let mut a: Vec<f64> = (0..n).map(|c| area[c] * weight[c]).collect();
        for &c in fl.order.iter().rev() {
            let (c, r) = (c as usize, rcv[c as usize] as usize);
            if r != c {
                a[r] += a[c];
            }
        }

        // Implicit stream power, downstream first.
        let mut hn = h.to_vec();
        let mut ero = vec![0.0f64; n];
        for &c in &fl.order {
            let c = c as usize;
            let r = rcv[c] as usize;
            let h0 = h[c] + uplift[c] * DT_MYR;
            if r == c {
                hn[c] = h0;
                continue;
            }
            let floor = if glacial[c] && coastal0[c] {
                -FJORD_DEPTH
            } else {
                0.0
            };
            let base = hn[r].max(floor);
            let k = if glacial[c] {
                // Warm-based ice near the snowline slides and scours (the glacial
                // buzzsaw); far colder summit ice is frozen to its bed and protects the
                // highest peaks.
                let t = f64::from(water.temp_ann[c]) - LAPSE * (h[c].max(0.0) - h_init[c].max(0.0));
                let warm = 1.0 - crate::math::smoothstep(COLD_BASED_T + 3.0, COLD_BASED_T - 3.0, t);
                K_F * (1.0 + (GLACIAL_MULT - 1.0) * warm)
            } else {
                K_F
            };
            let f = k * dt_yr * a[c].sqrt() / ndist(mesh, nd, c, r);
            let new = if h0 > base {
                (h0 + f * base) / (1.0 + f)
            } else {
                h0
            };
            hn[c] = new;
            let e = (h0 - new).max(0.0);
            ero[c] = e * area[c];
            sediment[c] = (sediment[c] - e).max(0.0);
        }

        // Sediment transport, upstream first: deposit where the slope falls below the
        // equilibrium slope for the incoming flux (fans, floodplains, pit filling).
        let mut qs = vec![0.0f64; n];
        let mut donor_min = vec![f64::INFINITY; n];
        let mut ocean_in = vec![0.0f64; n];
        for &c in fl.order.iter().rev() {
            let c = c as usize;
            let r = rcv[c] as usize;
            qs[c] += ero[c];
            if r == c {
                continue;
            }
            if hn[r] < 0.0 {
                ocean_in[r] += qs[c];
                continue;
            }
            if qs[c] > 0.0 {
                let s_eq = qs[c] / (KCAP * a[c] * DT_MYR);
                let target = (hn[r] + s_eq * ndist(mesh, nd, c, r))
                    .min(donor_min[c] - 0.01)
                    .min(hn[c] + MAX_DEP);
                if target > hn[c] {
                    let dep = qs[c].min((target - hn[c]) * area[c]);
                    hn[c] += dep / area[c];
                    sediment[c] += dep / area[c];
                    qs[c] -= dep;
                }
            }
            qs[r] += qs[c];
            donor_min[r] = donor_min[r].min(hn[c]);
        }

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
