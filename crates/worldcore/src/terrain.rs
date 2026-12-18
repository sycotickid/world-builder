//! Terrain synthesis (SPEC §6.4). M1 provides the noise-only planet used for previews and
//! tests; feature-aware detail on top of tectonics lands with M2.

use std::sync::Arc;

use rayon::prelude::*;

use crate::config::WorldConfig;
use crate::mesh::{self, SphereMesh};
use crate::noise;
use crate::rng::Key;
use crate::sealevel;
use crate::world::World;

/// Builds the Tier A mesh for a config (seeded, jittered, one Lloyd pass).
pub fn build_mesh(config: &WorldConfig) -> SphereMesh {
    let key = Key::from_seed(&config.seed).derive("mesh");
    SphereMesh::build(mesh::cells_for_quality(config.quality), key, 0.5, 1)
}

/// Noise-only elevation: warped continental fBm plus ridged mountains, sea level solved to
/// the configured ocean fraction. Returns metres relative to sea level.
pub fn noise_elevation(config: &WorldConfig, mesh: &SphereMesh) -> Vec<f32> {
    let key = Key::from_seed(&config.seed).derive("noise-planet");
    let (s_cont, s_warp, s_mtn) = (
        key.derive("continents").0,
        key.derive("warp").0,
        key.derive("mountains").0,
    );
    let raw: Vec<f32> = mesh
        .points
        .par_iter()
        .map(|&p| {
            let q = noise::warp(s_warp, crate::math::scale(p, 1.6), 0.45, 3);
            let cont = noise::fbm(s_cont, crate::math::scale(q, 1.2), 6, 2.0, 0.5);
            let mtn = noise::ridged(s_mtn, crate::math::scale(q, 3.0), 5, 2.1, 0.5);
            let land_bias = crate::math::smoothstep(-0.05, 0.25, cont);
            (cont * 4000.0 + mtn * mtn * 3500.0 * land_bias) as f32
        })
        .collect();
    let sl = sealevel::solve(&raw, &mesh.area, config.planet.ocean_fraction);
    raw.into_iter()
        .map(|e| {
            let r = e - sl;
            // Deepen the ocean and keep land relief plausible.
            if r < 0.0 { r * 1.6 - 200.0 } else { r }
        })
        .collect()
}

/// A complete noise-only preview world.
pub fn noise_world(config: &WorldConfig) -> World {
    let mesh = Arc::new(build_mesh(config));
    let elev = noise_elevation(config, &mesh);
    World::new(config.clone(), mesh, elev)
}

/// Distance fields (km, `INFINITY` where unreached) that place tectonic landforms.
struct Fields {
    /// Continental crust, plus small oceanic inclusions inside continents.
    land_like: Vec<bool>,
    /// From oceanic crust, through continental crust: coastal plains vs interiors.
    ocean: Vec<f32>,
    /// From continental crust, through oceanic crust: shelves and continental rise.
    cont: Vec<f32>,
    /// From subducting-plate cells through oceanic crust: trenches.
    trench: Vec<f32>,
    /// From ocean–continent subduction, through anything: Andean ranges and back-arcs.
    active: Vec<f32>,
    /// From continent–continent convergence and orogen crust: Himalayan ranges, plateaus.
    collision: Vec<f32>,
    /// From old sutures (crust-age jumps inside continents): eroded Appalachian belts.
    suture: Vec<f32>,
    /// From rift crust: grabens and uplifted shoulders.
    rift: Vec<f32>,
}

/// Crust formation-age jump between neighbouring continental cells (Myr per 100 km) that
/// marks an old terrane boundary.
const SUTURE_AGE_JUMP: f64 = 400.0;
/// Oceanic regions smaller than this (cells) inside continents are treated as continental.
const MIN_OCEAN_CELLS: usize = 150;

fn fields(mesh: &SphereMesh, g: &crate::tectonics::Geology, r: f64) -> Fields {
    use crate::graph::distance_field;
    use crate::tectonics::{Boundary, CrustType, is_cont};
    let n = mesh.len();
    // Small oceanic inclusions inside continents (relic basins, upsampling specks) count as
    // continental, so they neither fake an interior coastline nor punch abyssal holes.
    let mut land_like: Vec<bool> = (0..n).map(|c| is_cont(g.crust[c])).collect();
    let (_, oceans) = crate::graph::components(mesh, |c| !land_like[c]);
    for cells in oceans.iter().filter(|cs| cs.len() < MIN_OCEAN_CELLS) {
        for &c in cells {
            land_like[c as usize] = true;
        }
    }
    let cont = |c: usize| land_like[c];
    let to_km =
        |v: Vec<f32>| -> Vec<f32> { v.into_iter().map(|d| (f64::from(d) * r) as f32).collect() };
    let conv = Boundary::Convergent as u8;
    let sub = Boundary::Subduction as u8;

    // Independent Dijkstra fields run concurrently (each is serial and deterministic).
    let ((ocean, cont_d), (trench, active)) = rayon::join(
        || {
            rayon::join(
                || {
                    to_km(distance_field(
                        mesh,
                        (0..n).filter(|&c| !cont(c)),
                        cont,
                        2500.0 / r,
                    ))
                },
                || {
                    to_km(distance_field(
                        mesh,
                        (0..n).filter(|&c| cont(c)),
                        |c| !cont(c),
                        500.0 / r,
                    ))
                },
            )
        },
        || {
            rayon::join(
                || {
                    to_km(distance_field(
                        mesh,
                        (0..n).filter(|&c| g.boundary[c] == sub),
                        |c| !cont(c),
                        250.0 / r,
                    ))
                },
                || {
                    to_km(distance_field(
                        mesh,
                        (0..n).filter(|&c| {
                            g.boundary[c] == sub || (g.boundary[c] == conv && !cont(c))
                        }),
                        |_| true,
                        900.0 / r,
                    ))
                },
            )
        },
    );
    let collision_f = || {
        to_km(distance_field(
            mesh,
            (0..n).filter(|&c| {
                cont(c)
                    && (g.crust[c] == CrustType::Orogen as u8
                        || (g.boundary[c] == conv && f64::from(ocean[c]) > 120.0))
            }),
            cont,
            1500.0 / r,
        ))
    };
    let suture_f = || {
        let suture_src: Vec<usize> = (0..n)
            .filter(|&c| {
                cont(c)
                    && is_cont(g.crust[c])
                    && ocean[c] > 150.0
                    && mesh.neighbors(c).iter().any(|&j| {
                        let j = j as usize;
                        is_cont(g.crust[j])
                            && f64::from((g.crust_age[j] - g.crust_age[c]).abs())
                                > SUTURE_AGE_JUMP * mesh.dist(c, j) * r / 100.0
                    })
            })
            .collect();
        to_km(distance_field(mesh, suture_src, cont, 500.0 / r))
    };
    let rift_f = || {
        to_km(distance_field(
            mesh,
            (0..n).filter(|&c| g.crust[c] == CrustType::Rift as u8),
            |_| true,
            400.0 / r,
        ))
    };
    let (collision, (suture, rift)) = rayon::join(collision_f, || rayon::join(suture_f, rift_f));
    Fields {
        land_like,
        ocean,
        cont: cont_d,
        trench,
        active,
        collision,
        suture,
        rift,
    }
}

/// Seeds for every noise channel used by synthesis.
struct Seeds {
    region: u64,
    region_warp: u64,
    province: u64,
    rugged: u64,
    hills: u64,
    coast: u64,
    segment: u64,
    plateau: u64,
    mountains: u64,
    volcanic: u64,
    rift: u64,
    abyss: u64,
}

impl Seeds {
    fn new(key: Key) -> Self {
        let s = |l: &str| key.derive(l).0;
        Self {
            region: s("region"),
            region_warp: s("region-warp"),
            province: s("province"),
            rugged: s("rugged"),
            hills: s("hills"),
            coast: s("coast"),
            segment: s("segment"),
            plateau: s("plateau"),
            mountains: s("mountains"),
            volcanic: s("volcanic"),
            rift: s("rift"),
            abyss: s("abyss"),
        }
    }
}

/// One cell's elevation split into the large-scale form (`broad`, which decides where
/// coasts fall) and fine relief (`detail`, damped near sea level so coasts stay coherent).
#[derive(Clone, Copy)]
struct Parts {
    broad: f32,
    detail: f32,
}

/// Everything about a cell that does not depend on where the shoreline sits (all noise
/// evaluations), so the shoreline can be solved for cheaply. Heights in raw metres,
/// already gravity-scaled.
#[derive(Clone, Copy, Default)]
struct CellTerms {
    land_like: bool,
    /// Distance inland from oceanic crust (km).
    dk: f64,
    /// Share of the shoreline offset applied here: active margins keep their coasts at
    /// the crust edge (narrow shelves); passive margins take the wide flooded shelves.
    shelf_share: f64,
    /// Airy isostasy of thickened crust and the sag of thinned crust.
    excess_iso: f64,
    deficit_iso: f64,
    /// Coastal shaping noise (bays and peninsulas).
    coast: f64,
    /// Interior province level, escarpment-bounded plateau lift, sedimentary basin depth.
    regional: f64,
    plateau: f64,
    basin: f64,
    /// Hill relief at full interior ruggedness.
    hills: f64,
    /// Mountain belts, arcs, rifts and hotspot swells (added after the lowland floor).
    relief: f64,
    /// Shore-independent detail (ridges, cones, fault blocks, abyssal hills).
    detail: f64,
    /// Ocean cells: final broad form.
    ocean_broad: f64,
    cap: f64,
}

impl CellTerms {
    /// Composes the cell's form for a shoreline `shore` km inland of the crust edge.
    fn compose(&self, shore: f64) -> Parts {
        use crate::math::smoothstep;
        if !self.land_like {
            return Parts {
                broad: self.ocean_broad as f32,
                detail: self.detail as f32,
            };
        }
        // Signed distance from the nominal shoreline (negative: continental shelf).
        let off = shore * self.shelf_share;
        let x = self.dk - off;
        let interior = smoothstep(0.0, 450.0, x);
        let coastal = smoothstep(0.0, 300.0, x);
        // Shelf deepening toward the crust edge; coastal plain rising inland.
        let mut b = if x < 0.0 {
            -40.0 - 200.0 * smoothstep(0.0, off.max(1.0), -x)
        } else {
            40.0 + 260.0 * coastal
        };
        // Thinned crust floods near margins but only sags gently inland (sediment-filled).
        b += self.excess_iso - self.deficit_iso * (0.6 - 0.45 * interior);
        b += self.coast * (1.0 - smoothstep(60.0, 320.0, x.abs()));
        b += self.regional * interior + self.plateau * smoothstep(60.0, 260.0, x)
            - self.basin * interior;
        // Inland, the surface stays above the coastal-plain profile: interior basins are
        // lowlands, not drowned seas.
        if x > 0.0 {
            b = b.max(30.0 + 160.0 * coastal + 40.0 * interior);
        }
        b += self.relief;
        // Soft ceiling: the gravity-scaled relief limit.
        if b > self.cap {
            b = self.cap + (b - self.cap) * 0.3;
        }
        Parts {
            broad: b as f32,
            detail: (self.detail + self.hills * (0.35 + 0.65 * interior)) as f32,
        }
    }
}

/// Phase F terrain synthesis from upsampled geology (SPEC §6.4).
///
/// Builds the large-scale form first (Airy isostasy, passive-margin coastal plains and
/// shelves, interior provinces with basins, shields and escarpment-bounded plateaus,
/// Andean ranges behind trenches, Himalayan ranges with plateaus at collisions, eroded
/// belts along old sutures, rift grabens with raised shoulders, volcanic arcs and hotspot
/// swells). The shoreline is placed a solved distance inland of the continental-crust edge
/// so that, when there is more continental crust than land, the outer band floods as
/// shelf instead of the sea drowning interior basins. Fine relief (anisotropic ridged
/// mountains perpendicular to convergence, hills, cones, fault blocks, abyssal hills)
/// fades near sea level, so coastlines keep their shape without speckled islets and
/// ponds. A last pass drowns stray non-volcanic islets and fills tiny enclosed seas.
/// Returns metres relative to sea level.
pub fn synthesize(
    config: &WorldConfig,
    mesh: &SphereMesh,
    g: &crate::tectonics::Geology,
) -> Vec<f32> {
    let r = config.planet.radius_km();
    let g_rel = config.planet.g_rel() as f32;
    let n = mesh.len();
    let key = Key::from_seed(&config.seed).derive("terrain");
    let seeds = Seeds::new(key);
    let f = fields(mesh, g, r);
    let of = config.planet.ocean_fraction;

    let terms: Vec<CellTerms> = (0..n)
        .into_par_iter()
        .map(|c| cell_terms(c, mesh, g, &f, &seeds, r, g_rel))
        .collect();

    // Shoreline offset: bisect so the broad form's sea level sits at the coastal datum.
    let broad_sl = |shore: f64| {
        let b: Vec<f32> = terms.par_iter().map(|t| t.compose(shore).broad).collect();
        sealevel::solve(&b, &mesh.area, of)
    };
    let mut shore = 0.0;
    if broad_sl(0.0) > 0.0 {
        let (mut lo, mut hi) = (0.0f64, 2500.0f64);
        for _ in 0..12 {
            let mid = 0.5 * (lo + hi);
            if broad_sl(mid) > 0.0 {
                lo = mid
            } else {
                hi = mid
            }
        }
        shore = hi;
    }
    let parts: Vec<Parts> = terms.par_iter().map(|t| t.compose(shore)).collect();

    // Provisional sea level on the broad form decides where fine relief must stay gentle.
    let broad: Vec<f32> = parts.iter().map(|p| p.broad).collect();
    let sl0 = sealevel::solve(&broad, &mesh.area, of);
    let raw: Vec<f32> = parts
        .iter()
        .map(|p| {
            let h = f64::from((p.broad - sl0).abs());
            let k = 0.18 + 0.82 * crate::math::smoothstep(0.0, 450.0, h);
            p.broad + p.detail * k as f32
        })
        .collect();
    let sl = sealevel::solve(&raw, &mesh.area, of);
    let mut elev: Vec<f32> = raw.into_iter().map(|e| e - sl).collect();
    tidy_coasts(mesh, g, &mut elev);
    elev
}

/// Shore-independent terms of cell `c`.
fn cell_terms(
    c: usize,
    mesh: &SphereMesh,
    g: &crate::tectonics::Geology,
    f: &Fields,
    s: &Seeds,
    r: f64,
    g_rel: f32,
) -> CellTerms {
    use crate::math::{self, smoothstep};
    use crate::tectonics::{CrustType, is_cont, sim::isostasy};

    let p = mesh.points[c];
    let crust = g.crust[c];
    let gk = 1.0 / f64::from(g_rel);
    let d = |v: &[f32]| f64::from(v[c]);
    let mut t = CellTerms {
        land_like: f.land_like[c],
        cap: 5000.0 * gk,
        ..Default::default()
    };
    // Along-strike segmentation of belts (wavelength ≈ 1500 km): 0.3 … 1.2.
    let segment = (0.75 + 0.9 * noise::fbm(s.segment, math::scale(p, r / 1500.0), 3, 2.0, 0.5))
        .clamp(0.3, 1.2);

    // Hotspot swells and shields.
    for &h in &g.hotspots {
        let dh = math::angle(p, h) * r;
        if dh < 900.0 {
            let x = dh / 380.0;
            t.relief += math::exp(-x * x) * 900.0 * gk;
            let y = dh / 90.0;
            t.detail += math::exp(-y * y) * 2200.0 * gk;
        }
    }

    if !t.land_like {
        let thick = g.thickness[c];
        let mut b = f64::from(isostasy(crust, thick, g.crust_age[c], g_rel));
        // Continental rise and slope off the shelf edge.
        let dc = d(&f.cont);
        if dc.is_finite() {
            b = b.max(-250.0 - 3000.0 * smoothstep(0.0, 170.0, dc));
        }
        let dt = d(&f.trench);
        if dt.is_finite() {
            b -= 3000.0 * math::exp(-(dt / 110.0) * (dt / 110.0));
        }
        t.ocean_broad = b + t.relief;
        t.detail += noise::fbm(s.abyss, math::scale(p, r / 150.0), 4, 2.0, 0.5) * 260.0;
        if thick > 12.0 {
            // Hotspot / island-arc volcanoes on oceanic crust.
            let w = noise::worley3(s.volcanic, math::scale(p, r / 120.0), 0.9);
            t.detail += (1.0 - w.f1 * 2.0).max(0.0) * f64::from(thick - 12.0) * 140.0;
        }
        return t;
    }

    // Oceanic inclusions behave as thinned continental crust.
    let thick = if is_cont(crust) {
        g.thickness[c]
    } else {
        g.thickness[c].max(30.0)
    };
    // Inland crust sits ~1–2 km above the reference thickness without being orogenic;
    // only clearly thickened crust lifts as mountains.
    let excess = f64::from((thick - crate::tectonics::CONT_THICKNESS - 2.5).max(0.0));
    let deficit = f64::from((crate::tectonics::CONT_THICKNESS - thick).max(0.0));
    let dk = d(&f.ocean);
    t.dk = if dk.is_finite() { dk } else { 2500.0 };
    let da = d(&f.active);
    t.shelf_share = if da.is_finite() {
        smoothstep(350.0, 900.0, da)
    } else {
        1.0
    };
    t.excess_iso = excess * 150.0 * gk;
    t.deficit_iso = deficit * 150.0 * gk;
    t.coast = noise::fbm(s.coast, math::scale(p, r / 700.0), 3, 2.1, 0.5) * 650.0;

    // Interior provinces: broad basins, shield uplands and swells (0–1200 m).
    let craton = crust == CrustType::Craton as u8;
    let q = noise::warp(s.region_warp, math::scale(p, r / 3000.0), 0.6, 3);
    let level = noise::fbm(s.region, q, 4, 2.0, 0.5);
    t.regional = (160.0 + 700.0 * level).max(30.0) * if craton { 0.8 } else { 1.0 } * gk;

    // Escarpment-bounded plateaus and sedimentary basins: Worley provinces (≈ 1200 km).
    let wq = noise::warp(s.region_warp ^ 0x77, math::scale(p, r / 1200.0), 0.35, 2);
    let wv = noise::worley3(s.province, wq, 0.9);
    let pick = crate::rng::to_unit(crate::rng::mix64(wv.id ^ s.province));
    if pick > 0.80 {
        let lift = 400.0 + 1200.0 * (pick - 0.80) / 0.20;
        t.plateau = lift * smoothstep(0.04, 0.16, wv.f2 - wv.f1) * gk;
    } else if pick < 0.22 {
        t.basin = 220.0 * smoothstep(0.0, 0.25, wv.f2 - wv.f1) * gk;
    }

    // Hills: regional ruggedness from flat plains to hill country.
    let rug = 60.0
        + 650.0
            * smoothstep(
                -0.15,
                0.35,
                noise::fbm(s.rugged, math::scale(p, r / 1800.0), 3, 2.0, 0.5),
            );
    let rug = rug * if craton { 0.55 } else { 1.0 };
    let hq = noise::warp(s.hills ^ 0x3, math::scale(p, r / 380.0), 0.4, 2);
    t.hills = noise::fbm(s.hills, hq, 5, 2.1, 0.5) * 2.0 * rug * gk;

    // Mountain belts: height of the range and weight of ridged detail.
    let mut range = 0.0f64;
    let mut ridge_w = 0.0f64;

    // Andean ranges ≈ 150–350 km behind the trench, with back-arc plateaus in places.
    // Only some margins carry great ranges; the rest have modest coastal mountains.
    if da.is_finite() {
        let mn = noise::fbm(s.segment ^ 0x33, math::scale(p, r / 2500.0), 3, 2.0, 0.5);
        let seg_a = (0.12 + 0.95 * smoothstep(0.0, 0.45, mn)) * segment;
        let x = (da - 220.0) / 105.0;
        let core = math::exp(-x * x) * 3600.0 * seg_a;
        let sel = noise::fbm(s.plateau, math::scale(p, r / 1800.0), 3, 2.0, 0.5);
        let back = smoothstep(0.32, 0.55, sel)
            * 2800.0
            * seg_a.min(1.0)
            * smoothstep(150.0, 260.0, da)
            * (1.0 - smoothstep(400.0, 580.0, da));
        range = range.max(core.max(back));
        ridge_w = ridge_w.max(math::exp(-x * x) * seg_a.min(1.0));
    }

    // Collision orogens: a high core range and, on some segments, a broad plateau.
    let dc = d(&f.collision);
    if dc.is_finite() {
        let wn = noise::fbm(s.segment ^ 0x9, math::scale(p, r / 1200.0), 2, 2.0, 0.5);
        let k = 1.0 - smoothstep(0.0, 210.0 + 120.0 * wn, dc);
        let core = k * k * 5200.0 * segment;
        let sel = noise::fbm(s.plateau ^ 0x5, math::scale(p, r / 2200.0), 3, 2.0, 0.5);
        let psel = smoothstep(0.2, 0.45, sel);
        let pw = 300.0 + 450.0 * psel;
        let pk = psel * (1.0 - smoothstep(pw * 0.65, pw, dc));
        range = range.max(core.max(pk * 4000.0 * segment.min(1.0)));
        ridge_w = ridge_w.max(k.max(0.35 * pk));
    }

    // Old belts along some sutures: low, worn-down parallel ridges (Appalachians, Urals).
    let ds = d(&f.suture);
    if ds.is_finite() {
        let gate = noise::fbm(s.segment ^ 0x21, math::scale(p, r / 2000.0), 3, 2.0, 0.5);
        let k = (1.0 - smoothstep(0.0, 220.0, ds)) * smoothstep(-0.05, 0.25, gate);
        range = range.max(k * 1300.0 * segment);
        ridge_w = ridge_w.max(k * 0.6);
    }

    // Thickened crust lifts isostatically; its relief is ridged.
    ridge_w = ridge_w.max((excess / 10.0).min(1.0));

    t.relief += range * gk;
    if ridge_w > 0.01 {
        // Anisotropic ridged multifractal: crests run across the convergence vector.
        let sd = g.stress_dir[c];
        let sd = [f64::from(sd[0]), f64::from(sd[1]), f64::from(sd[2])];
        let q = math::scale(p, r / 240.0);
        let q = math::add(q, math::scale(sd, math::dot(q, sd) * 1.8));
        let wq = noise::warp(s.mountains ^ 0x51, q, 0.35, 2);
        let ridge = noise::ridged(s.mountains, wq, 6, 2.05, 0.5);
        let amp = (0.45 * range + 900.0 * ridge_w) * ridge_w;
        t.detail += amp * (ridge * 2.0 - 0.8) * gk;
    }

    // Volcanic arcs: only where subduction is still active (relict arc crust on passive
    // margins is ordinary continental crust by now).
    if crust == CrustType::VolcanicArc as u8 && t.shelf_share < 1.0 {
        let active = 1.0 - t.shelf_share;
        let w = noise::worley3(s.volcanic, math::scale(p, r / 120.0), 0.9);
        let cone = (1.0 - w.f1 * 2.2).max(0.0);
        t.relief += 300.0 * gk * active;
        t.detail += cone * cone * 1800.0 * gk * active;
    }

    // Rifts: graben floors with fault blocks, uplifted shoulders alongside.
    let dr = d(&f.rift);
    if dr.is_finite() {
        let x = (dr - 110.0) / 70.0;
        t.relief += math::exp(-x * x) * 900.0 * segment * gk;
        if crust == CrustType::Rift as u8 {
            let blocks = noise::worley3(s.rift, math::scale(p, r / 120.0), 1.0);
            t.relief -= 700.0 * gk;
            t.detail += (blocks.f2 - blocks.f1) * 500.0 * gk;
        }
    }
    t
}

/// Largest stray islet (cells) drowned unless volcanic, and largest enclosed sea filled.
const MAX_STRAY_ISLET: usize = 3;
const MAX_STRAY_SEA: usize = 24;

/// Drowns tiny non-volcanic islets and turns tiny enclosed seas into land depressions
/// (hydrology then decides whether they hold lakes).
fn tidy_coasts(mesh: &SphereMesh, g: &crate::tectonics::Geology, elev: &mut [f32]) {
    use crate::tectonics::{CrustType, is_cont};
    let volcanic = |c: usize| {
        g.crust[c] == CrustType::VolcanicArc as u8
            || (!is_cont(g.crust[c]) && g.thickness[c] > 12.0)
    };
    let (_, islands) = crate::graph::components(mesh, |c| elev[c] >= 0.0);
    for cells in islands.iter().filter(|cs| cs.len() <= MAX_STRAY_ISLET) {
        if cells.iter().any(|&c| volcanic(c as usize)) {
            continue;
        }
        for &c in cells {
            elev[c as usize] = -40.0;
        }
    }
    let (_, seas) = crate::graph::components(mesh, |c| elev[c] < 0.0);
    for cells in seas.iter().filter(|cs| cs.len() <= MAX_STRAY_SEA) {
        // Rim height: the lowest land neighbour.
        let mut rim = f32::INFINITY;
        for &c in cells {
            for &j in mesh.neighbors(c as usize) {
                let e = elev[j as usize];
                if e >= 0.0 {
                    rim = rim.min(e);
                }
            }
        }
        let rim = if rim.is_finite() { rim } else { 5.0 };
        for &c in cells {
            elev[c as usize] = (rim * 0.6).max(2.0);
        }
    }
}
