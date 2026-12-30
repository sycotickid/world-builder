//! Climatic water balance: monthly temperature/precipitation (from the climate stage or a
//! synthetic latitude climate), Thornthwaite PET, Budyko–Fu runoff and open-water
//! evaporation.

use rayon::prelude::*;

use crate::climate::icesheet::SURFACE_RISE;
use crate::graph;
use crate::math;
use crate::world::World;

/// Environmental lapse rate (°C per m).
const LAPSE: f64 = 0.0065;
/// Fu-curve parameter ω (global catchment mean, Zhang et al. 2004).
const FU_OMEGA: f64 = 2.6;
/// Extra open-water evaporation in fully arid climates (fraction of the temperature-based
/// estimate).
const ARID_EVAP_BOOST: f64 = 0.6;

/// Ice and frozen ground lose this much to the air by sublimation (mm/yr): tens of mm on
/// Antarctica's margins, a few mm on its cold plateau.
const SUBLIMATION_MM: f64 = 10.0;

#[derive(Clone)]
pub(super) struct Water {
    /// Annual runoff (mm/yr).
    pub runoff_mm: Vec<f32>,
    /// `runoff_mm` before ice carries any of it away.
    pub ground_runoff_mm: Vec<f32>,
    /// Annual precipitation (mm/yr); without an ocean, 0 where no month thaws.
    pub precip_mm: Vec<f32>,
    /// Annual open-water evaporation (mm/yr), including `lake_evaporation_factor`.
    pub lake_evap_mm: Vec<f32>,
    /// Annual mean temperature (°C) at the current surface.
    pub temp_ann: Vec<f32>,
    /// Height (m) of the ice surface above the bed where ice covers the cell: an ice sheet,
    /// or firn (height 0) where no month thaws.
    pub ice: Vec<Option<f32>>,
    /// Meltwater that ice leaves on each ice-free cell at its margin (m³/s).
    pub melt_m3s: Vec<f64>,
}

/// Synthetic annual mean sea-level temperature (°C) by latitude.
fn synth_temp(lat: f64) -> f64 {
    let a = lat.abs();
    28.0 - 0.003 * a * a - 0.25 * a
}

/// Synthetic annual precipitation (mm) by latitude: wet tropics and mid-latitude storm
/// tracks, dry subtropics and poles.
fn synth_precip(lat: f64) -> f64 {
    let a = lat.abs();
    let t = lat / 12.0;
    let m = (a - 55.0) / 14.0;
    let s = (a - 25.0) / 8.0;
    (250.0 + 1800.0 * math::exp(-t * t) + 800.0 * math::exp(-m * m))
        * (1.0 - 0.5 * math::exp(-s * s))
}

/// Fu's (1981) form of the Budyko curve: annual ET/P for the aridity index φ = PET/P.
fn fu_et_ratio(phi: f64, omega: f64) -> f64 {
    if phi <= 0.0 {
        return 0.0;
    }
    (1.0 + phi - math::pow(1.0 + math::pow(phi, omega), 1.0 / omega)).clamp(0.0, 1.0)
}

/// Annual (runoff, open-water evaporation) in mm from monthly T (°C), P (mm).
///
/// Runoff is anchored to the Budyko curve in Fu's form with the global ω = 2.6
/// (Fu 1981; Zhang et al. 2004): `R = P·(1 − ET/P)`. A monthly bucket put cold, seasonal
/// climates far above the curve (snowmelt soaked into the soil and evaporated in summer),
/// while catchments plot near it worldwide. Where no month thaws, PET is 0 and all
/// precipitation leaves as ice (`ice`).
fn bucket(t: &[f64; 12], p: &[f64; 12], lat_deg: f64, tilt_deg: f64) -> (f64, f64) {
    let pet: f64 = crate::biome::pet_thornthwaite_f64(t, lat_deg, tilt_deg)
        .iter()
        .sum();
    let p_ann: f64 = p.iter().sum();
    let runoff = if p_ann > 0.0 {
        p_ann * (1.0 - fu_et_ratio(pet / p_ann, FU_OMEGA))
    } else {
        0.0
    };
    let evap_t: f64 = t
        .iter()
        .map(|&x| if x > 0.0 { 20.0 + 5.5 * x } else { 0.0 })
        .sum();
    // Dry air over desert lakes (advection, the oasis effect) evaporates far more than
    // the temperature alone suggests: up to `ARID_EVAP_BOOST` more where P ≪ E.
    let dry = if evap_t > 0.0 {
        (1.0 - p_ann / evap_t).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (runoff, evap_t * (1.0 + ARID_EVAP_BOOST * dry))
}

/// [`bucket`] on a planet without an ocean, with the precipitation that can run off. All
/// rain and snow there comes from the land and its lakes and must return to the air from
/// them. Winter snow melts with the next thaw, but where no month thaws it stays ice and
/// sublimates: no glacier carries it to a sea.
/// Lakes lose at least what the soil beside them could (PET), whatever the
/// `lake_evaporation_factor`, because evaporation is their only outlet.
fn closed_bucket(
    t: &[f64; 12],
    p: &mut [f64; 12],
    lat_deg: f64,
    tilt_deg: f64,
    evap_factor: f64,
) -> (f64, f64) {
    let thaws = t.iter().any(|&t| t > 0.0);
    if !thaws {
        p.fill(0.0);
    }
    let (runoff, evap) = bucket(t, p, lat_deg, tilt_deg);
    let pet: f64 = crate::biome::pet_thornthwaite_f64(t, lat_deg, tilt_deg)
        .iter()
        .sum();
    (runoff, (evap * evap_factor).max(pet) + SUBLIMATION_MM)
}

/// Water balance on surface `h` (m). `ref_elev` is the surface the climate fields were
/// computed for (temperatures are lapse-rate corrected for elevation changes).
pub(super) fn balance(world: &World, h: &[f64], ref_elev: &[f32]) -> Water {
    let mesh = &world.mesh;
    let n = mesh.len();
    let evap_factor = world.config.hydrology.lake_evaporation_factor.max(0.0);
    let tilt = world.config.planet.axial_tilt_deg;
    let oceanless = h.iter().all(|&e| e >= 0.0);
    let climate = world
        .climate
        .as_ref()
        .filter(|c| c.temp.len() == n && c.precip.len() == n);
    // Continentality for the synthetic climate: drier far from the sea.
    let coast_km: Vec<f32> = if climate.is_none() {
        let r = world.radius_km();
        graph::distance_field(mesh, (0..n).filter(|&c| h[c] < 0.0), |_| true, 3000.0 / r)
            .into_iter()
            .map(|d| {
                if d.is_finite() {
                    (f64::from(d) * r) as f32
                } else {
                    3000.0
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    let sheet = climate
        .map(|c| c.ice_thickness.as_slice())
        .filter(|thickness| thickness.len() == n);
    let rows: Vec<(f32, f32, f32, f32, Option<f32>)> = (0..n)
        .into_par_iter()
        .map(|c| {
            let p3 = mesh.points[c];
            let lat_rad = math::asin(p3[2].clamp(-1.0, 1.0));
            let lat = lat_rad.to_degrees();
            let land_h = h[c].max(0.0);
            let mut t = [0.0; 12];
            let mut p = [0.0; 12];
            if let Some(cl) = climate {
                let dz = land_h - f64::from(ref_elev[c]).max(0.0);
                for m in 0..12 {
                    t[m] = f64::from(cl.temp[c][m]) - LAPSE * dz;
                    p[m] = f64::from(cl.precip[c][m]).max(0.0);
                }
            } else {
                let tann = synth_temp(lat) - LAPSE * land_h;
                let amp = 0.25 * lat.abs();
                let sign = if lat >= 0.0 { 1.0 } else { -1.0 };
                let cont = 0.4 + 0.6 * math::exp(-f64::from(coast_km[c]) / 1200.0);
                let pann = synth_precip(lat) * cont;
                for m in 0..12 {
                    t[m] = tann - sign * amp * math::cos(math::TAU * m as f64 / 12.0);
                    p[m] = pann / 12.0;
                }
            }
            let (ro, ev) = if oceanless {
                closed_bucket(&t, &mut p, lat, tilt, evap_factor)
            } else {
                let (ro, ev) = bucket(&t, &p, lat, tilt);
                (ro, ev * evap_factor)
            };
            let tann = t.iter().sum::<f64>() / 12.0;
            let thickness = sheet.map_or(0.0, |thickness| thickness[c]);
            let iced = h[c] >= 0.0 && (thickness > 0.0 || t.iter().all(|&t| t <= 0.0));
            (
                ro as f32,
                p.iter().sum::<f64>() as f32,
                ev as f32,
                tann as f32,
                iced.then_some(SURFACE_RISE as f32 * thickness),
            )
        })
        .collect();
    Water {
        ground_runoff_mm: rows.iter().map(|r| r.0).collect(),
        runoff_mm: rows.iter().map(|r| r.0).collect(),
        precip_mm: rows.iter().map(|r| r.1).collect(),
        lake_evap_mm: rows.iter().map(|r| r.2).collect(),
        temp_ann: rows.iter().map(|r| r.3).collect(),
        ice: rows.iter().map(|r| r.4).collect(),
        melt_m3s: vec![0.0; n],
    }
}

/// Converts mm/yr over `area_km2` into m³/s.
pub(super) fn mm_to_m3s(mm: f64, area_km2: f64) -> f64 {
    mm * area_km2 * 1000.0 / 31_557_600.0
}

#[cfg(test)]
mod budyko {
    use super::{FU_OMEGA, SUBLIMATION_MM, bucket, closed_bucket, fu_et_ratio};
    use crate::biome::pet_thornthwaite_f64;
    use crate::math;

    /// Runoff follows the Budyko limits: energy-limited climates lose ≈ PET and shed the
    /// rest, water-limited ones evaporate almost everything, and frozen ones run off all
    /// precipitation as glacier discharge.
    #[test]
    fn runoff_follows_budyko_fu() {
        let (lat, tilt) = (30.0, 23.44);
        for t_ann in [-25.0, 5.0, 15.0, 25.0] {
            let t: [f64; 12] = std::array::from_fn(|m| {
                t_ann - 8.0 * math::cos(math::TAU * (m as f64 + 0.5) / 12.0)
            });
            let pet: f64 = pet_thornthwaite_f64(&t, lat, tilt).iter().sum();
            let mut last = 0.0;
            for p_ann in [100.0, 500.0, 1000.0, 2000.0, 4000.0] {
                let (ro, _) = bucket(&t, &[p_ann / 12.0; 12], lat, tilt);
                let et = p_ann - ro;
                assert!(ro >= last - 1e-9, "runoff grows with P");
                last = ro;
                assert!(
                    et <= pet + 1e-6 && et <= p_ann + 1e-6,
                    "ET within both limits"
                );
                let phi = pet / p_ann;
                let want = 1.0 - fu_et_ratio(phi, FU_OMEGA);
                assert!((ro / p_ann - want).abs() < 1e-9);
                if pet == 0.0 {
                    assert!((ro - p_ann).abs() < 1e-9, "frozen: all P runs off");
                }
            }
        }
        // Anchor: φ = 1 gives ET/P ≈ 0.69 at ω = 2.6 (runoff ratio ≈ 0.31).
        assert!((fu_et_ratio(1.0, FU_OMEGA) - 0.695).abs() < 0.005);
        assert!(fu_et_ratio(5.0, FU_OMEGA) > 0.97);
        assert!(fu_et_ratio(0.2, FU_OMEGA) > 0.19 && fu_et_ratio(0.2, FU_OMEGA) < 0.2);
    }

    /// Without an ocean, snow of the frost months runs off with the thaw as it does
    /// elsewhere. Only ground that never thaws keeps it.
    #[test]
    fn winter_snow_without_an_ocean_melts_unless_no_month_thaws() {
        let (lat, tilt) = (50.0, 23.44);
        let year = |t_ann: f64| -> [f64; 12] {
            std::array::from_fn(|m| t_ann - 15.0 * math::cos(math::TAU * (m as f64 + 0.5) / 12.0))
        };
        let snow = [60.0; 12];
        for t_ann in [-10.0, 0.0, 10.0] {
            let t = year(t_ann);
            assert!(t.iter().any(|&t| t <= 0.0) && t.iter().any(|&t| t > 0.0));
            let mut p = snow;
            let (runoff, loss) = closed_bucket(&t, &mut p, lat, tilt, 1.0);
            let (expected, evaporation) = bucket(&t, &snow, lat, tilt);
            assert_eq!((p, runoff), (snow, expected), "{t_ann} °C");
            assert!(runoff > 0.0 && loss >= evaporation);
        }
        let mut p = snow;
        let frozen = closed_bucket(&year(-20.0), &mut p, lat, tilt, 1.0);
        assert_eq!((p, frozen), ([0.0; 12], (0.0, SUBLIMATION_MM)));
    }
}
