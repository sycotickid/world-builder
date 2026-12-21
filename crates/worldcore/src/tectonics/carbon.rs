//! Long-term carbon cycle for `co2Evolution: tectonic` (SPEC §6.2 step 9; research R13).
//!
//! The ocean–atmosphere carbon reservoir turns over in ~10⁵ yr, far faster than a history
//! step, so CO₂ is solved as a **steady state** every [`UPDATE_MYR`]: the CO₂ at which the
//! silicate-weathering (plus seafloor-weathering) sink balances the net carbon input.
//!
//! * **Outgassing** from the simulated tectonics, relative to a present-Earth-like state:
//!   ridge production (young-seafloor area per Myr), arc magma flux, plume and flood-basalt
//!   flux, continental rifts and metamorphic decarbonation in rising collisional orogens.
//!   Mantle sources scale with the melt factor of secular cooling (`secular`).
//! * **Organic carbon burial** takes a share of the input (≈ 20 % today) that grows with
//!   continental erosion (sediment delivery; France-Lanord & Derry 1997).
//! * **Silicate weathering** per land cell follows Maher & Chamberlain (2014): solute flux
//!   `q·Ceq·x/(1+x)` with Damköhler number `x = e²·Dw/q`, so it is *runoff-limited* where
//!   water is scarce and *supply-limited* where fresh rock is scarce. `Dw` grows with the
//!   erosion / uplift rate (West 2012: fresh-mineral supply) and with temperature (Arrhenius,
//!   E = 63 kJ/mol); runoff grows ≈ 4.5 %/K (GEOCARB III RUN); `Ceq ∝ CO₂^0.3`; plant
//!   enhancement fades toward the C3 compensation point (≈ 100 ppm), a soft floor; frozen
//!   ground does not weather; basalt weathers ≈ 2.5× granite, carbonate cover shields the
//!   silicate beneath it.
//! * **Temperature and runoff** come from the cheap annual climate (`climate::quick`) on
//!   the history surface, shifted by 3 K per CO₂ doubling within the solve.
//!
//! CO₂ is found by bisection on ln CO₂ within [`CO2_MIN`, `CO2_MAX`] (fixed iteration
//! count). The user's `co2Ppm` is the start value and the level a present-Earth-like state
//! balances at, so presets keep their character while the plates move it.

use super::sim::{SimParams, SimState};
use super::strata::Lith;
use super::volcanism::{self, Source};
use super::{CrustType, is_cont};
use crate::climate::quick_annual;
use crate::math;
use crate::mesh::SphereMesh;

/// Interval (Myr) between carbon-cycle solves (each costs one cheap annual climate).
pub const UPDATE_MYR: f64 = 10.0;
/// Bounds of the steady-state CO₂ (ppm).
pub const CO2_MIN: f64 = 100.0;
pub const CO2_MAX: f64 = 10_000.0;

/// Warming per e-fold of CO₂ (K): 3 K per doubling.
const GAMMA: f64 = 3.0 / core::f64::consts::LN_2;
/// Silicate dissolution activation energy over R (K): 63 kJ/mol (Maher & Chamberlain).
const E_OVER_R: f64 = 63_000.0 / 8.314;
const T_REF_K: f64 = 288.15;
/// Runoff sensitivity to temperature (GEOCARB III `RUN`, per K).
const RUN: f64 = 0.045;
/// `τ` of Maher & Chamberlain's Damköhler number (e²).
const TAU: f64 = 7.389_056_098_930_65;
/// CO₂ exponent of the equilibrium solute concentration.
const BETA_CO2: f64 = 0.3;
/// C3 compensation point and half-saturation (ppm above it) of the plant factor.
const PLANT_C0: f64 = 100.0;
const PLANT_K: f64 = 60.0;
/// Share of the present carbon sink taken by seafloor (basalt) weathering.
const SEAFLOOR_SHARE: f64 = 0.1;
/// Present-day share of carbon input buried as organic carbon (δ¹³C mass balance).
const F_ORG_REF: f64 = 0.2;

/// Present-Earth-like references of the outgassing sources on the history mesh and their
/// shares of total outgassing. Each reference is the mean over default 600 Myr histories of
/// the seeds terraforge, alpha, kepler and beta (see `tests::calibration`), so the average
/// default history outgasses and weathers like the reference state that balances at `co2Ppm`.
/// Ridge production: young (< `RIDGE_WINDOW_MYR`) ocean floor as a surface fraction per Myr.
/// Only gaps where plates move apart start new floor (`sim`), so this is spreading alone.
/// The history runs ≈ 2× Earth's ≈ 0.0067 /Myr (3.4 km²/yr), so its own mean is the
/// reference.
const RIDGE_REF: f64 = 0.01331;
const RIDGE_WINDOW_MYR: f32 = 20.0;
/// Magma fluxes: Σ area × eruption rate (m/Myr) over the sphere's area.
const ARC_REF: f64 = 1.078;
const PLUME_REF: f64 = 0.219;
const RIFT_REF: f64 = 0.01237;
/// Metamorphic decarbonation: area share of rising orogen weighted by uplift / 100 m/Myr.
const OROGEN_REF: f64 = 0.00815;
const SHARES: [f64; 5] = [0.3, 0.35, 0.1, 0.1, 0.15];
/// Mean continental denudation of the reference state (m/Myr).
const EROSION_REF: f64 = 17.98;
/// Land weathering of the reference state at 280 ppm (model units).
const W_LAND_REF: f64 = 0.00635;

/// One carbon-cycle solve: the inputs and the steady state.
#[derive(Clone, Copy, Debug, Default)]
pub struct CarbonSolve {
    /// Source strengths relative to present Earth: ridge, arc, plume, rift, orogen.
    pub sources: [f64; 5],
    /// Raw (unnormalised) source measures, for calibration.
    pub raw: [f64; 5],
    /// Total outgassing relative to present Earth (after the secular melt factor).
    pub outgas: f64,
    /// Mean land denudation (m/Myr).
    pub erosion_m_myr: f64,
    /// Organic share of carbon burial.
    pub f_org: f64,
    /// Land weathering at 280 ppm in model units (calibration of `W_LAND_REF`).
    pub w_land_280: f64,
    /// Land area fraction.
    pub land: f64,
    /// Steady-state CO₂ (ppm) and global mean temperature (°C) there.
    pub co2_ppm: f64,
    pub temp_c: f64,
}

/// Temperature proxy (°C) before any solve: 14 °C at 280 ppm, 3 K per doubling.
pub fn temp_proxy_c(co2_ppm: f64) -> f64 {
    14.0 + 3.0 * math::log2(co2_ppm.max(1.0) / 280.0)
}

/// Per-step hook: fixed CO₂ when the cycle is off, else a steady-state solve every
/// [`UPDATE_MYR`] (CO₂ is held in between, so checkpoints resume exactly).
pub fn update(st: &mut SimState, mesh: &SphereMesh, params: &SimParams) {
    if !params.co2_tectonic {
        st.co2_ppm = params.co2_base;
        return;
    }
    let every = (UPDATE_MYR / params.dt).round().max(1.0) as u64;
    if !st.step.is_multiple_of(every) || st.surf.len() != mesh.len() {
        return;
    }
    let s = solve(st, mesh, params);
    st.co2_ppm = s.co2_ppm;
    st.global_temp_c = s.temp_c;
}

/// Weathering inputs of one land cell.
struct Land {
    area: f64,
    /// Annual-mean temperature (°C) at the climate's CO₂.
    t0: f64,
    /// Runoff (m/yr) at the climate's CO₂.
    q0: f64,
    /// Damköhler reaction-supply velocity at `T_REF_K` (m/yr).
    dw: f64,
    /// Lithology factor on `Ceq`.
    lith: f64,
}

/// Solute flux of one cell (model units per unit area) at CO₂ `c`, given the warming `dt`
/// (K) relative to the cell's climate.
fn cell_flux(l: &Land, c: f64, dt: f64) -> f64 {
    let t = l.t0 + dt;
    let frozen = math::smoothstep(-12.0, 2.0, t);
    if frozen <= 0.0 {
        return 0.0;
    }
    let q = (l.q0 * math::pow((1.0 + RUN * dt).max(0.2), 0.65)).max(1e-4);
    let k_t = math::exp(E_OVER_R * (1.0 / T_REF_K - 1.0 / (t + 273.15)));
    let x = TAU * l.dw * k_t / q;
    let ceq = math::pow(c / 280.0, BETA_CO2) * plants(c) * l.lith;
    ceq * q * x / (1.0 + x) * frozen
}

/// Biological weathering enhancement relative to 280 ppm: Michaelis–Menten in CO₂ above
/// the C3 compensation point (≈ 100 ppm). Starved plants weather little, which gives the
/// soft CO₂ floor of icehouses (Pagani et al. 2009).
fn plants(c: f64) -> f64 {
    let x = (c - PLANT_C0).max(0.0);
    let r = 280.0 - PLANT_C0;
    (x / (x + PLANT_K)) / (r / (r + PLANT_K))
}

/// Damköhler velocity (m/yr) from the denudation rate (m/Myr): 0.001 m/yr at ≤ 1 m/Myr,
/// rising log-linearly to 0.3 m/yr at ≥ 1 mm/yr (fresh-mineral supply).
fn damkohler(erosion_m_myr: f64) -> f64 {
    let s = ((math::log10(erosion_m_myr.max(1e-3)) - 0.0) / 3.0).clamp(0.0, 1.0);
    math::exp(math::ln(0.001) + s * math::ln(300.0))
}

/// Runoff (m/yr) from annual precipitation (mm/yr): ratio ≈ 0.17 at 300 mm, 0.4 at
/// 1000 mm, 0.62 at 2500 mm (a Budyko-like curve).
fn runoff_m(p_mm: f64) -> f64 {
    let p = p_mm.max(0.0);
    p * p / (p + 1500.0) / 1000.0
}

/// Weathering of a reference land cell (15 °C at 280 ppm, 0.4 m/yr runoff, the reference
/// denudation (`EROSION_REF`), granite): scales outgassing so present-Earth tectonics balance at `co2Ppm`.
fn reference_sink(c: f64) -> f64 {
    let l = Land {
        area: 1.0,
        t0: 15.0,
        q0: 0.4,
        dw: damkohler(EROSION_REF),
        lith: 1.0,
    };
    let dt = GAMMA * math::ln(c / 280.0);
    (1.0 - SEAFLOOR_SHARE) * cell_flux(&l, c, dt) / cell_flux(&l, 280.0, 0.0)
        + SEAFLOOR_SHARE * math::pow(c / 280.0, 0.25)
}

/// Steady-state carbon cycle for the current state.
pub fn solve(st: &SimState, mesh: &SphereMesh, params: &SimParams) -> CarbonSolve {
    let n = mesh.len();
    let total: f64 = mesh.area.iter().sum();
    let elev: Vec<f32> = (0..n).map(|c| st.surf[c] - st.sea_level).collect();
    let clim_co2 = st.co2_ppm.clamp(CO2_MIN, CO2_MAX);
    let clim = quick_annual(&params.world, mesh, &elev, clim_co2);

    // Outgassing sources.
    let mut raw = [0.0f64; 5];
    for c in 0..n {
        let a = mesh.area[c];
        if !is_cont(st.crust[c]) && st.age[c] < RIDGE_WINDOW_MYR {
            raw[0] += a;
        }
        if let Some(v) = st.volc.get(c) {
            let f = f64::from(v.flux) * a;
            match Source::from_u8(v.source) {
                Source::Arc => raw[1] += f,
                Source::Hotspot | Source::FloodBasalt => raw[2] += f,
                Source::Rift => raw[3] += f,
                Source::None => {}
            }
        }
        if st.crust[c] == CrustType::Orogen as u8 {
            let rate = f64::from(st.upl.get(c).copied().unwrap_or(0.0)) / 20.0;
            raw[4] += a * (rate / 100.0).clamp(0.0, 3.0);
        }
    }
    raw[0] /= total * f64::from(RIDGE_WINDOW_MYR);
    for r in &mut raw[1..] {
        *r /= total;
    }
    let refs = [RIDGE_REF, ARC_REF, PLUME_REF, RIFT_REF, OROGEN_REF];
    let mut sources = [0.0; 5];
    let mut outgas = 0.0;
    for i in 0..5 {
        sources[i] = (raw[i] / refs[i]).min(8.0);
        // Mantle melt sources scale with the secular melt factor; metamorphism does not.
        let melt = if i < 4 { params.degas } else { 1.0 };
        outgas += SHARES[i] * sources[i] * melt;
    }

    // Land cells.
    let mut land = Vec::new();
    let (mut ero, mut la) = (0.0, 0.0);
    for c in 0..n {
        let h = f64::from(elev[c]);
        if h < 0.0 {
            continue;
        }
        let a = mesh.area[c];
        let up = f64::from(st.upl.get(c).copied().unwrap_or(0.0)).max(0.0) / 20.0;
        let e = up + 0.02 * h;
        ero += a * e;
        la += a;
        let v = st.volc.get(c).copied().unwrap_or_default();
        let lith = match volcanism::rock_class(v.pile, v.silicic) {
            1 => 2.5,
            2 => 1.6,
            _ => match st.strata.get(c).map(|s| s.top()) {
                Some(Lith::Basalt) => 2.5,
                Some(Lith::Carbonate | Lith::Evaporite) => 0.3,
                _ => 1.0,
            },
        };
        land.push(Land {
            area: a / total,
            t0: f64::from(clim.temp[c]),
            q0: runoff_m(f64::from(clim.precip_mm_yr[c])),
            dw: damkohler(e),
            lith,
        });
    }
    let erosion = if la > 0.0 { ero / la } else { 0.0 };
    let f_org = F_ORG_REF * math::pow((erosion / EROSION_REF).max(1e-3), 0.4).clamp(0.5, 1.75);
    let w_land = |c: f64| {
        let dt = GAMMA * math::ln(c / clim_co2);
        land.iter()
            .map(|l| l.area * cell_flux(l, c, dt))
            .sum::<f64>()
    };
    let ridge = sources[0] * params.degas;
    let sink = |c: f64| {
        (1.0 - SEAFLOOR_SHARE) * w_land(c) / W_LAND_REF
            + SEAFLOOR_SHARE * ridge.max(0.05) * math::pow(c / 280.0, 0.25)
    };
    let source = outgas * (1.0 - f_org) / (1.0 - F_ORG_REF) * reference_sink(params.co2_base);

    // Bisection on ln CO₂ (the sink grows monotonically with CO₂).
    let (mut lo, mut hi) = (math::ln(CO2_MIN), math::ln(CO2_MAX));
    for _ in 0..30 {
        let mid = 0.5 * (lo + hi);
        if sink(math::exp(mid)) > source {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let co2 = math::exp(0.5 * (lo + hi));
    CarbonSolve {
        sources,
        raw,
        outgas,
        erosion_m_myr: erosion,
        f_org,
        w_land_280: w_land(280.0),
        land: la / total,
        co2_ppm: co2,
        temp_c: f64::from(clim.global_mean_c) + GAMMA * math::ln(co2 / clim_co2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Co2Evolution, Quality, WorldConfig};
    use crate::history::History;
    use crate::progress::Ctx;

    fn cfg(seed: &str) -> WorldConfig {
        let mut c = WorldConfig {
            seed: seed.into(),
            quality: Quality::Draft,
            ..Default::default()
        };
        c.atmosphere.co2_evolution = Co2Evolution::Tectonic;
        c
    }

    #[test]
    fn fixed_mode_holds_the_configured_co2() {
        let mut c = cfg("carbon-fixed");
        c.atmosphere.co2_evolution = Co2Evolution::Fixed;
        c.atmosphere.co2_ppm = 415.0;
        let mut h = History::new(&c);
        h.run(0, 30.0, &Ctx::silent()).unwrap();
        assert!(h.frames(0).iter().all(|f| f.metrics.co2_ppm == 415.0));
    }

    #[test]
    fn steady_state_follows_outgassing_and_weathering() {
        let c = cfg("carbon-response");
        let mut h = History::new(&c);
        h.run(0, 60.0, &Ctx::silent()).unwrap();
        let params = SimParams::from_config(&c);
        let st = h.branches[0].head.clone();
        let t = std::time::Instant::now();
        let base = solve(&st, &h.mesh, &params);
        eprintln!("carbon solve {:.1?}: {base:?}", t.elapsed());
        assert!((CO2_MIN..=CO2_MAX).contains(&base.co2_ppm), "{base:?}");
        assert!(base.temp_c.is_finite());
        // The history itself moved CO₂ and the temperature metric with it.
        let fr = h.frames(0);
        let last = &fr.last().unwrap().metrics;
        assert!(last.co2_ppm != c.atmosphere.co2_ppm);
        assert!((last.est_global_temp_c - temp_proxy_c(last.co2_ppm)).abs() < 15.0);

        // More volcanism → more CO₂.
        let mut hot = st.clone();
        for v in &mut hot.volc {
            v.flux *= 2.0;
        }
        let s_hot = solve(&hot, &h.mesh, &params);
        assert!(
            s_hot.co2_ppm > base.co2_ppm * 1.1,
            "{} vs {}",
            s_hot.co2_ppm,
            base.co2_ppm
        );

        // Faster uplift and erosion (fresh rock) → more weathering → less CO₂.
        let mut up = st.clone();
        for u in &mut up.upl {
            *u = u.abs() * 3.0 + 200.0;
        }
        let s_up = solve(&up, &h.mesh, &params);
        assert!(
            s_up.co2_ppm < base.co2_ppm * 0.9,
            "{} vs {}",
            s_up.co2_ppm,
            base.co2_ppm
        );

        // A young, hot mantle degasses more.
        let mut young = params.clone();
        young.degas = 1.8;
        assert!(solve(&st, &h.mesh, &young).co2_ppm > base.co2_ppm);

        // The configured CO₂ sets the balance level of the same tectonics.
        let mut hi = c.clone();
        hi.atmosphere.co2_ppm = 1120.0;
        let s_hi = solve(&st, &h.mesh, &SimParams::from_config(&hi));
        assert!(
            s_hi.co2_ppm > base.co2_ppm * 2.0,
            "{} vs {}",
            s_hi.co2_ppm,
            base.co2_ppm
        );
    }

    #[test]
    fn carbon_and_secular_cooling_resume_exactly_and_feed_the_climate() {
        let mut c = cfg("carbon-resume");
        c.tectonics.secular_cooling = crate::config::SecularCooling::Sluggish;
        c.tectonics.planet_age_gyr = 2.5;
        let mut h = History::new(&c);
        h.run(0, 50.0, &Ctx::silent()).unwrap();
        let resumed = h.state_at(0, 34.0);
        let fresh = History::new(&c);
        let mut st = fresh.state_at(0, 0.0);
        let params = SimParams::from_config(&c);
        while st.time_myr + 1e-9 < 34.0 {
            st.step(&fresh.mesh, &params, fresh.branches[0].key);
        }
        assert_eq!(resumed, st);
        let w = h.finish_terrain(0, 50.0, &c);
        let co2 = h.branches[0].head.co2_ppm;
        assert_eq!(w.geology.as_ref().unwrap().co2_ppm, Some(co2));
        assert_eq!(w.co2_ppm(), co2);
    }

    /// CO₂ and temperature curves plus run time, tectonic vs. fixed (for the PR / SPEC).
    /// `cargo test --release carbon_curves -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn carbon_curves() {
        for seed in ["curve-a", "curve-b", "curve-c"] {
            let mut c = cfg(seed);
            c.timeline.duration_myr = 600.0;
            let mut fixed = c.clone();
            fixed.atmosphere.co2_evolution = Co2Evolution::Fixed;
            let t0 = std::time::Instant::now();
            let mut hf = History::new(&fixed);
            hf.run(0, 600.0, &Ctx::silent()).unwrap();
            let tf = t0.elapsed();
            let t1 = std::time::Instant::now();
            let mut h = History::new(&c);
            h.run(0, 600.0, &Ctx::silent()).unwrap();
            let tt = t1.elapsed();
            let line: Vec<String> = h
                .frames(0)
                .iter()
                .filter(|f| (f.time_myr / 25.0).fract().abs() < 1e-6)
                .map(|f| {
                    format!(
                        "{:.0}:{:.0}/{:.1}",
                        f.time_myr, f.metrics.co2_ppm, f.metrics.est_global_temp_c
                    )
                })
                .collect();
            eprintln!(
                "{seed} fixed {tf:.2?} tectonic {tt:.2?}\n  {}",
                line.join(" ")
            );
            for mode in [
                crate::config::SecularCooling::Sluggish,
                crate::config::SecularCooling::Conventional,
            ] {
                let mut s = c.clone();
                s.tectonics.secular_cooling = mode;
                s.tectonics.planet_age_gyr = 2.6;
                let mut h = History::new(&s);
                h.run(0, 600.0, &Ctx::silent()).unwrap();
                let line: Vec<String> = h
                    .frames(0)
                    .iter()
                    .filter(|f| (f.time_myr / 100.0).fract().abs() < 1e-6)
                    .map(|f| {
                        format!(
                            "{:.0}:{:.0}/{:.1}/{:.1}cm",
                            f.time_myr,
                            f.metrics.co2_ppm,
                            f.metrics.est_global_temp_c,
                            f.metrics.mean_plate_speed_cm_yr
                        )
                    })
                    .collect();
                eprintln!("  {mode:?} (age 2.0→2.6 Gyr): {}", line.join(" "));
            }
        }
    }

    /// Prints the raw source measures and land weathering over default histories of the
    /// relief-gate seeds, sampled every 10 Myr after a 50 Myr spin-up; the means set the
    /// `*_REF` constants. `cargo test --release calibration -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn calibration() {
        let mut cols: Vec<Vec<f64>> = vec![Vec::new(); 8];
        for seed in ["terraforge", "alpha", "kepler", "beta"] {
            let c = cfg(seed);
            let mut h = History::new(&c);
            let params = SimParams::from_config(&c);
            for k in 1..=60 {
                h.run(0, f64::from(k) * 10.0, &Ctx::silent()).unwrap();
                let st = &h.branches[0].head;
                let s = solve(st, &h.mesh, &params);
                eprintln!(
                    "{seed} t={:>4} raw={:.4?} src={:.2?} ero={:.1} land={:.2} w280={:.5} co2={:.0} T={:.1}",
                    st.time_myr,
                    s.raw,
                    s.sources,
                    s.erosion_m_myr,
                    s.land,
                    s.w_land_280,
                    s.co2_ppm,
                    s.temp_c
                );
                if k > 5 {
                    for i in 0..5 {
                        cols[i].push(s.raw[i]);
                    }
                    cols[5].push(s.erosion_m_myr);
                    cols[6].push(s.w_land_280);
                    cols[7].push(s.co2_ppm);
                }
            }
        }
        for (i, col) in cols.iter_mut().enumerate() {
            col.sort_by(f64::total_cmp);
            let mean = col.iter().sum::<f64>() / col.len() as f64;
            eprintln!("col {i}: median {:.5} mean {:.5}", col[col.len() / 2], mean);
        }
    }
}
