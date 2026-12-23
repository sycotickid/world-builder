//! Ocean-floor production diagnostics (research R24).
//!
//! `cargo run -p terraforge-worldcore --release --example ridge_diag -- [seed] [myr] [every]`
//!
//! Steps a Standard plate history and prints, every `every` Myr (means over the steps since
//! the last line, areas scaled to Earth's radius):
//! - `young`: ocean floor younger than 10 Myr per Myr, the scorecard's production C₀;
//! - `net`: Σ over plate pairs of the net opening flux across their shared boundary. For rigid
//!   plates this depends only on where the boundary ends (the flux of a rotation field across
//!   a curve is the difference of its stream function between the ends), not on how ragged
//!   the boundary is, so it is the production the plate motions call for;
//! - `gross`: Σ of the opening flux over boundary cells with opening > 0, which also counts
//!   the opening half of every cell-scale zig-zag, and `close`, its converging counterpart;
//! - `ridgeL`: length of boundary opening faster than 0.5 cm/yr, and `uFull` its mean
//!   full spreading rate. Each boundary cell takes the normal toward its other-plate
//!   neighbours and stands for half of √area of boundary (a boundary is seen from both sides);
//! - the area-weighted median plate RMS speed, mean and 99th-percentile seafloor age.
//! - `made`: new ocean floor per Myr (cells no older than one step), and `cons`, the floor
//!   consumed (`made` less the change in ocean area);
//! - `ocean`: ocean share of the surface, `sea`: sea level on the isostasy datum (m), and `sc`:
//!   1 while a supercontinent is assembled.
//! - With `EVENTS=1`, the tectonic events of each interval by kind.
//! - With `OLD_FLOOR=1`, where ocean floor older than 180 Myr sits: its share of the floor, the
//!   share in oceanic regions enclosed by their own plate's continent, and its distance in cells
//!   to its plate's edge and to its own coast.

use std::collections::BTreeMap;

use worldcore::config::WorldConfig;
use worldcore::history::History;
use worldcore::math::{self, Vec3};
use worldcore::mesh::SphereMesh;
use worldcore::tectonics::ledger::Rates;
use worldcore::tectonics::sim::{SimParams, SimState, back_arc_basins};
use worldcore::tectonics::{is_cont, rad_per_myr_to_cm_per_yr};

/// Opening rate (cm/yr) above which a boundary counts as a spreading ridge.
const RIDGE_CM_YR: f64 = 0.5;

#[derive(Default)]
struct Sums {
    steps: f64,
    young: f64,
    net: f64,
    gross: f64,
    close: f64,
    ridge_km: f64,
    ridge_flux: f64,
    made: f64,
    consumed: f64,
}

fn main() {
    let mut a = std::env::args().skip(1);
    let seed = a.next().unwrap_or_else(|| "terraforge".into());
    let myr: f64 = a.next().and_then(|s| s.parse().ok()).unwrap_or(400.0);
    let every: f64 = a.next().and_then(|s| s.parse().ok()).unwrap_or(50.0);
    let mut cfg = WorldConfig {
        seed: seed.clone(),
        ..Default::default()
    };
    cfg.timeline.duration_myr = myr;
    let h = History::new(&cfg);
    let mesh = h.mesh.clone();
    let mut st = h.branches[0].head.clone();
    let key = h.branches[0].key;
    let params = SimParams::from_config(&cfg);
    let r = params.radius_km;
    let earth_len = 6371.0 / r;
    let n = mesh.len();
    let km2 = |sr: f64| sr * (r * earth_len).powi(2);
    println!(
        "seed {seed}, {n} cells, radius {r:.0} km, dt {} Myr",
        params.dt
    );
    println!(
        "{:>5} {:>3} | {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} | {:>6} {:>5} | {:>5} {:>5} {:>4} | {:>5} {:>5} {:>2}",
        "t",
        "pl",
        "young",
        "made",
        "cons",
        "net",
        "gross",
        "close",
        "ridgeL",
        "uFull",
        "speed",
        "meanA",
        "p99",
        "ocean",
        "sea",
        "sc"
    );
    let ocean_area = |st: &SimState| -> f64 {
        km2((0..n)
            .filter(|&c| !is_cont(st.crust[c]))
            .map(|c| mesh.area[c])
            .sum::<f64>())
    };
    let mut ocean_before = ocean_area(&st);
    let mut sums = Sums::default();
    let mut next_print = every;
    let mut ledger_prev = st.ledger;
    while st.time_myr + 1e-9 < myr {
        st.step(&mesh, &params, key);
        sums.steps += 1.0;
        let made = km2((0..n)
            .filter(|&c| !is_cont(st.crust[c]) && f64::from(st.age[c]) <= params.dt + 1e-6)
            .map(|c| mesh.area[c])
            .sum::<f64>())
            / (params.dt * 1.0e6);
        let ocean_now = ocean_area(&st);
        sums.made += made;
        sums.consumed += made - (ocean_now - ocean_before) / (params.dt * 1.0e6);
        ocean_before = ocean_now;
        sums.young += km2((0..n)
            .filter(|&c| !is_cont(st.crust[c]) && st.age[c] < 10.0)
            .map(|c| mesh.area[c])
            .sum::<f64>())
            / 10.0e6;
        let mut pair = BTreeMap::<(u16, u16), f64>::new();
        for c in 0..n {
            let p = st.plate[c];
            let pc = mesh.points[c];
            let mut normal = [0.0; 3];
            let mut other = None;
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if st.plate[nb] != p {
                    normal = math::add(normal, tangent(pc, mesh.points[nb]));
                    other = Some(st.plate[nb]);
                }
            }
            let Some(q) = other else { continue };
            if math::len(normal) < 1e-12 {
                continue;
            }
            let rel = math::sub(
                st.plates[q as usize].velocity(pc),
                st.plates[p as usize].velocity(pc),
            );
            let open_cm = rad_per_myr_to_cm_per_yr(math::dot(rel, math::normalize(normal)), r);
            let len_km = 0.5 * mesh.area[c].sqrt() * r * earth_len;
            // cm/yr × km = 1e-5 km²/yr.
            let flux = open_cm * 1.0e-5 * len_km;
            *pair.entry((p.min(q), p.max(q))).or_insert(0.0) += flux;
            if open_cm > 0.0 {
                sums.gross += flux;
            } else {
                sums.close -= flux;
            }
            if open_cm > RIDGE_CM_YR {
                sums.ridge_km += len_km;
                sums.ridge_flux += open_cm * len_km;
            }
        }
        sums.net += pair.values().map(|v| v.max(0.0)).sum::<f64>();
        if st.time_myr + 1e-9 < next_print {
            continue;
        }
        next_print += every;
        let k = sums.steps;
        let (mean_age, p99) = age_stats(&mesh, &st);
        println!(
            "{:>5.0} {:>3} | {:>5.2} {:>5.2} {:>5.2} {:>5.2} {:>5.2} {:>5.2} | {:>6.0} {:>5.2} | {:>5.2} {:>5.1} {:>4.0} | {:>5.3} {:>5.0} {:>2}",
            st.time_myr,
            st.alive_plates(),
            sums.young / k,
            sums.made / k,
            sums.consumed / k,
            sums.net / k,
            sums.gross / k,
            sums.close / k,
            sums.ridge_km / k,
            sums.ridge_flux / sums.ridge_km.max(1e-9),
            median_speed(&mesh, &st, r),
            mean_age,
            p99,
            ocean_now / km2(4.0 * std::f64::consts::PI),
            st.sea_level,
            u8::from(st.supercontinent_since_myr.is_some())
        );
        let rates = Rates::between(&ledger_prev, &st.ledger, every, r);
        let basins = back_arc_basins(&mesh, &st);
        println!(
            "      trench retreat {:.2} velocity {:+.2} cm/yr extending {:.2} shortening {:.2} flat {:.3} | back-arc basins {} ({} major, {} spreading) area {:.0} km2 floor {:.3} km2/yr thinned {:.0} km3/Myr",
            rates.retreat_share,
            rates.trench_velocity_cm,
            rates.extending_share,
            rates.shortening_share,
            rates.flat_share,
            basins.count,
            basins.major,
            basins.spreading,
            km2(basins.area),
            rates.backarc_floor * earth_len * earth_len,
            rates.backarc_thinned * earth_len * earth_len,
        );
        ledger_prev = st.ledger;
        if std::env::var("EVENTS").is_ok() {
            let mut counts = std::collections::BTreeMap::<String, usize>::new();
            for e in st
                .events
                .iter()
                .filter(|e| e.time_myr > st.time_myr - every)
            {
                *counts.entry(format!("{:?}", e.kind)).or_insert(0) += 1;
            }
            println!("      events {counts:?}");
        }
        sums = Sums::default();
        if std::env::var("OLD_FLOOR").is_ok() {
            old_floor(&mesh, &st);
        }
    }
}

/// Where ocean floor older than 180 Myr sits: share by enclosure of its oceanic
/// region on its plate, distance (cells) to the plate's edge and to its own continent.
fn old_floor(mesh: &SphereMesh, st: &SimState) {
    let n = mesh.len();
    let ocean = |c: usize| !is_cont(st.crust[c]);
    let mut comp = vec![u32::MAX; n];
    let mut enclosed = Vec::new();
    for s in 0..n {
        if !ocean(s) || comp[s] != u32::MAX {
            continue;
        }
        let id = enclosed.len() as u32;
        let mut open = false;
        let mut stack = vec![s];
        comp[s] = id;
        while let Some(c) = stack.pop() {
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if st.plate[nb] != st.plate[c] {
                    open = true;
                } else if ocean(nb) && comp[nb] == u32::MAX {
                    comp[nb] = id;
                    stack.push(nb);
                }
            }
        }
        enclosed.push(!open);
    }
    let hops = |seed: &dyn Fn(usize) -> bool| {
        let mut d = vec![u16::MAX; n];
        let mut q = std::collections::VecDeque::new();
        for c in 0..n {
            if seed(c) {
                d[c] = 0;
                q.push_back(c);
            }
        }
        while let Some(c) = q.pop_front() {
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if st.plate[nb] == st.plate[c] && d[nb] == u16::MAX {
                    d[nb] = d[c] + 1;
                    q.push_back(nb);
                }
            }
        }
        d
    };
    let edge = hops(&|c| {
        mesh.neighbors(c)
            .iter()
            .any(|&nb| st.plate[nb as usize] != st.plate[c])
    });
    let coast = hops(&|c| is_cont(st.crust[c]));
    let (mut total, mut old, mut encl) = (0.0, 0.0, 0.0);
    let mut by_edge = [0.0; 4];
    let mut by_coast = [0.0; 4];
    let bin = |d: u16| match d {
        0..=2 => 0,
        3..=6 => 1,
        7..=15 => 2,
        _ => 3,
    };
    for c in 0..n {
        if !ocean(c) {
            continue;
        }
        total += mesh.area[c];
        if st.age[c] <= 180.0 {
            continue;
        }
        let a = mesh.area[c];
        old += a;
        if enclosed[comp[c] as usize] {
            encl += a;
        }
        by_edge[bin(edge[c])] += a;
        by_coast[bin(coast[c])] += a;
    }
    let pct = |x: f64| 100.0 * x / old.max(1e-12);
    println!(
        "      old>180: {:.2}% of floor; enclosed {:.0}%; edge hops ≤2/3-6/7-15/>15: {:.0}/{:.0}/{:.0}/{:.0}%; own-coast hops: {:.0}/{:.0}/{:.0}/{:.0}%",
        100.0 * old / total,
        pct(encl),
        pct(by_edge[0]),
        pct(by_edge[1]),
        pct(by_edge[2]),
        pct(by_edge[3]),
        pct(by_coast[0]),
        pct(by_coast[1]),
        pct(by_coast[2]),
        pct(by_coast[3]),
    );
}

fn tangent(p: Vec3, q: Vec3) -> Vec3 {
    let d = math::sub(q, p);
    math::normalize(math::sub(d, math::scale(p, math::dot(d, p))))
}

/// Area-weighted mean and 99th percentile of the seafloor age (Myr).
fn age_stats(mesh: &SphereMesh, st: &SimState) -> (f64, f32) {
    let mut ages: Vec<(f32, f64)> = (0..mesh.len())
        .filter(|&c| !is_cont(st.crust[c]))
        .map(|c| (st.age[c], mesh.area[c]))
        .collect();
    ages.sort_by(|x, y| x.0.total_cmp(&y.0));
    let total: f64 = ages.iter().map(|x| x.1).sum();
    let mean = ages.iter().map(|x| f64::from(x.0) * x.1).sum::<f64>() / total;
    let mut cum = 0.0;
    let p99 = ages
        .iter()
        .find(|x| {
            cum += x.1;
            cum >= 0.99 * total
        })
        .map_or(0.0, |x| x.0);
    (mean, p99)
}

/// Area-weighted median of the plates' RMS surface speeds (cm/yr).
fn median_speed(mesh: &SphereMesh, st: &SimState, r: f64) -> f64 {
    let np = st.plates.len();
    let (mut area, mut v2) = (vec![0.0; np], vec![0.0; np]);
    for c in 0..mesh.len() {
        let p = st.plate[c] as usize;
        let v = rad_per_myr_to_cm_per_yr(math::len(st.plates[p].velocity(mesh.points[c])), r);
        area[p] += mesh.area[c];
        v2[p] += v * v * mesh.area[c];
    }
    let mut speeds: Vec<(f64, f64)> = (0..np)
        .filter(|&p| area[p] > 0.0)
        .map(|p| ((v2[p] / area[p]).sqrt(), area[p]))
        .collect();
    speeds.sort_by(|x, y| x.0.total_cmp(&y.0));
    let half = speeds.iter().map(|x| x.1).sum::<f64>() / 2.0;
    let mut cum = 0.0;
    speeds
        .iter()
        .find(|x| {
            cum += x.1;
            cum >= half
        })
        .map_or(0.0, |x| x.0)
}
