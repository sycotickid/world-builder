//! Visual QA for the life stages: builds a noise world with the synthetic fallback climate,
//! runs the recent epoch and biomes, and writes equirectangular PNGs.
//! `cargo run -p terraforge-worldcore --release --example biome_preview -- <out_dir> [seed] [draft|standard|high]`

use std::time::Instant;

use worldcore::biome;
use worldcore::config::{Quality, WorldConfig};
use worldcore::epoch;
use worldcore::progress::Ctx;
use worldcore::render::{self, Layer};

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().expect("out dir"));
    let seed = args.next().unwrap_or_else(|| "terraforge".into());
    let quality = match args.next().as_deref() {
        Some("draft") => Quality::Draft,
        Some("high") => Quality::High,
        _ => Quality::Standard,
    };
    std::fs::create_dir_all(&out).unwrap();
    let cfg = WorldConfig {
        seed,
        quality,
        ..Default::default()
    };
    let t = Instant::now();
    let mut world = worldcore::terrain::noise_world(&cfg);
    // The noise planet drops every ocean cell at least 200 m; restore shallow shelves so
    // sea-level change and turquoise shelf water show up in the preview.
    for e in &mut world.elevation {
        if *e < 0.0 {
            *e = ((*e + 200.0) / 1.6).min(-1.0);
        }
    }
    world.elevation_changed();
    world.climate = Some(biome::fallback_climate(&world));
    eprintln!("world + fallback climate: {:.2?}", t.elapsed());

    let ctx = Ctx::silent();
    let t = Instant::now();
    let ep = epoch::simulate(&world, &ctx).unwrap();
    eprintln!("epoch: {:.2?}", t.elapsed());
    eprintln!(
        "glacial max {:.1} kyr BP, sea level min {:.0} m, {} land bridges",
        ep.glacial_max_kyr,
        ep.sea_level_min_m,
        ep.land_bridges.len()
    );
    for b in ep.land_bridges.iter().take(8) {
        eprintln!(
            "  bridge at {:.1},{:.1}: {} cells, {:.0} km², sill {:.0} m, joins {:?}",
            b.lat,
            b.lon,
            b.cells.len(),
            b.area_km2,
            b.sill_m,
            b.connects
        );
    }
    world.epoch = Some(ep);

    let t = Instant::now();
    let life = biome::classify(&world, &ctx).unwrap();
    eprintln!("biomes: {:.2?}", t.elapsed());
    let mut hist = [0usize; biome::id::COUNT];
    for &b in &life.biome {
        hist[b as usize] += 1;
    }
    for (b, &count) in hist.iter().enumerate() {
        if count > 0 {
            eprintln!("  {:<30} {count}", biome::biome_name(b as u8));
        }
    }
    world.life = Some(life);

    let (w, h) = (1440u32, 720u32);
    for name in [
        "satellite",
        "biome",
        "koppen",
        "aridity",
        "ice",
        "npp",
        "soil",
    ] {
        let t = Instant::now();
        let layer = Layer::parse(name).unwrap();
        let rgba = render::render_equirect_rows(&world, layer, w, h, 0, h);
        let path = out.join(format!("{name}.png"));
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        eprintln!("wrote {} in {:.2?}", path.display(), t.elapsed());
    }
}
