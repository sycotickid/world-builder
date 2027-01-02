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
pub mod icesheet;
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
use atmosphere::{Radiative, column_foot};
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
    /// Equilibrium ice-sheet thickness (m, 0 = none). The ice surface stands
    /// `icesheet::SURFACE_RISE·H` above the bedrock `elevation`; temperatures are given there.
    pub ice_thickness: Vec<f32>,
    /// Years the second pass ran until it settled, at most [`SECOND_PASS_MAX_YEARS`].
    pub second_pass_years: usize,
}

impl Climate {
    pub fn annual_temp(&self, c: usize) -> f32 {
        self.temp[c].iter().sum::<f32>() / 12.0
    }
    pub fn annual_precip(&self, c: usize) -> f32 {
        self.precip[c].iter().sum()
    }
}

/// Limit on the second pass. It ends earlier once it has settled, within 20 years on most
/// worlds; planets on the verge of freezing over take longest.
pub const SECOND_PASS_MAX_YEARS: usize = 60;
/// W/m² of EBM heating per K of SST anomaly.
const OCEAN_COUPLING: f64 = 12.0;
/// Share of the ocean model's SST anomaly added directly to the fine sea surface on top of
/// the coarse ocean tile (which resolves only the broad part of it through `OCEAN_COUPLING`).
const SST_LOCAL: f64 = 0.7;
/// Seasonal-anomaly amplification of the land surface temperature: at the coast and deep
/// inland (added). Small, since the land tiles of the EBM already carry most of the
/// continental seasonality; it restores what the coarse grid diffuses away.
const CONT_COAST: f64 = 0.2;
const CONT_INLAND: f64 = 0.4;
/// The same for the circulation (thermal lows and the ITCZ): column heating over a summer
/// continent outruns its surface warming, so monsoon lows respond more strongly.
const CIRC_COAST: f64 = 0.9;
const CIRC_INLAND: f64 = 1.1;
/// Phase lead (months) of the land heating that drives the circulation over its surface
/// temperature: thermal lows and the ITCZ follow the net energy input to the column, which
/// leads the monthly-mean land temperature by about its thermal response time
/// (`T + τ·dT/dt`, τ ≈ C_land/B ≈ 0.5–1 month).
const CIRC_LEAD_MONTHS: f64 = 0.5;
/// Surface warming per metre of broad (coarse-scale) elevation, K/m: wide plateaus stand
/// several kelvin above the free-air lapse rate (Tibet ≈ +10 K).
const PLATEAU_WARMING: f64 = 2.0e-3;
/// Plateau warming (K) of broad ground `z` meters above the sea.
fn plateau_warming(rad: &Radiative, z: f64) -> f64 {
    PLATEAU_WARMING * rad.earth_height(z).max(0.0)
}

/// Height (m) above the sea at which free air is as cold as plateau-warmed ground `z` meters
/// above the sea, of which `broad` meters are broad high ground. Snow cover is judged there.
fn snow_height(rad: &Radiative, broad: f64, z: f64) -> f64 {
    z - plateau_warming(rad, broad.min(z)) / rad.lapse_rate
}

/// Share of the winter cold that ground `z` meters above the sea escapes: it stands above
/// the shallow dome of cold air over the lowland.
fn above_winter_dome(rad: &Radiative, z: f64) -> f64 {
    WINTER_DOME_SHARE * smoothstep(500.0, 3500.0, rad.earth_height(z))
}

/// Sea-level temperature of the tile that covers most of a cell.
fn main_tile(land_share: f64, land: [f64; 12], ocean: [f64; 12]) -> [f64; 12] {
    if land_share > 0.5 { land } else { ocean }
}

/// The temperatures at which air standing on other ground radiates as much as `tiles` do.
fn radiating_alike(tiles: &ebm::Tiles, before: &Radiative, after: &Radiative) -> ebm::Tiles {
    tiles.warmer_by(after.sea_warming - before.sea_warming)
}

/// Surface-based inversion over ice sheets in the polar night (K): the snow surface
/// radiates far below the air aloft, giving the flat "coreless" Antarctic winter.
const ICE_INVERSION_K: f64 = 8.0;
/// Share of the cold-season temperature anomaly that high terrain (≳ 3.5 km) escapes by
/// standing above the shallow winter inversion of the continental lowlands.
const WINTER_DOME_SHARE: f64 = 0.35;
/// Seasonal range (K) at which the amplification is halved.
const CONT_RANGE_K: f64 = 15.0;

/// Surface energy partition (Bowen ratio): where the soil is dry, absorbed sunlight heats
/// the boundary layer as sensible heat instead of evaporating water, so desert and dry-season
/// air stands well above the column temperature the EBM resolves (Sahara and pre-monsoon
/// India ≈ 7 K in summer); wet, transpiring ground runs cooler (rainforest). K per unit of
/// dryness offset from the neutral dryness, at full sun.
const BOWEN_K: f64 = 9.5;
const BOWEN_NEUTRAL: f64 = 0.2;

/// Monthly soil dryness 0 (wet) .. 1 (parched): rainfall of the month and the two before
/// (soil memory) against the potential evapotranspiration at the surface temperature.
fn soil_dryness(p: &[f64; 12], t: &[f64; 12]) -> [f64; 12] {
    std::array::from_fn(|m| {
        let pe = 0.5 * p[m] + 0.3 * p[(m + 11) % 12] + 0.2 * p[(m + 10) % 12];
        let pet = moisture::DAYS_PER_MONTH * (0.25 + 0.17 * t[m].max(0.0));
        1.0 - smoothstep(0.1, 1.0, pe / pet)
    })
}

/// Bowen warming (K) of land surface air for a dryness, the daily-mean TOA insolation (W/m²)
/// and the sine of latitude: it scales with the surface net radiation, small in winter and at
/// high latitudes, where the low sun crosses a long, cloudy path (the polar summer day has
/// a large daily-mean insolation but little of it heats the ground).
fn bowen_warming(dry: f64, q: f64, sinlat: f64) -> f64 {
    let q_surface = q * (1.0 - 0.6 * sinlat * sinlat);
    BOWEN_K * (dry - BOWEN_NEUTRAL) * ((q_surface - 200.0) / 250.0).clamp(0.0, 1.2)
}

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

fn diagnose(s: &Setup, geo: &Geo, t: &[[f64; 12]], land: &[f64], sst: Option<&[f64]>) -> Circ {
    let belts = circulation::belts(&s.world.config, equator_pole_contrast(geo, t));
    let itcz = circulation::itcz(geo, t, &belts);
    let pressure = circulation::pressure(geo, t, sst, &belts, &itcz, &s.decl, s.tilt);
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
    simulate_with(world, ctx, &Options::default())
}

/// Options for validation runs; the default is what every generated world uses.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// The elevation already includes ice sheets (imported ice-surface topography, e.g.
    /// the Earth validation DEM): ice sheets are found but do not raise the surface again.
    pub surface_includes_ice: bool,
}

/// [`simulate`] with explicit [`Options`].
pub fn simulate_with(world: &World, ctx: &Ctx, opts: &Options) -> StageResult<Climate> {
    let cfg = &world.config;
    let key = Key::from_seed(&cfg.seed).derive("climate");
    let stage = "climate";
    ctx.report(stage, 0.0);
    ctx.check()?;
    let orbit = solar::Orbit::new(&cfg.planet);
    let atmosphere = Radiative::with_co2(cfg, world.co2_ppm());
    let mut s = Setup {
        world,
        rad: atmosphere,
        radius_m: cfg.planet.radius_km() * 1000.0,
        omega: cfg.planet.omega(),
        decl: std::array::from_fn(|m| {
            orbit
                .state(solar::month_mid_day(m))
                .declination
                .to_degrees()
        }),
        // Season strength: the maximum |declination| (obliquity), not the raw tilt.
        tilt: cfg.planet.obliquity_deg(),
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
    let standing_on =
        |heights: &[f64]| atmosphere.standing_at(column_foot(heights, &fine.area, lapse));
    s.rad = standing_on(&zpos_f);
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
        // Inland weight 0 (coast) .. 1 (deep interior); sea cells are marked −1.
        (0..nf)
            .map(|c| {
                if land_f[c] < 0.5 {
                    -1.0
                } else {
                    let km = f64::from(d[c]).min(max_d) * r_km;
                    smoothstep(100.0, 2000.0, km)
                }
            })
            .collect::<Vec<f64>>()
    };
    let cont_gain = |w: f64, coast: f64, inland: f64| -> f64 {
        if w < 0.0 {
            1.0
        } else {
            1.0 + coast + inland * w
        }
    };
    // Continentality of the land part of each coarse cell (for its land tile).
    let cont_c: Vec<f64> = {
        let lc: Vec<f64> = (0..nf)
            .map(|c| land_f[c] * cont_gain(continentality[c], CIRC_COAST, CIRC_INLAND))
            .collect();
        let lc = grid.to_coarse(fine, &lc);
        (0..nc)
            .map(|c| {
                if land_c[c] > 1e-6 {
                    lc[c] / land_c[c]
                } else {
                    1.0 + CIRC_COAST
                }
            })
            .collect()
    };
    let zmean_c = grid.to_coarse(fine, &zpos_f);
    // Broad high terrain heats the air above it (elevated heat source): the surface of a
    // wide plateau is warmer than the free atmosphere at its height. The excess scales with
    // the large-scale (coarse, smoothed) elevation, so isolated peaks get none of it.
    let zbig_c = {
        let mut z = zmean_c.clone();
        cgeo.smooth(&mut z, 1, None);
        z
    };
    let zplateau_f: Vec<f64> = {
        let zb = grid.to_fine(&zbig_c);
        (0..nf).map(|c| zb[c].min(zpos_f[c])).collect()
    };
    let table = solar::InsolationTable::new(&cfg.planet);
    let q_c: Vec<[f64; 12]> = cgeo
        .lat
        .iter()
        .map(|l| table.months(l.to_degrees()))
        .collect();
    let mut surf = ebm::Surface {
        land: land_c.clone(),
        zland: (0..nc)
            .map(|c| snow_height(&s.rad, zbig_c[c], zl_c[c]))
            .collect(),
        arid: vec![0.0; nc],
        ocean_flux: vec![0.0; nc],
        ice: vec![0.0; nc],
        forest: vec![0.0; nc],
        channel: [false; 2],
    };
    let ocean_c: Vec<bool> = land_c.iter().map(|&l| l < 0.5).collect();
    let hadley0 = circulation::belts(cfg, circulation::CONTRAST_EARTH).hadley_deg;
    let overturning = ocean::overturning(cgeo, &ocean_c);
    surf.channel = [!overturning[0], !overturning[1]];
    let dk = ebm::edge_diffusivity(cgeo, s.rad.diffusivity, hadley0, overturning);
    ctx.report(stage, 0.05);
    ctx.check()?;

    // Temperature seen by the circulation: the land tile with its sub-grid continental
    // seasons, mixed with the ocean tile by land fraction. The dry-ground (Bowen) warming of
    // the surface air is left out: a desert heat low is shallow, and the ITCZ and the deep
    // monsoon lows follow the moist column, not the dry surface layer.
    let amplified = |st: &ebm::State| -> Vec<[f64; 12]> {
        (0..nc)
            .map(|c| {
                let l = amplify_seasons(st.land[c], cont_c[c]);
                let l: [f64; 12] = std::array::from_fn(|m| {
                    l[m] + CIRC_LEAD_MONTHS * 0.5 * (l[(m + 1) % 12] - l[(m + 11) % 12])
                });
                let f = land_c[c];
                std::array::from_fn(|m| f * l[m] + (1.0 - f) * st.ocean[c][m])
            })
            .collect()
    };

    // Fine sea-level temperature: land cells take the land tile with the sub-grid
    // continental seasons, sea cells the ocean tile.
    let fine_sl = |st: &ebm::State| -> Vec<[f64; 12]> {
        let mut out = vec![[0.0; 12]; nf];
        for m in 0..12 {
            let lcol: Vec<f64> = st.land.iter().map(|v| v[m]).collect();
            let ocol: Vec<f64> = st.ocean.iter().map(|v| v[m]).collect();
            let (lf, of) = (grid.to_fine(&lcol), grid.to_fine(&ocol));
            for c in 0..nf {
                out[c][m] = if land_f[c] > 0.5 { lf[c] } else { of[c] };
            }
        }
        out.par_iter_mut()
            .zip(&continentality)
            .for_each(|(m, &w)| *m = amplify_seasons(*m, cont_gain(w, CONT_COAST, CONT_INLAND)));
        out
    };

    let q_fine: Vec<[f64; 12]> = fgeo
        .lat
        .iter()
        .map(|l| table.months(l.to_degrees()))
        .collect();
    let ice_h: Vec<f32>;
    let dry_c: Vec<[f64; 12]>;
    let zsurf_f: Vec<f64>;
    let second_start: ebm::Tiles;
    // Maritime advection for the first pass: idealised trades and westerlies.
    let up1 = {
        let wind: Vec<[[f64; 2]; 12]> = (0..nc)
            .map(|c| {
                let la = cgeo.lat[c].to_degrees().abs();
                let hd = hadley0;
                let u =
                    8.0 * smoothstep(0.8 * hd, 1.15 * hd, la) * smoothstep(2.3 * hd, 1.9 * hd, la)
                        - 6.0 * smoothstep(0.75 * hd, 0.4 * hd, la);
                [[u, 0.0]; 12]
            })
            .collect();
        ebm::Upwind::new(cgeo, &wind, s.radius_m / 1000.0)
    };
    // Pass 1: EBM → circulation → ocean → coarse moisture (for desert albedo).
    let st1 = ebm::Ebm {
        geo: cgeo,
        rad: &s.rad,
        q: &q_c,
        surf: &surf,
        dk: &dk,
        upwind: Some(&up1),
    }
    .run(None, 12);
    ctx.report(stage, 0.25);
    ctx.check()?;
    let circ1 = diagnose(&s, cgeo, &amplified(&st1), &land_c, None);
    let ann1 = annual(&st1.monthly);
    let ocean_input = |t_annual: &'_ [f64], wind: &'_ [[[f64; 2]; 12]]| -> ocean::OceanState {
        ocean::simulate(&ocean::OceanInput {
            geo: cgeo,
            ocean: &ocean_c,
            wind,
            t_annual,
            air_density: atmosphere.air_density,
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
    // Ocean heat-transport anomalies, energy-neutral over the ocean of each latitude band:
    // they redistribute heat between the sides of a basin (warm western boundary currents,
    // cold upwelling coasts), while the net poleward transport stays with the EBM diffusion.
    // (A global offset would warm every polar sea by the tropical upwelling's heat uptake.)
    let set_flux = |surf: &mut ebm::Surface, sst: &[f64]| {
        const NB: usize = 36;
        let band = |c: usize| (((cgeo.lat[c].to_degrees() + 90.0) / 5.0) as usize).min(NB - 1);
        let (mut sm, mut sw) = ([0.0; NB], [0.0; NB]);
        for c in 0..nc {
            let w = (1.0 - land_c[c]) * cgeo.mesh.area[c];
            sm[band(c)] += OCEAN_COUPLING * sst[c] * w;
            sw[band(c)] += w;
        }
        for c in 0..nc {
            let b = band(c);
            let mean = if sw[b] > 0.0 { sm[b] / sw[b] } else { 0.0 };
            surf.ocean_flux[c] = OCEAN_COUPLING * sst[c] - mean;
        }
    };
    set_flux(&mut surf, &oc1.sst_anomaly);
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
        let ground_or_sea: Vec<[f64; 12]> = (0..nc)
            .map(|c| main_tile(land_c[c], st1.land[c], st1.ocean[c]))
            .collect();
        let m1 = moisture::simulate(&moisture::MoistureInput {
            geo: cgeo,
            radius_m: s.radius_m,
            elev: &zmean_c,
            land: &land_c,
            t_surf: &ts,
            sst: &ground_or_sea,
            wind: moisture::Winds::F64(&circ1.wind),
            transport: moisture::Winds::F64(&circ1.twind),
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
        // Forest cover (masks snow): humid land with a real growing season.
        for c in 0..nc {
            let warm = st1.land[c].iter().copied().fold(f64::MIN, f64::max) - lapse * surf.zland[c];
            surf.forest[c] = (1.0 - surf.arid[c]) * smoothstep(6.0, 14.0, warm);
        }
        // Equilibrium ice sheets from the first-pass climate (SPEC §6.6): they feed back
        // on the second pass through albedo and surface height.
        // The ice sees the ocean heat transport: a short run of the first-pass surface (bare
        // ground: no ice, canopy or desert albedo yet) with the ocean flux.
        let bare = ebm::Surface {
            forest: vec![0.0; nc],
            arid: vec![0.0; nc],
            ..surf.clone()
        };
        let st1b = ebm::Ebm {
            geo: cgeo,
            rad: &s.rad,
            q: &q_c,
            surf: &bare,
            dk: &dk,
            upwind: Some(&up1),
        }
        .run(Some(&st1.end), 4);
        let mut ts_f = surf_t(&fine_sl(&st1b), &zpos_f);
        for (c, t) in ts_f.iter_mut().enumerate() {
            let warm = land_f[c] * plateau_warming(&s.rad, zplateau_f[c]);
            for v in t.iter_mut() {
                *v += warm;
            }
        }
        let p_cols: Vec<Vec<f64>> = (0..12)
            .map(|m| {
                let col: Vec<f64> = m1.precip.iter().map(|v| v[m]).collect();
                grid.to_fine(&col)
            })
            .collect();
        let p_f: Vec<[f64; 12]> = (0..nf)
            .map(|c| std::array::from_fn(|m| p_cols[m][c].max(0.0)))
            .collect();
        let land_b: Vec<bool> = land_f.iter().map(|&l| l > 0.5).collect();
        ice_h = icesheet::IceInput {
            mesh: fine,
            radius_km: s.radius_m / 1000.0,
            gravity_rel: cfg.planet.g_rel(),
            land: &land_b,
            t_surf: &ts_f,
            precip: &p_f,
            insolation: &q_fine,
            lapse,
            ice_ages: cfg.climate.ice_age_cycles,
            surface_includes_ice: opts.surface_includes_ice,
        }
        .equilibrium();
        let rise = |h: f32| {
            if opts.surface_includes_ice {
                0.0
            } else {
                icesheet::SURFACE_RISE * f64::from(h)
            }
        };
        zsurf_f = (0..nf).map(|c| zpos_f[c] + rise(ice_h[c])).collect();
        // The ice sheets are ground to the air as well.
        let bare_ground = s.rad;
        s.rad = standing_on(&zsurf_f);
        second_start = radiating_alike(&st1.end, &bare_ground, &s.rad);
        let iced: Vec<f64> = (0..nf)
            .map(|c| if ice_h[c] > 0.0 { land_f[c] } else { 0.0 })
            .collect();
        let iced = grid.to_coarse(fine, &iced);
        let lz: Vec<f64> = (0..nf).map(|c| land_f[c] * zsurf_f[c]).collect();
        let lz = grid.to_coarse(fine, &lz);
        for c in 0..nc {
            if land_c[c] > 1e-6 {
                surf.ice[c] = (iced[c] / land_c[c]).clamp(0.0, 1.0);
                surf.zland[c] = snow_height(&s.rad, zbig_c[c], lz[c] / land_c[c]);
                surf.forest[c] *= 1.0 - surf.ice[c];
            }
        }
        // Soil dryness of the land part from the first-pass rainfall (SPEC §6.6.1, surface
        // energy partition).
        dry_c = (0..nc)
            .map(|c| {
                let tl: [f64; 12] = std::array::from_fn(|m| st1.land[c][m] - lapse * surf.zland[c]);
                soil_dryness(&m1.precip[c], &tl)
            })
            .collect();
    }
    ctx.report(stage, 0.45);
    ctx.check()?;

    // Pass 2: coupled EBM → circulation → ocean.
    let up2 = ebm::Upwind::new(cgeo, &circ1.twind, s.radius_m / 1000.0);
    let st2 = ebm::Ebm {
        geo: cgeo,
        rad: &s.rad,
        q: &q_c,
        surf: &surf,
        dk: &dk,
        upwind: Some(&up2),
    }
    .run(Some(&second_start), SECOND_PASS_MAX_YEARS);
    let circ2 = diagnose(&s, cgeo, &amplified(&st2), &land_c, Some(&oc1.sst_anomaly));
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
    let sst_f = grid.to_fine(&oc2.sst_anomaly);
    let mut t_sl = fine_sl(&st2);
    // The ocean anomalies are narrower than the EBM resolves (coastal upwelling, boundary
    // currents): the sea surface carries the part the coarse ocean tile smooths away.
    for c in 0..nf {
        if land_f[c] < 0.5 {
            for v in t_sl[c].iter_mut() {
                *v += SST_LOCAL * sst_f[c];
            }
        }
    }
    drop(continentality);
    // Soil dryness on the fine mesh (smooth, from the coarse first pass).
    let dry_cols: Vec<Vec<f64>> = (0..12)
        .map(|m| {
            let col: Vec<f64> = dry_c.iter().map(|v| v[m]).collect();
            grid.to_fine(&col)
        })
        .collect();
    // Surface temperature: lapse rate to the (ice) surface, plateau heating and dry-ground
    // (Bowen) warming where ice free, and the surface inversion over ice sheets in the polar
    // night.
    let t_surf: Vec<[f64; 12]> = (0..nf)
        .into_par_iter()
        .map(|c| {
            let ice = ice_h[c] > 0.0;
            let dry_land = land_f[c] > 0.5 && !ice;
            let warm = if dry_land {
                plateau_warming(&s.rad, zplateau_f[c])
            } else {
                0.0
            };
            let mut t: [f64; 12] = std::array::from_fn(|m| {
                let mut t = t_sl[c][m] - lapse * zsurf_f[c] + warm;
                if dry_land {
                    t += bowen_warming(dry_cols[m][c], q_fine[c][m], fine.points[c][2]);
                }
                if ice {
                    t -= ICE_INVERSION_K * smoothstep(100.0, 10.0, q_fine[c][m]);
                }
                t
            });
            // Winter cold is a shallow dome: high ice-free terrain stands above the
            // continental inversion, so its cold-season anomaly is damped (Tibet stays
            // milder than the Siberian lowland).
            if land_f[c] > 0.5 && !ice {
                let above = above_winter_dome(&s.rad, zsurf_f[c]);
                let ann = t.iter().sum::<f64>() / 12.0;
                for v in t.iter_mut() {
                    if *v < ann {
                        *v = ann + (*v - ann) * (1.0 - above);
                    }
                }
            }
            t
        })
        .collect();
    // Free the t_surf inputs before the moisture peak (audit H2): soil dryness and plateau
    // heating are dead now, and only the f32 insolation output is kept.
    drop((dry_cols, zplateau_f));
    let insolation: Vec<[f32; 12]> = q_fine
        .iter()
        .map(|q| std::array::from_fn(|m| q[m] as f32))
        .collect();
    drop(q_fine);
    let gz_f: Vec<[f64; 2]> = (0..nf)
        .into_par_iter()
        .map(|c| {
            let g = fgeo.grad(&zsurf_f, c);
            [g[0] / s.radius_m, g[1] / s.radius_m]
        })
        .collect();
    let pg_cols: Vec<Vec<[f64; 3]>> = (0..12)
        .map(|m| {
            let col: Vec<[f64; 3]> = circ2.pgrad.iter().map(|v| v[m]).collect();
            grid.to_fine3(&col)
        })
        .collect();
    let wind_f: Vec<[[f32; 2]; 12]> = (0..nf)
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
                let d = circulation::deflect(u, gz_f[c]);
                [d[0] as f32, d[1] as f32]
            })
        })
        .collect();
    let twind_f: Vec<[[f32; 2]; 12]> = (0..nf)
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
                let d = circulation::deflect(u, gz_f[c]);
                [d[0] as f32, d[1] as f32]
            })
        })
        .collect();
    drop(pg_cols);
    drop(gz_f);
    let storm_f = storm_field(&fgeo, &jets2);
    // Large-scale convergence of the flow that carries the moisture, at surface speed (coarse
    // and so smooth), and smoothed relief for lift.
    let div_f: Vec<[f64; 12]> = {
        let cols: Vec<Vec<f64>> = (0..12)
            .map(|m| {
                let u3: Vec<[f64; 3]> = (0..nc).map(|c| cgeo.to3(c, circ2.twind[c][m])).collect();
                let d: Vec<f64> = (0..nc)
                    .map(|c| cgeo.div(&u3, c) / (circulation::TRANSPORT_GAIN * s.radius_m))
                    .collect();
                grid.to_fine(&d)
            })
            .collect();
        (0..nf)
            .map(|c| std::array::from_fn(|m| cols[m][c]))
            .collect()
    };
    let mut zsmooth = zsurf_f.clone();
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
        wind: moisture::Winds::F32(&wind_f),
        transport: moisture::Winds::F32(&twind_f),
        itcz: &circ2.itcz,
        storm: &storm_f,
        steps: 36,
        div: Some(&div_f),
    });
    drop((t_sl, twind_f, storm_f, div_f, zsmooth));
    ctx.report(stage, 0.95);
    ctx.check()?;

    let cur_f = grid.to_fine3(&oc2.current);
    let up_f = grid.to_fine(&oc2.upwelling);
    let annual_surf: Vec<f64> = t_surf
        .iter()
        .map(|m| m.iter().sum::<f64>() / 12.0)
        .collect();
    let global_mean = fgeo.mean(&annual_surf);
    // Only the f32 output is kept (the same rounding the output conversion applies). Built
    // after the moisture solve: it is not needed before.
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
    let to32 = |v: &[[f64; 12]]| -> Vec<[f32; 12]> {
        v.iter()
            .map(|a| std::array::from_fn(|m| a[m] as f32))
            .collect()
    };
    let climate = Climate {
        temp: to32(&t_surf),
        precip: to32(&mo.precip),
        wind: wind_f,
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
        ice_thickness: ice_h,
        second_pass_years: st2.years,
    };
    ctx.report(stage, 1.0);
    Ok(climate)
}
