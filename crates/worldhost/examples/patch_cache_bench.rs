//! Numbers behind the persistent detail-patch cache (`worldhost::patchcache`): single-thread
//! solve time vs encoded size and encode/decode time per cascade level, on a Standard world.
//!
//! `cargo run -p terraforge-worldhost --release --example patch_cache_bench -- [seed]`

use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::detail::{CascadeCache, CubeGrid, ensure_cascade, patches_at, solve_patch};
use worldcore::detail_view;
use worldcore::history::History;
use worldcore::math;
use worldcore::progress::Ctx;
use worldhost::patchcache;

fn main() {
    let seed = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "terraforge".into());
    let cfg = WorldConfig {
        seed,
        quality: Quality::Standard,
        ..Default::default()
    };
    let ctx = Ctx::silent();
    let mut h = History::new(&cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx).unwrap();
    let mut world = h.finish_terrain(0, cfg.timeline.duration_myr, &cfg);
    worldcore::pipeline::finish(&mut world, &ctx).unwrap();
    // Highest cell.
    let c = (0..world.mesh.len())
        .max_by(|&a, &b| world.elevation[a].total_cmp(&world.elevation[b]))
        .unwrap();
    let p = world.mesh.points[c];
    eprintln!("site {:?}", math::to_lat_lon(p));
    let cascade = detail_view::cascade();
    let t = Instant::now();
    let wk = patchcache::world_key(&world, &cascade.levels[0]);
    eprintln!("world key {wk:016x}: {:.2?}", t.elapsed());
    let mut cache = CascadeCache::for_world(&world, &cascade);
    ensure_cascade(&world, &cascade, 0, &[p], &mut cache);
    for level in 0..=1usize {
        let prm = &cascade.levels[level];
        if level > 0 {
            ensure_cascade(&world, &cascade, level, &[p], &mut cache);
        }
        let grid = CubeGrid::new(world.radius_km(), prm.res_km);
        for id in patches_at(&world, prm, &[p]).into_iter().take(3) {
            let parent = (level > 0).then(|| (&cascade.levels[level - 1], &cache.sets[level - 1]));
            let t = Instant::now();
            let coarse = cache.coarse.as_ref().expect("built");
            let patch = solve_patch(&world, coarse, &grid, prm, parent, id);
            let solve = t.elapsed();
            let key = patchcache::patch_key(wk, level, prm, id);
            let kh = patchcache::key_hash(&key);
            let t = Instant::now();
            let enc = patchcache::encode(&patch, kh);
            let te = t.elapsed();
            let t = Instant::now();
            let dec = patchcache::decode(&enc, kh, id).unwrap();
            let td = t.elapsed();
            assert_eq!(dec.height, patch.height);
            eprintln!(
                "level {level} {:?}: {}x{} solve {:.2?} (1 thread) | raw {} B, encoded {} B ({:.0} %), encode {:.1?}, decode {:.1?}",
                id,
                patch.nx,
                patch.ny,
                solve,
                patch.bytes(),
                enc.len(),
                100.0 * enc.len() as f64 / patch.bytes() as f64,
                te,
                td
            );
        }
    }
}
