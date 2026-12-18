//! Visual QA: renders equirectangular PNGs of a world's layers.
//! `cargo run -p terraforge-worldcore --release --example preview -- <out_dir> [seed] [quality] [layers,...]`

use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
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
    let layers = args.next().unwrap_or_else(|| "elevation".into());
    std::fs::create_dir_all(&out).unwrap();
    let cfg = WorldConfig {
        seed,
        quality,
        ..Default::default()
    };
    let t = Instant::now();
    let world = worldcore::golden::preview_world(&cfg);
    eprintln!("world built in {:.2?}", t.elapsed());
    let (w, h) = (1024u32, 512u32);
    for name in layers.split(',') {
        let layer = Layer::parse(name).unwrap_or_else(|| panic!("bad layer {name}"));
        let rgba = render::render_equirect_rows(&world, layer, w, h, 0, h);
        let path = out.join(format!("{}.png", name.replace(':', "_")));
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        eprintln!("wrote {}", path.display());
    }
}
