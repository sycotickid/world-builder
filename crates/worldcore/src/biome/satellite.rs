//! Satellite (true-colour) rendering, styled after Blue Marble mosaics.
//!
//! Every pixel is a pure function of the world and the position. Ground and vegetation
//! color follow aridity, temperature and geology without class boundaries (`landscape`), and
//! trunk rivers green dry land (`riparian`). Ice sheets, wetlands and mangroves are the only
//! biome classes that still tint their cells. Bare rock and snow follow relief and the snow
//! line; sea colour follows depth, with a coherent pack-ice edge and a soft marginal ice zone.
//! Relief is shaded smoothly from per-vertex elevation gradients interpolated across the
//! Delaunay triangle (no faceting), plus a light texture.

use super::climate_input::LAPSE;
use super::landscape::{OpenGround, Spot, open_ground, stand_in};
use super::{Life, id};
use crate::hydro::Hydrology;
use crate::math::{self, Vec3};
use crate::noise;
use crate::palette::{self, Ramp, Rgb};
use crate::world::World;

const SAT_SEED: u64 = 0x5A7E_111E_C010_0125;

/// Water colour by depth (m, negative): dark navy abyss, blue slope, turquoise shelf.
const SEA: Ramp = Ramp(&[
    (-6000.0, [5, 12, 34]),
    (-4000.0, [7, 18, 46]),
    (-2200.0, [9, 26, 64]),
    (-900.0, [12, 40, 88]),
    (-300.0, [18, 70, 118]),
    (-(crate::consts::SHELF_BREAK_M as f32), [28, 108, 140]),
    (-45.0, [44, 140, 154]),
    (-10.0, [74, 168, 166]),
    (0.0, [96, 178, 170]),
]);

const LAKE_RGB: [f32; 3] = [24.0, 52.0, 78.0];
const PLAYA_RGB: [f32; 3] = [220.0, 210.0, 188.0];
const SNOW_RGB: [f32; 3] = [244.0, 246.0, 250.0];
const PACK_ICE_RGB: [f32; 3] = [226.0, 233.0, 240.0];
const FLOE_RGB: [f32; 3] = [196.0, 210.0, 224.0];
/// Annual-mean sea-ice fraction at the consolidated pack edge.
const ICE_EDGE: f32 = 0.45;
/// Tundra: grey-brown polar desert (frost-shattered ground, lichen) to brownish-olive
/// shrub and sedge tundra.
const POLAR_BARE_RGB: [f32; 3] = [124.0, 118.0, 104.0];
const TUNDRA_RGB: [f32; 3] = [96.0, 94.0, 68.0];
const ALPINE_RGB: [f32; 3] = [122.0, 114.0, 100.0];
/// Water-logged and frozen ground, which aridity and temperature do not describe, in the
/// colors these classes have always had in this view.
const ICE_RGB: [f32; 3] = [240.0, 243.0, 248.0];
const WETLAND_RGB: [f32; 3] = [50.0, 76.0, 52.0];
const MANGROVE_RGB: [f32; 3] = [32.0, 64.0, 40.0];
/// Bare rock: light limestone/granite and dark grey-brown.
const ROCK_LIGHT_RGB: [f32; 3] = [146.0, 136.0, 122.0];
const ROCK_DARK_RGB: [f32; 3] = [98.0, 90.0, 82.0];

/// Endorheic salt lakes no larger than this many mean cells are drawn and classified as
/// playas (salt pans), not open water.
const PLAYA_MAX_CELLS: f64 = 2.5;

#[inline]
fn f3(c: Rgb) -> [f32; 3] {
    [f32::from(c[0]), f32::from(c[1]), f32::from(c[2])]
}

#[inline]
pub(super) fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
pub(super) fn scale3(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

#[inline]
fn to_rgb(c: [f32; 3]) -> Rgb {
    [
        c[0].clamp(0.0, 255.0).round() as u8,
        c[1].clamp(0.0, 255.0).round() as u8,
        c[2].clamp(0.0, 255.0).round() as u8,
    ]
}

#[inline]
pub(super) fn sm(a: f32, b: f32, x: f32) -> f32 {
    math::smoothstep(f64::from(a), f64::from(b), f64::from(x)) as f32
}

/// Whether lake `id` (1-based) is a small endorheic salt lake: a playa / salt pan that is
/// dry most of the time, drawn as a light salt crust and not classified as open water.
pub fn is_playa(world: &World, h: &Hydrology, id: u32) -> bool {
    let Some(l) = h.lakes.get(id as usize - 1) else {
        return false;
    };
    let mean_cell_km2 =
        4.0 * math::PI * world.radius_km() * world.radius_km() / world.mesh.len().max(1) as f64;
    l.endorheic && l.salt && l.area_km2 <= PLAYA_MAX_CELLS * mean_cell_km2
}

/// Per-pixel noise values.
struct Tone {
    /// Regional soil hue (−1..1, wavelength 1/7 of the radius).
    hue: f32,
    /// Patches (−1..1, wavelength 1/34 of the radius).
    hue2: f32,
    /// Fine texture (−1..1).
    fine: f32,
}

/// Tint of cells whose look also depends on standing water or ice: color times share, and
/// the share of the cell it fills. A mangrove fringe is a few kilometers wide, a floodplain
/// wider.
fn water_logged_or_frozen(biome: u8) -> [f32; 4] {
    let (color, share) = match biome {
        id::ICE => (ICE_RGB, 1.0),
        id::WETLAND => (WETLAND_RGB, 0.5),
        id::MANGROVE => (MANGROVE_RGB, 0.25),
        _ => return [0.0; 4],
    };
    [color[0] * share, color[1] * share, color[2] * share, share]
}

/// Ground beyond the tree line: polar desert to shrub and sedge tundra with productivity,
/// stonier on high mountains.
fn treeless_ground(npp: f32, elevation: f32, t: &Tone) -> [f32; 3] {
    let npp = (npp / 2000.0).clamp(0.0, 1.0);
    let patch = 0.5 * (0.08 * t.hue + 0.05 * t.hue2);
    let tundra = mix(POLAR_BARE_RGB, TUNDRA_RGB, sm(0.02, 0.14, npp + patch));
    let tundra = mix(tundra, scale3(tundra, 1.1), 0.5 + 0.5 * t.hue2);
    let alpine = mix(ALPINE_RGB, TUNDRA_RGB, 0.6 * sm(0.05, 0.3, npp));
    mix(tundra, alpine, sm(1200.0, 1800.0, elevation))
}

/// Least-squares elevation gradient at a mesh vertex as a tangent vector (m per m).
fn vertex_gradient(world: &World, v: usize, r_m: f64) -> Vec3 {
    let mesh = &world.mesh;
    let pv = mesh.points[v];
    let zv = f64::from(world.elevation[v].max(0.0));
    let mut g = [0.0; 3];
    let mut s = 0.0;
    for &j in mesh.neighbors(v) {
        let j = j as usize;
        let mut d = math::sub(mesh.points[j], pv);
        d = math::sub(d, math::scale(pv, math::dot(d, pv)));
        let dz = f64::from(world.elevation[j].max(0.0)) - zv;
        g = math::add(g, math::scale(d, dz));
        s += math::dot(d, d);
    }
    if s > 0.0 {
        // Σ d·dᵀ ≈ (Σ|d|²/2)·I in the tangent plane.
        math::scale(g, 2.0 / (s * r_m))
    } else {
        [0.0; 3]
    }
}

/// Horizontal unit vector at `p` pointing towards the light (north-west).
pub fn light_dir(p: Vec3) -> Vec3 {
    let (east, north) = math::tangent_basis(p);
    math::normalize(math::sub(north, east))
}

/// Whether sub-cell relief at land cell `c` is strong enough to be worth a second
/// elevation sample for detail shading (see [`satellite_color_with`]).
pub fn wants_detail_shading(world: &World, c: usize) -> bool {
    world.elevation[c] >= 0.0 && world.relief()[c] > DETAIL_SHADE_RELIEF
}

/// Distance (radians, in cell spacings) between the two elevation samples of the detail
/// slope, and the relief (m) above which it is taken.
pub const DETAIL_SHADE_STEP: f64 = 0.12;
const DETAIL_SHADE_RELIEF: f32 = 350.0;

/// Smooth relief shading (1 = flat): light from the north-west, 45° altitude. The
/// cell-scale slope is interpolated from vertex gradients (exaggerated for planet-scale
/// views); `along`, if given, is the sampled slope of the detailed surface towards the
/// light, which adds sub-cell ridges and valleys.
fn shade(p: Vec3, land: &LandTriangle, w: [f64; 3], along: Option<f32>) -> f32 {
    if land.cells[0] == land.cells[1] {
        return 1.0;
    }
    let mut g = [0.0; 3];
    for (gradient, &weight) in land.gradient.iter().zip(&w) {
        g = math::add(g, math::scale(*gradient, weight));
    }
    let (east, north) = math::tangent_basis(p);
    const EXAG: f64 = 50.0;
    const DETAIL_EXAG: f64 = 3.0;
    let mut gx = math::dot(g, east) * EXAG;
    let mut gy = math::dot(g, north) * EXAG;
    if let Some(a) = along {
        // Detail = sampled slope minus the cell-scale slope, along the light direction
        // (−1, 1)/√2 in (east, north). Rising towards the light faces it.
        let dir = [-math::sqrt(0.5), math::sqrt(0.5)];
        let base = math::dot(g, east) * dir[0] + math::dot(g, north) * dir[1];
        let d = (f64::from(a) - base).clamp(-0.5, 0.5) * DETAIL_EXAG;
        gx += d * dir[0];
        gy += d * dir[1];
    }
    // Normal (−gx, −gy, 1) against light (−0.5, 0.5, √0.5) (normalised).
    let l = [-0.5, 0.5, math::sqrt(0.5)];
    let nl = math::sqrt(gx * gx + gy * gy + 1.0);
    let s = (-gx * l[0] - gy * l[1] + l[2]) / nl / l[2];
    s.clamp(0.45, 1.3) as f32
}

/// What the land pixels of one mesh triangle share: the values at its three corners.
struct LandTriangle {
    cells: [u32; 3],
    /// Snow line, height, ice, and the tint of standing water and ice.
    surface: [[f32; 7]; 3],
    ground: [OpenGround; 3],
    gradient: [Vec3; 3],
}

impl LandTriangle {
    fn new(world: &World, life: &Life, cells: [u32; 3]) -> Self {
        let epoch = world
            .epoch
            .as_ref()
            .filter(|e| e.ice.len() == world.mesh.len());
        let is_land = |c: usize| world.elevation[c] >= 0.0;
        let surface = |c: usize| {
            let [red, green, blue, share] = water_logged_or_frozen(life.biome[c]);
            let ice = epoch.map_or(0.0, |e| e.ice[c]);
            let (snowline, height) = (life.snowline_m[c], world.elevation[c]);
            [snowline, height, ice, red, green, blue, share]
        };
        let radius_m = world.radius_km() * 1000.0;
        Self {
            cells,
            surface: cells.map(|c| stand_in(world, c as usize, is_land, surface)),
            ground: cells.map(|c| open_ground(world, life, c as usize)),
            gradient: cells.map(|c| vertex_gradient(world, c as usize, radius_m)),
        }
    }
}

/// The land triangle of the last pixel. Neighboring pixels mostly lie in the same one, so
/// its corners are worked out once. Use one for each world.
#[derive(Default)]
pub struct NearbyLand(Option<LandTriangle>);

impl NearbyLand {
    fn around(&mut self, world: &World, life: &Life, cells: [u32; 3]) -> &LandTriangle {
        if self.0.as_ref().is_some_and(|land| land.cells != cells) {
            self.0 = None;
        }
        self.0
            .get_or_insert_with(|| LandTriangle::new(world, life, cells))
    }
}

fn sea_color(world: &World, p: Vec3, tri: [u32; 3], w: [f64; 3], elevation: f32) -> Rgb {
    let n = world.mesh.len();
    let fine = noise::simplex3(SAT_SEED, math::scale(p, 160.0)) as f32;
    let mut col = f3(SEA.at(elevation));
    col = scale3(col, 1.0 + 0.04 * fine);
    if let Some(e) = world.epoch.as_ref().filter(|e| e.sea_ice.len() == n) {
        let si = (f64::from(e.sea_ice[tri[0] as usize]) * w[0]
            + f64::from(e.sea_ice[tri[1] as usize]) * w[1]
            + f64::from(e.sea_ice[tri[2] as usize]) * w[2]) as f32;
        let tone = 0.95 + 0.05 * fine;
        if si > ICE_EDGE + 0.1 {
            col = scale3(PACK_ICE_RGB, tone);
        } else if si > ICE_EDGE - 0.15 {
            // A wavy but coherent pack-ice edge (large-scale noise only), then a marginal
            // ice zone of separate floes thinning towards open water.
            let wave = noise::fbm(SAT_SEED ^ 0x1CE, math::scale(p, 6.0), 3, 2.2, 0.45) as f32;
            let cover = si + 0.07 * wave.clamp(-1.0, 1.0);
            let pack = sm(ICE_EDGE - 0.01, ICE_EDGE + 0.02, cover);
            let miz = sm(ICE_EDGE - 0.09, ICE_EDGE, cover);
            let floe = noise::fbm(SAT_SEED ^ 0xF10E, math::scale(p, 48.0), 2, 2.4, 0.5) as f32;
            let floes = sm(0.55 - 1.1 * miz, 0.75 - 1.1 * miz, floe) * miz;
            // Grease/brash ice tints the water between floes.
            col = mix(col, [72.0, 96.0, 120.0], 0.5 * miz);
            col = mix(col, FLOE_RGB, floes);
            col = mix(col, scale3(PACK_ICE_RGB, tone), pack);
        }
    }
    to_rgb(col)
}

/// Realistic true-colour look at `p`; `c` is the nearest cell and `elevation` the detailed
/// surface elevation there (m).
pub fn satellite_color(world: &World, p: Vec3, c: usize, elevation: f32) -> Rgb {
    satellite_color_with(world, p, c, elevation, None, &mut NearbyLand::default())
}

/// [`satellite_color`] with the slope (m/m) of the detailed surface towards the light
/// ([`light_dir`]), sampled by the caller where [`wants_detail_shading`] holds. `nearby`
/// carries over from pixel to pixel.
pub fn satellite_color_with(
    world: &World,
    p: Vec3,
    c: usize,
    elevation: f32,
    along: Option<f32>,
    nearby: &mut NearbyLand,
) -> Rgb {
    let n = world.mesh.len();
    let Some(life) = world.life.as_ref().filter(|l| l.aridity.len() == n) else {
        return palette::elevation(elevation);
    };
    let mesh = &world.mesh;
    let (tri, w, _) = mesh.locate(p, Some(c as u32));
    if elevation < 0.0 {
        return sea_color(world, p, tri, w, elevation);
    }
    let tone = Tone {
        hue: noise::simplex3(SAT_SEED ^ 0x50, math::scale(p, 7.0)) as f32,
        hue2: noise::simplex3(SAT_SEED ^ 0x51, math::scale(p, 34.0)) as f32,
        fine: noise::simplex3(SAT_SEED, math::scale(p, 240.0)) as f32,
    };
    let warp = noise::simplex3(SAT_SEED ^ 0x9E37, math::scale(p, 70.0));

    // Lakes: open water where lake vertices dominate the triangle (rounded shapes);
    // small endorheic salt lakes are playas, a faint salt crust.
    let hydro = world.hydro.as_ref().filter(|h| h.lake.len() == n);
    let (mut lake_w, mut playa_w) = (0.0, 0.0);
    if let Some(h) = hydro {
        for i in 0..3 {
            let l = h.lake[tri[i] as usize];
            if l != 0 {
                if is_playa(world, h, l) {
                    playa_w += w[i];
                } else {
                    lake_w += w[i];
                }
            }
        }
    }
    if lake_w > 0.5 + 0.15 * warp {
        let col = mix(LAKE_RGB, [36.0, 72.0, 96.0], 0.5 + 0.5 * tone.fine);
        return to_rgb(col);
    }

    // Irregular borders for ice, wetlands and mangroves, the classes that tint their cells:
    // perturb the barycentric weights with low-frequency noise and sharpen them, so that
    // neighboring cells interlock instead of forming polygons.
    let mut ww = [0f64; 3];
    let mut wsum = 0.0;
    for i in 0..3 {
        let sign = if (tri[i].wrapping_mul(2_654_435_761) >> 15) & 1 == 0 {
            1.0
        } else {
            -1.0
        };
        let x = (w[i] * (1.0 + 0.9 * warp * sign)).max(0.0);
        ww[i] = x * x;
        wsum += ww[i];
    }
    let patch_weights = ww.map(|x| {
        if wsum > 0.0 {
            (x / wsum) as f32
        } else {
            1.0 / 3.0
        }
    });
    let land = nearby.around(world, life, tri);
    let (mut snowline, mut base_height, mut ice) = (0f32, 0f32, 0f32);
    let mut tint = [0f32; 4];
    for i in 0..3 {
        let at_corner = &land.surface[i];
        snowline += at_corner[0] * w[i] as f32;
        base_height += at_corner[1] * w[i] as f32;
        ice += at_corner[2] * w[i] as f32;
        for (sum, value) in tint.iter_mut().zip(&at_corner[3..]) {
            *sum += value * patch_weights[i];
        }
    }
    let spot = Spot {
        world,
        position: p,
        triangle: tri,
        weights: w,
        ground: &land.ground,
        hue: tone.hue + 0.15 * tone.hue2,
        patches: [tone.hue2, warp as f32, tone.fine],
    };
    let warmest_month = (snowline - base_height) * LAPSE;
    let (below_tree_line, npp) = spot.color_and_npp();
    let treeless = sm(11.5, 8.5, warmest_month);
    let ground = mix(
        below_tree_line,
        treeless_ground(npp, elevation, &tone),
        treeless,
    );
    let [red, green, blue, water_or_ice] = tint;
    let mut col = scale3(ground, 1.0 - water_or_ice);
    for (sum, value) in col.iter_mut().zip([red, green, blue]) {
        *sum += value;
    }
    let relief = spot.interpolate(world.relief());
    let fine = tone.fine;

    // Salt pans.
    if playa_w > 0.0 {
        let k = sm(0.15, 1.0, playa_w as f32 + 0.15 * warp as f32 + 0.1 * fine);
        col = mix(col, scale3(PLAYA_RGB, 0.97 + 0.03 * fine), 0.6 * k);
    }

    // Bare rock on steep, high terrain: grey-brown, lighter or darker by lithology.
    let rock = sm(350.0, 1800.0, relief) * sm(700.0, 3200.0, elevation) * 0.9;
    let rock_rgb = mix(ROCK_DARK_RGB, ROCK_LIGHT_RGB, 0.5 + 0.5 * tone.hue2);
    col = mix(col, rock_rgb, rock * (0.85 + 0.15 * fine));

    // Snow above the snow line (ragged with the fine texture) and ice caps.
    let snow = sm(snowline - 200.0, snowline + 250.0, elevation + 180.0 * fine).max(sm(
        0.35,
        0.8,
        ice + 0.15 * fine,
    ));
    col = mix(col, SNOW_RGB, snow);

    let k = shade(p, land, w, along) * (1.0 + 0.06 * fine);
    to_rgb(scale3(col, k))
}
