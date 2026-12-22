//! Visual and numeric QA for the climate, biome and satellite stages on a full pipeline world.
//! Prints climate timing, zonal-mean precipitation over land and ocean separately,
//! precipitation against distance from the coast, biome area shares, and renders layers.
//! `cargo run -p terraforge-worldcore --release --example climate_preview -- <out_dir> [seed] [quality] [layers,...]`
//! `PREVIEW_WIDTH` (default 1024) and `PREVIEW_VIEW="latN,latS,lonW,lonE"` as in `preview`.

use std::time::Instant;

use rayon::prelude::*;

use worldcore::biome::{self, id};
use worldcore::config::{Quality, WorldConfig};
use worldcore::history::History;
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer};
use worldcore::world::World;

fn stats(world: &World) {
    let cl = world.climate.as_ref().unwrap();
    let mesh = &world.mesh;
    let n = mesh.len();
    let r_km = world.radius_km();
    // Zonal means, 10° bands: land and ocean separately.
    let mut s = [[0.0f64; 8]; 18];
    let (mut gp, mut ga) = (0.0, 0.0);
    for c in 0..n {
        let (lat, _) = worldcore::math::to_lat_lon(mesh.points[c]);
        let b = (((lat + 90.0) / 10.0) as usize).min(17);
        let a = mesh.area[c];
        let p = f64::from(cl.annual_precip(c));
        gp += a * p;
        ga += a;
        let k = if world.is_land(c) { 0 } else { 3 };
        s[b][k] += a;
        s[b][k + 1] += a * p;
        s[b][k + 2] += a * f64::from(cl.annual_temp(c));
        if k == 0 {
            s[b][6] += a * f64::from(world.elevation[c]);
            let t = &cl.temp[c];
            let mx = t.iter().copied().fold(f32::MIN, f32::max);
            let mn = t.iter().copied().fold(f32::MAX, f32::min);
            s[b][7] += a * f64::from(mx - mn);
        }
    }
    let tot = |k: usize| {
        let (a, p): (f64, f64) = s
            .iter()
            .fold((0.0, 0.0), |acc, v| (acc.0 + v[k], acc.1 + v[k + 1]));
        p / a
    };
    eprintln!(
        "global mean P {:.0} mm/yr (land {:.0}, ocean {:.0}), T {:.2} C",
        gp / ga,
        tot(0),
        tot(3),
        cl.global_mean_c
    );
    // Area-weighted annual surface temperature over all cells, over land, and the
    // equator–pole contrast (|lat| < 10° minus |lat| > 60°, land and sea together).
    let band_mean = |lo: usize, hi: usize| {
        let (a, t) = s[lo..hi].iter().fold((0.0, 0.0), |acc, v| {
            (acc.0 + v[0] + v[3], acc.1 + v[2] + v[5])
        });
        t / a
    };
    let (mut ta, mut tl, mut al) = (0.0, 0.0, 0.0);
    for v in &s {
        ta += v[2] + v[5];
        tl += v[2];
        al += v[0];
    }
    let pole = 0.5 * (band_mean(0, 3) + band_mean(15, 18));
    eprintln!(
        "[metrics] T surface {:.2} C, land {:.2} C, equator {:.2} C, poles {:.2} C, equator-pole {:.2} K | P all {:.0} land {:.0} mm",
        ta / ga,
        tl / al,
        band_mean(8, 10),
        pole,
        band_mean(8, 10) - pole,
        gp / ga,
        tot(0)
    );
    eprintln!("band        landfrac  P_land  T_land   P_ocean T_ocean  z_land  Trange_land");
    for (b, v) in s.iter().enumerate().rev() {
        let d = |x: f64, w: f64| if w > 0.0 { x / w } else { f64::NAN };
        eprintln!(
            "{:4}..{:4}   {:5.2}   {:6.0}  {:6.1}   {:6.0}  {:6.1}  {:5.0}  {:5.1}",
            b as i32 * 10 - 90,
            b as i32 * 10 - 80,
            v[0] / (v[0] + v[3]),
            d(v[1], v[0]),
            d(v[2], v[0]),
            d(v[4], v[3]),
            d(v[5], v[3]),
            d(v[6], v[0]),
            d(v[7], v[0]),
        );
    }
    // Land precipitation by distance from the coast, per climate zone.
    let d = worldcore::graph::distance_field(
        mesh,
        (0..n).filter(|&c| !world.is_land(c)),
        |_| true,
        4000.0 / r_km,
    );
    const DB: [f64; 6] = [150.0, 400.0, 800.0, 1500.0, 2500.0, f64::INFINITY];
    let zones: [(&str, f64, f64); 4] = [
        ("tropics <15", 0.0, 15.0),
        ("subtrop 15-35", 15.0, 35.0),
        ("midlat 35-60", 35.0, 60.0),
        ("polar >60", 60.0, 90.0),
    ];
    eprintln!("land P by coast distance (km): <150 <400 <800 <1500 <2500 >2500");
    for (name, lo, hi) in zones {
        let mut acc = [[0.0f64; 2]; 6];
        for c in 0..n {
            if !world.is_land(c) {
                continue;
            }
            let (lat, _) = worldcore::math::to_lat_lon(mesh.points[c]);
            if lat.abs() < lo || lat.abs() >= hi {
                continue;
            }
            let km = f64::from(d[c]) * r_km;
            let k = DB.iter().position(|&x| km < x).unwrap();
            acc[k][0] += mesh.area[c];
            acc[k][1] += mesh.area[c] * f64::from(cl.annual_precip(c));
        }
        let mut line = format!("  {name:<14}");
        for a in acc {
            if a[0] > 0.0 {
                line += &format!(" {:5.0}", a[1] / a[0]);
            } else {
                line += "     -";
            }
        }
        eprintln!("{line}");
    }
    // Seasonal range over land (warmest − coldest month), area weighted.
    let (mut sr, mut sa) = (0.0, 0.0);
    for c in 0..n {
        if world.is_land(c) {
            let t = &cl.temp[c];
            let mx = t.iter().copied().fold(f32::MIN, f32::max);
            let mn = t.iter().copied().fold(f32::MAX, f32::min);
            sr += mesh.area[c] * f64::from(mx - mn);
            sa += mesh.area[c];
        }
    }
    eprintln!("mean land seasonal range {:.1} K", sr / sa);
    // Biome shares of land area.
    if let Some(life) = &world.life {
        let mut a = [0.0f64; id::COUNT];
        let mut land = 0.0;
        for c in 0..n {
            let b = life.biome[c];
            if b != id::OCEAN {
                a[b as usize] += mesh.area[c];
                land += mesh.area[c];
            }
        }
        let g = |ids: &[u8]| ids.iter().map(|&b| a[b as usize]).sum::<f64>() / land * 100.0;
        eprintln!(
            "biome shares: desert {:.1}%  xeric {:.1}%  forest {:.1}%  grass/savanna {:.1}%  tundra/ice {:.1}%  other {:.1}%",
            g(&[id::HOT_DESERT, id::COLD_DESERT]),
            g(&[id::XERIC_SHRUBLAND]),
            g(&[
                id::BOREAL_FOREST,
                id::TEMPERATE_CONIFER,
                id::TEMPERATE_BROADLEAF,
                id::TEMPERATE_RAINFOREST,
                id::TROPICAL_DRY_FOREST,
                id::TROPICAL_RAINFOREST,
                id::MANGROVE
            ]),
            g(&[
                id::TEMPERATE_GRASSLAND,
                id::TROPICAL_SAVANNA,
                id::MEDITERRANEAN
            ]),
            g(&[id::TUNDRA, id::ICE, id::ALPINE]),
            g(&[id::LAKE, id::WETLAND]),
        );
        let mut line = String::from(" ");
        for (b, &v) in a.iter().enumerate() {
            if v > 0.0 && b != 0 {
                line += &format!(" {}:{:.1}", biome::biome_name(b as u8), v / land * 100.0);
            }
        }
        eprintln!("{line}");
    }
    seed_qa(world);
    if let Some(h) = &world.hydro {
        let lakes = h.lake.iter().filter(|&&l| l != 0).count();
        let mut hist = [[0usize; 3]; 5];
        for l in &h.lakes {
            let cells = h.lake.iter().filter(|&&x| x == l.id).count();
            let b = match cells {
                1 => 0,
                2..=3 => 1,
                4..=9 => 2,
                10..=40 => 3,
                _ => 4,
            };
            let k = if l.salt {
                2
            } else if l.endorheic {
                1
            } else {
                0
            };
            hist[b][k] += 1;
        }
        eprintln!(
            "lake cells {lakes}; lakes by cells [1,2-3,4-9,10-40,>40] x [open,endorheic,salt]: {hist:?}"
        );
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().expect("out dir"));
    let seed = args.next().unwrap_or_else(|| "terraforge".into());
    let quality = match args.next().as_deref() {
        Some("draft") => Quality::Draft,
        Some("high") => Quality::High,
        _ => Quality::Standard,
    };
    let layers = args
        .next()
        .unwrap_or_else(|| "satellite,precipitation,biome".into());
    std::fs::create_dir_all(&out).unwrap();
    let cfg = WorldConfig {
        seed,
        quality,
        ..Default::default()
    };
    let ctx = Ctx::silent();
    let mut h = History::new(&cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx).unwrap();
    let mut world = h.finish_terrain(0, cfg.timeline.duration_myr, &cfg);
    let t = Instant::now();
    world.climate = Some(worldcore::climate::simulate(&world, &ctx).unwrap());
    eprintln!("climate #1 {:.2?}", t.elapsed());
    worldcore::hydro::simulate(&mut world, &ctx).unwrap();
    let t = Instant::now();
    world.climate = Some(worldcore::climate::simulate(&world, &ctx).unwrap());
    eprintln!("climate #2 {:.2?}", t.elapsed());
    worldcore::hydro::route(&mut world, &ctx).unwrap();
    world.epoch = Some(worldcore::epoch::simulate(&world, &ctx).unwrap());
    let t = Instant::now();
    world.life = Some(biome::classify(&world, &ctx).unwrap());
    eprintln!("biomes {:.2?}", t.elapsed());
    stats(&world);

    let view: [f64; 4] = std::env::var("PREVIEW_VIEW")
        .ok()
        .map(|v| {
            let x: Vec<f64> = v.split(',').map(|s| s.trim().parse().unwrap()).collect();
            [x[0], x[1], x[2], x[3]]
        })
        .unwrap_or([90.0, -90.0, -180.0, 180.0]);
    let w: u32 = std::env::var("PREVIEW_WIDTH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1024);
    let h = ((f64::from(w) * (view[0] - view[1]) / (view[3] - view[2])).round() as u32).max(1);
    // PREVIEW_BENCH=1: time all 64 zoom-3 tiles (256 px) per layer, best of 3.
    if std::env::var("PREVIEW_BENCH").is_ok() {
        for name in layers.split(',') {
            let layer = Layer::parse(name).unwrap();
            let mut best = f64::INFINITY;
            for _ in 0..3 {
                let t = Instant::now();
                for y in 0..8 {
                    for x in 0..8 {
                        std::hint::black_box(render::render_tile(&world, layer, 3, x, y, 256));
                    }
                }
                best = best.min(t.elapsed().as_secs_f64());
            }
            eprintln!("bench {name}: 64 tiles in {:.1} ms", best * 1000.0);
        }
        return;
    }
    for name in layers.split(',').filter(|s| *s != "none") {
        let layer = Layer::parse(name).unwrap_or_else(|| panic!("bad layer {name}"));
        let t = Instant::now();
        let rows: Vec<Vec<u8>> = (0..h)
            .into_par_iter()
            .map(|py| {
                let mut s = render::Sampler::new(&world);
                let lat = view[0] - (f64::from(py) + 0.5) * (view[0] - view[1]) / f64::from(h);
                let mut row = Vec::with_capacity(w as usize * 4);
                for px in 0..w {
                    let lon = view[2] + (f64::from(px) + 0.5) * (view[3] - view[2]) / f64::from(w);
                    row.extend_from_slice(&s.pixel(layer, worldcore::math::from_lat_lon(lat, lon)));
                }
                row
            })
            .collect();
        let el = t.elapsed();
        let rgba = rows.concat();
        let path = out.join(format!("{}.png", name.replace(':', "_")));
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        eprintln!("wrote {} ({el:.2?})", path.display());
    }
}

/// Seed-level QA against Earth targets: Köppen B and Cs shares, polar ice and
/// precipitation, and the timing of the tropical summer rains (first-harmonic peak month of
/// land precipitation, 5–25° each side; Earth ≈ Jul–Aug north, Jan–Feb south).
fn seed_qa(world: &World) {
    use worldcore::biome::koppen;
    use worldcore::math;
    let (Some(cl), Some(life)) = (world.climate.as_ref(), world.life.as_ref()) else {
        return;
    };
    let mesh = &world.mesh;
    let n = mesh.len();
    let (mut land, mut bw, mut bs, mut cs) = (0.0, 0.0, 0.0, 0.0);
    let mut group = [0.0f64; 7]; // Köppen A, B, C, D, E land area, then ET and EF
    let mut polar = [[0.0f64; 4]; 2]; // per hemisphere: land area, iced, area, area·P
    let mut rain = [[0.0f64; 12]; 2];
    for c in 0..n {
        let (lat, _) = math::to_lat_lon(mesh.points[c]);
        let a = mesh.area[c];
        let h = usize::from(lat < 0.0);
        if lat.abs() > 60.0 {
            polar[h][2] += a;
            polar[h][3] += a * f64::from(cl.annual_precip(c));
        }
        if !world.is_land(c) {
            continue;
        }
        land += a;
        let class = life.koppen[c];
        let g = match class {
            0..=3 => 0,
            4..=7 => 1,
            8..=16 => 2,
            17..=28 => 3,
            _ => 4,
        };
        group[g] += a;
        if class == koppen::ET {
            group[5] += a;
        } else if class == koppen::EF {
            group[6] += a;
        }
        match class {
            koppen::BWH | koppen::BWK => bw += a,
            koppen::BSH | koppen::BSK => bs += a,
            koppen::CSA | koppen::CSB | koppen::CSC => cs += a,
            _ => {}
        }
        if lat.abs() > 60.0 {
            polar[h][0] += a;
            if world.epoch.as_ref().is_some_and(|e| e.ice[c] >= 0.5) {
                polar[h][1] += a;
            }
        }
        if lat.abs() > 5.0 && lat.abs() < 25.0 {
            for m in 0..12 {
                rain[h][m] += a * f64::from(cl.precip[c][m]);
            }
        }
    }
    let peak = |v: &[f64; 12]| {
        let (mut s, mut co) = (0.0, 0.0);
        for (m, &x) in v.iter().enumerate() {
            let ang = math::TAU * m as f64 / 12.0;
            s += x * math::sin(ang);
            co += x * math::cos(ang);
        }
        (math::atan2(s, co) / math::TAU * 12.0).rem_euclid(12.0) + 1.0
    };
    // Polar land by latitude band: annual and warmest-month T, precipitation, ice share.
    for (lo, hi) in [
        (-90.0, -80.0),
        (-80.0, -70.0),
        (-70.0, -60.0),
        (60.0, 70.0),
        (70.0, 80.0),
        (80.0, 90.0),
    ] {
        let (mut a, mut t, mut tx, mut p, mut ice) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for c in 0..n {
            let (lat, _) = math::to_lat_lon(mesh.points[c]);
            if !world.is_land(c) || lat < lo || lat >= hi {
                continue;
            }
            let ar = mesh.area[c];
            a += ar;
            t += ar * f64::from(cl.annual_temp(c));
            tx += ar * f64::from(cl.temp[c].iter().copied().fold(f32::MIN, f32::max));
            p += ar * f64::from(cl.annual_precip(c));
            if cl.ice_thickness.get(c).is_some_and(|&h| h > 0.0) {
                ice += ar;
            }
        }
        if a > 0.0 {
            eprintln!(
                "[qa] land {lo:.0}..{hi:.0}: T {:.1} Tmax {:.1} P {:.0} mm, ice sheet {:.0}%",
                t / a,
                tx / a,
                p / a,
                100.0 * ice / a
            );
        }
    }
    // Land share per |latitude| band, with the Köppen E share of each band and how much of
    // that E land carries an ice sheet (separates "too much polar land" from "too cold").
    let mut bands = [[0.0f64; 4]; 6];
    for c in 0..n {
        if !world.is_land(c) {
            continue;
        }
        let (lat, _) = math::to_lat_lon(mesh.points[c]);
        let b = match lat.abs() {
            l if l < 30.0 => 0,
            l if l < 45.0 => 1,
            l if l < 55.0 => 2,
            l if l < 65.0 => 3,
            l if l < 75.0 => 4,
            _ => 5,
        };
        let a = mesh.area[c];
        bands[b][0] += a;
        if life.koppen[c] >= koppen::ET && life.koppen[c] != koppen::KOPPEN_OCEAN {
            bands[b][1] += a;
            if cl.ice_thickness.get(c).is_some_and(|&h| h > 0.0) {
                bands[b][2] += a;
            }
        }
        if (koppen::DSA..=koppen::DFD).contains(&life.koppen[c]) {
            bands[b][3] += a;
        }
    }
    let mut line = String::from("[qa] |lat| bands land%/E%/iceE%/D%:");
    for (label, v) in ["0-30", "30-45", "45-55", "55-65", "65-75", "75-90"]
        .iter()
        .zip(&bands)
    {
        let pct = |x: f64| 100.0 * x / v[0].max(1e-12);
        line += &format!(
            " {label} {:.0}/{:.0}/{:.0}/{:.0}",
            100.0 * v[0] / land,
            pct(v[1]),
            pct(v[2]),
            pct(v[3])
        );
    }
    eprintln!("{line}");
    let share = |x: f64| 100.0 * x / land;
    eprintln!(
        "[qa] Koppen groups A {:.1}% B {:.1}% C {:.1}% D {:.1}% E {:.1}% (ET {:.1}% EF {:.1}%)",
        share(group[0]),
        share(group[1]),
        share(group[2]),
        share(group[3]),
        share(group[4]),
        share(group[5]),
        share(group[6])
    );
    eprintln!(
        "[qa] Koppen BW {:.1}% BS {:.1}% Cs {:.1}% | polar land ice N {:.0}% S {:.0}% | polar P (>60, all) N {:.0} S {:.0} mm | tropical rain peak month N {:.1} S {:.1}",
        100.0 * bw / land,
        100.0 * bs / land,
        100.0 * cs / land,
        100.0 * polar[0][1] / polar[0][0].max(1e-12),
        100.0 * polar[1][1] / polar[1][0].max(1e-12),
        polar[0][3] / polar[0][2],
        polar[1][3] / polar[1][2],
        peak(&rain[0]),
        peak(&rain[1]),
    );
}
