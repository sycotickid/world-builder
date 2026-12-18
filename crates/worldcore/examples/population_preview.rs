//! Visual QA for the population stage: renders `population` and `regions` over the
//! elevation map with settlement dots and routes, prints the eras and a chronicle excerpt.
//!
//! `cargo run -p terraforge-worldcore --release --example population_preview -- <out_dir> [seed] [quality] [tier] [flat|glacial]`

use std::time::Instant;

use worldcore::config::{PopulationDetail, Quality, WorldConfig};
use worldcore::population::{self, FlatHistory, GlacialHistory, RouteKind, SettlementTier};
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer};

const W: u32 = 1440;
const H: u32 = 720;

fn px(lat: f32, lon: f32) -> (i64, i64) {
    let x = ((f64::from(lon) + 180.0) / 360.0 * f64::from(W)) as i64;
    let y = ((90.0 - f64::from(lat)) / 180.0 * f64::from(H)) as i64;
    (x, y)
}

fn put(img: &mut [u8], x: i64, y: i64, c: [u8; 3]) {
    let x = x.rem_euclid(i64::from(W));
    if y < 0 || y >= i64::from(H) {
        return;
    }
    let i = ((y as u32 * W + x as u32) * 4) as usize;
    img[i..i + 3].copy_from_slice(&c);
    img[i + 3] = 255;
}

fn dot(img: &mut [u8], lat: f32, lon: f32, r: i64, c: [u8; 3]) {
    let (x, y) = px(lat, lon);
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r {
                put(img, x + dx, y + dy, c);
            }
        }
    }
}

fn line(img: &mut [u8], a: [f32; 2], b: [f32; 2], c: [u8; 3]) {
    let (x0, y0) = px(a[0], a[1]);
    let (mut x1, y1) = px(b[0], b[1]);
    if (x1 - x0).abs() > i64::from(W) / 2 {
        x1 += if x1 > x0 { -i64::from(W) } else { i64::from(W) };
    }
    let n = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for i in 0..=n {
        put(img, x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n, c);
    }
}

fn blend(base: &[u8], over: &[u8]) -> Vec<u8> {
    base.chunks(4)
        .zip(over.chunks(4))
        .flat_map(|(b, o)| {
            let a = u32::from(o[3]);
            let mix = |i: usize| ((u32::from(o[i]) * a + u32::from(b[i]) * (255 - a)) / 255) as u8;
            [mix(0), mix(1), mix(2), 255]
        })
        .collect()
}

fn save(path: &std::path::Path, rgba: &[u8]) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W, H);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
    eprintln!("wrote {}", path.display());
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
    let detail = match args.next().as_deref() {
        Some("low") => PopulationDetail::Low,
        Some("medium") => PopulationDetail::Medium,
        Some("extreme") => PopulationDetail::Extreme,
        _ => PopulationDetail::High,
    };
    let glacial = args.next().as_deref() != Some("flat");
    std::fs::create_dir_all(&out).unwrap();
    let mut cfg = WorldConfig {
        seed,
        quality,
        ..Default::default()
    };
    cfg.population.detail = detail;
    let t = Instant::now();
    let mut world = worldcore::golden::preview_world(&cfg);
    eprintln!("world built in {:.2?}", t.elapsed());
    let t = Instant::now();
    let people = if glacial {
        let h = GlacialHistory::new(&world);
        population::simulate(&world, &h, &Ctx::silent()).unwrap()
    } else {
        population::simulate(&world, &FlatHistory, &Ctx::silent()).unwrap()
    };
    eprintln!(
        "population ({detail:?}) in {:.2?}: {:.3e} people, {} settlements, {} routes, {} regions, {} cultures, {} migrations, {} crossings, band peak {}",
        t.elapsed(),
        people.total_population,
        people.settlements.len(),
        people.routes.len(),
        people.regions.len(),
        people.cultures.len(),
        people.migrations.len(),
        people.crossings.len(),
        people.band_peak
    );
    for w in &people.warnings {
        eprintln!("warning: {w}");
    }
    world.people = Some(people);
    let people = world.people.as_ref().unwrap();

    let base = render::render_equirect_rows(&world, Layer::Elevation, W, H, 0, H);
    let pop = render::render_equirect_rows(&world, Layer::Population, W, H, 0, H);
    let mut img = blend(&base, &pop);
    for s in &people.settlements {
        if s.ruin {
            dot(&mut img, s.lat, s.lon, 1, [90, 90, 90]);
        }
    }
    save(&out.join("population.png"), &img);

    let reg = render::render_equirect_rows(&world, Layer::Regions, W, H, 0, H);
    let mut img = blend(&base, &reg);
    for r in &people.routes {
        let c = match r.kind {
            RouteKind::SeaLane => [40, 80, 220],
            RouteKind::TradeRoute => [250, 250, 250],
            RouteKind::Road => [200, 200, 160],
            RouteKind::Track => [130, 120, 100],
        };
        if r.abandoned {
            continue;
        }
        for w in r.path.windows(2) {
            line(&mut img, w[0], w[1], c);
        }
    }
    for s in &people.settlements {
        let (r, c) = match (s.ruin, s.tier) {
            (true, _) => (1, [80, 80, 80]),
            (false, SettlementTier::City) => (4, [255, 255, 255]),
            (false, SettlementTier::Town) => (2, [255, 230, 120]),
            (false, SettlementTier::Village) => (1, [20, 20, 20]),
        };
        dot(&mut img, s.lat, s.lon, r, c);
    }
    for m in &people.migrations {
        for w in m.path.windows(2) {
            line(
                &mut img,
                [w[0][0], w[0][1]],
                [w[1][0], w[1][1]],
                [255, 0, 255],
            );
        }
    }
    save(&out.join("regions.png"), &img);

    if let Some(e) = &people.eras {
        println!("Global eras:");
        for era in &e.global {
            println!(
                "  {:>5.1} – {:>5.1} kyr BP  {:<28} {:<12} align {:.2}  {}",
                era.start_kyr_bp,
                era.end_kyr_bp,
                era.name,
                era.kind.label(),
                era.alignment,
                era.summary
            );
        }
    }
    let biggest: Vec<String> = people
        .settlements
        .iter()
        .filter(|s| s.tier == SettlementTier::City && !s.ruin)
        .map(|s| s.name.clone())
        .collect();
    println!("Cities: {}", biggest.join(", "));
    let md = people.chronicle_markdown();
    println!("--- chronicle excerpt ---");
    for l in md.lines().take(70) {
        println!("{l}");
    }
    println!("--- ({} lines total) ---", md.lines().count());
}
