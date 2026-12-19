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

/// Concentration and clustering metrics (printed to stdout).
fn metrics(world: &worldcore::world::World, people: &population::People) {
    let n = world.mesh.len();
    let mut cells: Vec<(f64, f64)> = (0..n)
        .filter(|&c| world.is_land(c))
        .map(|c| (f64::from(people.density[c]), world.cell_area_km2(c)))
        .collect();
    cells.sort_by(|a, b| b.0.total_cmp(&a.0));
    let total_area: f64 = cells.iter().map(|x| x.1).sum();
    let total_pop: f64 = cells.iter().map(|x| x.0 * x.1).sum::<f64>().max(1e-9);
    let share = |frac: f64| {
        let (mut a, mut p) = (0.0, 0.0);
        for &(d, ar) in &cells {
            if a >= frac * total_area {
                break;
            }
            let take = ar.min(frac * total_area - a);
            a += take;
            p += d * take;
        }
        p / total_pop
    };
    // Area-weighted Gini of density over land (Lorenz curve, ascending).
    let (mut cum_p, mut under) = (0.0, 0.0);
    for &(d, ar) in cells.iter().rev() {
        let p0 = cum_p;
        cum_p += d * ar / total_pop;
        under += (p0 + cum_p) * 0.5 * ar / total_area;
    }
    let gini = 1.0 - 2.0 * under;
    let q = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        [0.1, 0.25, 0.5, 0.75, 0.9, 0.99, 0.999]
            .iter()
            .map(|f| format!("{:.2}", v[((v.len() - 1) as f64 * f) as usize]))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut k: Vec<f32> = (0..n)
        .filter(|&c| world.is_land(c))
        .map(|c| people.capacity[c])
        .collect();
    let mut d: Vec<f32> = (0..n)
        .filter(|&c| world.is_land(c))
        .map(|c| people.density[c])
        .collect();
    println!("METRIC K0 quantiles (10..99.9%): {}", q(&mut k));
    println!("METRIC density quantiles (10..99.9%): {}", q(&mut d));
    let mut dh: Vec<f32> = (0..n)
        .filter(|&c| world.is_land(c) && people.capacity[c] >= 5.0)
        .map(|c| people.density[c] / people.capacity[c])
        .collect();
    println!(
        "METRIC density/K0 on habitable land (K0>=5, {} cells): {}",
        dh.len(),
        q(&mut dh)
    );
    let sparse = cells.iter().filter(|x| x.0 < 1.0).map(|x| x.1).sum::<f64>() / total_area;
    println!(
        "METRIC concentration: top1%={:.3} top10%={:.3} gini={:.3} land<1/km2={:.3} total={:.3e}",
        share(0.01),
        share(0.10),
        gini,
        sparse,
        total_pop
    );
    let living: Vec<&population::Settlement> =
        people.settlements.iter().filter(|s| !s.ruin).collect();
    let count = |t: SettlementTier| living.iter().filter(|s| s.tier == t).count();
    let r_km = world.radius_km();
    let pts: Vec<[f64; 3]> = living
        .iter()
        .map(|s| world.mesh.points[s.cell as usize])
        .collect();
    let mut nn_sum = 0.0;
    for (i, p) in pts.iter().enumerate() {
        let mut best = f64::INFINITY;
        for (j, q) in pts.iter().enumerate() {
            if i != j {
                let d = (p[0] * q[0] + p[1] * q[1] + p[2] * q[2]).clamp(-1.0, 1.0);
                best = best.min(libm::acos(d));
            }
        }
        nn_sum += best * r_km;
    }
    let nl = pts.len().max(1) as f64;
    let r_obs = nn_sum / nl;
    let r_exp = 0.5 * (total_area / nl).sqrt();
    let in_sett: f64 = living.iter().map(|s| f64::from(s.population)).sum();
    println!(
        "METRIC settlements: living={} city={} town={} village={} ruins={} clark_evans_R={:.3} (obs {:.0} km, exp {:.0} km) settled_pop={:.3e} routes={}",
        living.len(),
        count(SettlementTier::City),
        count(SettlementTier::Town),
        count(SettlementTier::Village),
        people.settlements.len() - living.len(),
        r_obs / r_exp,
        r_obs,
        r_exp,
        in_sett,
        people.routes.len()
    );
    let mut sizes: Vec<f32> = living.iter().map(|s| s.population).collect();
    sizes.sort_by(|a, b| b.total_cmp(a));
    let top: Vec<String> = sizes.iter().take(10).map(|x| format!("{x:.0}")).collect();
    println!("METRIC top sizes: {}", top.join(" "));
    // Do the densest cells (urban cores) host a living settlement?
    let mut has = vec![false; n];
    for s in &living {
        has[s.cell as usize] = true;
    }
    let mut dense: Vec<usize> = (0..n).filter(|&c| world.is_land(c)).collect();
    dense.sort_by(|&a, &b| people.density[b].total_cmp(&people.density[a]));
    let top = (dense.len() / 200).max(1);
    let hosted = dense[..top].iter().filter(|&&c| has[c]).count();
    println!(
        "METRIC densest 0.5% of land cells ({top}) hosting a settlement: {:.2}",
        hosted as f64 / top as f64
    );
    // Population and city sizes through time (pre-agricultural worlds should be tiny).
    let s = &people.series;
    let at = |kyr: f32| {
        s.kyr_bp
            .iter()
            .position(|&k| k <= kyr + 1e-3)
            .map_or(0.0, |i| s.population[i])
    };
    let times = [18.0f32, 15.0, 12.0, 10.0, 8.0, 5.0, 3.0, 2.0, 1.0, 0.0];
    let pops: Vec<String> = times
        .iter()
        .map(|&k| format!("{k}k={:.2e}", at(k)))
        .collect();
    println!("METRIC world population: {}", pops.join(" "));
    let largest: Vec<String> = times
        .iter()
        .map(|&k| {
            let i = people
                .snapshot_kyr
                .iter()
                .position(|&t| t <= k + 1e-3)
                .unwrap_or(people.snapshot_kyr.len().saturating_sub(1));
            let m = people
                .settlements
                .iter()
                .filter_map(|x| x.size_history.get(i).copied())
                .fold(0.0f32, f32::max);
            format!("{k}k={m:.0}")
        })
        .collect();
    println!("METRIC largest settlement: {}", largest.join(" "));
    let founded: Vec<f32> = living.iter().map(|x| x.founded_kyr_bp).collect();
    let oldest = founded.iter().copied().fold(0.0f32, f32::max);
    let pre12 = founded.iter().filter(|&&f| f > 12.0).count();
    let big = living
        .iter()
        .max_by(|a, b| a.population.total_cmp(&b.population))
        .map_or(String::new(), |b| {
            let tail: Vec<String> = people
                .snapshot_kyr
                .iter()
                .zip(&b.size_history)
                .rev()
                .take(6)
                .map(|(t, s)| format!("{t}k={s:.0}"))
                .collect();
            format!(
                "{} pop {:.0} founded {:.1} kyr, history {}",
                b.name,
                b.population,
                b.founded_kyr_bp,
                tail.join(" ")
            )
        });
    println!(
        "METRIC founding: oldest living {oldest:.1} kyr BP, living founded > 12 kyr BP: {pre12}; largest: {big}"
    );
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
    for s in &people.spawns {
        eprintln!(
            "spawn ({:.1}, {:.1}) start {:.1} kyr K {:.1}",
            s.lat, s.lon, s.start_kyr_bp, s.capacity
        );
    }
    for c in people.crossings.iter().filter(|c| c.first_landfall) {
        eprintln!(
            "landfall {:.1} kyr ({:.1}, {:.1}) -> ({:.1}, {:.1})",
            c.kyr_bp, c.from[0], c.from[1], c.to[0], c.to[1]
        );
    }
    for w in &people.warnings {
        eprintln!("warning: {w}");
    }
    world.people = Some(people);
    let people = world.people.as_ref().unwrap();
    metrics(&world, people);

    let base = render::render_equirect_rows(&world, Layer::Elevation, W, H, 0, H);
    let pop = render::render_equirect_rows(&world, Layer::Population, W, H, 0, H);
    let mut img = blend(&base, &pop);
    for s in &people.settlements {
        if s.ruin {
            dot(&mut img, s.lat, s.lon, 1, [90, 90, 90]);
        }
    }
    save(&out.join("population.png"), &img);
    // Present-day carrying capacity at full development, on the same colour scale.
    let mut kw = world.clone();
    if let Some(p) = kw.people.as_mut() {
        p.density = p.capacity.clone();
    }
    let kimg = render::render_equirect_rows(&kw, Layer::Population, W, H, 0, H);
    save(&out.join("capacity.png"), &blend(&base, &kimg));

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
    zoom(&world, people, &out.join("zoom.png"));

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
    let md = people.chronicle_markdown(&world);
    println!("--- chronicle excerpt ---");
    for l in md.lines().take(70) {
        println!("{l}");
    }
    println!("--- ({} lines total) ---", md.lines().count());
}

/// A 4× close-up (1080 × 720 px) of the population around the largest city, with routes
/// and settlements.
fn zoom(world: &worldcore::world::World, people: &population::People, path: &std::path::Path) {
    const Z: u32 = 4;
    const ZW: u32 = 1080;
    const ZH: u32 = 720;
    let Some(top) = people
        .settlements
        .iter()
        .filter(|s| !s.ruin)
        .min_by_key(|s| s.rank)
    else {
        return;
    };
    let (fw, fh) = (W * Z, H * Z);
    let cy = ((90.0 - f64::from(top.lat)) / 180.0 * f64::from(fh)) as i64;
    let cx = ((f64::from(top.lon) + 180.0) / 360.0 * f64::from(fw)) as i64;
    let y0 = (cy - i64::from(ZH) / 2).clamp(0, i64::from(fh - ZH)) as u32;
    let x0 = cx - i64::from(ZW) / 2;
    let crop = |full: &[u8]| -> Vec<u8> {
        let mut v = vec![0u8; (ZW * ZH * 4) as usize];
        for y in 0..ZH {
            for x in 0..ZW {
                let sx = (x0 + i64::from(x)).rem_euclid(i64::from(fw)) as u32;
                let si = ((y * fw + sx) * 4) as usize;
                let di = ((y * ZW + x) * 4) as usize;
                v[di..di + 4].copy_from_slice(&full[si..si + 4]);
            }
        }
        v
    };
    let base = crop(&render::render_equirect_rows(
        world,
        Layer::Elevation,
        fw,
        fh,
        y0,
        y0 + ZH,
    ));
    let pop = crop(&render::render_equirect_rows(
        world,
        Layer::Population,
        fw,
        fh,
        y0,
        y0 + ZH,
    ));
    let mut img = blend(&base, &pop);
    let to_px = |ll: [f32; 2]| -> (i64, i64) {
        let x = ((f64::from(ll[1]) + 180.0) / 360.0 * f64::from(fw)) as i64 - x0;
        let x = (x + i64::from(fw) / 2).rem_euclid(i64::from(fw)) - i64::from(fw) / 2;
        let y = ((90.0 - f64::from(ll[0])) / 180.0 * f64::from(fh)) as i64 - i64::from(y0);
        (x, y)
    };
    let put = |img: &mut Vec<u8>, x: i64, y: i64, c: [u8; 3]| {
        if x >= 0 && y >= 0 && x < i64::from(ZW) && y < i64::from(ZH) {
            let i = ((y as u32 * ZW + x as u32) * 4) as usize;
            img[i..i + 3].copy_from_slice(&c);
        }
    };
    for r in people.routes.iter().filter(|r| !r.abandoned) {
        let c = match r.kind {
            RouteKind::SeaLane => [40, 80, 220],
            RouteKind::TradeRoute => [250, 250, 250],
            RouteKind::Road => [200, 200, 160],
            RouteKind::Track => [130, 120, 100],
        };
        for w in r.path.windows(2) {
            let (a, b) = (to_px(w[0]), to_px(w[1]));
            let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
            if n > i64::from(ZW) {
                continue;
            }
            for i in 0..=n {
                put(
                    &mut img,
                    a.0 + (b.0 - a.0) * i / n,
                    a.1 + (b.1 - a.1) * i / n,
                    c,
                );
            }
        }
    }
    for s in &people.settlements {
        let (r, c) = match (s.ruin, s.tier) {
            (true, _) => (2, [80, 80, 80]),
            (false, SettlementTier::City) => (6, [255, 255, 255]),
            (false, SettlementTier::Town) => (3, [255, 230, 120]),
            (false, SettlementTier::Village) => (2, [20, 20, 20]),
        };
        let (x, y) = to_px([s.lat, s.lon]);
        let ro = r + 1;
        for dy in -ro..=ro {
            for dx in -ro..=ro {
                let d2 = dx * dx + dy * dy;
                if d2 <= r * r {
                    put(&mut img, x + dx, y + dy, c);
                } else if d2 <= ro * ro {
                    put(&mut img, x + dx, y + dy, [0, 0, 0]);
                }
            }
        }
    }
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), ZW, ZH);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&img).unwrap();
    eprintln!("wrote {}", path.display());
}
