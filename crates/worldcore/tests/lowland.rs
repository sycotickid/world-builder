//! The lowland layer against its pass bounds (`docs/design/lowland-detail.md`): Earth-target
//! statistics on several seeds, qualities and kinds of land, agreement of overlapping
//! patches, purity and cancelling.

use std::sync::{Arc, Mutex, OnceLock};

use rayon::prelude::*;
use worldcore::config::{Quality, WorldConfig};
use worldcore::detail::lowland::{LowlandModel, lowland_patch};
use worldcore::detail::stats::{SiteKind, lowland_box, pick_site, terrain_stats};
use worldcore::detail::{Coarse, CubeGrid, GeoBox, PatchId, patches_at};
use worldcore::detail_rivers::CoarseRivers;
use worldcore::detail_view;
use worldcore::history::History;
use worldcore::math;
use worldcore::progress::Ctx;
use worldcore::world::World;

type Built = (Arc<World>, Arc<CoarseRivers>);

/// A finished world (history, terrain and hydrology) and its drawn rivers, built once per
/// seed and quality.
fn world(seed: &str, quality: Quality) -> Built {
    static WORLDS: OnceLock<Mutex<Vec<(String, Quality, Built)>>> = OnceLock::new();
    let worlds = WORLDS.get_or_init(Mutex::default);
    if let Some((_, _, b)) = worlds
        .lock()
        .unwrap()
        .iter()
        .find(|(s, q, _)| s == seed && *q == quality)
    {
        return b.clone();
    }
    let cfg = WorldConfig {
        seed: seed.into(),
        quality,
        ..Default::default()
    };
    let ctx = Ctx::silent();
    let mut h = History::new(&cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx).unwrap();
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, &cfg);
    worldcore::pipeline::finish(&mut w, &ctx).unwrap();
    let coarse = Coarse::new(&w, &detail_view::cascade().levels[0].relief);
    let rivers = CoarseRivers::with_trunks(&w, coarse.trunks.clone());
    let built = (Arc::new(w), Arc::new(rivers));
    worlds
        .lock()
        .unwrap()
        .push((seed.into(), quality, built.clone()));
    built
}

fn site_box(w: &World, kind: SiteKind, km: f64) -> GeoBox {
    let c = pick_site(w, kind).expect("site");
    let (lat, lon) = math::to_lat_lon(w.mesh.points[c]);
    GeoBox::around(lat, lon, km, w.radius_km())
}

/// Every bound B1–B10 holds on a plain, hills, a coast, a river valley and a desert of two
/// Draft worlds and a Standard one.
#[test]
fn lowland_meets_the_earth_targets() {
    let cascade = detail_view::cascade();
    let mut failures = Vec::new();
    let mut checked = 0;
    for (seed, quality) in [
        ("terraforge", Quality::Draft),
        ("alpha", Quality::Draft),
        ("alpha", Quality::Standard),
    ] {
        let (w, rivers) = world(seed, quality);
        for kind in SiteKind::ALL {
            let b = lowland_box(&w, &rivers, &cascade, &site_box(&w, kind, 24.0));
            for bound in b.bounds(kind) {
                checked += 1;
                if !bound.pass {
                    failures.push(format!(
                        "{seed} {quality:?} {}: {} ({})",
                        kind.name(),
                        bound.name,
                        bound.value
                    ));
                }
            }
        }
    }
    assert!(checked >= 150, "{checked} bounds checked");
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Neighbouring patches agree where they are blended (B11): over the cells both have weight
/// at (the blend band, at least `margin − blend / 2` cells inside either patch's rim), the
/// rms difference of land heights is at most a quarter of the 1 km relief and four in five
/// channel cells are channels in both, so the blend between them shows no seam or doubled
/// valley.
#[test]
fn overlapping_patches_agree() {
    let (w, rivers) = world("terraforge", Quality::Draft);
    let cascade = detail_view::cascade();
    let level = cascade.lowland_level().expect("lowland layer");
    let prm = cascade.params(level);
    let model = cascade.lowland.expect("lowland layer");
    let grid = CubeGrid::new(w.radius_km(), prm.res_km);
    let rim = i64::from(prm.margin - prm.blend / 2);
    for kind in [SiteKind::Hills, SiteKind::Valley] {
        let b = site_box(&w, kind, 4.0);
        let centre = b.pixel(3, 3, 1, 1);
        let id = patches_at(&w, prm, &[centre])[0];
        let pairs = [
            (
                id,
                PatchId {
                    pi: id.pi + 1,
                    ..id
                },
            ),
            (
                id,
                PatchId {
                    pj: id.pj + 1,
                    ..id
                },
            ),
        ];
        for (a, c) in pairs {
            let [la, lc] = [a, c].map(|id| {
                lowland_patch(&w, &rivers, &grid, prm, &model, id, &|| false).expect("not stopped")
            });
            let (pa, pc) = (&la.patch, &lc.patch);
            let (mut sq, mut n, mut channels, mut shared) = (0.0, 0usize, 0usize, 0usize);
            for y in 0..pa.ny {
                for x in 0..pa.nx {
                    let (gi, gj) = (pa.i0 + x as i64, pa.j0 + y as i64);
                    let (xc, yc) = (gi - pc.i0, gj - pc.j0);
                    let inner = |v: i64, len: usize| v >= rim && v < len as i64 - rim;
                    if !(inner(xc, pc.nx) && inner(yc, pc.ny))
                        || !inner(x as i64, pa.nx)
                        || !inner(y as i64, pa.ny)
                    {
                        continue;
                    }
                    let ha = pa.height[y * pa.nx + x];
                    let hc = pc.height[yc as usize * pc.nx + xc as usize];
                    if ha <= 0.0 {
                        continue;
                    }
                    sq += f64::from(ha - hc).powi(2);
                    n += 1;
                    let ca = la.channel[y * pa.nx + x];
                    let cc = lc.channel[yc as usize * pc.nx + xc as usize];
                    channels += usize::from(ca || cc);
                    shared += usize::from(ca && cc);
                }
            }
            assert!(n > 1000, "{kind:?}: {n} blended cells");
            let land: Vec<bool> = pa.height.iter().map(|&h| h > 0.0).collect();
            let relief = terrain_stats(&pa.height, pa.nx, pa.ny, 62.5, Some(&land)).relief_1km;
            let rms = math::sqrt(sq / n as f64);
            let agree = shared as f64 / channels.max(1) as f64;
            println!(
                "{kind:?} {a:?}/{c:?}: rms {rms:.2} m, 1 km relief {relief:.2} m, channels agree {agree:.3} of {channels}"
            );
            assert!(
                agree >= 0.8,
                "{kind:?} {a:?}/{c:?}: channels agree on {agree:.3} of {channels} cells"
            );
            assert!(
                rms <= 0.25 * relief.max(1.0),
                "{kind:?} {a:?}/{c:?}: rms {rms:.2} m against 1 km relief {relief:.2} m"
            );
        }
    }
}

/// A patch is a pure function of the world and its id: built alone, or among others on
/// several threads in any order, it is bit-identical.
#[test]
fn patches_do_not_depend_on_order() {
    let (w, rivers) = world("alpha", Quality::Draft);
    let cascade = detail_view::cascade();
    let level = cascade.lowland_level().expect("lowland layer");
    let prm = cascade.params(level);
    let model = cascade.lowland.expect("lowland layer");
    let grid = CubeGrid::new(w.radius_km(), prm.res_km);
    let b = site_box(&w, SiteKind::Valley, 30.0);
    let pts: Vec<_> = (0..64).map(|i| b.pixel(8, 8, i % 8, i / 8)).collect();
    let ids = patches_at(&w, prm, &pts);
    assert!(ids.len() >= 4, "{} patches", ids.len());
    let build = |id: PatchId| {
        lowland_patch(&w, &rivers, &grid, prm, &model, id, &|| false)
            .expect("not stopped")
            .patch
    };
    let forward: Vec<_> = ids.par_iter().map(|&id| build(id)).collect();
    let mut backward: Vec<_> = ids.iter().rev().map(|&id| build(id)).collect();
    backward.reverse();
    for (a, b) in forward.iter().zip(&backward) {
        assert_eq!(a.height, b.height, "{:?}", a.id);
        assert_eq!(a.area_km2, b.area_km2, "{:?}", a.id);
        assert_eq!(a.dir, b.dir, "{:?}", a.id);
    }
}

/// Building a patch stops when asked.
#[test]
fn building_stops_when_asked() {
    let (w, rivers) = world("alpha", Quality::Draft);
    let cascade = detail_view::cascade();
    let level = cascade.lowland_level().expect("lowland layer");
    let prm = cascade.params(level);
    let model = cascade.lowland.expect("lowland layer");
    let grid = CubeGrid::new(w.radius_km(), prm.res_km);
    let b = site_box(&w, SiteKind::Hills, 4.0);
    let id = patches_at(&w, prm, &[b.pixel(3, 3, 1, 1)])[0];
    assert!(lowland_patch(&w, &rivers, &grid, prm, &model, id, &|| true).is_none());
    let polls = std::sync::atomic::AtomicUsize::new(0);
    let late = || polls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 2;
    assert!(lowland_patch(&w, &rivers, &grid, prm, &model, id, &late).is_none());
}

/// Flat land gets no valley relief, and the relief ramps in with the coarse relief.
#[test]
fn flat_land_gets_no_valleys() {
    let m = LowlandModel::default();
    assert_eq!(m.weight(m.flat_m.0), 0.0);
    assert_eq!(m.valley_relief(40.0, 3.0, 10.0), 0.0);
    assert_eq!(m.weight(m.flat_m.1), 1.0);
    assert!(m.valley_relief(40.0, 3.0, 50.0) > 0.0);
    assert!(m.valley_relief(40.0, 3.0, 50.0) < m.valley_relief(40.0, 3.0, 200.0));
    assert!(m.valley_relief(30.0, 3.0, 200.0) < m.valley_relief(60.0, 3.0, 200.0));
    assert!(m.valley_relief(40.0, 12.0, 200.0) < m.valley_relief(40.0, 3.0, 200.0));
}

struct Fake {
    lowland: Option<f32>,
}

impl worldcore::render::ElevationDetail for Fake {
    fn eroded(&self, world: &World, p: math::Vec3) -> Option<f32> {
        Some(worldcore::render::Sampler::new(world).elevation(p) + 40.0)
    }

    fn lowland(&self, _world: &World, _p: math::Vec3, plain: f32) -> Option<f32> {
        self.lowland.map(|d| plain + d)
    }
}

/// The rendered surface is the lowland one where the detail-erosion gate is shut (kept above
/// min(plain, 0.5 m), so land stays land), cross-fades to the eroded one as the gate opens (so
/// it is continuous at gate borders), leaves water alone, and without a lowland layer is
/// exactly what it was.
#[test]
fn rendering_blends_lowland_under_the_gate() {
    let (w, _) = world("alpha", Quality::Draft);
    let without = Fake { lowland: None };
    let with = Fake {
        lowland: Some(-3.0),
    };
    let mut plain = worldcore::render::Sampler::new(&w);
    let mut a = worldcore::render::Sampler::with_detail(&w, Some(&without));
    let mut b = worldcore::render::Sampler::with_detail(&w, Some(&with));
    let (mut shut, mut open, mut water) = (0, 0, 0);
    for c in (0..w.mesh.len()).step_by(7) {
        let p = w.mesh.points[c];
        let inputs = plain.detail_inputs(p);
        let e = inputs.elevation;
        let k = inputs.gate;
        let eroded = e + 40.0;
        let old = if k > 0.0 {
            (f64::from(e) + k * f64::from(eroded - e)).max(1.0) as f32
        } else {
            e
        };
        assert_eq!(a.elevation(p), old, "cell {c}");
        let got = b.elevation(p);
        if e <= 0.0 {
            water += 1;
            assert_eq!(got, e, "cell {c}");
        } else if k <= 0.0 {
            shut += 1;
            assert_eq!(got, (e - 3.0).max(e.min(0.5)), "cell {c}");
        } else {
            open += 1;
            let low = f64::from((e - 3.0).max(e.min(0.5)));
            let want = (low + k * (f64::from(eroded) - low)).max(1.0) as f32;
            assert_eq!(got, want, "cell {c}");
        }
    }
    assert!(
        shut > 100 && open > 10 && water > 100,
        "{shut} {open} {water}"
    );
}

/// At the edge of a high-detail area the lowland surface cross-fades into the plain one over
/// the blend band, in proportion to the weight of the patches present, so there is no step
/// where the area ends.
#[test]
fn lowland_fades_into_the_plain_surface_where_patches_are_missing() {
    let (w, rivers) = world("terraforge", Quality::Draft);
    let cascade = detail_view::cascade();
    let level = cascade.lowland_level().expect("lowland layer");
    let prm = cascade.params(level);
    let model = cascade.lowland.expect("lowland layer");
    let grid = CubeGrid::new(w.radius_km(), prm.res_km);
    let b = site_box(&w, SiteKind::Hills, 4.0);
    let id = patches_at(&w, prm, &[b.pixel(3, 3, 1, 1)])[0];
    let built = lowland_patch(&w, &rivers, &grid, prm, &model, id, &|| false).expect("built");
    let set: worldcore::detail::PatchSet = [(id, Arc::new(built.patch))].into_iter().collect();
    let mut plain = worldcore::render::Sampler::new(&w);
    let (patch, margin) = (f64::from(prm.patch), f64::from(prm.margin));
    let start = f64::from(id.pi) * patch + 0.5 * patch;
    let row = f64::from(id.pj) * patch + 0.5 * patch;
    let (mut previous, mut faded, mut outside, mut changed) = (None, 0, 0, 0);
    for step in 0..(patch + 2.0 * margin) as usize {
        let p = grid.point(id.face, start + step as f64 + 0.5, row + 0.5);
        let e = plain.elevation(p);
        let (h, missing) = worldcore::detail::partial_sample(&w, prm, &set, p);
        let got = detail_view::lowland_height(&w, prm, &set, p, e);
        if missing >= 1.0 - 1e-9 {
            outside += 1;
            assert_eq!(got, None, "step {step}");
        } else {
            let want = (h + missing * f64::from(e)) as f32;
            assert_eq!(got, Some(want), "step {step}");
            faded += usize::from(missing > 0.0);
            changed += usize::from((want - e).abs() > 0.5);
        }
        if let Some(m) = previous {
            let jump: f64 = missing - m;
            assert!(
                jump.abs() <= 0.05,
                "step {step}: missing weight jumps by {jump}"
            );
        }
        previous = Some(missing);
    }
    assert!(
        faded > 20 && outside > 20 && changed > 20,
        "{faded} {outside} {changed}"
    );
}
