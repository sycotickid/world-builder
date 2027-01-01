//! R14 validation (rivers-first detail): trunk planform statistics, detail-network scaling
//! and valley/river coincidence, with rivers-first off ("before") and on ("after").
//!
//! `cargo run -p terraforge-worldcore --release --example river_stats -- <out_dir> [seed] [site] [box_km]`
//!
//! The site is the `site`-th largest trunk river node (≤ 8000 m³/s) in rugged terrain (coarse
//! relief ≥ 700 m). Writes `<seed>_t<site>_{before,after}_1km.png` (eroded 1 km relief with the drawn
//! rivers: trunk planform red, detail channels blue, coarse network orange) and a 250 m zoom
//! `<seed>_t<site>_{before,after}_zoom.png`.

use std::path::PathBuf;
use std::time::Instant;

use worldcore::config::{Quality, WorldConfig};
use worldcore::detail::trunks::Trunks;
use worldcore::detail::{
    Cascade, CascadeCache, GeoBox, PatchSet, ensure_cascade, solver, try_sample_area,
};
use worldcore::detail_rivers::{CoarseRivers, tile_rivers};
use worldcore::history::History;
use worldcore::math::{self, Vec3};
use worldcore::palette;
use worldcore::progress::Ctx;
use worldcore::world::World;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "river_stats".into()));
    let seed = args.next().unwrap_or_else(|| "terraforge".into());
    let site: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let box_km: f64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(300.0);
    std::fs::create_dir_all(&out).unwrap();
    let cfg = WorldConfig {
        seed: seed.clone(),
        quality: Quality::Standard,
        ..Default::default()
    };
    let t = Instant::now();
    let world = build(&cfg);
    eprintln!("[{seed}] world: {:.2?}", t.elapsed());
    let t = Instant::now();
    let base = Cascade::new(1.0);
    let cache0 = CascadeCache::for_world(&world, &base);
    let coarse = cache0.coarse.as_ref().unwrap();
    eprintln!("Coarse::new (incl. trunks): {:.2?}", t.elapsed());
    let tr = coarse.trunks.clone();
    planform_stats(&tr);

    // Site: the site-th largest trunk node in the detail zone, ≥ 600 km apart.
    let relief = world.relief();
    let mut cand: Vec<usize> = (0..tr.nodes.len())
        .filter(|&i| relief[tr.nodes[i].cell as usize] >= 700.0 && tr.nodes[i].q <= 8000.0)
        .collect();
    cand.sort_by(|&a, &b| {
        tr.nodes[b]
            .area
            .total_cmp(&tr.nodes[a].area)
            .then(a.cmp(&b))
    });
    let mut sites: Vec<usize> = Vec::new();
    for i in cand {
        let p = world.mesh.points[tr.nodes[i].cell as usize];
        if sites.iter().all(|&s| {
            math::angle(p, world.mesh.points[tr.nodes[s].cell as usize]) * world.radius_km() > 600.0
        }) {
            sites.push(i);
        }
    }
    let Some(&ni) = sites.get(site.min(sites.len().saturating_sub(1))) else {
        eprintln!("no trunk in the detail zone");
        return;
    };
    let nd = tr.nodes[ni];
    let (lat, lon) = math::to_lat_lon(world.mesh.points[nd.cell as usize]);
    eprintln!(
        "site {site}: {lat:.2},{lon:.2}  Q {:.0} m3/s  W {:.0} m  lambda {:.0} m  sinuosity {:.2}  braid {:.2}  floodplain ±{:.0} m  relief {:.0} m",
        nd.q, nd.w, nd.lam, nd.sinuosity, nd.braid, nd.flood, relief[nd.cell as usize]
    );

    for (label, on) in [("before", false), ("after", true)] {
        let mut c1 = Cascade::new(1.0);
        let mut cz = Cascade::new(0.25);
        for l in c1.levels.iter_mut().chain(cz.levels.iter_mut()) {
            l.rivers_first = on;
        }
        let bbox = GeoBox::around(lat, lon, box_km, world.radius_km());
        let mut cache = CascadeCache::for_world(&world, &c1);
        let t = Instant::now();
        let img = region(&world, &c1, &mut cache, bbox, 1.0);
        eprintln!(
            "[{label}] 1 km region: {:.2?}, {} patches",
            t.elapsed(),
            cache.patches()
        );
        for (l, set) in cache.sets.iter().enumerate() {
            let ps: Vec<_> = set.values().collect();
            let k = ps.len().max(1) as f64;
            let lp: f64 = ps.iter().map(|p| p.stats.lp_error_m).sum::<f64>() / k;
            let rr: f64 = ps.iter().map(|p| p.stats.relief_ratio).sum::<f64>() / k;
            let leak: f64 = ps.iter().map(|p| p.stats.inflow_leak_km2).sum::<f64>();
            let inf: f64 = ps.iter().map(|p| p.stats.inflow_km2).sum::<f64>();
            eprintln!(
                "  L{l}: lp err {lp:.0} m, relief/target {rr:.2}, rim leak {:.1}%",
                100.0 * leak / inf.max(1.0)
            );
        }
        let set = &cache.sets[1];
        let prm = *c1.finest();
        hack(set, "  ");
        coincidence(&world, &tr, &prm, set, bbox);
        let rivers = if on {
            CoarseRivers::with_trunks(&world, tr.clone())
        } else {
            CoarseRivers::new(&world)
        };
        write_png(
            &world,
            &out.join(format!("{seed}_t{site}_{label}_1km.png")),
            &img,
            bbox,
            &prm,
            set,
            &rivers,
            1.0,
        );

        // 250 m zoom on the trunk.
        let zb = GeoBox::around(lat, lon, box_km / 5.0, world.radius_km());
        let mut cachez = CascadeCache::for_world(&world, &cz);
        let t = Instant::now();
        let imgz = region(&world, &cz, &mut cachez, zb, 0.25);
        eprintln!(
            "[{label}] 250 m zoom: {:.2?}, {} patches",
            t.elapsed(),
            cachez.patches()
        );
        let prmz = *cz.finest();
        hack(&cachez.sets[2], "  250 m ");
        coincidence(&world, &tr, &prmz, &cachez.sets[2], zb);
        write_png(
            &world,
            &out.join(format!("{seed}_t{site}_{label}_zoom.png")),
            &imgz,
            zb,
            &prmz,
            &cachez.sets[2],
            &rivers,
            0.25,
        );
    }
}

fn pct(v: &mut [f64], q: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * q).round() as usize]
}

/// Measured planform statistics of the trunk network (rendered at full resolution).
fn planform_stats(t: &Trunks) {
    let total: f64 = t.pieces.iter().map(|p| p.len_m).sum();
    eprintln!(
        "trunks: {} nodes, {} pieces, {:.0} km of axis",
        t.nodes.len(),
        t.pieces.len(),
        total * 1e-3
    );
    let r = t.radius_m();
    let (mut sin, mut lw, mut rcw, mut wsin) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut braided = 0.0;
    for (i, p) in t.pieces.iter().enumerate() {
        let (main, _) = t.polylines(i, 0.0);
        let axis: Vec<Vec3> = (0..=400).map(|k| t.axis(i, f64::from(k) / 400.0)).collect();
        let l = |v: &[Vec3]| v.windows(2).map(|w| math::angle(w[0], w[1])).sum::<f64>() * r;
        let (lm, la) = (l(&main), l(&axis));
        let nd = t.params(i, 0.5);
        if nd.braid > 0.3 {
            braided += p.len_m;
        }
        let s = lm / la.max(1.0);
        sin.push(s);
        if nd.w < 150.0 {
            wsin.push(s);
        }
        // Lateral offset sign changes → wavelength; minimum curvature radius per bend.
        let mut crossings = 0usize;
        let mut prev_sign = 0.0f64;
        let mut bend_min = f64::INFINITY;
        for (k, &q) in main.iter().enumerate() {
            let sa = k as f64 / (main.len() - 1) as f64;
            let a = t.axis(i, sa);
            let a2 = t.axis(i, (sa + 1e-3).min(1.0));
            let a1 = t.axis(i, (sa - 1e-3).max(0.0));
            let tan = math::sub(a2, a1);
            let side = math::dot(math::cross(tan, math::sub(q, a)), a);
            let sg = side.signum();
            if prev_sign != 0.0 && sg != 0.0 && sg != prev_sign {
                crossings += 1;
                if bend_min.is_finite() {
                    rcw.push(bend_min / nd.w);
                }
                bend_min = f64::INFINITY;
            }
            if sg != 0.0 {
                prev_sign = sg;
            }
            if k > 0 && k + 1 < main.len() {
                let (u, v, w) = (main[k - 1], q, main[k + 1]);
                let (a, b, c) = (
                    math::angle(u, v) * r,
                    math::angle(v, w) * r,
                    math::angle(u, w) * r,
                );
                let s = 0.5 * (a + b + c);
                let area = math::sqrt((s * (s - a) * (s - b) * (s - c)).max(0.0));
                if area > 0.0 {
                    bend_min = bend_min.min(a * b * c / (4.0 * area));
                }
            }
        }
        if crossings >= 4 {
            lw.push(la / (0.5 * crossings as f64) / nd.w);
        }
    }
    let n = sin.len();
    let gt = |v: &[f64], x: f64| {
        100.0 * v.iter().filter(|&&s| s > x).count() as f64 / v.len().max(1) as f64
    };
    eprintln!(
        "  sinuosity p10 {:.2} p50 {:.2} p90 {:.2} p99 {:.2} (n {n}; >1.5: {:.0}%, <1.05: {:.0}%); W<150 m p10–p90 {:.2}–{:.2}",
        pct(&mut sin, 0.1),
        pct(&mut sin, 0.5),
        pct(&mut sin, 0.9),
        pct(&mut sin, 0.99),
        gt(&sin, 1.5),
        100.0 - gt(&sin, 1.05),
        pct(&mut wsin, 0.1),
        pct(&mut wsin, 0.9)
    );
    eprintln!(
        "  meander wavelength / width p10 {:.1} p50 {:.1} p90 {:.1} (n {})",
        pct(&mut lw, 0.1),
        pct(&mut lw, 0.5),
        pct(&mut lw, 0.9),
        lw.len()
    );
    eprintln!(
        "  bend radius / width p25 {:.1} p50 {:.1} p75 {:.1}",
        pct(&mut rcw, 0.25),
        pct(&mut rcw, 0.5),
        pct(&mut rcw, 0.75)
    );
    eprintln!(
        "  braided (>0.3) share of trunk length: {:.1}%",
        100.0 * braided / total
    );
}

/// Cells of a patch, each after all that drain into it.
fn upstream_first(p: &worldcore::detail::Patch) -> Vec<usize> {
    let next = |c: usize| {
        let (ox, oy) = *solver::OFFS.get(usize::from(p.dir[c]))?;
        let (x, y) = ((c % p.nx) as isize + ox, (c / p.nx) as isize + oy);
        let inside = x >= 0 && y >= 0 && (x as usize) < p.nx && (y as usize) < p.ny;
        inside.then_some(y as usize * p.nx + x as usize)
    };
    let cells = p.nx * p.ny;
    let mut waiting = vec![0u8; cells];
    (0..cells).filter_map(next).for_each(|r| waiting[r] += 1);
    let mut order: Vec<usize> = (0..cells).filter(|&c| waiting[c] == 0).collect();
    let mut k = 0;
    while let Some(&c) = order.get(k) {
        k += 1;
        if let Some(r) = next(c) {
            waiting[r] -= 1;
            if waiting[r] == 0 {
                order.push(r);
            }
        }
    }
    order
}

/// Hack's law `L ∝ A^h` on solved patches (core cells): longest upstream flow length vs
/// drainage area, binned medians, least squares in log–log.
fn hack(set: &PatchSet, tag: &str) {
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for p in set.values() {
        let n = p.nx * p.ny;
        let area_km2: Vec<f32> = (0..n).map(|c| p.areas.water(c)).collect();
        let order = upstream_first(p);
        let mut len = vec![0.0f64; n];
        let cell = (f64::from(area_km2.iter().copied().fold(f32::INFINITY, f32::min)))
            .max(1e-6)
            .sqrt();
        for &c in &order {
            let d = p.dir[c];
            if d == solver::NO_DIR {
                continue;
            }
            let (ox, oy) = solver::OFFS[d as usize];
            let (x, y) = ((c % p.nx) as isize + ox, (c / p.nx) as isize + oy);
            if x < 0 || y < 0 || x as usize >= p.nx || y as usize >= p.ny {
                continue;
            }
            let r = y as usize * p.nx + x as usize;
            let step = if ox != 0 && oy != 0 {
                cell * std::f64::consts::SQRT_2
            } else {
                cell
            };
            len[r] = len[r].max(len[c] + step);
        }
        let m = p.nx / 4;
        for y in m..p.ny - m {
            for x in m..p.nx - m {
                let c = y * p.nx + x;
                let a = f64::from(area_km2[c]);
                // No injected inflow (its length is outside the patch).
                if a >= 20.0 * cell * cell && a < 5e3 && len[c] > 0.0 {
                    pts.push((math::log10(a), math::log10(len[c])));
                }
            }
        }
    }
    if pts.len() < 50 {
        eprintln!("{tag}Hack: too few cells");
        return;
    }
    // Bin medians by log area (0.1 decades).
    let mut bins: std::collections::BTreeMap<i64, Vec<f64>> = Default::default();
    for &(a, l) in &pts {
        bins.entry((a * 10.0).floor() as i64).or_default().push(l);
    }
    let mut xs = Vec::new();
    for (k, mut v) in bins {
        if v.len() >= 20 {
            xs.push(((k as f64 + 0.5) / 10.0, pct(&mut v, 0.5)));
        }
    }
    let n = xs.len() as f64;
    let (sx, sy) = xs.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
    let (mx, my) = (sx / n, sy / n);
    let (mut num, mut den) = (0.0, 0.0);
    for &(x, y) in &xs {
        num += (x - mx) * (y - my);
        den += (x - mx) * (x - mx);
    }
    eprintln!(
        "{tag}Hack exponent h = {:.3} ({} cells, {} bins)",
        num / den,
        pts.len(),
        xs.len()
    );
}

/// Share of trunk axis samples (inside the box) where the carved thalweg is within one detail
/// cell: the lowest point of a cross-section ±6 cells lies within ±1 cell of the axis.
fn coincidence(
    world: &World,
    t: &Trunks,
    prm: &worldcore::detail::DetailParams,
    set: &PatchSet,
    bbox: GeoBox,
) {
    let r = t.radius_m();
    let res = prm.res_km * 1000.0;
    let (mut n, mut hit, mut near_area) = (0usize, 0usize, 0usize);
    for (i, p) in t.pieces.iter().enumerate() {
        let steps = (p.len_m / (2.0 * res)).ceil().max(2.0) as usize;
        for k in 0..=steps {
            let s = k as f64 / steps as f64;
            let q = t.axis(i, s);
            let (lat, lon) = math::to_lat_lon(q);
            let mlat = 0.15 * (bbox.lat_max - bbox.lat_min);
            let mlon = 0.15 * (bbox.lon_max - bbox.lon_min);
            if lat < bbox.lat_min + mlat
                || lat > bbox.lat_max - mlat
                || lon < bbox.lon_min + mlon
                || lon > bbox.lon_max - mlon
            {
                continue;
            }
            if world.relief()[world.mesh.locate(q, None).2 as usize] < 300.0 {
                continue;
            }
            let a1 = t.axis(i, (s + 1e-3).min(1.0));
            let a0 = t.axis(i, (s - 1e-3).max(0.0));
            let nrm = math::normalize(math::cross(q, math::sub(a1, a0)));
            let mut best = (f64::INFINITY, 0i32);
            let mut amax = 0.0f32;
            let mut ok = true;
            for o in -6..=6i32 {
                let pt = math::normalize(math::add(q, math::scale(nrm, f64::from(o) * res / r)));
                match try_sample_area(world, prm, set, pt) {
                    Some((h, a)) => {
                        // Flat water (lakes) ties: prefer the offset nearest the axis.
                        let h = f64::from(h);
                        if h < best.0 - 0.01 || (h <= best.0 + 0.01 && o.abs() < best.1.abs()) {
                            best = (h.min(best.0), o);
                        }
                        if o.abs() <= 1 {
                            amax = amax.max(a);
                        }
                    }
                    None => ok = false,
                }
            }
            if !ok {
                continue;
            }
            n += 1;
            if best.1.abs() <= 1 {
                hit += 1;
            } else if std::env::var("RIVER_DEBUG").is_ok() && n - hit < 40 {
                let hs: Vec<String> = (-6..=6i32)
                    .map(|o| {
                        let pt =
                            math::normalize(math::add(q, math::scale(nrm, f64::from(o) * res / r)));
                        format!("{:.1}", try_sample_area(world, prm, set, pt).unwrap().0)
                    })
                    .collect();
                eprintln!(
                    "    miss piece {i} (trib {}, head {}) s {s:.3} amax {amax:.0} trunk {:.0}: {}",
                    p.trib,
                    p.donor == worldcore::detail::trunks::NONE,
                    t.params(i, s).area * 1e-6,
                    hs.join(" ")
                );
            }
            if f64::from(amax) >= 0.5 * t.params(i, s).area * 1e-6 {
                near_area += 1;
            }
        }
    }
    eprintln!(
        "  coincidence: thalweg within 1 cell of the trunk axis {:.1}%, trunk-sized area within 1 cell {:.1}% ({n} samples)",
        100.0 * hit as f64 / n.max(1) as f64,
        100.0 * near_area as f64 / n.max(1) as f64
    );
}

fn region(
    world: &World,
    cascade: &Cascade,
    cache: &mut CascadeCache,
    bbox: GeoBox,
    res_km: f64,
) -> (usize, usize, Vec<f32>) {
    let (w, h) = bbox.raster(res_km, world.radius_km());
    let pts: Vec<Vec3> = (0..w * h).map(|i| bbox.pixel(w, h, i % w, i / w)).collect();
    let last = cascade.levels.len() - 1;
    ensure_cascade(world, cascade, last, &pts, cache);
    let mut s = worldcore::render::Sampler::new(world);
    let data = pts
        .iter()
        .map(|&p| {
            let e = s.elevation(p);
            if e < 0.0 {
                e
            } else {
                worldcore::detail::sample(world, cascade.finest(), &cache.sets[last], p).0
            }
        })
        .collect();
    (w, h, data)
}

#[allow(clippy::too_many_arguments)]
fn write_png(
    world: &World,
    path: &std::path::Path,
    img: &(usize, usize, Vec<f32>),
    bbox: GeoBox,
    prm: &worldcore::detail::DetailParams,
    set: &PatchSet,
    rivers: &CoarseRivers,
    res_km: f64,
) {
    let (w, h, elev) = (img.0, img.1, &img.2);
    let run = 2.0 * res_km * 1000.0;
    let mut px = vec![[0u8; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let e = elev[i];
            let ex = elev[y * w + (x + 1).min(w - 1)] - elev[y * w + x.saturating_sub(1)];
            let ey = elev[(y + 1).min(h - 1) * w + x] - elev[y.saturating_sub(1) * w + x];
            let (dzdx, dzdy) = (f64::from(ex) / run, -f64::from(ey) / run);
            let nl = math::sqrt(dzdx * dzdx + dzdy * dzdy + 1.0);
            let s = ((0.5 * dzdx - 0.5 * dzdy + math::sqrt(0.5)) / nl).clamp(0.0, 1.0);
            let col = palette::elevation(e);
            let k = if e >= 0.0 { 0.25 + s } else { 0.8 + 0.2 * s };
            px[i] = col.map(|v| (f64::from(v) * k).clamp(0.0, 255.0) as u8);
        }
    }
    // River tiles covering the box at a zoom whose level matches `res_km`.
    let z: u8 = if res_km >= 1.0 { 7 } else { 9 };
    let amin = worldcore::detail_rivers::min_area_km2(z + 1, prm.res_km);
    let n = f64::from(1u32 << z);
    let tx = |lon: f64| ((lon + 180.0) / 360.0 * n).floor() as u32;
    let ty = |lat: f64| {
        let lr = f64::to_radians(lat);
        ((1.0 - math::ln(math::tan(lr) + 1.0 / math::cos(lr)) / math::PI) * 0.5 * n).floor() as u32
    };
    let to_px = |ll: [f64; 2]| {
        (
            (ll[0] - bbox.lon_min) / (bbox.lon_max - bbox.lon_min) * w as f64,
            (bbox.lat_max - ll[1]) / (bbox.lat_max - bbox.lat_min) * h as f64,
        )
    };
    for yy in ty(bbox.lat_max)..=ty(bbox.lat_min) {
        for xx in tx(bbox.lon_min)..=tx(bbox.lon_max) {
            let (feats, _) = tile_rivers(world, Some((prm, set, amin)), rivers, z, xx, yy);
            for f in feats {
                let trunk = f.detail
                    && f.river.is_some()
                    && f.order >= 1
                    && f.lonlat.len() > 2
                    && rivers_is_trunk(&f);
                let col = if !f.detail {
                    [240, 140, 20]
                } else if trunk {
                    [220, 30, 30]
                } else {
                    [40, 90, 230]
                };
                draw(
                    &mut px,
                    w,
                    h,
                    &f.lonlat,
                    &to_px,
                    col,
                    if trunk { 1.2 } else { 0.6 },
                );
            }
        }
    }
    let mut rgba = vec![255u8; w * h * 4];
    for i in 0..w * h {
        rgba[i * 4..i * 4 + 3].copy_from_slice(&px[i]);
    }
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    eprintln!("wrote {}", path.display());
}

/// Trunk planform features carry the discharge of a trunk (≥ ~127 m³/s).
fn rivers_is_trunk(f: &worldcore::detail_rivers::RiverFeature) -> bool {
    f64::from(f.discharge)
        >= 0.95
            * worldcore::detail::trunks::TRUNK_AREA_M2
            * 1e-6
            * worldcore::detail::trunks::Q_PER_KM2
}

#[allow(clippy::too_many_arguments)]
fn draw(
    img: &mut [[u8; 3]],
    w: usize,
    h: usize,
    ll: &[[f64; 2]],
    to_px: &dyn Fn([f64; 2]) -> (f64, f64),
    col: [u8; 3],
    r: f64,
) {
    for seg in ll.windows(2) {
        let (a, b) = (to_px(seg[0]), to_px(seg[1]));
        let len = math::hypot(b.0 - a.0, b.1 - a.1);
        let n = (len * 2.0).ceil().max(1.0) as usize;
        for s in 0..=n {
            let t = s as f64 / n as f64;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let ri = r.ceil() as i64;
            for dy in -ri..=ri {
                for dx in -ri..=ri {
                    if (dx * dx + dy * dy) as f64 > r * r + 0.25 {
                        continue;
                    }
                    let (px, py) = (x as i64 + dx, y as i64 + dy);
                    if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                        img[py as usize * w + px as usize] = col;
                    }
                }
            }
        }
    }
}

fn build(cfg: &WorldConfig) -> World {
    let ctx = Ctx::silent();
    let mut h = History::new(cfg);
    h.run(0, cfg.timeline.duration_myr, &ctx).unwrap();
    let mut w = h.finish_terrain(0, cfg.timeline.duration_myr, cfg);
    worldcore::pipeline::finish(&mut w, &ctx).unwrap();
    w
}
