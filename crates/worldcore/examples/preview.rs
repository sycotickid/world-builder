//! Visual QA: renders equirectangular PNGs of a world's layers and prints stage timings and a
//! land hypsometry histogram.
//! `cargo run -p terraforge-worldcore --release --example preview -- <out_dir> [seed] [quality] [layers,...]`

use std::time::Instant;

use rayon::prelude::*;

use worldcore::config::{Quality, WorldConfig};
use worldcore::history::History;
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer};
use worldcore::world::World;

/// Prints the area-weighted share of land per elevation band, plus median and max.
fn hypsometry(label: &str, world: &World) {
    const BANDS: [f32; 10] = [
        200.0, 500.0, 1000.0, 1500.0, 2000.0, 3000.0, 4000.0, 5000.0, 6000.0, 8000.0,
    ];
    let mut land: Vec<(f32, f64)> = (0..world.mesh.len())
        .filter(|&c| world.elevation[c] >= 0.0)
        .map(|c| (world.elevation[c], world.mesh.area[c]))
        .collect();
    let total: f64 = land.iter().map(|l| l.1).sum();
    let all: f64 = world.mesh.area.iter().sum();
    land.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut acc = 0.0;
    let mut median = 0.0;
    for &(e, a) in &land {
        acc += a;
        if acc >= total * 0.5 {
            median = e;
            break;
        }
    }
    let max = land.last().map_or(0.0, |l| l.0);
    let mut line = format!(
        "[{label}] land {:.1}%  median {:.0} m  max {:.0} m |",
        100.0 * total / all,
        median,
        max
    );
    let mut lo = 0.0f32;
    for hi in BANDS.iter().copied().chain([f32::INFINITY]) {
        let a: f64 = land
            .iter()
            .filter(|l| l.0 >= lo && l.0 < hi)
            .map(|l| l.1)
            .sum();
        line += &format!(" <{}:{:.1}", hi, 100.0 * a / total);
        lo = hi;
    }
    let above2k: f64 = land.iter().filter(|l| l.0 >= 2000.0).map(|l| l.1).sum();
    line += &format!(" | >=2000m {:.1}%", 100.0 * above2k / total);
    eprintln!("{line}");
}

/// Elevation against distance from the coast on the current surface: mean land elevation
/// per distance bin, the share of deep interior (> 500 km) standing ≥ 1500 m, and the
/// number of distinct interior highlands (connected ≥ 1500 m regions > 500 km inland,
/// over 20 cells).
fn profile(world: &World) {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mesh = &world.mesh;
    let n = mesh.len();
    let r = world.radius_km();
    let land = |c: usize| world.elevation[c] >= 0.0;
    // Multi-source Dijkstra from every sea cell (distances in metres as integers).
    let mut dist = vec![u64::MAX; n];
    let mut heap = BinaryHeap::new();
    for (c, d) in dist.iter_mut().enumerate() {
        if !land(c) {
            *d = 0;
            heap.push(Reverse((0u64, c)));
        }
    }
    while let Some(Reverse((d, c))) = heap.pop() {
        if d > dist[c] {
            continue;
        }
        let p = mesh.points[c];
        for &nb in mesh.neighbors(c) {
            let nb = nb as usize;
            let q = mesh.points[nb];
            let dot = (p[0] * q[0] + p[1] * q[1] + p[2] * q[2]).clamp(-1.0, 1.0);
            let nd = d + (worldcore::math::acos(dot) * r * 1000.0) as u64;
            if nd < dist[nb] {
                dist[nb] = nd;
                heap.push(Reverse((nd, nb)));
            }
        }
    }
    let km = |c: usize| dist[c] as f64 / 1000.0;
    const BINS: [(f64, f64); 5] = [
        (0.0, 100.0),
        (100.0, 300.0),
        (300.0, 700.0),
        (700.0, 1500.0),
        (1500.0, f64::INFINITY),
    ];
    let all: f64 = (0..n).filter(|&c| land(c)).map(|c| mesh.area[c]).sum();
    let mut line = String::from("[profile] mean elev by coast distance:");
    for (lo, hi) in BINS {
        let (mut s, mut a) = (0.0, 0.0);
        for c in (0..n).filter(|&c| land(c) && km(c) >= lo && km(c) < hi) {
            s += f64::from(world.elevation[c]) * mesh.area[c];
            a += mesh.area[c];
        }
        let mean = if a > 0.0 { s / a } else { 0.0 };
        if hi.is_finite() {
            line += &format!(" {lo:.0}-{hi:.0}km {mean:.0} m ({:.0}%)", 100.0 * a / all);
        } else {
            line += &format!(" >{lo:.0}km {mean:.0} m ({:.0}%)", 100.0 * a / all);
        }
    }
    // Coastal band split by crust: belts (orogen / arc) vs. the rest (plains, shields).
    if let Some(g) = world.geology.as_ref() {
        use worldcore::tectonics::CrustType;
        let belt = |c: usize| {
            g.crust[c] == CrustType::Orogen as u8 || g.crust[c] == CrustType::VolcanicArc as u8
        };
        let coastal = |c: usize| land(c) && km(c) < 100.0;
        for (name, sel) in [("belts", true), ("other", false)] {
            let (mut s, mut a) = (0.0, 0.0);
            for c in (0..n).filter(|&c| coastal(c) && belt(c) == sel) {
                s += f64::from(world.elevation[c]) * mesh.area[c];
                a += mesh.area[c];
            }
            line += &format!(
                " [coast {name} {:.0} m, {:.0}%]",
                s / a.max(1e-12),
                100.0 * a / all
            );
        }
        // Islands on oceanic crust (volcanic islands, arcs) within the coastal band.
        let (mut s, mut a) = (0.0, 0.0);
        for c in (0..n).filter(|&c| coastal(c) && !worldcore::tectonics::is_cont(g.crust[c])) {
            s += f64::from(world.elevation[c]) * mesh.area[c];
            a += mesh.area[c];
        }
        line += &format!(
            " [coast oceanic {:.0} m, {:.1}%]",
            s / a.max(1e-12),
            100.0 * a / all
        );
    }
    let deep = |c: usize| land(c) && km(c) > 500.0;
    let high = |c: usize| deep(c) && world.elevation[c] >= 1500.0;
    let deep_a: f64 = (0..n).filter(|&c| deep(c)).map(|c| mesh.area[c]).sum();
    let high_a: f64 = (0..n).filter(|&c| high(c)).map(|c| mesh.area[c]).sum();
    // Distinct interior highlands, and the large landmasses that have a deep interior.
    let mut seen = vec![false; n];
    let mut ranges = Vec::new();
    for s in 0..n {
        if seen[s] || !high(s) {
            continue;
        }
        let mut stack = vec![s];
        seen[s] = true;
        let mut size = 0usize;
        while let Some(c) = stack.pop() {
            size += 1;
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if !seen[nb] && high(nb) {
                    seen[nb] = true;
                    stack.push(nb);
                }
            }
        }
        if size > 20 {
            ranges.push(size);
        }
    }
    let mut seen = vec![false; n];
    let mut big = 0;
    for s in 0..n {
        if seen[s] || !deep(s) {
            continue;
        }
        let mut stack = vec![s];
        seen[s] = true;
        let mut size = 0usize;
        while let Some(c) = stack.pop() {
            size += 1;
            for &nb in mesh.neighbors(c) {
                let nb = nb as usize;
                if !seen[nb] && deep(nb) {
                    seen[nb] = true;
                    stack.push(nb);
                }
            }
        }
        if size > 200 {
            big += 1;
        }
    }
    ranges.sort_unstable_by(|a, b| b.cmp(a));
    line += &format!(
        " | interior >500km: {:.0}% of land, {:.1}% >=1500 m | interior ranges {} (cells {:?}) over {} deep interiors",
        100.0 * deep_a / all,
        100.0 * high_a / deep_a.max(1e-12),
        ranges.len(),
        &ranges[..ranges.len().min(8)],
        big
    );
    eprintln!("{line}");
}

/// Prints what the deep-time surface model produced: young vs old orogens, sediment in
/// basins and on margins, and uplifted sediment-covered plateaus.
fn surface_stats(world: &World, g: &worldcore::tectonics::Geology) {
    use worldcore::tectonics::CrustType;
    let n = world.mesh.len();
    let a = &world.mesh.area;
    let mean = |pred: &dyn Fn(usize) -> bool, f: &dyn Fn(usize) -> f32| {
        let (mut s, mut w) = (0.0, 0.0);
        for c in (0..n).filter(|&c| pred(c)) {
            s += f64::from(f(c)) * a[c];
            w += a[c];
        }
        (s / w.max(1e-12), w / a.iter().sum::<f64>())
    };
    let oro = |c: usize| {
        g.crust[c] == CrustType::Orogen as u8 || g.crust[c] == CrustType::VolcanicArc as u8
    };
    let rel = |c: usize| g.relief_m[c];
    let (young, yf) = mean(&|c| oro(c) && g.uplift_recent_m[c] > 300.0, &rel);
    let (old, of) = mean(&|c| oro(c) && g.uplift_recent_m[c].abs() < 50.0, &rel);
    let sed = |c: usize| g.sediment_m[c];
    let (land_sed, _) = mean(&|c| g.relief_m[c] >= 0.0, &sed);
    let (shelf_sed, shf) = mean(&|c| g.relief_m[c] < 0.0 && g.relief_m[c] > -200.0, &sed);
    let (basin, bf) = mean(&|c| g.relief_m[c] >= 0.0 && g.sediment_m[c] > 2000.0, &rel);
    let plateau = mean(
        &|c| g.relief_m[c] > 1000.0 && g.sediment_m[c] > 500.0 && g.uplift_recent_m[c] > 100.0,
        &rel,
    );
    let (thick, _) = mean(&|c| g.relief_m[c] >= 0.0, &|c| g.thickness[c]);
    let (low_t, lowf) = mean(&|c| g.relief_m[c] >= 0.0 && g.relief_m[c] < 200.0, &|c| {
        g.thickness[c]
    });
    let (low_s, _) = mean(&|c| g.relief_m[c] >= 0.0 && g.relief_m[c] < 200.0, &sed);
    let (low_x, _) = mean(&|c| g.relief_m[c] >= 0.0 && g.relief_m[c] < 200.0, &|c| {
        g.exhumation_m[c]
    });
    if g.lith_top.len() == n {
        let land_a: f64 = (0..n)
            .filter(|&c| world.elevation[c] >= 0.0)
            .map(|c| a[c])
            .sum();
        let mut line = String::from("[strata] land top unit:");
        for (k, name) in [
            (0u8, "shale"),
            (1, "sandstone"),
            (2, "limestone"),
            (3, "evaporite"),
            (4, "basalt"),
            (5, "sand"),
            (255, "basement"),
        ] {
            let s: f64 = (0..n)
                .filter(|&c| world.elevation[c] >= 0.0 && g.lith_top[c] == k)
                .map(|c| a[c])
                .sum();
            line += &format!(" {name} {:.1}%", 100.0 * s / land_a);
        }
        let capped: f64 = (0..n)
            .filter(|&c| {
                world.elevation[c] >= 300.0
                    && matches!(g.lith_top[c], 1 | 2 | 4)
                    && g.lith_top_m[c] >= 25.0
                    && g.weak_below_m[c] >= 40.0
            })
            .map(|c| a[c])
            .sum();
        let karst: f64 = (0..n)
            .filter(|&c| world.elevation[c] >= 0.0 && g.lith_top[c] == 2 && g.karst_myr[c] > 0.0)
            .map(|c| a[c])
            .sum();
        line += &format!(
            " | cap over weak ≥300 m: {:.2}% | exposed limestone: {:.2}%",
            100.0 * capped / land_a,
            100.0 * karst / land_a
        );
        eprintln!("{line}");
    }
    eprintln!(
        "[crust] land thickness {thick:.1} km | lowlands <200 m: {:.1}% of sphere, {low_t:.1} km crust, {low_s:.0} m sediment, {low_x:.0} m exhumed",
        100.0 * lowf
    );
    eprintln!(
        "[surface] young orogens {:.0} m ({:.2}% of sphere) | old orogens {:.0} m ({:.2}%) | \
         sediment: land {:.0} m, shelf {:.0} m ({:.1}% shelf) | basins >2 km fill {:.0} m \
         ({:.2}%) | uplifted strata plateaus {:.0} m ({:.2}%)",
        young,
        100.0 * yf,
        old,
        100.0 * of,
        land_sed,
        shelf_sed,
        100.0 * shf,
        basin,
        100.0 * bf,
        plateau.0,
        100.0 * plateau.1
    );
}

type GeoRamp = fn(f32, f32) -> [u8; 3];

/// A `Geology` surface-evolution field and its colour ramp (value, final elevation → RGB).
/// Ocean pixels are dimmed so coastlines stay readable.
fn geo_field(world: &World, name: &str) -> (Vec<f32>, GeoRamp) {
    use worldcore::palette::{self, SEQUENTIAL};
    let g = world
        .geology
        .as_ref()
        .expect("geo layers need a history world");
    fn dim(c: [u8; 3], e: f32) -> [u8; 3] {
        if e < 0.0 {
            c.map(|v| (f32::from(v) * 0.55) as u8)
        } else {
            c
        }
    }
    // Magmatism fields (owned: some are categorical).
    let volc: Option<(Vec<f32>, GeoRamp)> = match name {
        "volcanic" => Some((g.volcanic_m.clone(), |v, e| {
            dim(SEQUENTIAL.at((v.max(0.0) / 6000.0).sqrt()), e)
        })),
        "magma" => Some((g.magma_flux.clone(), |v, e| {
            dim(SEQUENTIAL.at((v.max(0.0) / 400.0).sqrt()), e)
        })),
        "silicic" => Some((
            g.volcanic_m
                .iter()
                .zip(&g.volcanic_silicic)
                .map(|(&p, &s)| if p < 50.0 { -1.0 } else { s })
                .collect(),
            |v, e| {
                if v < 0.0 {
                    dim([40, 40, 40], e)
                } else {
                    // Basalt dark red → rhyolite pale yellow.
                    let t = v.clamp(0.0, 1.0);
                    dim(
                        [
                            (150.0 + 105.0 * t) as u8,
                            (30.0 + 200.0 * t) as u8,
                            (30.0 + 120.0 * t) as u8,
                        ],
                        e,
                    )
                }
            },
        )),
        "eruption" => Some((g.eruption_age_myr.clone(), |v, e| {
            if v > 200.0 {
                dim([40, 40, 40], e)
            } else {
                dim(SEQUENTIAL.at(1.0 - (v / 200.0).sqrt()), e)
            }
        })),
        "vsource" => Some((
            g.volcanic_source
                .iter()
                .zip(&g.volcanic_m)
                .map(|(&s, &p)| if p < 100.0 { 0.0 } else { f32::from(s) })
                .collect(),
            |v, e| {
                let c = match v as u8 {
                    1 => [230, 90, 40],
                    2 => [240, 220, 60],
                    3 => [60, 200, 120],
                    4 => [170, 60, 200],
                    _ => [45, 45, 45],
                };
                dim(c, e)
            },
        )),
        _ => None,
    };
    if let Some((f, ramp)) = volc {
        assert_eq!(f.len(), world.mesh.len(), "geo field {name} unavailable");
        return (f, ramp);
    }
    let (f, ramp): (&Vec<f32>, GeoRamp) = match name {
        "relief" => (&g.relief_m, |v, _| palette::elevation(v)),
        "sediment" => (&g.sediment_m, |v, e| {
            dim(SEQUENTIAL.at((v.max(0.0) / 6000.0).sqrt()), e)
        }),
        "erodibility" => (&g.erodibility, |v, e| {
            dim(SEQUENTIAL.at((v - 0.2) / 0.8), e)
        }),
        "exhumation" => (&g.exhumation_m, |v, e| {
            dim(SEQUENTIAL.at((v.max(0.0) / 25000.0).sqrt()), e)
        }),
        "lfmk" => {
            // Mesa (orange), tower karst (green) and sinkhole-plain (cyan) features over a
            // grey elevation map.
            use worldcore::landforms::LandformKind as K;
            let lf = world.landforms.as_ref().expect("lfmk needs landforms");
            let v: Vec<f32> = (0..world.mesh.len())
                .map(|c| {
                    let code = match lf.at(c).map(|f| f.kind) {
                        Some(K::Mesa) => 1.0,
                        Some(K::Karst) => 2.0,
                        Some(K::SinkholePlain) => 3.0,
                        _ => 0.0,
                    };
                    code + (world.elevation[c].max(0.0) / 4000.0).min(0.99)
                })
                .collect();
            return (v, |v, e| {
                if e < 0.0 {
                    return [25, 35, 60];
                }
                let t = v - v.floor();
                let g = (90.0 + 160.0 * t.sqrt()) as u8;
                match v as u8 {
                    1 => [255, 120, 20],
                    2 => [20, 200, 60],
                    3 => [40, 220, 230],
                    _ => [g, g, g],
                }
            });
        }
        "lith" => {
            // Top unit: shale grey-green, sandstone ochre, limestone pale blue, evaporite
            // pink, basalt dark red, basement grey; shaded by unit thickness.
            let v: Vec<f32> = g
                .lith_top
                .iter()
                .zip(&g.lith_top_m)
                .map(|(&k, &m)| f32::from(k.min(6)) + (m / 1000.0).clamp(0.0, 0.99))
                .collect();
            assert_eq!(v.len(), world.mesh.len(), "lith unavailable");
            return (v, |v, e| {
                let base: [u8; 3] = match v as u8 {
                    0 => [120, 140, 110],
                    1 => [215, 160, 80],
                    2 => [140, 200, 235],
                    3 => [235, 150, 200],
                    4 => [140, 40, 40],
                    5 => [240, 225, 150],
                    _ => [150, 150, 150],
                };
                let t = 0.55 + 0.45 * (v - v.floor()).sqrt();
                let c = base.map(|x| (f32::from(x) * t) as u8);
                if e < 0.0 {
                    c.map(|x| (f32::from(x) * 0.5) as u8)
                } else {
                    c
                }
            });
        }
        "karst" => (&g.karst_myr, |v, e| {
            dim(SEQUENTIAL.at((v.max(0.0) / 40.0).sqrt()), e)
        }),
        "weak" => (&g.weak_below_m, |v, e| {
            dim(SEQUENTIAL.at((v.max(0.0) / 2000.0).sqrt()), e)
        }),
        "uplift" => (&g.uplift_recent_m, |v, e| {
            let t = (v / 1500.0).clamp(-1.0, 1.0);
            let c = if t >= 0.0 {
                [255, (255.0 * (1.0 - t)) as u8, (255.0 * (1.0 - t)) as u8]
            } else {
                [(255.0 * (1.0 + t)) as u8, (255.0 * (1.0 + t)) as u8, 255]
            };
            dim(c, e)
        }),
        _ => panic!("unknown geo field {name}"),
    };
    assert_eq!(f.len(), world.mesh.len(), "geo field {name} unavailable");
    (f.clone(), ramp)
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
    let layers = args.next().unwrap_or_else(|| "elevation".into());
    std::fs::create_dir_all(&out).unwrap();
    let mut cfg = WorldConfig {
        seed,
        quality,
        ..Default::default()
    };
    // `PREVIEW_MYR=3000` runs a longer timeline.
    if let Some(m) = std::env::var("PREVIEW_MYR")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        cfg.timeline.duration_myr = m;
    }
    let ctx = Ctx::silent();
    let t = Instant::now();
    let mut h = History::new(&cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx)
        .expect("not cancelled");
    eprintln!("history {:.2?}", t.elapsed());
    let t = Instant::now();
    let mut world = h.finish_terrain(0, cfg.timeline.duration_myr, &cfg);
    eprintln!(
        "finish_terrain {:.2?} ({} cells)",
        t.elapsed(),
        world.mesh.len()
    );
    hypsometry("synth", &world);
    profile(&world);
    if let Some(g) = world.geology.as_ref().filter(|g| !g.relief_m.is_empty()) {
        let mut rw = world.clone();
        rw.elevation = g.relief_m.clone();
        hypsometry("relief_m", &rw);
        surface_stats(&world, g);
    }
    // `PREVIEW_TERRAIN_ONLY=1` stops after terrain synthesis (fast QA of the broad form).
    let terrain_only = std::env::var_os("PREVIEW_TERRAIN_ONLY").is_some();
    // Same sequence as `pipeline::finish`, timed per stage.
    if !terrain_only {
        let t = Instant::now();
        world.climate = Some(worldcore::climate::simulate(&world, &ctx).expect("not cancelled"));
        eprintln!("climate {:.2?}", t.elapsed());
        let t = Instant::now();
        worldcore::hydro::simulate(&mut world, &ctx).expect("not cancelled");
        eprintln!("hydro #1 {:.2?}", t.elapsed());
        hypsometry("hydro1", &world);
        world.climate = Some(worldcore::climate::simulate(&world, &ctx).expect("not cancelled"));
        let t = Instant::now();
        worldcore::hydro::simulate(&mut world, &ctx).expect("not cancelled");
        eprintln!("hydro #2 {:.2?}", t.elapsed());
        let t = Instant::now();
        worldcore::pipeline::run_from(&mut world, worldcore::pipeline::Stage::Epoch, &ctx)
            .expect("not cancelled");
        eprintln!("epoch+biomes+population {:.2?}", t.elapsed());
        hypsometry("final", &world);
        profile(&world);
        life_stats(&world);
        layered_stats(&world);
        volcanic_stats(&world);
    }

    // Optional regional view: PREVIEW_VIEW="lat_north,lat_south,lon_west,lon_east".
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
    // Hillshade sample step: about one output pixel, but never finer than the detail noise.
    let px_rad = (view[3] - view[2]).to_radians() / f64::from(w);
    let step = px_rad.max(world.mesh.spacing * 0.08);
    for name in layers.split(',') {
        // `<layer>+shade` multiplies the layer by a hillshade (QA only).
        let (lname, shade) = match name.strip_suffix("+shade") {
            Some(l) => (l, true),
            None => (name, false),
        };
        // `geo:<field>` renders a deep-time surface field of `Geology` (QA only).
        let geo = lname.strip_prefix("geo:").map(|f| geo_field(&world, f));
        let layer = if geo.is_some() {
            Layer::Elevation
        } else {
            Layer::parse(lname).unwrap_or_else(|| panic!("bad layer {lname}"))
        };
        let rows: Vec<Vec<u8>> = (0..h)
            .into_par_iter()
            .map(|py| {
                let mut s = render::Sampler::new(&world);
                let mut hint = None;
                let lat = view[0] - (f64::from(py) + 0.5) * (view[0] - view[1]) / f64::from(h);
                let mut row = Vec::with_capacity(w as usize * 4);
                for px in 0..w {
                    let lon = view[2] + (f64::from(px) + 0.5) * (view[3] - view[2]) / f64::from(w);
                    let p = worldcore::math::from_lat_lon(lat, lon);
                    let mut c = match &geo {
                        Some((field, ramp)) => {
                            let (v, c) = world.mesh.sample(field, p, hint);
                            // Categorical fields use the nearest cell.
                            let v = if matches!(lname, "geo:lith" | "geo:lfmk") {
                                field[c as usize]
                            } else {
                                v
                            };
                            hint = Some(c);
                            let rgb = ramp(v, world.elevation[c as usize]);
                            [rgb[0], rgb[1], rgb[2], 255]
                        }
                        None => s.pixel(layer, p),
                    };
                    if shade {
                        let k = s.hillshade(p, step, 12.0);
                        for v in &mut c[..3] {
                            *v = (f32::from(*v) * k).clamp(0.0, 255.0) as u8;
                        }
                    }
                    row.extend_from_slice(&c);
                }
                row
            })
            .collect();
        let rgba = rows.concat();
        let path = out.join(format!("{}.png", name.replace([':', '+'], "_")));
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        eprintln!("wrote {}", path.display());
    }
}

/// Prints volcanic piles by source and the volcanic landforms detected from them.
fn volcanic_stats(world: &World) {
    let Some(g) = world
        .geology
        .as_ref()
        .filter(|g| g.has_volcanism(world.mesh.len()))
    else {
        return;
    };
    let all: f64 = world.mesh.area.iter().sum();
    let mut line = String::from("[volcanism] pile >100 m by source (% sphere, mean m):");
    for (k, name) in ["none", "arc", "hotspot", "rift", "flood"]
        .iter()
        .enumerate()
    {
        let (mut a, mut v) = (0.0, 0.0);
        for c in 0..world.mesh.len() {
            if g.volcanic_m[c] > 100.0 && g.volcanic_source[c] as usize == k {
                a += world.mesh.area[c];
                v += world.mesh.area[c] * f64::from(g.volcanic_m[c]);
            }
        }
        if a > 0.0 {
            line += &format!(" {name} {:.2}% {:.0} m", 100.0 * a / all, v / a);
        }
    }
    let active = (0..world.mesh.len())
        .filter(|&c| g.magma_flux[c] > 5.0)
        .map(|c| world.mesh.area[c])
        .sum::<f64>();
    line += &format!(" | active (flux > 5 m/Myr) {:.2}%", 100.0 * active / all);
    line += &format!(" | hotspots active {}", g.hotspots.len());
    eprintln!("{line}");
    let Some(lf) = world.landforms.as_ref() else {
        return;
    };
    use worldcore::landforms::LandformKind as K;
    for f in &lf.features {
        if !matches!(
            f.kind,
            K::Caldera
                | K::VolcanicArc
                | K::ShieldVolcano
                | K::IslandChain
                | K::SeamountChain
                | K::FloodBasalt
                | K::OceanicPlateau
        ) {
            continue;
        }
        let c = f.name_hint_cell as usize;
        eprintln!(
            "[volcanic] {:<22} at {:>6.1},{:>7.1}  {:>5.0} km  cells {:>4}  pile {:>5.0} m  sil {:.2}  flux {:>6.1}  last {:>6.1} Myr  src {}  thick {:.0} km  elev {:.0} m  score {:.1}{}",
            f.kind.label(),
            f.lat,
            f.lon,
            f.length_km,
            f.cells.len(),
            g.volcanic_m[c],
            g.volcanic_silicic[c],
            g.magma_flux[c],
            g.eruption_age_myr[c],
            g.volcanic_source[c],
            g.thickness[c],
            world.elevation[c],
            f.score,
            if f.label_rank.is_some() {
                "  [labelled]"
            } else {
                ""
            }
        );
    }
}

/// Prints land biome / Köppen-B area shares and precipitation quantiles (QA against Earth:
/// about a third of land arid or semi-arid, land precipitation median roughly 500-600 mm).
fn life_stats(world: &World) {
    use worldcore::biome::{self, id, koppen};
    let (Some(life), Some(cl)) = (world.life.as_ref(), world.climate.as_ref()) else {
        return;
    };
    let mut hist = [0f64; id::COUNT];
    let (mut bw, mut bs, mut tot) = (0.0, 0.0, 0.0);
    let mut p: Vec<(f32, f64)> = Vec::new();
    for c in 0..world.mesh.len() {
        if world.elevation[c] < 0.0 {
            continue;
        }
        let a = world.mesh.area[c];
        tot += a;
        hist[life.biome[c] as usize] += a;
        match life.koppen[c] {
            koppen::BWH | koppen::BWK => bw += a,
            koppen::BSH | koppen::BSK => bs += a,
            _ => {}
        }
        p.push((cl.annual_precip(c), a));
    }
    p.sort_by(|a, b| a.0.total_cmp(&b.0));
    let q = |f: f64| {
        let mut acc = 0.0;
        for &(v, a) in &p {
            acc += a;
            if acc >= tot * f {
                return v;
            }
        }
        0.0
    };
    eprintln!(
        "[life] land precip p10 {:.0} p25 {:.0} median {:.0} p75 {:.0} p90 {:.0} mm | Koppen BW {:.1}% BS {:.1}%",
        q(0.1),
        q(0.25),
        q(0.5),
        q(0.75),
        q(0.9),
        100.0 * bw / tot,
        100.0 * bs / tot
    );
    let mut line = String::from("[life] biomes:");
    for (b, &a) in hist.iter().enumerate() {
        if a > 0.0 {
            line += &format!(" {}={:.1}%", biome::biome_name(b as u8), 100.0 * a / tot);
        }
    }
    eprintln!("{line}");
}

/// Lists the mesa and karst features (layered-cover processes) with where and why.
fn layered_stats(world: &World) {
    use worldcore::landforms::LandformKind as K;
    let Some(lf) = &world.landforms else { return };
    let g = world.geology.as_ref();
    let mut line = String::from("[landforms]");
    for (k, n) in lf.summary() {
        line += &format!(" {}={n}", k.id());
    }
    eprintln!("{line} (total {})", lf.features.len());
    for f in &lf.features {
        if !matches!(f.kind, K::Mesa | K::Karst | K::SinkholePlain) {
            continue;
        }
        let c = f.name_hint_cell as usize;
        let lith = g.and_then(|g| {
            (g.lith_top.len() == world.mesh.len()).then(|| {
                format!(
                    "{} {:.0} m over {:.0} m weak, exposed {:.1} Myr",
                    worldcore::tectonics::strata::Lith::from_u8(g.lith_top[c]).name(),
                    g.lith_top_m[c],
                    g.weak_below_m[c],
                    g.karst_myr[c]
                )
            })
        });
        let (t, p) = world
            .climate
            .as_ref()
            .map(|cl| {
                (
                    cl.temp[c].iter().sum::<f32>() / 12.0,
                    cl.precip[c].iter().sum::<f32>(),
                )
            })
            .unwrap_or((f32::NAN, f32::NAN));
        eprintln!(
            "  {:<15} {:>6.1},{:>7.1}  cells {:>3}  relief {:>5.0} m  score {:>7.1}  elev {:>5.0} m  T {:>4.1}°C  P {:>5.0} mm  {}{}",
            f.kind.id(),
            f.lat,
            f.lon,
            f.cells.len(),
            f.relief_m,
            f.score,
            world.elevation[c],
            t,
            p,
            lith.unwrap_or_default(),
            if f.label_rank.is_some() {
                "  [labelled]"
            } else {
                ""
            }
        );
    }
}
