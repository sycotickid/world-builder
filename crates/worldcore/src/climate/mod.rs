//! Climate (SPEC §6.5–6.6): solar geometry, atmosphere forcing, a 2D seasonal EBM, general
//! circulation, jets, wind-driven ocean currents and a moisture/precipitation model.
//!
//! Large-scale solvers (EBM, pressure, ocean) run on a coarse grid of ≤ [`geom::GRID_CELLS`]
//! cells; temperature, pressure gradient and currents are interpolated onto the world mesh,
//! where lapse-rate correction, topographic wind steering and moisture transport happen at
//! full resolution.

pub mod atmosphere;
pub mod circulation;
pub mod ebm;
pub mod geom;
pub mod jets;
pub mod moisture;
pub mod ocean;
pub mod quick;
pub mod solar;

#[cfg(test)]
mod tests;

use rayon::prelude::*;

pub use quick::{QuickClimate, quick_annual};
pub use solar::{solar_position, subsolar_point};

use crate::math::smoothstep;
use crate::progress::{Ctx, StageResult};
use crate::rng::Key;
use crate::world::World;
use atmosphere::Radiative;
use circulation::ITCZ_BINS;
use geom::{Geo, Grid};

/// Monthly climate fields per cell.
#[derive(Clone, Debug, Default)]
pub struct Climate {
    /// °C, 12 months.
    pub temp: Vec<[f32; 12]>,
    /// mm per month.
    pub precip: Vec<[f32; 12]>,
    /// Surface wind (east, north) m/s per month.
    pub wind: Vec<[[f32; 2]; 12]>,
    /// Ocean surface current (east, north) m/s, annual.
    pub current: Vec<[f32; 2]>,
    /// Daily-mean TOA insolation W/m² per month.
    pub insolation: Vec<[f32; 12]>,
    /// Jet stream polylines per month: (lat, lon) degrees with speed m/s.
    pub jets: Vec<Vec<Vec<[f32; 3]>>>,
    /// Effective global mean surface temperature (°C).
    pub global_mean_c: f32,
    /// Sea-level pressure anomaly (hPa) per month.
    pub pressure: Vec<[f32; 12]>,
    /// Annual SST anomaly from currents and upwelling (K, 0 on land).
    pub sst_anomaly: Vec<f32>,
    /// Ekman upwelling (m/day, positive up; 0 on land).
    pub upwelling: Vec<f32>,
    /// ITCZ latitude per month at longitudes −177.5, −172.5, … (5° bins).
    pub itcz: Vec<[f32; ITCZ_BINS]>,
    /// Meridional circulation cells per hemisphere.
    pub hadley_cells: u32,
    /// Poleward edge of the Hadley cell (degrees).
    pub hadley_edge_deg: f32,
    /// Ocean basins large enough to carry gyres.
    pub ocean_basins: u32,
}

impl Climate {
    pub fn annual_temp(&self, c: usize) -> f32 {
        self.temp[c].iter().sum::<f32>() / 12.0
    }
    pub fn annual_precip(&self, c: usize) -> f32 {
        self.precip[c].iter().sum()
    }
}

/// W/m² of EBM heating per K of SST anomaly.
const OCEAN_COUPLING: f64 = 3.0;
/// Seasonal-anomaly amplification over land: at the coast and deep inland (added).
const CONT_COAST: f64 = 0.9;
const CONT_INLAND: f64 = 1.1;
/// Seasonal range (K) at which the amplification is halved.
const CONT_RANGE_K: f64 = 15.0;

/// Amplifies one cell's seasonal anomaly by the continentality factor `g` (1 = unchanged).
/// Saturating: weak (ocean-damped) cycles are amplified most; a cycle the EBM already
/// resolves (large continent interiors) much less. The annual mean is unchanged.
fn amplify_seasons(m: [f64; 12], g: f64) -> [f64; 12] {
    let ann = m.iter().sum::<f64>() / 12.0;
    let range =
        m.iter().fold(f64::MIN, |a, &b| a.max(b)) - m.iter().fold(f64::MAX, |a, &b| a.min(b));
    let g = 1.0 + (g - 1.0) * CONT_RANGE_K / (CONT_RANGE_K + range);
    std::array::from_fn(|k| ann + (m[k] - ann) * g)
}

/// Circulation diagnosed from an EBM state on the coarse grid.
struct Circ {
    belts: circulation::Belts,
    itcz: circulation::Itcz,
    pressure: Vec<[f64; 12]>,
    /// Pressure gradient (Pa/m, 3D).
    pgrad: Vec<[[f64; 3]; 12]>,
    /// Coarse surface wind (east, north).
    wind: Vec<[[f64; 2]; 12]>,
    /// Coarse steering wind for moisture transport.
    twind: Vec<[[f64; 2]; 12]>,
}

struct Setup<'a> {
    world: &'a World,
    rad: Radiative,
    radius_m: f64,
    omega: f64,
    decl: [f64; 12],
    tilt: f64,
}

fn equator_pole_contrast(geo: &Geo, t: &[[f64; 12]]) -> f64 {
    let ann: Vec<f64> = t.iter().map(|m| m.iter().sum::<f64>() / 12.0).collect();
    let (mut se, mut we, mut sp, mut wp) = (0.0, 0.0, 0.0, 0.0);
    for c in 0..geo.len() {
        let la = geo.lat[c].to_degrees().abs();
        let a = geo.mesh.area[c];
        if la < 10.0 {
            se += ann[c] * a;
            we += a;
        } else if la > 70.0 {
            sp += ann[c] * a;
            wp += a;
        }
    }
    if we > 0.0 && wp > 0.0 {
        se / we - sp / wp
    } else {
        circulation::CONTRAST_EARTH
    }
}

fn diagnose(s: &Setup, geo: &Geo, t: &[[f64; 12]], land: &[f64]) -> Circ {
    let belts = circulation::belts(&s.world.config, equator_pole_contrast(geo, t));
    let itcz = circulation::itcz(geo, t, &belts);
    let pressure = circulation::pressure(geo, t, &belts, &itcz, &s.decl, s.tilt);
    let pgrad = circulation::pressure_gradient(geo, &pressure, s.radius_m);
    let wind = (0..geo.len())
        .map(|c| {
            std::array::from_fn(|m| {
                circulation::surface_wind(
                    geo.to2(c, pgrad[c][m]),
                    geo.lat[c],
                    land[c],
                    s.rad.air_density,
                    s.omega,
                    30.0,
                )
            })
        })
        .collect();
    let twind = (0..geo.len())
        .map(|c| {
            std::array::from_fn(|m| {
                circulation::transport_wind(
                    geo.to2(c, pgrad[c][m]),
                    geo.lat[c],
                    land[c],
                    s.rad.air_density,
                    s.omega,
                )
            })
        })
        .collect();
    Circ {
        belts,
        itcz,
        pressure,
        pgrad,
        wind,
        twind,
    }
}

fn annual(t: &[[f64; 12]]) -> Vec<f64> {
    t.iter().map(|m| m.iter().sum::<f64>() / 12.0).collect()
}

fn storm_field(geo: &Geo, jets: &[Vec<jets::Jet>]) -> Vec<[f64; 12]> {
    (0..geo.len())
        .into_par_iter()
        .map(|c| {
            let lat = geo.lat[c].to_degrees();
            std::array::from_fn(|m| jets::storm_factor(&jets[m], lat, geo.lon_deg[c]))
        })
        .collect()
}

/// Runs the full climate stage on a world.
pub fn simulate(world: &World, ctx: &Ctx) -> StageResult<Climate> {
    let cfg = &world.config;
    let key = Key::from_seed(&cfg.seed).derive("climate");
    let stage = "climate";
    ctx.report(stage, 0.0);
    ctx.check()?;
    let orbit = solar::Orbit::new(&cfg.planet);
    let s = Setup {
        world,
        rad: Radiative::new(cfg),
        radius_m: cfg.planet.radius_km() * 1000.0,
        omega: cfg.planet.omega(),
        decl: std::array::from_fn(|m| {
            orbit
                .state(solar::month_mid_day(m))
                .declination
                .to_degrees()
        }),
        tilt: cfg.planet.axial_tilt_deg,
    };
    let fine = &world.mesh;
    let nf = fine.len();
    let mut fgeo = Geo::new(fine);
    let grid = Grid::new(fine, key.derive("grid"));
    let cgeo_own;
    let cgeo: &Geo = if grid.is_identity() {
        &fgeo
    } else {
        cgeo_own = Geo::new(&grid.mesh);
        &cgeo_own
    };
    let nc = cgeo.len();
    let lapse = s.rad.lapse_rate;

    // Surface description.
    let land_f: Vec<f64> = (0..nf)
        .map(|c| if world.is_land(c) { 1.0 } else { 0.0 })
        .collect();
    let zpos_f: Vec<f64> = world
        .elevation
        .iter()
        .map(|&z| f64::from(z.max(0.0)))
        .collect();
    let land_c = grid.to_coarse(fine, &land_f);
    let zl_c = {
        let lz: Vec<f64> = (0..nf).map(|c| land_f[c] * zpos_f[c]).collect();
        let lz = grid.to_coarse(fine, &lz);
        (0..nc)
            .map(|c| {
                if land_c[c] > 1e-6 {
                    lz[c] / land_c[c]
                } else {
                    0.0
                }
            })
            .collect::<Vec<f64>>()
    };
    // Sub-grid continentality: the diffusive EBM smooths land–sea contrast below its
    // diffusion length (~3000 km), so the seasonal anomaly over land is amplified with
    // distance from the sea. The annual mean is unchanged. The circulation (thermal lows,
    // ITCZ) sees the same amplified seasons as the surface, so summer continents pull the
    // rain belt and the monsoon inland as far as their heating warrants.
    let continentality = {
        let r_km = s.radius_m / 1000.0;
        let max_d = 2500.0 / r_km;
        let d = crate::graph::distance_field(
            fine,
            (0..nf).filter(|&c| land_f[c] < 0.5),
            |_| true,
            max_d,
        );
        (0..nf)
            .map(|c| {
                if land_f[c] < 0.5 {
                    1.0
                } else {
                    let km = f64::from(d[c]).min(max_d) * r_km;
                    1.0 + CONT_COAST + CONT_INLAND * smoothstep(100.0, 2000.0, km)
                }
            })
            .collect::<Vec<f64>>()
    };
    let cont_c = grid.to_coarse(fine, &continentality);
    let zmean_c = grid.to_coarse(fine, &zpos_f);
    let table = solar::InsolationTable::new(&cfg.planet);
    let q_c: Vec<[f64; 12]> = cgeo
        .lat
        .iter()
        .map(|l| table.months(l.to_degrees()))
        .collect();
    let mut surf = ebm::Surface {
        land: land_c.clone(),
        zland: zl_c,
        arid: vec![0.0; nc],
        ocean_flux: vec![0.0; nc],
    };
    let ocean_c: Vec<bool> = land_c.iter().map(|&l| l < 0.5).collect();
    let hadley0 = circulation::belts(cfg, circulation::CONTRAST_EARTH).hadley_deg;
    let dk = ebm::edge_diffusivity(cgeo, s.rad.diffusivity, hadley0);
    ctx.report(stage, 0.05);
    ctx.check()?;

    let amplified = |t: &[[f64; 12]]| -> Vec<[f64; 12]> {
        t.iter()
            .zip(&cont_c)
            .map(|(&m, &g)| amplify_seasons(m, g))
            .collect()
    };

    // Pass 1: EBM → circulation → ocean → coarse moisture (for desert albedo).
    let st1 = ebm::Ebm {
        geo: cgeo,
        rad: &s.rad,
        q: &q_c,
        surf: &surf,
        dk: &dk,
    }
    .run(None, 12);
    ctx.report(stage, 0.25);
    ctx.check()?;
    let circ1 = diagnose(&s, cgeo, &amplified(&st1.monthly), &land_c);
    let ann1 = annual(&st1.monthly);
    let ocean_input = |t_annual: &'_ [f64], wind: &'_ [[[f64; 2]; 12]]| -> ocean::OceanState {
        ocean::simulate(&ocean::OceanInput {
            geo: cgeo,
            ocean: &ocean_c,
            wind,
            t_annual,
            air_density: s.rad.air_density,
            omega: s.omega,
            radius_m: s.radius_m,
        })
    };
    let oc1 = ocean_input(&ann1, &circ1.wind);
    ctx.report(stage, 0.35);
    ctx.check()?;
    let surf_t = |t: &[[f64; 12]], z: &[f64]| -> Vec<[f64; 12]> {
        (0..t.len())
            .map(|c| std::array::from_fn(|m| t[c][m] - lapse * z[c]))
            .collect()
    };
    {
        let jets1 = jets::jets(
            cgeo,
            &st1.monthly,
            &circ1.belts,
            &circ1.itcz,
            key,
            s.omega,
            &s.decl,
            s.tilt,
        );
        let storm = storm_field(cgeo, &jets1);
        let ts = surf_t(&st1.monthly, &zmean_c);
        let m1 = moisture::simulate(&moisture::MoistureInput {
            geo: cgeo,
            radius_m: s.radius_m,
            elev: &zmean_c,
            land: &land_c,
            t_surf: &ts,
            sst: &st1.monthly,
            wind: &circ1.wind,
            transport: &circ1.twind,
            itcz: &circ1.itcz,
            storm: &storm,
            steps: 24,
            div: None,
        });
        for c in 0..nc {
            let p: f64 = m1.precip[c].iter().sum();
            let t = ann1[c] - lapse * surf.zland[c];
            surf.arid[c] = (1.0 - smoothstep(150.0, 750.0, p)) * smoothstep(3.0, 15.0, t);
        }
    }
    // Ocean heat-transport anomalies, energy-neutral over the ocean.
    let set_flux = |surf: &mut ebm::Surface, sst: &[f64]| {
        let (mut sm, mut sw) = (0.0, 0.0);
        for c in 0..nc {
            let w = (1.0 - land_c[c]) * cgeo.mesh.area[c];
            sm += OCEAN_COUPLING * sst[c] * w;
            sw += w;
        }
        let mean = if sw > 0.0 { sm / sw } else { 0.0 };
        for c in 0..nc {
            surf.ocean_flux[c] = (1.0 - land_c[c]) * (OCEAN_COUPLING * sst[c] - mean);
        }
    };
    set_flux(&mut surf, &oc1.sst_anomaly);
    ctx.report(stage, 0.45);
    ctx.check()?;

    // Pass 2: coupled EBM → circulation → ocean.
    let st2 = ebm::Ebm {
        geo: cgeo,
        rad: &s.rad,
        q: &q_c,
        surf: &surf,
        dk: &dk,
    }
    .run(Some(&st1.end), 8);
    let circ2 = diagnose(&s, cgeo, &amplified(&st2.monthly), &land_c);
    let ann2 = annual(&st2.monthly);
    let oc2 = ocean_input(&ann2, &circ2.wind);
    let jets2 = jets::jets(
        cgeo,
        &st2.monthly,
        &circ2.belts,
        &circ2.itcz,
        key,
        s.omega,
        &s.decl,
        s.tilt,
    );
    ctx.report(stage, 0.6);
    ctx.check()?;

    // Fine-resolution fields.
    let t_sl: Vec<[f64; 12]> = {
        let cols: Vec<Vec<f64>> = (0..12)
            .map(|m| {
                let col: Vec<f64> = st2.monthly.iter().map(|v| v[m]).collect();
                grid.to_fine(&col)
            })
            .collect();
        (0..nf)
            .map(|c| std::array::from_fn(|m| cols[m][c]))
            .collect()
    };
    // Consumes the raw field so only one fine monthly copy is alive.
    let t_sl: Vec<[f64; 12]> = t_sl
        .into_iter()
        .zip(&continentality)
        .map(|(m, &g)| amplify_seasons(m, g))
        .collect();
    drop(continentality);
    let t_surf = surf_t(&t_sl, &zpos_f);
    // Only the f32 output is kept (the same rounding the output conversion applies).
    let pres_f: Vec<[f32; 12]> = {
        let cols: Vec<Vec<f64>> = (0..12)
            .map(|m| {
                let col: Vec<f64> = circ2.pressure.iter().map(|v| v[m]).collect();
                grid.to_fine(&col)
            })
            .collect();
        (0..nf)
            .map(|c| std::array::from_fn(|m| cols[m][c] as f32))
            .collect()
    };
    let gz_f: Vec<[f64; 2]> = (0..nf)
        .into_par_iter()
        .map(|c| {
            let g = fgeo.grad(&zpos_f, c);
            [g[0] / s.radius_m, g[1] / s.radius_m]
        })
        .collect();
    let pg_cols: Vec<Vec<[f64; 3]>> = (0..12)
        .map(|m| {
            let col: Vec<[f64; 3]> = circ2.pgrad.iter().map(|v| v[m]).collect();
            grid.to_fine3(&col)
        })
        .collect();
    let wind_f: Vec<[[f64; 2]; 12]> = (0..nf)
        .into_par_iter()
        .map(|c| {
            std::array::from_fn(|m| {
                let u = circulation::surface_wind(
                    fgeo.to2(c, pg_cols[m][c]),
                    fgeo.lat[c],
                    land_f[c],
                    s.rad.air_density,
                    s.omega,
                    30.0,
                );
                circulation::deflect(u, gz_f[c])
            })
        })
        .collect();
    let twind_f: Vec<[[f64; 2]; 12]> = (0..nf)
        .into_par_iter()
        .map(|c| {
            std::array::from_fn(|m| {
                let u = circulation::transport_wind(
                    fgeo.to2(c, pg_cols[m][c]),
                    fgeo.lat[c],
                    land_f[c],
                    s.rad.air_density,
                    s.omega,
                );
                circulation::deflect(u, gz_f[c])
            })
        })
        .collect();
    drop(pg_cols);
    drop(gz_f);
    let storm_f = storm_field(&fgeo, &jets2);
    // Large-scale convergence from the coarse wind (smooth), and smoothed relief for lift.
    let div_f: Vec<[f64; 12]> = {
        let cols: Vec<Vec<f64>> = (0..12)
            .map(|m| {
                let u3: Vec<[f64; 3]> = (0..nc).map(|c| cgeo.to3(c, circ2.wind[c][m])).collect();
                let d: Vec<f64> = (0..nc).map(|c| cgeo.div(&u3, c) / s.radius_m).collect();
                grid.to_fine(&d)
            })
            .collect();
        (0..nf)
            .map(|c| std::array::from_fn(|m| cols[m][c]))
            .collect()
    };
    let mut zsmooth = zpos_f.clone();
    fgeo.smooth(&mut zsmooth, 3, None);
    // The fine moisture model takes `div_f`, so it needs no diffusion stencils.
    fgeo.release_stencils();
    ctx.report(stage, 0.7);
    ctx.check()?;
    let mo = moisture::simulate(&moisture::MoistureInput {
        geo: &fgeo,
        radius_m: s.radius_m,
        elev: &zsmooth,
        land: &land_f,
        t_surf: &t_surf,
        sst: &t_sl,
        wind: &wind_f,
        transport: &twind_f,
        itcz: &circ2.itcz,
        storm: &storm_f,
        steps: 36,
        div: Some(&div_f),
    });
    drop((t_sl, twind_f, storm_f, div_f, zsmooth));
    ctx.report(stage, 0.95);
    ctx.check()?;

    let cur_f = grid.to_fine3(&oc2.current);
    let sst_f = grid.to_fine(&oc2.sst_anomaly);
    let up_f = grid.to_fine(&oc2.upwelling);
    let annual_surf: Vec<f64> = t_surf
        .iter()
        .map(|m| m.iter().sum::<f64>() / 12.0)
        .collect();
    let global_mean = fgeo.mean(&annual_surf);
    let insolation: Vec<[f32; 12]> = fgeo
        .lat
        .iter()
        .map(|l| {
            let q = table.months(l.to_degrees());
            std::array::from_fn(|m| q[m] as f32)
        })
        .collect();
    let to32 = |v: &[[f64; 12]]| -> Vec<[f32; 12]> {
        v.iter()
            .map(|a| std::array::from_fn(|m| a[m] as f32))
            .collect()
    };
    let climate = Climate {
        temp: to32(&t_surf),
        precip: to32(&mo.precip),
        wind: wind_f
            .iter()
            .map(|a| std::array::from_fn(|m| [a[m][0] as f32, a[m][1] as f32]))
            .collect(),
        current: (0..nf)
            .map(|c| {
                if land_f[c] > 0.5 {
                    [0.0, 0.0]
                } else {
                    let u = fgeo.to2(c, cur_f[c]);
                    [u[0] as f32, u[1] as f32]
                }
            })
            .collect(),
        insolation,
        jets: jets2
            .iter()
            .map(|js| js.iter().map(|j| j.polyline()).collect())
            .collect(),
        global_mean_c: global_mean as f32,
        pressure: pres_f,
        sst_anomaly: (0..nf)
            .map(|c| {
                if land_f[c] > 0.5 {
                    0.0
                } else {
                    sst_f[c] as f32
                }
            })
            .collect(),
        upwelling: (0..nf)
            .map(|c| {
                if land_f[c] > 0.5 {
                    0.0
                } else {
                    (up_f[c] * 86_400.0) as f32
                }
            })
            .collect(),
        itcz: circ2
            .itcz
            .lat
            .iter()
            .map(|r| std::array::from_fn(|b| r[b] as f32))
            .collect(),
        hadley_cells: circ2.belts.cells as u32,
        hadley_edge_deg: circ2.belts.hadley_deg as f32,
        ocean_basins: oc2.basins as u32,
    };
    ctx.report(stage, 1.0);
    Ok(climate)
}
