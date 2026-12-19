//! M12 performance harness: per-stage Phase F timings, peak working set, and output
//! fingerprints (to prove optimizations are bit-identical at Standard/High/Ultra).
//! `cargo run -p terraforge-worldcore --release --example stage_bench -- [quality] [seed]`
//! Set `STAGE_BENCH_PROGRESS=1` to also print sub-stage progress timestamps.

use std::sync::Mutex;
use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::hashing::Fingerprint;
use worldcore::history::History;
use worldcore::progress::Ctx;

#[cfg(windows)]
mod win {
    #[repr(C)]
    #[derive(Default)]
    pub struct ProcessMemoryCounters {
        pub cb: u32,
        pub page_fault_count: u32,
        pub peak_working_set_size: usize,
        pub working_set_size: usize,
        pub quota_peak_paged_pool_usage: usize,
        pub quota_paged_pool_usage: usize,
        pub quota_peak_non_paged_pool_usage: usize,
        pub quota_non_paged_pool_usage: usize,
        pub pagefile_usage: usize,
        pub peak_pagefile_usage: usize,
    }
    unsafe extern "system" {
        pub fn GetCurrentProcess() -> isize;
        pub fn K32GetProcessMemoryInfo(
            process: isize,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }
}

/// (current, peak) working set of this process in MB (Windows: psapi; elsewhere: VmRSS/VmHWM).
fn mem_mb() -> Option<(f64, f64)> {
    #[cfg(windows)]
    {
        let mut c = win::ProcessMemoryCounters {
            cb: std::mem::size_of::<win::ProcessMemoryCounters>() as u32,
            ..Default::default()
        };
        // SAFETY: valid out-pointer and size for the current-process pseudo handle.
        let ok = unsafe { win::K32GetProcessMemoryInfo(win::GetCurrentProcess(), &mut c, c.cb) };
        (ok != 0).then(|| {
            (
                c.working_set_size as f64 / 1048576.0,
                c.peak_working_set_size as f64 / 1048576.0,
            )
        })
    }
    #[cfg(not(windows))]
    {
        let s = std::fs::read_to_string("/proc/self/status").ok()?;
        let kb = |k: &str| -> Option<f64> {
            let l = s.lines().find(|l| l.starts_with(k))?;
            l.split_whitespace().nth(1)?.parse().ok()
        };
        Some((kb("VmRSS")? / 1024.0, kb("VmHWM")? / 1024.0))
    }
}

fn mem_str() -> String {
    mem_mb().map_or_else(String::new, |(c, p)| {
        format!("   ws {c:>6.0} MB  peak {p:>6.0} MB")
    })
}

fn main() {
    let mut args = std::env::args().skip(1);
    let quality = match args.next().as_deref() {
        Some("draft") => Quality::Draft,
        Some("high") => Quality::High,
        Some("ultra") => Quality::Ultra,
        _ => Quality::Standard,
    };
    let seed = args.next().unwrap_or_else(|| "terraforge".into());
    let progress = std::env::var_os("STAGE_BENCH_PROGRESS").is_some();
    let cfg = WorldConfig {
        seed,
        quality,
        ..Default::default()
    };
    println!(
        "quality {:?}, threads {}",
        quality,
        rayon::current_num_threads()
    );
    let t0 = Instant::now();
    let last = Mutex::new((String::new(), Instant::now()));
    let report = |stage: &str, _f: f64| {
        if !progress {
            return;
        }
        let mut l = last.lock().unwrap();
        if l.0 != stage {
            let now = Instant::now();
            if !l.0.is_empty() {
                println!("    · {:<28} {:>8.2?}", l.0, now - l.1);
            }
            *l = (stage.to_string(), now);
        }
    };
    let never = std::sync::atomic::AtomicBool::new(false);
    let ctx = Ctx::new(&report, &never);

    let t = Instant::now();
    let mut h = History::new(&cfg);
    h.run(0, cfg.timeline.duration_myr, &Ctx::silent())
        .expect("not cancelled");
    println!("{:<18} {:>9.2?}{}", "history", t.elapsed(), mem_str());
    let t = Instant::now();
    let mesh = worldcore::terrain::build_mesh(&cfg);
    println!("{:<18} {:>9.2?}{}", "mesh (alone)", t.elapsed(), mem_str());
    drop(mesh);
    let t = Instant::now();
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, &cfg);
    println!(
        "{:<18} {:>9.2?}{}",
        "finish_terrain",
        t.elapsed(),
        mem_str()
    );
    drop(h);

    let tf = Instant::now();
    let time = |name: &str, f: &mut dyn FnMut()| {
        let t = Instant::now();
        f();
        println!("{:<18} {:>9.2?}{}", name, t.elapsed(), mem_str());
    };
    time("climate #1", &mut || {
        w.climate = Some(worldcore::climate::simulate(&w, &ctx).unwrap());
    });
    time("hydro #1", &mut || {
        worldcore::hydro::simulate(&mut w, &ctx).unwrap();
    });
    time("climate #2", &mut || {
        w.climate = None; // as `pipeline::run_climate`
        w.climate = Some(worldcore::climate::simulate(&w, &ctx).unwrap());
    });
    time("hydro #2", &mut || {
        worldcore::hydro::simulate(&mut w, &ctx).unwrap();
    });
    time("epoch", &mut || {
        w.epoch = Some(worldcore::epoch::simulate(&w, &ctx).unwrap());
    });
    time("landforms", &mut || {
        let lf = worldcore::landforms::apply(&mut w, &ctx).unwrap();
        w.landforms = Some(lf);
    });
    time("biomes", &mut || {
        w.life = Some(worldcore::biome::classify(&w, &ctx).unwrap());
    });
    time("population", &mut || {
        worldcore::pipeline::run_from(&mut w, worldcore::pipeline::Stage::Population, &ctx)
            .unwrap();
    });
    report("", 1.0);
    println!("{:<18} {:>9.2?}", "PHASE F total", tf.elapsed());
    println!("{:<18} {:>9.2?}", "wall total", t0.elapsed());
    if let Some((_, peak)) = mem_mb() {
        println!("peak working set   {peak:.0} MB");
    }

    // Fingerprints of every stage output.
    let mut f = Fingerprint::default();
    f.vec3s(&w.mesh.points)
        .u32s(&w.mesh.triangles.concat())
        .f64s(&w.mesh.area);
    println!("hash mesh       {}", f.hex());
    let mut f = Fingerprint::default();
    f.f32s(&w.elevation);
    if let Some(h) = &w.hydro {
        f.f32s(&h.discharge).bytes(&h.order);
    }
    println!("hash hydrology  {}", f.hex());
    if let Some(c) = &w.climate {
        let mut f = Fingerprint::default();
        for (t, p) in c.temp.iter().zip(&c.precip) {
            f.f32s(t).f32s(p);
        }
        println!("hash climate    {}", f.hex());
    }
    if let Some(e) = &w.epoch {
        let mut f = Fingerprint::default();
        f.f32s(&e.ice).f32s(&e.aridity);
        println!("hash epoch      {}", f.hex());
    }
    if let Some(lf) = &w.landforms {
        let mut f = Fingerprint::default();
        for l in &lf.features {
            f.bytes(l.kind.id().as_bytes());
            for c in &l.cells {
                f.bytes(&c.to_le_bytes());
            }
        }
        println!("hash landforms  {}", f.hex());
    }
    if let Some(l) = &w.life {
        let mut f = Fingerprint::default();
        f.bytes(&l.biome).bytes(&l.koppen).f32s(&l.npp);
        println!("hash biomes     {}", f.hex());
    }
    if let Some(p) = &w.people {
        let mut f = Fingerprint::default();
        f.f32s(&p.density);
        for r in &p.region {
            f.bytes(&r.to_le_bytes());
        }
        f.bytes(
            format!(
                "{:?}{:?}{:?}{:?}",
                p.settlements, p.routes, p.regions, p.cultures
            )
            .as_bytes(),
        );
        f.bytes(format!("{:?}{:?}", p.migrations, p.culture_events).as_bytes());
        println!("hash population {}", f.hex());
    }

    // Tile throughput (256 px XYZ tiles, as the explorer requests them) around the
    // largest-elevation land cell, at a few zooms.
    let peak = (0..w.mesh.len())
        .max_by(|&a, &b| w.elevation[a].total_cmp(&w.elevation[b]))
        .unwrap_or(0);
    let (lat, lon) = worldcore::math::to_lat_lon(w.mesh.points[peak]);
    for layer in ["elevation", "satellite", "biome"] {
        let l = worldcore::render::Layer::parse(layer).expect("layer");
        for z in [4u8, 9, 14] {
            let nz = f64::from(1u32 << z);
            let x = (((lon + 180.0) / 360.0) * nz) as u32;
            let lr = lat.to_radians();
            let merc =
                worldcore::math::ln(worldcore::math::tan(lr) + 1.0 / worldcore::math::cos(lr));
            let y = ((1.0 - merc / std::f64::consts::PI) / 2.0 * nz) as u32;
            let t = Instant::now();
            let mut tiles = 0;
            for dy in 0..3u32 {
                for dx in 0..3u32 {
                    let (tx, ty) = ((x + dx).min((1 << z) - 1), (y + dy).min((1 << z) - 1));
                    std::hint::black_box(worldcore::render::render_tile(&w, l, z, tx, ty, 256));
                    tiles += 1;
                }
            }
            println!(
                "tile {layer:<10} z{z:<2} {:>7.1} ms/tile",
                t.elapsed().as_secs_f64() * 1000.0 / f64::from(tiles)
            );
        }
    }
}
