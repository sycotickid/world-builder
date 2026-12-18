//! Wind-driven ocean circulation (SPEC §6.6.4) on the coarse grid: basins, a Stommel
//! barotropic streamfunction (`r∇²ψ + β∂ψ/∂x = curl τ/ρ₀`, ψ = 0 on coasts) giving gyres with
//! western intensification, Ekman drift, circumpolar currents through open channels,
//! Ekman-pumping upwelling, and the resulting SST anomalies fed back into the EBM.

use super::geom::Geo;
use crate::graph;
use crate::math::{self, Vec3};

const RHO_WATER: f64 = 1025.0;
const DRAG: f64 = 1.3e-3;
/// Depth over which gyre transport is spread for surface speed (m).
const SURFACE_DEPTH: f64 = 200.0;
/// Basins smaller than this many coarse cells get no gyre (lakes, inland seas).
const MIN_BASIN_CELLS: usize = 40;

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

pub fn simulate(inp: &OceanInput) -> OceanState {
    let geo = inp.geo;
    let mesh = geo.mesh;
    let n = geo.len();
    let r_m = inp.radius_m;
    let ocean = inp.ocean;

    // Basins; tiny ones are excluded from the gyre solve.
    let (comp, basins) = graph::components(mesh, |c| ocean[c]);
    let big: Vec<bool> = basins.iter().map(|b| b.len() >= MIN_BASIN_CELLS).collect();
    let in_big: Vec<bool> = (0..n)
        .map(|c| comp[c] != u32::MAX && big[comp[c] as usize])
        .collect();
    // Circumpolar channels: latitude rows that are ocean all the way around. They carry a
    // wind-driven zonal current instead of a gyre (no eastern boundary to close one).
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
    let row = |c: usize| ((geo.lat[c].to_degrees() + 90.0).round() as usize).min(180);
    let channel = |c: usize| {
        let k = row(c);
        open[k.saturating_sub(1)] || open[k] || open[(k + 1).min(180)]
    };
    let gyre: Vec<bool> = (0..n).map(|c| in_big[c] && !channel(c)).collect();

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

    // Currents: geostrophic gyre transport + Ekman drift + circumpolar flow.
    let current: Vec<Vec3> = (0..n)
        .map(|c| {
            if !ocean[c] {
                return [0.0; 3];
            }
            let g = geo.grad(&psi, c);
            let mut u = [-g[1] / r_m / SURFACE_DEPTH, g[0] / r_m / SURFACE_DEPTH];
            let lat = geo.lat[c].to_degrees();
            let turn = -lat.signum() * 30f64.to_radians() * (lat.abs() / 10.0).min(1.0);
            let d = rotate2([0.015 * wmean[c][0], 0.015 * wmean[c][1]], turn);
            u[0] += d[0];
            u[1] += d[1];
            if channel(c) && in_big[c] {
                let k = row(c);
                let tx = if zw[k] > 0.0 { zs[k] / zw[k] } else { 0.0 };
                u[0] += (tx / 0.1 * 0.25).clamp(-0.3, 0.6);
            }
            let s = math::sqrt(u[0] * u[0] + u[1] * u[1]);
            let k = if s > 2.5 { 2.5 / s } else { 1.0 };
            geo.to3(c, [u[0] * k, u[1] * k])
        })
        .collect();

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

    // SST anomalies: cold upwelling and advection of the mean temperature gradient.
    let mut sst: Vec<f64> = (0..n)
        .map(|c| {
            if !ocean[c] {
                return 0.0;
            }
            let up = -(3.5e5 * upwelling[c].max(0.0)).min(6.0);
            let g = geo.grad(inp.t_annual, c);
            let u = geo.to2(c, current[c]);
            let adv = -(u[0] * g[0] + u[1] * g[1]) / r_m * 12.0 * 86_400.0;
            (up + adv.clamp(-6.0, 6.0)).clamp(-8.0, 8.0)
        })
        .collect();
    geo.smooth(&mut sst, 2, Some(ocean));

    OceanState {
        current,
        sst_anomaly: sst,
        upwelling,
        psi,
        basins: basins.iter().filter(|b| b.len() >= MIN_BASIN_CELLS).count(),
        sor_iterations: iters,
    }
}
