//! Per-stage timings against SPEC §10:
//! `cargo run -p terraforge-worldhost --release --example budget_bench -- [quality] [seed] [population]`
//! (quality: draft|standard|high|ultra; population: off|low|medium|high|extreme).
//!
//! Prints one `stage  seconds` line per budget row, then tile render times and, on Windows,
//! the process peak working set.

use std::time::Instant;

use worldcore::config::{PopulationDetail, Quality, WorldConfig};
use worldcore::history::History;
use worldcore::progress::Ctx;
use worldcore::render::Layer;
use worldcore::world::World;

struct EpochHistory<'a> {
    world: &'a World,
    epoch: &'a worldcore::epoch::RecentEpoch,
}

impl worldcore::population::ClimateHistory for EpochHistory<'_> {
    fn k_modifier(&self, cell: usize, kyr_bp: f32) -> f32 {
        self.epoch.k_modifier(self.world, cell, kyr_bp)
    }
    fn sea_level_m(&self, kyr_bp: f32) -> f32 {
        self.epoch.sample_at(kyr_bp).sea_level_m
    }
}

fn secs(t: Instant) -> f64 {
    t.elapsed().as_secs_f64()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let quality = match args.get(1).map(String::as_str) {
        Some("draft") => Quality::Draft,
        Some("high") => Quality::High,
        Some("ultra") => Quality::Ultra,
        _ => Quality::Standard,
    };
    let seed = args.get(2).cloned().unwrap_or_else(|| "terraforge".into());
    let detail = match args.get(3).map(String::as_str) {
        Some("off") => PopulationDetail::Off,
        Some("low") => PopulationDetail::Low,
        Some("high") => PopulationDetail::High,
        Some("extreme") => PopulationDetail::Extreme,
        _ => PopulationDetail::Medium,
    };
    let mut cfg = WorldConfig {
        quality,
        seed: seed.clone(),
        ..Default::default()
    };
    cfg.population.detail = detail;
    println!("# {quality:?} seed={seed} population={detail:?}");
    let ctx = Ctx::silent();
    let total = Instant::now();
    let row = |name: &str, s: f64| println!("{name:<24} {s:>8.3}");

    let t = Instant::now();
    let mut h = History::new(&cfg);
    let _preview = h.frame_world(0, 0.0).expect("frame");
    row("mesh+plates+preview", secs(t));

    let t = Instant::now();
    h.run(0, cfg.timeline.duration_myr, &ctx).expect("run");
    row("phase_h", secs(t));

    // Resume: the last checkpoint before the end plus up to 12 steps.
    let ci = cfg.timeline.checkpoint_interval_myr;
    let resume_t =
        (cfg.timeline.duration_myr / ci).floor() * ci - ci + 12.0 * cfg.timeline.step_myr;
    let t = Instant::now();
    let _st = h.state_at(0, resume_t);
    row("resume_12_steps", secs(t));

    let t = Instant::now();
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, &cfg);
    row("phase_f_terrain", secs(t));
    println!("{:<24} {:>8}", "cells", w.mesh.len());
    drop(h);

    let t = Instant::now();
    w.climate = Some(worldcore::climate::simulate(&w, &ctx).expect("climate"));
    row("climate", secs(t));

    let t = Instant::now();
    worldcore::hydro::simulate(&mut w, &ctx).expect("hydro");
    let t_h1 = secs(t);
    let t2 = Instant::now();
    w.climate = None; // as `pipeline::run_climate`: the re-pass does not hold both
    w.climate = Some(worldcore::climate::simulate(&w, &ctx).expect("climate"));
    let t_c2 = secs(t2);
    let t2 = Instant::now();
    worldcore::hydro::simulate(&mut w, &ctx).expect("hydro");
    let t_h2 = secs(t2);
    row("hydro_pass1", t_h1);
    row("climate_repass", t_c2);
    row("hydro_pass2", t_h2);
    row("hydro_total(+repass)", secs(t));

    let t = Instant::now();
    w.epoch = Some(worldcore::epoch::simulate(&w, &ctx).expect("epoch"));
    let t_e = secs(t);
    row("epoch", t_e);
    let t = Instant::now();
    w.landforms = Some(worldcore::landforms::apply(&mut w, &ctx).expect("landforms"));
    let t_l = secs(t);
    row("landforms", t_l);
    let t = Instant::now();
    w.life = Some(worldcore::biome::classify(&w, &ctx).expect("biomes"));
    let t_b = secs(t);
    row("biomes", t_b);
    row("epoch+landforms+biomes", t_e + t_l + t_b);

    let t = Instant::now();
    let people = {
        let epoch = w.epoch.as_ref().expect("epoch");
        let hist = EpochHistory { world: &w, epoch };
        worldcore::population::simulate(&w, &hist, &ctx).expect("population")
    };
    w.people = Some(people);
    row("population", secs(t));

    let t = Instant::now();
    let mut vec_total = 0.0_f64;
    let mut vec_hashes = Vec::new();
    for kind in [
        "coastline",
        "contours",
        "rivers",
        "lakes",
        "plates",
        "jets",
        "settlements",
        "routes",
        "regions",
        "migrations",
        "labels",
    ] {
        let tk = Instant::now();
        let s = worldhost::vectors::vectors(&w, kind).expect("vectors");
        let dt = secs(tk);
        vec_total += dt;
        vec_hashes.push((kind, hash_str(&s)));
        println!("  vec {kind:<18} {dt:>8.3}  ({} KB)", s.len() / 1024);
    }
    let _ = vec_total;
    row("vectors+labels", secs(t));
    row("TOTAL", secs(total));

    // Tiles (render + PNG encode), plain layers, several zooms.
    let layers = [
        "elevation",
        "satellite",
        "biome",
        "temperature",
        "precipitation",
        "population",
    ];
    let tiles: [(u8, u32, u32); 6] = [
        (0, 0, 0),
        (2, 1, 1),
        (4, 9, 6),
        (6, 33, 25),
        (8, 130, 100),
        (10, 520, 400),
    ];
    let mut all = Vec::new();
    for l in layers {
        let layer = Layer::parse(l).expect("layer");
        let mut per = Vec::new();
        for &(z, x, y) in &tiles {
            let t = Instant::now();
            let rgba = worldcore::render::render_tile(&w, layer, z, x, y, 256);
            let _png = worldhost::tiles::encode_png(&rgba, 256, 256).expect("png");
            per.push(secs(t) * 1000.0);
        }
        all.extend_from_slice(&per);
        let s: Vec<String> = per.iter().map(|v| format!("{v:.1}")).collect();
        println!("  tile {l:<14} ms z0,2,4,6,8,10: {}", s.join(" "));
    }
    all.sort_by(f64::total_cmp);
    println!(
        "tile_ms median {:.1} max {:.1}",
        all[all.len() / 2],
        all[all.len() - 1]
    );

    #[cfg(windows)]
    {
        let pid = std::process::id();
        if let Ok(o) = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!("(Get-Process -Id {pid}).PeakWorkingSet64"),
            ])
            .output()
        {
            let b: f64 = String::from_utf8_lossy(&o.stdout)
                .trim()
                .parse()
                .unwrap_or(0.0);
            println!("peak_working_set_mb {:.0}", b / 1048576.0);
        }
    }

    // Full output fingerprints (Debug streams every field; f32/f64 Debug is round-trip
    // exact), computed after the peak-memory probe so they do not distort it.
    if std::env::var_os("BUDGET_BENCH_NO_HASH").is_none() {
        println!("fp mesh        {}", hash_dbg(&*w.mesh));
        println!("fp elevation   {}", hash_dbg(&w.elevation));
        println!("fp geology     {}", hash_dbg(&w.geology));
        println!("fp climate     {}", hash_dbg(&w.climate));
        println!("fp hydro       {}", hash_dbg(&w.hydro));
        println!("fp epoch       {}", hash_dbg(&w.epoch));
        // `elapsed_ms` is wall-clock diagnostics, not output.
        let lf = w.landforms.as_ref().map(|l| (&l.features, &l.cell_feature));
        println!("fp landforms   {}", hash_dbg(&lf));
        println!("fp life        {}", hash_dbg(&w.life));
        println!("fp people      {}", hash_dbg(&w.people));
        for (k, hsh) in vec_hashes {
            println!("fp vec {k:<14} {hsh}");
        }
    }
}

struct FpWriter(worldcore::hashing::Fingerprint);

impl std::fmt::Write for FpWriter {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.bytes(s.as_bytes());
        Ok(())
    }
}

fn hash_dbg<T: std::fmt::Debug + ?Sized>(v: &T) -> String {
    use std::fmt::Write;
    let mut h = FpWriter(worldcore::hashing::Fingerprint::default());
    let _ = write!(h, "{v:?}");
    h.0.hex()
}

fn hash_str(s: &str) -> String {
    let mut f = worldcore::hashing::Fingerprint::default();
    f.bytes(s.as_bytes());
    f.hex()
}
