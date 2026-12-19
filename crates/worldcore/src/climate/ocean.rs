//! Wind-driven ocean circulation (SPEC §6.6.4) on the coarse grid: basins, a Stommel
//! barotropic streamfunction (`r∇²ψ + β∂ψ/∂x = curl τ/ρ₀`, ψ = 0 on coasts) giving gyres with
//! western intensification, Ekman drift, circumpolar currents through open channels,
//! Ekman-pumping upwelling, and the resulting SST anomalies fed back into the EBM.

use super::geom::Geo;
use crate::graph;
use crate::math::{self, Vec3, smoothstep};

const RHO_WATER: f64 = 1025.0;
const DRAG: f64 = 1.3e-3;
/// Depth over which gyre transport is spread for surface speed (m).
const SURFACE_DEPTH: f64 = 200.0;
/// Basins smaller than this many coarse cells get no gyre (lakes, inland seas).
const MIN_BASIN_CELLS: usize = 40;

/// Relaxation time (s) of a temperature anomaly carried by a current: the warm water of a
/// gyre reaches a few hundred metres down (≈ 300 m against ≈ 30 W m⁻² K⁻¹ of air–sea
/// exchange), so boundary currents keep their warmth for thousands of kilometres.
const SST_TAU: f64 = 400.0 * 86_400.0;
/// Share of the (shallow) Ekman drift in the heat-carrying flow.
const EKMAN_HEAT_SHARE: f64 = 0.3;
/// Poleward drift (m/s, 35–55° latitude) of the upper-ocean overturning in the heat-carrying
/// flow.
const MOC_SPEED: f64 = 0.02;
/// Cooling of the source water (K per m/s of Ekman upwelling) and its cap (K).
const UPWELL_K: f64 = 6.0e5;
const UPWELL_MAX: f64 = 9.0;
/// Largest SST anomaly (K).
const SST_MAX: f64 = 14.0;
/// Annual air temperature (°C) range over which warm anomalies stop reaching the surface.
const POLAR_CAP_T: (f64, f64) = (-6.0, 4.0);

/// Steady state of `u·∇T = (src − T)/τ` on the ocean cells by semi-Lagrangian Jacobi sweeps:
/// each cell looks one cell spacing upstream, `T = (src + a·T_up)/(1 + a)` with
/// `a = τ·|u|/h` (the number of cell crossings within one relaxation time).
fn advect_relax(geo: &Geo, ocean: &[bool], current: &[Vec3], src: &[f64], r_m: f64) -> Vec<f64> {
    let mesh = geo.mesh;
    let n = geo.len();
    let h = mesh.spacing;
    struct Up {
        tri: [u32; 3],
        w: [f64; 3],
        a: f64,
    }
    let mut hint = None;
    let up: Vec<Option<Up>> = (0..n)
        .map(|c| {
            if !ocean[c] {
                return None;
            }
            let u = current[c];
            let s = math::len(u);
            if s < 1e-4 {
                return None;
            }
            let p = mesh.points[c];
            let dep = math::normalize(math::sub(p, math::scale(u, h / s)));
            let (tri, w, t) = mesh.locate(dep, hint);
            hint = Some(t);
            // Upstream land carries no water: renormalise over the ocean vertices.
            let mut wo = [0.0; 3];
            let mut sw = 0.0;
            for k in 0..3 {
                if ocean[tri[k] as usize] {
                    wo[k] = w[k];
                    sw += w[k];
                }
            }
            if sw < 1e-9 {
                return None;
            }
            Some(Up {
                tri,
                w: [wo[0] / sw, wo[1] / sw, wo[2] / sw],
                a: SST_TAU * s / (h * r_m),
            })
        })
        .collect();
    let mut t = src.to_vec();
    let mut next = t.clone();
    for _ in 0..600 {
        let mut max_d: f64 = 0.0;
        for c in 0..n {
            if let Some(u) = &up[c] {
                let tu = u.w[0] * t[u.tri[0] as usize]
                    + u.w[1] * t[u.tri[1] as usize]
                    + u.w[2] * t[u.tri[2] as usize];
                let v = (src[c] + u.a * tu) / (1.0 + u.a);
                max_d = max_d.max((v - t[c]).abs());
                next[c] = v;
            }
        }
        std::mem::swap(&mut t, &mut next);
        if max_d < 1e-3 {
            break;
        }
    }
    t
}

pub struct OceanState {
    /// Surface current, 3D tangent vectors (m/s).
    pub current: Vec<Vec3>,
    /// Annual SST anomaly from currents and upwelling (K); 0 on land.
    pub sst_anomaly: Vec<f64>,
    /// Upwelling velocity (m/s, positive up).
    pub upwelling: Vec<f64>,
    /// Transport streamfunction (m³/s).
    pub psi: Vec<f64>,
    pub basins: usize,
    pub sor_iterations: usize,
}

pub struct OceanInput<'a> {
    pub geo: &'a Geo<'a>,
    pub ocean: &'a [bool],
    /// Monthly surface wind (east, north) m/s.
    pub wind: &'a [[[f64; 2]; 12]],
    /// Annual-mean sea-level temperature (°C).
    pub t_annual: &'a [f64],
    pub air_density: f64,
    pub omega: f64,
    pub radius_m: f64,
}

fn rotate2(v: [f64; 2], ang: f64) -> [f64; 2] {
    let (s, c) = (math::sin(ang), math::cos(ang));
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

/// Ocean cells in basins big enough for a gyre, and the latitude rows (1° steps from the
/// south pole) that are ocean all the way around: circumpolar channels, which carry a
/// wind-driven zonal current instead of a gyre (no eastern boundary to close one). Also
/// returns the number of big basins.
fn basins_and_channels(geo: &Geo, ocean: &[bool]) -> (Vec<bool>, [bool; 181], usize) {
    let mesh = geo.mesh;
    let n = geo.len();
    let (comp, basins) = graph::components(mesh, |c| ocean[c]);
    let big: Vec<bool> = basins.iter().map(|b| b.len() >= MIN_BASIN_CELLS).collect();
    let in_big: Vec<bool> = (0..n)
        .map(|c| comp[c] != u32::MAX && big[comp[c] as usize])
        .collect();
    let mut open = [false; 181];
    let mut hint = 0u32;
    for (k, o) in open.iter_mut().enumerate() {
        let lat = -90.0 + k as f64;
        if lat.abs() > 80.0 {
            continue;
        }
        let mut all = true;
        for i in 0..360 {
            let p = math::from_lat_lon(lat, -180.0 + i as f64 + 0.5);
            hint = mesh.nearest(p, Some(hint));
            if !in_big[hint as usize] {
                all = false;
                break;
            }
        }
        *o = all;
    }
    (in_big, open, big.iter().filter(|&&b| b).count())
}

/// Whether each hemisphere (north, south) carries a meridional overturning: a circumpolar
/// channel blocks it, because with no zonal boundary there is no geostrophic return flow
/// and the circumpolar current isolates the polar ocean (Drake Passage).
pub fn overturning(geo: &Geo, ocean: &[bool]) -> [bool; 2] {
    let (_, open, _) = basins_and_channels(geo, ocean);
    [
        !open[91..].iter().any(|&o| o),
        !open[..90].iter().any(|&o| o),
    ]
}

pub fn simulate(inp: &OceanInput) -> OceanState {
    let geo = inp.geo;
    let mesh = geo.mesh;
    let n = geo.len();
    let r_m = inp.radius_m;
    let ocean = inp.ocean;

    let (in_big, open, big_basins) = basins_and_channels(geo, ocean);
    let row = |c: usize| ((geo.lat[c].to_degrees() + 90.0).round() as usize).min(180);
    let channel = |c: usize| {
        let k = row(c);
        open[k.saturating_sub(1)] || open[k] || open[(k + 1).min(180)]
    };
    let gyre: Vec<bool> = (0..n).map(|c| in_big[c] && !channel(c)).collect();
    // A circumpolar channel blocks the meridional overturning of its hemisphere: with no
    // zonal boundary there is no geostrophic return flow, and the circumpolar current
    // isolates the polar ocean (Drake Passage).
    let moc_south = !open[..90].iter().any(|&o| o);
    let moc_north = !open[91..].iter().any(|&o| o);

    // Subpolar seas that open to the polar ocean (ocean poleward of 45° connected to 75°):
    // the overturning's warm limb continues through them to sink in the polar sea (Nordic
    // Seas); elsewhere it turns back in a closed subpolar gyre near 60°.
    let polar_link: Vec<bool> = {
        let hi = |c: usize| ocean[c] && geo.lat[c].to_degrees().abs() >= 45.0;
        let (pc, pb) = graph::components(mesh, hi);
        let reach: Vec<f64> = pb
            .iter()
            .map(|b| {
                b.iter()
                    .map(|&c| geo.lat[c as usize].to_degrees().abs())
                    .fold(0.0, f64::max)
            })
            .collect();
        (0..n)
            .map(|c| pc[c] != u32::MAX && reach[pc[c] as usize] >= 75.0)
            .collect()
    };
    // Annual-mean wind stress and wind.
    let mut tau = vec![[0.0; 2]; n];
    let mut wmean = vec![[0.0; 2]; n];
    for c in 0..n {
        for m in 0..12 {
            let u = inp.wind[c][m];
            let s = math::sqrt(u[0] * u[0] + u[1] * u[1]);
            for k in 0..2 {
                tau[c][k] += inp.air_density * DRAG * s * u[k] / 12.0;
                wmean[c][k] += u[k] / 12.0;
            }
        }
    }
    let tau3: Vec<Vec3> = (0..n).map(|c| geo.to3(c, tau[c])).collect();
    let forcing: Vec<f64> = (0..n)
        .map(|c| geo.curl(&tau3, c) / r_m / RHO_WATER)
        .collect();

    // Stommel solve by SOR, sweeping east→west (the direction information travels).
    let h_m = mesh.spacing * r_m;
    let beta0 = 2.0 * inp.omega / r_m;
    let fric = beta0 * (0.6 * h_m).max(40_000.0);
    let mut order: Vec<u32> = (0..n as u32).filter(|&c| gyre[c as usize]).collect();
    order.sort_by(|&a, &b| {
        geo.lon_deg[b as usize]
            .total_cmp(&geo.lon_deg[a as usize])
            .then(a.cmp(&b))
    });
    struct Row {
        c: u32,
        nb: Vec<(u32, f64)>,
        inv: f64,
        rhs: f64,
    }
    let rows: Vec<Row> = order
        .iter()
        .map(|&c| {
            let c = c as usize;
            let beta = beta0 * math::cos(geo.lat[c]);
            // Upwind (eastern) one-sided ∂ψ/∂x keeps every coefficient positive (M-matrix),
            // so Gauss–Seidel/SOR converges on any basin shape.
            let mut sxx = 0.0;
            for k in geo.slots(c) {
                let dx = mesh.dist(c, mesh.nbr[k] as usize) * math::dot(geo.dir[k], geo.east[c]);
                if dx > 0.0 {
                    sxx += dx * dx;
                }
            }
            let mut nb = Vec::new();
            let mut sum = 0.0;
            for k in geo.slots(c) {
                let dx = mesh.dist(c, mesh.nbr[k] as usize) * math::dot(geo.dir[k], geo.east[c]);
                let adv = if dx > 0.0 && sxx > 0.0 {
                    beta * dx / sxx / r_m
                } else {
                    0.0
                };
                let a = fric * geo.kw[k] / (mesh.area[c] * r_m * r_m) + adv;
                sum += a;
                let j = mesh.nbr[k];
                if gyre[j as usize] {
                    nb.push((j, a));
                }
            }
            Row {
                c: c as u32,
                nb,
                inv: if sum > 0.0 { 1.0 / sum } else { 0.0 },
                rhs: forcing[c],
            }
        })
        .collect();
    let mut psi = vec![0.0; n];
    let omega_sor = 1.2;
    let mut iters = 0;
    for it in 0..3000 {
        iters = it + 1;
        let mut max_d: f64 = 0.0;
        let mut max_p: f64 = 0.0;
        for row in &rows {
            let mut s = 0.0;
            for &(j, a) in &row.nb {
                s += a * psi[j as usize];
            }
            let new = (s - row.rhs) * row.inv;
            let c = row.c as usize;
            let d = omega_sor * (new - psi[c]);
            psi[c] += d;
            max_d = max_d.max(d.abs());
            max_p = max_p.max(psi[c].abs());
        }
        if !max_p.is_finite() || max_p > 1e12 {
            // Diverged (should not happen for an M-matrix): drop the gyres.
            psi.iter_mut().for_each(|p| *p = 0.0);
            break;
        }
        if max_d <= 2e-5 * max_p.max(1.0) {
            break;
        }
    }

    let mut zs = [0.0; 181];
    let mut zw = [0.0; 181];
    for c in 0..n {
        if ocean[c] {
            let k = (geo.lat[c].to_degrees() + 90.0).round() as usize;
            zs[k.min(180)] += tau[c][0] * mesh.area[c];
            zw[k.min(180)] += mesh.area[c];
        }
    }

    // Currents: geostrophic gyre transport + Ekman drift + circumpolar flow. The heat-carrying
    // flow weights the deep-reaching geostrophic and circumpolar parts fully and the shallow
    // Ekman drift by its share of the warm layer.
    let (current, heat_flow): (Vec<Vec3>, Vec<Vec3>) = (0..n)
        .map(|c| {
            if !ocean[c] {
                return ([0.0; 3], [0.0; 3]);
            }
            let g = geo.grad(&psi, c);
            let mut u = [-g[1] / r_m / SURFACE_DEPTH, g[0] / r_m / SURFACE_DEPTH];
            let lat = geo.lat[c].to_degrees();
            let turn = -lat.signum() * 30f64.to_radians() * (lat.abs() / 10.0).min(1.0);
            let d = rotate2([0.015 * wmean[c][0], 0.015 * wmean[c][1]], turn);
            if channel(c) && in_big[c] {
                let k = row(c);
                let tx = if zw[k] > 0.0 { zs[k] / zw[k] } else { 0.0 };
                u[0] += (tx / 0.1 * 0.25).clamp(-0.3, 0.6);
            }
            // Upper-ocean overturning: warm surface water drifts poleward to replace water
            // that sinks or is mixed down at high latitudes (strongest in midlatitudes).
            let la = lat.abs();
            let open_hemi = if lat >= 0.0 { moc_north } else { moc_south };
            let moc = if open_hemi && in_big[c] {
                lat.signum()
                    * MOC_SPEED
                    * smoothstep(15.0, 35.0, la)
                    * if polar_link[c] {
                        smoothstep(80.0, 65.0, la)
                    } else {
                        smoothstep(62.0, 45.0, la)
                    }
            } else {
                0.0
            };
            let heat = [
                u[0] + EKMAN_HEAT_SHARE * d[0],
                u[1] + EKMAN_HEAT_SHARE * d[1] + moc,
            ];
            u[0] += d[0];
            u[1] += d[1];
            let s = math::sqrt(u[0] * u[0] + u[1] * u[1]);
            let k = if s > 2.5 { 2.5 / s } else { 1.0 };
            let sh = math::sqrt(heat[0] * heat[0] + heat[1] * heat[1]);
            let kh = if sh > 2.5 { 2.5 / sh } else { 1.0 };
            (
                geo.to3(c, [u[0] * k, u[1] * k]),
                geo.to3(c, [heat[0] * kh, heat[1] * kh]),
            )
        })
        .unzip();

    // Ekman transport and pumping.
    let f_min = 2.0 * inp.omega * math::sin(4f64.to_radians());
    let ek: Vec<Vec3> = (0..n)
        .map(|c| {
            if !ocean[c] {
                return [0.0; 3];
            }
            let f = 2.0 * inp.omega * math::sin(geo.lat[c]);
            let fe = if f >= 0.0 {
                f.max(f_min)
            } else {
                f.min(-f_min)
            };
            geo.to3(
                c,
                [tau[c][1] / (RHO_WATER * fe), -tau[c][0] / (RHO_WATER * fe)],
            )
        })
        .collect();
    let upwelling: Vec<f64> = (0..n)
        .map(|c| if ocean[c] { geo.div(&ek, c) / r_m } else { 0.0 })
        .collect();

    // SST anomalies: the mixed layer is carried along the currents while it relaxes to the
    // local equilibrium, the annual air temperature or, where Ekman pumping brings it up,
    // cold thermocline water: `u·∇T = (T_src − T)/τ`. Western boundary currents carry warm
    // water poleward (Gulf Stream, North Atlantic Drift), eastern boundary currents carry
    // upwelled water equatorward (California, Canary, Peru, Benguela) and the equatorial
    // currents spread the cold tongue west.
    let src: Vec<f64> = (0..n)
        .map(|c| inp.t_annual[c] - (UPWELL_K * upwelling[c].max(0.0)).min(UPWELL_MAX))
        .collect();
    let sst = advect_relax(geo, ocean, &heat_flow, &src, r_m);
    let mut sst: Vec<f64> = (0..n)
        .map(|c| {
            if ocean[c] {
                let a = (sst[c] - inp.t_annual[c]).clamp(-SST_MAX, SST_MAX);
                // Warm water carried into a near-freezing polar sea sinks beneath its cold,
                // fresh surface layer (halocline) instead of melting the sea ice from above.
                // Judged at the temperature the inflow itself sets: water warm enough to
                // keep the sea open stays at the surface (Atlantic water in the Nordic Seas).
                if a > 0.0 {
                    a * smoothstep(POLAR_CAP_T.0, POLAR_CAP_T.1, inp.t_annual[c] + a)
                } else {
                    a
                }
            } else {
                0.0
            }
        })
        .collect();
    geo.smooth(&mut sst, 1, Some(ocean));

    OceanState {
        current,
        sst_anomaly: sst,
        upwelling,
        psi,
        basins: big_basins,
        sor_iterations: iters,
    }
}
