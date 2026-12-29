//! Earth validation harness for the climate, epoch (ice sheets) and biome/Köppen stages
//! (SPEC §13, risk "Climate looks procedural").
//!
//! Runs the climate on real Earth topography instead of a tectonic world and compares the
//! result with observed climatologies. Ignored by default (it takes ~10 s in release):
//!
//! `cargo test -p terraforge-worldcore --release --test earth_climate -- --ignored --nocapture`
//!
//! `EARTH_PNG_DIR=<dir>` also renders temperature, precipitation, Köppen, biome and
//! satellite maps of the Earth run there.
//!
//! **Topography fixture** `tests/fixtures/earth_etopo1_0p5deg.i16`: NOAA NGDC ETOPO1 Ice
//! Surface (Amante & Eakins 2009, public domain; ice-sheet surface, so Antarctica and
//! Greenland stand at their real height), sampled every 1/6° from the NOAA CoastWatch
//! ERDDAP `etopo180` dataset and reduced to a 0.5° grid: 720 × 360 little-endian i16 (m),
//! rows north → south from 89.75°N, columns west → east from 179.75°W. A cell is land when
//! most of its 9 samples are at or above sea level; it stores the mean of its land samples
//! (≥ 0), otherwise the mean of its sea samples (≤ −1 m).
//!
//! **Earth configuration:** radius 1 R⊕, tilt 23.44°, 24 h day, eccentricity 0.0167,
//! perihelion 283°, S₀ 1361 W/m², CO₂ 280 ppm / CH₄ 700 ppb. The engine's radiative
//! constants are calibrated at the pre-industrial reference (`CO2_REF_PPM`), so the run
//! represents a pre-industrial Earth; the observations below are 1981–2020 means, about
//! 0.5–0.8 K warmer than pre-industrial. Sea level comes from the DEM; there are no
//! tectonics, hydrology or erosion (the climate, recent epoch and biome stages run directly
//! on the imported elevation through the public `World::new`).
//!
//! **Observed references** (computed once from the gridded data, numbers hard-coded below):
//! - Zonal-mean annual temperature, all surfaces: NCEP/NCAR Reanalysis 1 2-m air
//!   temperature, 1991–2020 monthly long-term mean (Kalnay et al. 1996; NOAA PSL).
//! - Zonal-mean annual precipitation, all surfaces: GPCP v2.3 monthly, 1991–2020
//!   long-term mean (Adler et al. 2018; NOAA PSL).
//! - Land-only zonal means and the regional monthly cycles: University of Delaware air
//!   temperature and precipitation v5.01, 0.5°, 1981–2010 long-term mean (Willmott &
//!   Matsuura; NOAA PSL). Area weighted by cos(lat) over cells with data.
//! - Köppen–Geiger land shares: Peel, Finlayson & McMahon (2007), HESS 11:1633, §4:
//!   B 30.2 %, D 24.6 %, A 19.0 %, C 13.4 %, E 12.8 %; BWh 14.2 %, Aw 11.5 %. (Peel sets
//!   all of Antarctica to EF; whether it is inside their land-area denominator is not
//!   stated.) Engine realism targets (SPEC §6.9): BW 14–19 %, BS 10–14 %, Cs 2–3 %.
//! - Ice sheets: Antarctica ≈ 99.7 % ice covered, Greenland ≈ 80 % (1.71 of 2.17 M km²).

use std::sync::Arc;

use worldcore::biome::{self, id, koppen};
use worldcore::config::{Quality, WorldConfig};
use worldcore::math;
use worldcore::progress::Ctx;
use worldcore::world::World;

const W: usize = 720;
const H: usize = 360;

/// 10° bands from 90°S to 90°N.
const OBS_T_ALL: [f64; 18] = [
    -37.5, -29.3, -8.6, 3.0, 10.1, 16.6, 21.1, 24.3, 25.8, 26.3, 26.2, 22.3, 15.2, 8.6, 2.2, -5.8,
    -11.9, -16.3,
];
const OBS_P_ALL: [f64; 18] = [
    133.0, 269.0, 693.0, 1120.0, 1063.0, 959.0, 734.0, 904.0, 1425.0, 1893.0, 999.0, 665.0, 912.0,
    961.0, 884.0, 656.0, 337.0, 196.0,
];
const OBS_T_LAND: [f64; 18] = [
    -39.7, -35.2, -22.6, 5.8, 9.2, 16.0, 20.9, 23.0, 24.9, 25.4, 27.0, 22.6, 12.6, 6.6, 0.3, -7.2,
    -15.9, -19.0,
];
const OBS_P_LAND: [f64; 18] = [
    48.0, 254.0, 494.0, 794.0, 767.0, 589.0, 588.0, 1124.0, 1843.0, 1665.0, 772.0, 569.0, 523.0,
    516.0, 558.0, 405.0, 226.0, 135.0,
];
/// Global means: NCEP 2-m T, GPCP P, UDel land T and P.
const OBS_GLOBAL: [f64; 4] = [14.2, 983.0, 9.37, 725.0];

/// Reference regions (land only): name, lat range, lon range, monthly T (°C), P (mm).
type Region = (&'static str, f64, f64, f64, f64, [f64; 12], [f64; 12]);
#[rustfmt::skip]
const REGIONS: [Region; 14] = [
    ("India", 10.0, 28.0, 72.0, 88.0, [19.7, 22.2, 26.4, 30.1, 31.9, 30.3, 27.6, 27.0, 27.1, 25.9, 22.6, 20.0], [16.0, 16.0, 18.0, 22.0, 47.0, 152.0, 283.0, 258.0, 174.0, 84.0, 38.0, 16.0]),
    ("West Africa", 8.0, 16.0, -15.0, 20.0, [24.4, 27.1, 30.0, 31.8, 31.4, 29.5, 27.5, 26.6, 27.3, 28.3, 27.0, 24.8], [2.0, 4.0, 12.0, 31.0, 66.0, 106.0, 172.0, 217.0, 152.0, 60.0, 11.0, 3.0]),
    ("N Australia", -20.0, -12.0, 122.0, 145.0, [29.6, 29.1, 28.5, 27.0, 24.1, 21.4, 20.9, 22.6, 26.2, 28.9, 30.3, 30.3], [203.0, 197.0, 128.0, 41.0, 14.0, 10.0, 5.0, 2.0, 5.0, 23.0, 55.0, 127.0]),
    ("S Africa", -20.0, -10.0, 15.0, 35.0, [23.3, 23.2, 23.0, 22.2, 19.9, 17.5, 17.3, 19.7, 23.0, 24.7, 24.4, 23.6], [201.0, 170.0, 143.0, 55.0, 9.0, 4.0, 3.0, 3.0, 9.0, 42.0, 106.0, 164.0]),
    ("Amazon", -12.0, 2.0, -72.0, -50.0, [26.0, 25.9, 26.0, 26.0, 25.8, 25.5, 25.5, 26.2, 26.7, 26.9, 26.6, 26.3], [275.0, 266.0, 289.0, 261.0, 212.0, 131.0, 102.0, 93.0, 111.0, 149.0, 180.0, 234.0]),
    ("Siberia", 50.0, 65.0, 90.0, 130.0, [-28.5, -23.8, -14.3, -3.2, 6.0, 13.2, 16.3, 13.3, 5.6, -4.3, -17.8, -26.3], [12.0, 9.0, 10.0, 18.0, 32.0, 56.0, 70.0, 68.0, 45.0, 27.0, 21.0, 16.0]),
    ("Mediterranean", 35.0, 44.0, -9.0, 28.0, [5.1, 6.1, 9.0, 11.8, 15.9, 20.3, 23.1, 23.0, 19.4, 14.7, 9.7, 6.2], [70.0, 59.0, 60.0, 59.0, 55.0, 37.0, 23.0, 26.0, 46.0, 71.0, 83.0, 89.0]),
    ("Central US", 35.0, 45.0, -100.0, -85.0, [-2.5, -0.3, 5.2, 11.4, 16.9, 22.0, 24.4, 23.6, 19.1, 12.5, 5.6, -1.0], [44.0, 47.0, 69.0, 89.0, 114.0, 109.0, 96.0, 88.0, 84.0, 75.0, 68.0, 56.0]),
    ("Tibet", 30.0, 38.0, 80.0, 100.0, [-14.2, -11.1, -5.8, -0.7, 4.0, 7.8, 9.7, 8.9, 5.3, -1.3, -8.2, -12.9], [6.0, 6.0, 9.0, 12.0, 26.0, 56.0, 79.0, 72.0, 49.0, 15.0, 3.0, 3.0]),
    ("W Europe", 45.0, 55.0, -2.0, 15.0, [1.0, 1.8, 5.0, 8.4, 12.7, 15.7, 18.0, 17.6, 14.1, 9.8, 4.9, 1.9], [64.0, 52.0, 63.0, 61.0, 76.0, 77.0, 79.0, 77.0, 72.0, 77.0, 74.0, 73.0]),
    ("Canada", 50.0, 65.0, -120.0, -70.0, [-21.4, -19.2, -12.9, -3.4, 4.6, 11.3, 15.0, 13.7, 7.9, 0.7, -9.2, -17.6], [23.0, 18.0, 21.0, 23.0, 37.0, 57.0, 66.0, 62.0, 55.0, 39.0, 32.0, 25.0]),
    ("Sahara", 18.0, 30.0, -10.0, 30.0, [14.8, 17.4, 21.5, 26.0, 29.7, 32.5, 33.0, 32.5, 30.8, 26.5, 20.7, 16.2], [2.0, 2.0, 2.0, 1.0, 2.0, 3.0, 5.0, 10.0, 5.0, 3.0, 2.0, 2.0]),
    ("E Antarctica", -85.0, -70.0, 40.0, 150.0, [-25.6, -35.0, -45.0, -50.7, -52.3, -52.7, -53.1, -54.4, -52.1, -45.6, -34.3, -25.7], [13.0, 15.0, 20.0, 15.0, 16.0, 8.0, 9.0, 9.0, 9.0, 18.0, 20.0, 16.0]),
    ("Greenland", 65.0, 80.0, -50.0, -30.0, [-31.9, -33.1, -31.5, -25.0, -16.1, -10.4, -7.8, -9.9, -14.5, -22.2, -26.3, -29.8], [30.0, 28.0, 29.0, 21.0, 18.0, 19.0, 25.0, 39.0, 35.0, 27.0, 34.0, 30.0]),
];

fn load_dem() -> Vec<i16> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/earth_etopo1_0p5deg.i16");
    let bytes = std::fs::read(path).expect("Earth DEM fixture");
    assert_eq!(bytes.len(), W * H * 2);
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect()
}

pub fn earth_config() -> WorldConfig {
    let mut cfg = WorldConfig {
        seed: "earth-validation".into(),
        quality: Quality::Standard,
        ..Default::default()
    };
    cfg.planet.radius_earths = 1.0;
    cfg.planet.axial_tilt_deg = 23.44;
    cfg.planet.rotation_period_hours = 24.0;
    cfg.planet.orbital_eccentricity = 0.0167;
    cfg.planet.perihelion_longitude_deg = 283.0;
    cfg.planet.solar_constant = 1361.0;
    cfg.atmosphere.co2_ppm = 280.0;
    cfg.atmosphere.ch4_ppb = 700.0;
    cfg
}

/// Earth world on the Standard mesh: each cell takes the 0.5° fixture cell it falls in.
fn earth_world() -> World {
    let cfg = earth_config();
    let dem = load_dem();
    let mesh = Arc::new(worldcore::terrain::build_mesh(&cfg));
    let elev: Vec<f32> = mesh
        .points
        .iter()
        .map(|&p| {
            let (lat, lon) = math::to_lat_lon(p);
            let row = (((90.0 - lat) / 0.5) as usize).min(H - 1);
            let col = (((lon + 180.0) / 0.5) as usize).min(W - 1);
            f32::from(dem[row * W + col])
        })
        .collect();
    let geology = worldcore::terrain::noise_geology(&elev);
    let mut w = World::new(cfg, mesh, elev);
    w.geology = Some(geology);
    w
}

fn band(lat: f64) -> usize {
    (((lat + 90.0) / 10.0) as usize).min(17)
}

/// Month (0-based, fractional) of the first-harmonic peak of a monthly series.
fn peak_month(v: &[f64; 12]) -> f64 {
    let (mut s, mut c) = (0.0, 0.0);
    for (m, &x) in v.iter().enumerate() {
        let a = math::TAU * m as f64 / 12.0;
        s += x * math::sin(a);
        c += x * math::cos(a);
    }
    (math::atan2(s, c) / math::TAU * 12.0).rem_euclid(12.0)
}

fn wrap_months(d: f64) -> f64 {
    (d + 6.0).rem_euclid(12.0) - 6.0
}

fn corr(a: &[f64; 12], b: &[f64; 12]) -> f64 {
    let ma = a.iter().sum::<f64>() / 12.0;
    let mb = b.iter().sum::<f64>() / 12.0;
    let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
    for m in 0..12 {
        sab += (a[m] - ma) * (b[m] - mb);
        saa += (a[m] - ma) * (a[m] - ma);
        sbb += (b[m] - mb) * (b[m] - mb);
    }
    sab / math::sqrt(saa * sbb).max(1e-12)
}

/// Area-weighted RMSE and mean bias of model vs observed band values (bands where both
/// exist), weighted by the band's area share of the sphere (cos-lat) or model land area.
fn rmse(model: &[f64; 18], obs: &[f64; 18], w: &[f64; 18]) -> (f64, f64) {
    let (mut se, mut sb, mut sw) = (0.0, 0.0, 0.0);
    for b in 0..18 {
        if model[b].is_finite() && obs[b].is_finite() && w[b] > 0.0 {
            let d = model[b] - obs[b];
            se += w[b] * d * d;
            sb += w[b] * d;
            sw += w[b];
        }
    }
    (math::sqrt(se / sw), sb / sw)
}

#[derive(Debug, Default)]
pub struct Metrics {
    pub t_all_rmse: f64,
    pub p_all_rmse: f64,
    pub t_land_rmse: f64,
    pub p_land_rmse: f64,
    pub global_t: f64,
    pub global_p: f64,
    pub land_p: f64,
    pub tropical_rain_lag: f64,
    pub bw: f64,
    pub bs: f64,
    pub antarctic_ice: f64,
    pub greenland_ice: f64,
    pub runoff_ratio: f64,
}

fn run() -> Metrics {
    let ctx = Ctx::silent();
    let mut world = earth_world();
    let t0 = std::time::Instant::now();
    // The DEM is the ice-sheet surface: ice sheets are found but must not raise it again.
    let opts = worldcore::climate::Options {
        surface_includes_ice: true,
    };
    world.climate = Some(worldcore::climate::simulate_with(&world, &ctx, &opts).unwrap());
    let t_climate = t0.elapsed();
    world.epoch = Some(worldcore::epoch::simulate(&world, &ctx).unwrap());
    world.life = Some(biome::classify(&world, &ctx).unwrap());
    let cl = world.climate.as_ref().unwrap();
    let ep = world.epoch.as_ref().unwrap();
    let life = world.life.as_ref().unwrap();
    let mesh = &world.mesh;
    let n = mesh.len();
    println!("Earth validation: {n} cells, climate {t_climate:.2?}");

    // Zonal means.
    let mut acc = [[0.0f64; 6]; 18]; // area, T, P, land area, land T, land P
    let (mut ga, mut gt, mut gp, mut la, mut lp, mut lt) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for c in 0..n {
        let (lat, _) = math::to_lat_lon(mesh.points[c]);
        let b = band(lat);
        let a = mesh.area[c];
        let t = f64::from(cl.annual_temp(c));
        let p = f64::from(cl.annual_precip(c));
        acc[b][0] += a;
        acc[b][1] += a * t;
        acc[b][2] += a * p;
        ga += a;
        gt += a * t;
        gp += a * p;
        if world.is_land(c) {
            acc[b][3] += a;
            acc[b][4] += a * t;
            acc[b][5] += a * p;
            la += a;
            lt += a * t;
            lp += a * p;
        }
    }
    let col = |k: usize, w: usize| -> [f64; 18] {
        std::array::from_fn(|b| {
            if acc[b][w] > 0.0 {
                acc[b][k] / acc[b][w]
            } else {
                f64::NAN
            }
        })
    };
    let (t_all, p_all, t_land, p_land) = (col(1, 0), col(2, 0), col(4, 3), col(5, 3));
    let w_all: [f64; 18] = std::array::from_fn(|b| acc[b][0]);
    let w_land: [f64; 18] = std::array::from_fn(|b| acc[b][3]);
    println!(
        "global mean T {:.2} C (obs {:.2}), P {:.0} mm (obs {:.0}); land T {:.2} (obs {:.2}), land P {:.0} (obs {:.0})",
        gt / ga,
        OBS_GLOBAL[0],
        gp / ga,
        OBS_GLOBAL[1],
        lt / la,
        OBS_GLOBAL[2],
        lp / la,
        OBS_GLOBAL[3]
    );
    println!("band       T_all  obs   | P_all  obs  ratio | T_land  obs   | P_land  obs  ratio");
    for b in (0..18).rev() {
        println!(
            "{:4}..{:4} {:6.1} {:6.1} | {:5.0} {:5.0} {:5.2} | {:6.1} {:6.1} | {:5.0} {:5.0} {:5.2}",
            b as i32 * 10 - 90,
            b as i32 * 10 - 80,
            t_all[b],
            OBS_T_ALL[b],
            p_all[b],
            OBS_P_ALL[b],
            p_all[b] / OBS_P_ALL[b],
            t_land[b],
            OBS_T_LAND[b],
            p_land[b],
            OBS_P_LAND[b],
            p_land[b] / OBS_P_LAND[b],
        );
    }
    let (t_all_rmse, t_all_bias) = rmse(&t_all, &OBS_T_ALL, &w_all);
    let (p_all_rmse, p_all_bias) = rmse(&p_all, &OBS_P_ALL, &w_all);
    let (t_land_rmse, t_land_bias) = rmse(&t_land, &OBS_T_LAND, &w_land);
    let (p_land_rmse, p_land_bias) = rmse(&p_land, &OBS_P_LAND, &w_land);
    println!(
        "zonal RMSE (bias): T_all {t_all_rmse:.2} K ({t_all_bias:+.2}), P_all {p_all_rmse:.0} mm ({p_all_bias:+.0}), T_land {t_land_rmse:.2} K ({t_land_bias:+.2}), P_land {p_land_rmse:.0} mm ({p_land_bias:+.0})"
    );
    // Polar precipitation (|lat| > 60, all surfaces) relative to observed.
    let polar = |bands: &[usize]| -> (f64, f64) {
        let (mut m, mut o, mut w) = (0.0, 0.0, 0.0);
        for &b in bands {
            m += w_all[b] * p_all[b];
            o += w_all[b] * OBS_P_ALL[b];
            w += w_all[b];
        }
        (m / w, o / w)
    };
    let (pn, on) = polar(&[15, 16, 17]);
    let (ps, os) = polar(&[0, 1, 2]);
    println!(
        "polar P >60N {pn:.0} mm (obs {on:.0}, ratio {:.2}); >60S {ps:.0} mm (obs {os:.0}, ratio {:.2})",
        pn / on,
        ps / os
    );

    // Regional seasonal cycles.
    println!(
        "region          P peak (model/obs, lag months)  corr P  corr T   P ann (model/obs)  T range (model/obs)  T lag"
    );
    let mut tropical_lag = Vec::new();
    for (name, la0, la1, lo0, lo1, ot, op) in REGIONS {
        let (mut mt, mut mp, mut w) = ([0.0; 12], [0.0; 12], 0.0);
        let mut wind = [[0.0f64; 2]; 2];
        for c in 0..n {
            if !world.is_land(c) {
                continue;
            }
            let (lat, lon) = math::to_lat_lon(mesh.points[c]);
            if lat < la0 || lat > la1 || lon < lo0 || lon > lo1 {
                continue;
            }
            let a = mesh.area[c];
            w += a;
            for m in 0..12 {
                mt[m] += a * f64::from(cl.temp[c][m]);
                mp[m] += a * f64::from(cl.precip[c][m]);
            }
            for (k, m) in [0usize, 6].into_iter().enumerate() {
                wind[k][0] += a * f64::from(cl.wind[c][m][0]);
                wind[k][1] += a * f64::from(cl.wind[c][m][1]);
            }
        }
        for m in 0..12 {
            mt[m] /= w;
            mp[m] /= w;
        }
        let (pm, po) = (peak_month(&mp), peak_month(&op));
        let lag = wrap_months(pm - po);
        let t_lag = wrap_months(peak_month(&mt) - peak_month(&ot));
        if ["India", "West Africa", "N Australia", "S Africa", "Amazon"].contains(&name) {
            tropical_lag.push(lag);
        }
        let range = |v: &[f64; 12]| {
            v.iter().copied().fold(f64::MIN, f64::max) - v.iter().copied().fold(f64::MAX, f64::min)
        };
        println!(
            "{name:<14}  {:4.1} / {:4.1}  ({lag:+.1})               {:5.2}   {:5.2}    {:5.0} / {:5.0}      {:4.1} / {:4.1}  {t_lag:+.1}",
            pm + 1.0,
            po + 1.0,
            corr(&mp, &op),
            corr(&mt, &ot),
            mp.iter().sum::<f64>(),
            op.iter().sum::<f64>(),
            range(&mt),
            range(&ot),
        );
        println!(
            "    P model {:?}\n    T model {:?} (obs {:?})  wind Jan ({:.1}, {:.1}) Jul ({:.1}, {:.1})",
            mp.iter().map(|x| x.round() as i32).collect::<Vec<_>>(),
            mt.iter().map(|x| x.round() as i32).collect::<Vec<_>>(),
            ot.iter().map(|x| x.round() as i32).collect::<Vec<_>>(),
            wind[0][0] / w,
            wind[0][1] / w,
            wind[1][0] / w,
            wind[1][1] / w
        );
    }
    for (name, lon) in [
        ("S Africa", 25.0),
        ("N Australia", 135.0),
        ("India", 80.0),
        ("Amazon", -60.0),
    ] {
        let b = (((lon + 180.0) / 5.0) as usize).min(71);
        let row: Vec<i32> = (0..12).map(|m| cl.itcz[m][b].round() as i32).collect();
        println!("ITCZ lat by month at {name} ({lon}E): {row:?}");
    }
    // Ocean surface temperature at boundary-current and upwelling sites (approximate
    // observed SST climatology, °C: January, July). Diagnostic only.
    #[rustfmt::skip]
    let sites: [(&str, f64, f64, f64, f64); 10] = [
        ("NE Atlantic", 50.0, -20.0, 12.0, 16.0),
        ("Norwegian Sea", 66.0, 4.0, 7.0, 11.0),
        ("Gulf Stream", 38.0, -65.0, 19.0, 27.0),
        ("NW Pacific", 45.0, 160.0, 3.0, 13.0),
        ("NE Pacific", 45.0, -135.0, 10.0, 15.0),
        ("Eq W Pacific", 0.0, 160.0, 29.5, 29.5),
        ("Eq E Pacific", 0.0, -110.0, 25.0, 23.0),
        ("Peru", -15.0, -78.0, 21.0, 17.0),
        ("Canary", 25.0, -18.0, 19.0, 21.0),
        ("Benguela", -20.0, 10.0, 20.0, 16.0),
    ];
    // Subtropical coasts: humid east coasts, dry west coasts (approximate observed annual
    // precipitation, mm). Diagnostic only.
    #[rustfmt::skip]
    let coasts: [(&str, f64, f64, f64, f64, f64); 6] = [
        ("SE China", 22.0, 32.0, 105.0, 122.0, 1500.0),
        ("SE USA", 28.0, 36.0, -95.0, -78.0, 1300.0),
        ("E Australia", -35.0, -25.0, 148.0, 154.0, 1000.0),
        ("W Australia", -30.0, -20.0, 114.0, 125.0, 250.0),
        ("Namib", -28.0, -18.0, 12.0, 17.0, 100.0),
        ("Atacama", -28.0, -18.0, -71.0, -68.0, 30.0),
    ];
    for (name, la0, la1, lo0, lo1, obs) in coasts {
        let (mut p, mut w) = (0.0, 0.0);
        let mut pm = [0.0f64; 12];
        let mut wind = [[0.0f64; 2]; 2];
        for c in 0..n {
            let (lat, lon) = math::to_lat_lon(mesh.points[c]);
            if world.is_land(c) && lat >= la0 && lat <= la1 && lon >= lo0 && lon <= lo1 {
                let a = mesh.area[c];
                p += a * f64::from(cl.annual_precip(c));
                w += a;
                for m in 0..12 {
                    pm[m] += a * f64::from(cl.precip[c][m]);
                }
                for (k, m) in [0usize, 6].into_iter().enumerate() {
                    wind[k][0] += a * f64::from(cl.wind[c][m][0]);
                    wind[k][1] += a * f64::from(cl.wind[c][m][1]);
                }
            }
        }
        if std::env::var_os("EARTH_STRIPS").is_some() {
            let mut st = [(0.0f64, 0.0f64, 0.0f64); 8];
            for c in 0..n {
                let (lat, lon) = math::to_lat_lon(mesh.points[c]);
                if world.is_land(c) && lat >= la0 && lat <= la1 && lon >= lo0 && lon <= lo1 {
                    let k = (((lon - lo0) / (lo1 - lo0) * 8.0) as usize).min(7);
                    st[k].0 += mesh.area[c];
                    st[k].1 += mesh.area[c] * f64::from(cl.annual_precip(c));
                    st[k].2 += mesh.area[c] * f64::from(world.elevation[c]);
                }
            }
            let v: Vec<String> = st
                .iter()
                .map(|s| format!("{:.0}mm@{:.0}m", s.1 / s.0.max(1e-12), s.2 / s.0.max(1e-12)))
                .collect();
            println!("  strips {name}: {v:?}");
        }
        let w = w.max(1e-12);
        let pm: Vec<i64> = pm.iter().map(|v| (v / w).round() as i64).collect();
        println!(
            "coast {name:<12} P {:5.0} mm (obs ~{obs:.0})  P {pm:?}  wind Jan ({:.1}, {:.1}) Jul ({:.1}, {:.1})",
            p / w,
            wind[0][0] / w,
            wind[0][1] / w,
            wind[1][0] / w,
            wind[1][1] / w
        );
    }
    println!("ocean site       T Jan (obs)   T Jul (obs)   SST anomaly  current");
    for (name, lat, lon, oj, ol) in sites {
        let c = mesh.nearest(math::from_lat_lon(lat, lon), None) as usize;
        println!(
            "  {name:<14} {:5.1} ({oj:4.1})  {:5.1} ({ol:4.1})  {:+5.1}  {:.2} m/s{}",
            cl.temp[c][0],
            cl.temp[c][6],
            cl.sst_anomaly[c],
            (cl.current[c][0] * cl.current[c][0] + cl.current[c][1] * cl.current[c][1]).sqrt(),
            if world.is_land(c) { " (land)" } else { "" }
        );
    }
    let tropical_rain_lag = tropical_lag.iter().sum::<f64>() / tropical_lag.len() as f64;
    println!("mean tropical monsoon rain-peak lag {tropical_rain_lag:+.2} months");

    // Köppen shares.
    let mut ks = [0.0f64; koppen::KOPPEN_COUNT];
    let mut ks_na = [0.0f64; koppen::KOPPEN_COUNT];
    let (mut land, mut land_na) = (0.0, 0.0);
    for c in 0..n {
        let k = life.koppen[c];
        if (k as usize) < koppen::KOPPEN_COUNT {
            let a = mesh.area[c];
            ks[k as usize] += a;
            land += a;
            let (lat, _) = math::to_lat_lon(mesh.points[c]);
            if lat > -60.0 {
                ks_na[k as usize] += a;
                land_na += a;
            }
        }
    }
    // Where the polar classes sit: ET and EF share of all land per 10° band outside
    // Antarctica, and how much of the ET land stands above 1500 m (alpine tundra).
    {
        let mut line = String::from("polar classes by band (% of all land, ET/EF/ET>1.5km):");
        for lo in (-60..90).step_by(10).rev() {
            let (mut et, mut ef, mut alpine) = (0.0, 0.0, 0.0);
            for c in 0..n {
                let (lat, _) = math::to_lat_lon(mesh.points[c]);
                if lat < f64::from(lo) || lat >= f64::from(lo + 10) {
                    continue;
                }
                let a = mesh.area[c];
                match life.koppen[c] {
                    koppen::ET => {
                        et += a;
                        if world.elevation[c] > 1500.0 {
                            alpine += a;
                        }
                    }
                    koppen::EF => ef += a,
                    _ => {}
                }
            }
            if et + ef > 0.0 {
                let pct = |x: f64| 100.0 * x / land;
                line += &format!(" {lo}: {:.2}/{:.2}/{:.2}", pct(et), pct(ef), pct(alpine));
            }
        }
        println!("{line}");
    }
    let share = |v: &[f64], tot: f64, f: &dyn Fn(&str) -> bool| -> f64 {
        (0..koppen::KOPPEN_COUNT)
            .filter(|&k| f(koppen::koppen_code(k as u8)))
            .map(|k| v[k])
            .sum::<f64>()
            / tot
            * 100.0
    };
    type Group<'a> = (&'a str, f64, &'a dyn Fn(&str) -> bool);
    let groups: [Group; 12] = [
        ("A", 19.0, &|s| s.starts_with('A')),
        ("B", 30.2, &|s| s.starts_with('B')),
        ("C", 13.4, &|s| s.starts_with('C')),
        ("D", 24.6, &|s| s.starts_with('D')),
        ("E", 12.8, &|s| s.starts_with('E')),
        ("BW", f64::NAN, &|s| s.starts_with("BW")),
        ("BS", f64::NAN, &|s| s.starts_with("BS")),
        ("BWh", 14.2, &|s| s == "BWh"),
        ("Aw", 11.5, &|s| s == "Aw"),
        ("Cs", f64::NAN, &|s| s.starts_with("Cs")),
        ("ET", f64::NAN, &|s| s == "ET"),
        ("EF", f64::NAN, &|s| s == "EF"),
    ];
    println!("Koppen land share %   all land   excl. Antarctica   Peel 2007");
    let (mut bw, mut bs) = (0.0, 0.0);
    for (name, obs, f) in groups {
        let a = share(&ks, land, f);
        let b = share(&ks_na, land_na, f);
        if name == "BW" {
            bw = a;
        }
        if name == "BS" {
            bs = a;
        }
        println!("  {name:<4}               {a:6.1}     {b:6.1}             {obs:5.1}");
    }
    // Ice sheets.
    let ice_frac = |f: &dyn Fn(f64, f64) -> bool| -> f64 {
        let (mut iced, mut tot) = (0.0, 0.0);
        for c in 0..n {
            if !world.is_land(c) {
                continue;
            }
            let (lat, lon) = math::to_lat_lon(mesh.points[c]);
            if f(lat, lon) {
                tot += mesh.area[c];
                if ep.ice[c] >= 0.5 {
                    iced += mesh.area[c];
                }
            }
        }
        iced / tot.max(1e-12) * 100.0
    };
    let antarctic_ice = ice_frac(&|lat, _| lat < -60.0);
    let greenland_ice = ice_frac(&|lat, lon| {
        lat > 59.5 && lat < 84.0 && lon > -74.0 && lon < -11.0 && !(lat < 66.6 && lon < -55.0)
    });
    let other_ice = {
        let (mut a, mut t) = (0.0, 0.0);
        for c in 0..n {
            if !world.is_land(c) {
                continue;
            }
            let (lat, lon) = math::to_lat_lon(mesh.points[c]);
            let greenland = lat > 59.5 && lat < 84.0 && lon > -74.0 && lon < -11.0;
            if lat > -60.0 && !greenland {
                t += mesh.area[c];
                if ep.ice[c] >= 0.5 {
                    a += mesh.area[c];
                }
            }
        }
        a / t * 100.0
    };
    {
        let mut boxes: std::collections::BTreeMap<(i32, i32), (f64, f64)> = Default::default();
        for c in 0..n {
            let (lat, lon) = math::to_lat_lon(mesh.points[c]);
            let greenland = lat > 59.5 && lat < 84.0 && lon > -74.0 && lon < -11.0;
            if world.is_land(c) && ep.ice[c] >= 0.5 && lat > -60.0 && !greenland {
                let e = boxes
                    .entry((
                        (lat / 10.0).floor() as i32 * 10,
                        (lon / 20.0).floor() as i32 * 20,
                    ))
                    .or_default();
                e.0 += mesh.area[c] * 6371.0 * 6371.0;
                e.1 = e.1.max(f64::from(
                    cl.temp[c].iter().copied().fold(f32::MIN, f32::max),
                ));
            }
        }
        for ((la, lo), (a, tmax)) in boxes.into_iter().filter(|b| b.1.0 > 20_000.0) {
            println!("ice box lat {la} lon {lo}: {a:.0} km2, warmest month up to {tmax:.1} C");
        }
    }
    let biome_ice = {
        let (mut a, mut t) = (0.0, 0.0);
        for c in 0..n {
            if world.is_land(c) {
                t += mesh.area[c];
                if life.biome[c] == id::ICE {
                    a += mesh.area[c];
                }
            }
        }
        a / t * 100.0
    };
    println!(
        "ice sheets: Antarctica {antarctic_ice:.1}% of land >60S (obs ~99.7), Greenland {greenland_ice:.1}% (obs ~80); ice biome {biome_ice:.1}% of land (obs ~10.5); ice elsewhere {other_ice:.2}% of land (obs ~0.3)"
    );

    if let Some(dir) = std::env::var_os("EARTH_PNG_DIR") {
        render(&world, std::path::Path::new(&dir));
    }
    // Water balance (Budyko/Fu runoff): land runoff against precipitation. No erosion, so
    // the DEM is left as it is.
    let runoff_ratio = {
        let land: Vec<bool> = (0..n).map(|c| world.is_land(c)).collect();
        world.config.hydrology.erosion_strength = 0.0;
        worldcore::hydro::simulate(&mut world, &ctx).unwrap();
        let mesh = world.mesh.clone();
        let hy = world.hydro.as_ref().unwrap();
        let cl = world.climate.as_ref().unwrap();
        let (mut ro, mut p, mut a_tot, mut ro_dry, mut a_dry) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for c in 0..n {
            if !land[c] {
                continue;
            }
            let a = mesh.area[c];
            let pc = f64::from(cl.annual_precip(c));
            ro += a * f64::from(hy.runoff_mm[c]);
            p += a * pc;
            a_tot += a;
            if pc < 250.0 {
                ro_dry += a * f64::from(hy.runoff_mm[c]);
                a_dry += a;
            }
        }
        println!(
            "water balance: land runoff {:.0} mm/yr (obs ~270), runoff ratio {:.2} (obs 0.30-0.40), arid (P<250) runoff {:.0} mm",
            ro / a_tot,
            ro / p,
            ro_dry / a_dry.max(1e-12)
        );
        ro / p
    };
    Metrics {
        t_all_rmse,
        p_all_rmse,
        t_land_rmse,
        p_land_rmse,
        global_t: gt / ga,
        global_p: gp / ga,
        land_p: lp / la,
        tropical_rain_lag,
        bw,
        bs,
        antarctic_ice,
        greenland_ice,
        runoff_ratio,
    }
}

fn render(world: &World, dir: &std::path::Path) {
    use worldcore::render::{Layer, Sampler};
    std::fs::create_dir_all(dir).unwrap();
    world.warm_caches();
    let (w, h) = (1024u32, 512u32);
    for name in [
        "temperature",
        "precipitation",
        "koppen",
        "biome",
        "satellite",
        "ice",
        "temperature:0",
        "temperature:6",
        "precipitation:0",
        "precipitation:6",
    ] {
        let Some(layer) = Layer::parse(name) else {
            continue;
        };
        let mut s = Sampler::new(world);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for py in 0..h {
            let lat = 90.0 - (f64::from(py) + 0.5) * 180.0 / f64::from(h);
            for px in 0..w {
                let lon = -180.0 + (f64::from(px) + 0.5) * 360.0 / f64::from(w);
                rgba.extend_from_slice(&s.pixel(layer, math::from_lat_lon(lat, lon)));
            }
        }
        let path = dir.join(format!("earth_{}.png", name.replace(':', "_")));
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        println!("wrote {}", path.display());
    }
}

/// The height that counts as zero for the air column is Earth's own.
#[test]
fn earth_column_foot() {
    use worldcore::climate::atmosphere::{EARTH_COLUMN_FOOT_M, Radiative, column_foot};
    let world = earth_world();
    let lapse = Radiative::new(&world.config).lapse_rate;
    let heights: Vec<f64> = world.elevation.iter().map(|&z| f64::from(z)).collect();
    let foot = column_foot(&heights, &world.mesh.area, lapse);
    eprintln!("Earth's air column stands at {foot:.2} m");
    assert!((foot - EARTH_COLUMN_FOOT_M).abs() < 1.0, "{foot}");
}

#[test]
#[ignore = "slow Earth validation run; use --ignored --nocapture"]
fn earth_climate_validation() {
    let m = run();
    // Loose sanity bounds: the harness reports; these only catch gross regressions.
    assert!((m.global_t - OBS_GLOBAL[0]).abs() < 3.0, "{m:?}");
    assert!(m.t_all_rmse < 6.0 && m.t_land_rmse < 8.0, "{m:?}");
    assert!(m.p_all_rmse < 500.0 && m.p_land_rmse < 500.0, "{m:?}");
    assert!(m.global_p > 700.0 && m.global_p < 1300.0, "{m:?}");
    assert!(m.land_p > 500.0 && m.land_p < 1000.0, "{m:?}");
    assert!(m.tropical_rain_lag.abs() < 2.0, "{m:?}");
    assert!(m.bw > 5.0 && m.bs > 4.0, "{m:?}");
    assert!(m.antarctic_ice > 50.0, "{m:?}");
    assert!(m.runoff_ratio > 0.25 && m.runoff_ratio < 0.45, "{m:?}");
}
