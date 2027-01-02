//! Derived raster maps: colour maps, normal maps, splat/mask sets and cube maps.

use std::io::Write;

use rayon::prelude::*;
use worldcore::math;
use worldcore::project::{CubeFace, Projection};
use worldcore::render::Layer;
use worldcore::world::World;

use crate::pngio::{PngKind, png_stream};
use crate::raster::{self, RasterSpec, row_chunks};
use crate::{Progress, Result};

/// Writes `layer` as an RGBA PNG.
pub fn write_color_png<W: Write>(
    world: &World,
    layer: Layer,
    spec: &RasterSpec,
    out: W,
    progress: Progress,
) -> Result<()> {
    png_stream(out, spec.width, spec.height, PngKind::Rgba8, |png| {
        raster::render_spec(world, layer, spec, |y0, rows| {
            png.write_rows(rows)?;
            progress(f64::from(y0) / f64::from(spec.height));
            Ok(())
        })
    })?;
    progress(1.0);
    Ok(())
}

/// Like [`write_color_png`], with land multiplied by a hillshade (light from the NW at 45°;
/// see [`Hillshade`]). Gradients come from [`height_gradients`], so the shading is correct
/// in any projection.
pub fn write_shaded_color_png<W: Write>(
    world: &World,
    layer: Layer,
    spec: &RasterSpec,
    shade: Hillshade,
    out: W,
    progress: Progress,
) -> Result<()> {
    png_stream(out, spec.width, spec.height, PngKind::Rgba8, |png| {
        raster::render_spec(world, layer, spec, |y0, rows| {
            let mut shaded = rows.to_vec();
            shade_rows(world, spec, y0, &mut shaded, shade);
            png.write_rows(&shaded)?;
            progress(f64::from(y0) / f64::from(spec.height));
            Ok(())
        })
    })?;
    progress(1.0);
    Ok(())
}

/// How a raster is hillshaded: the vertical exaggeration, and whether the light factor rolls
/// off softly towards its limits (fine pixels) or is clamped (the long-standing look of
/// maps with pixels of 1 km and more).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hillshade {
    pub exaggeration: f64,
    pub soft: bool,
}

/// Hillshade for a raster. Coarse pixels flatten slopes, so the exaggeration grows with the
/// ground size of a pixel: `3·√px` for pixels in km, from 1 (true slopes, under ~110 m) to
/// 30. Crops and azimuthal views measure their real pixel size at the centre; other full
/// maps use the equatorial one (circumference / width), as they always have. Pixels under
/// 1 km show true slopes, steep enough that a clamp would crush many of them to the limits,
/// so their light factor rolls off softly ([`shade_factor`]).
pub fn hillshade(world: &World, spec: &RasterSpec) -> Hillshade {
    let equatorial = 2.0 * worldcore::math::PI * world.radius_km() / f64::from(spec.width.max(1));
    let zoomed =
        spec.crop.is_some() || matches!(spec.projection, Projection::AzimuthalEquidistant { .. });
    let px_km = if zoomed {
        spec.pixel_km(world).unwrap_or(equatorial)
    } else {
        equatorial
    };
    Hillshade {
        exaggeration: (3.0 * worldcore::math::sqrt(px_km)).clamp(1.0, 30.0),
        soft: px_km < 1.0,
    }
}

/// Light factor for a Lambertian ratio `lambert` (1 = flat ground): clamped to
/// [0.45, 1.25], or with `soft` a smooth roll-off (`tanh`) that equals it near flat ground
/// and approaches 0.35 and 1.3 without reaching them, so steep slopes keep their texture.
pub fn shade_factor(lambert: f64, soft: bool) -> f64 {
    if !soft {
        return lambert.clamp(0.45, 1.25);
    }
    let (down, up) = (0.65, 0.3);
    if lambert < 1.0 {
        1.0 - down * worldcore::math::tanh((1.0 - lambert) / down)
    } else {
        1.0 + up * worldcore::math::tanh((lambert - 1.0) / up)
    }
}

/// Multiplies land pixels of RGBA rows starting at raster row `y0` by a hillshade (light
/// from the NW at 45°).
pub fn shade_rows(world: &World, spec: &RasterSpec, y0: u32, rows: &mut [u8], shade: Hillshade) {
    let w = spec.width as usize;
    let l = [-0.5f64, 0.5, worldcore::math::sqrt(0.5)];
    let n = (rows.len() / (w * 4)) as u32;
    let (h, grad) = height_gradients(world, spec, y0, y0 + n);
    for (i, px) in rows.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if h[i].is_nan() || h[i] <= 0.0 || px[3] == 0 {
            continue;
        }
        // Image-down gradient is the negative of the northward one.
        let dx = f64::from(grad[i][0]) * shade.exaggeration;
        let dn = -f64::from(grad[i][1]) * shade.exaggeration;
        let nl = worldcore::math::sqrt(dx * dx + dn * dn + 1.0);
        let s = shade_factor((-dx * l[0] - dn * l[1] + l[2]) / nl / l[2], shade.soft);
        for ch in px.iter_mut().take(3) {
            *ch = (f64::from(*ch) * s).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Heights and surface gradients (m/m, toward image right and image down) for rows
/// `[y0, y1)`. Gradients use central differences over true ground distances, so they are
/// correct in any projection; non-finite neighbours give a zero gradient component.
pub fn height_gradients(
    world: &World,
    spec: &RasterSpec,
    y0: u32,
    y1: u32,
) -> (Vec<f32>, Vec<[f32; 2]>) {
    let w = spec.width as usize;
    let halo = raster::height_rows(world, spec, i64::from(y0) - 1, i64::from(y1) + 1);
    let hmax = spec.height as i64 - 1;
    let wraps = spec.wraps_x();
    let rows: Vec<(Vec<f32>, Vec<[f32; 2]>)> = (y0..y1)
        .into_par_iter()
        .map(|py| {
            let r = (py - y0 + 1) as usize;
            let at = |rr: usize, x: usize| halo[rr * w + x];
            let mut hs = Vec::with_capacity(w);
            let mut gs = Vec::with_capacity(w);
            for x in 0..w {
                let h = at(r, x);
                hs.push(h);
                let (xl, xr) = if wraps {
                    ((x + w - 1) % w, (x + 1) % w)
                } else {
                    (x.saturating_sub(1), (x + 1).min(w - 1))
                };
                let yu = (i64::from(py) - 1).max(0);
                let yd = (i64::from(py) + 1).min(hmax);
                let ground = |ax: f64, ay: f64, bx: f64, by: f64| -> f64 {
                    match (spec.point(ax, ay), spec.point(bx, by)) {
                        (Some(a), Some(b)) => raster::ground_m(world, a, b),
                        _ => 0.0,
                    }
                };
                let pyf = f64::from(py);
                let gx = {
                    let (a, b) = (at(r, xl), at(r, xr));
                    // Across the wrapped seam the pair spacing equals any other pair in the row.
                    let d = if wraps && (x == 0 || x + 1 == w) {
                        ground(0.0, pyf, 2.0, pyf)
                    } else {
                        ground(xl as f64, pyf, xr as f64, pyf)
                    };
                    if a.is_finite() && b.is_finite() && d > 0.0 {
                        (f64::from(b - a) / d) as f32
                    } else {
                        0.0
                    }
                };
                let gy = {
                    let (a, b) = (at(r - 1, x), at(r + 1, x));
                    let d = ground(x as f64, yu as f64, x as f64, yd as f64);
                    if a.is_finite() && b.is_finite() && d > 0.0 {
                        (f64::from(b - a) / d) as f32
                    } else {
                        0.0
                    }
                };
                gs.push([gx, gy]);
            }
            (hs, gs)
        })
        .collect();
    let mut hs = Vec::with_capacity(w * (y1 - y0) as usize);
    let mut gs = Vec::with_capacity(w * (y1 - y0) as usize);
    for (h, g) in rows {
        hs.extend(h);
        gs.extend(g);
    }
    (hs, gs)
}

/// Writes a tangent-space normal map (RGB PNG, OpenGL convention: +X right, +Y up,
/// +Z out of the surface). `strength` exaggerates relief (1 = true slope).
pub fn write_normal_map<W: Write>(
    world: &World,
    spec: &RasterSpec,
    strength: f32,
    out: W,
    progress: Progress,
) -> Result<()> {
    spec.validate()?;
    png_stream(out, spec.width, spec.height, PngKind::Rgb8, |png| {
        for (y0, y1) in row_chunks(spec.height) {
            let (_, gs) = height_gradients(world, spec, y0, y1);
            let mut buf = Vec::with_capacity(gs.len() * 3);
            for g in gs {
                let (nx, ny, nz) = (-f64::from(g[0] * strength), f64::from(g[1] * strength), 1.0);
                let l = math::sqrt(nx * nx + ny * ny + nz * nz);
                for c in [nx / l, ny / l, nz / l] {
                    buf.push(((c * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8);
                }
            }
            png.write_rows(&buf)?;
            progress(f64::from(y0) / f64::from(spec.height));
        }
        Ok(())
    })?;
    progress(1.0);
    Ok(())
}

/// Splat weights `[grass/forest, desert/sand, rock, snow]` summing to 1, plus water 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splat {
    pub weights: [f32; 4],
    pub water: f32,
}

/// Classifies a biome colour into splat weights. Neutral greys carry no information
/// (e.g. placeholder palettes) and return `None`.
fn biome_weights(c: [u8; 3]) -> Option<[f32; 4]> {
    let [r, g, b] = c.map(f32::from);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max - min < 12.0 {
        // Grey: very bright = snow/ice, otherwise unknown.
        return (min > 215.0).then_some([0.0, 0.0, 0.0, 1.0]);
    }
    if g >= r && g >= b {
        return Some([1.0, 0.0, 0.0, 0.0]);
    }
    if r >= g && g >= b && max > 150.0 {
        // Warm and light: sand / desert, blending toward grass when greenish.
        let sand = ((r - b) / max).clamp(0.0, 1.0);
        return Some([1.0 - sand, sand, 0.0, 0.0]);
    }
    Some([0.3, 0.0, 0.7, 0.0])
}

/// Splat classification at one pixel.
pub fn splat_at(
    world: &World,
    p: math::Vec3,
    h: f32,
    grad: [f32; 2],
    hint: &mut Option<u32>,
) -> Splat {
    let mesh = &world.mesh;
    let (lat, _) = math::to_lat_lon(p);
    let (triangle, weights, c) = mesh.locate(p, *hint);
    *hint = Some(c);
    let c = c as usize;
    let lake = world
        .hydro
        .as_ref()
        .is_some_and(|hy| hy.lake.get(c).is_some_and(|&l| l != 0));
    let water = if h < 0.0 || lake { 1.0 } else { 0.0 };

    // Snow: ice cover if simulated, else a latitude-dependent snow line.
    let snow_rule = {
        let t = (lat.abs() / 90.0).clamp(0.0, 1.0);
        let line = 5200.0 - 5000.0 * t * math::sqrt(t);
        math::smoothstep(line - 400.0, line + 400.0, f64::from(h)) as f32
    };
    let snow = match &world.epoch {
        Some(ep) if ep.ice.len() == mesh.len() => {
            let (ice, _) = mesh.sample(&ep.ice, p, Some(c as u32));
            ice.clamp(0.0, 1.0)
        }
        _ => snow_rule,
    };
    // Rock from slope: tan 27° .. tan 45°.
    let slope = math::sqrt(f64::from(grad[0] * grad[0] + grad[1] * grad[1]));
    let rock = math::smoothstep(0.5, 1.0, slope) as f32;

    // On a shore the sea corners have no ground to show.
    let land_weights: [f64; 3] = std::array::from_fn(|k| {
        if world.elevation[triangle[k] as usize] >= 0.0 {
            weights[k]
        } else {
            0.0
        }
    });
    let base = world
        .life
        .as_ref()
        .filter(|l| l.biome.len() == mesh.len())
        .map(|l| worldcore::biome::prevailing_class(triangle, land_weights, &l.biome))
        .and_then(|class| biome_weights(worldcore::biome::biome_color(class)))
        .unwrap_or([1.0, 0.0, 0.0, 0.0]);
    let mut wts = if water > 0.0 {
        // Lake and sea beds: sand.
        [0.0, 1.0, 0.0, 0.0]
    } else {
        let s = snow.max(base[3]);
        let r = (1.0 - s) * rock.max(base[2]);
        let rest = (1.0 - s - r).max(0.0);
        let bs = base[0] + base[1];
        let (g, d) = if bs > 0.0 {
            (rest * base[0] / bs, rest * base[1] / bs)
        } else {
            (rest, 0.0)
        };
        [g, d, r, s]
    };
    let sum: f32 = wts.iter().sum();
    if sum > 0.0 {
        wts.iter_mut().for_each(|w| *w /= sum);
    }
    Splat {
        weights: wts,
        water,
    }
}

/// Writes the splat set: an RGBA weight map (R grass/forest, G desert/sand, B rock,
/// A snow; channels sum to 255) and an 8-bit water mask. Pixels outside the projection
/// are zero in both.
pub fn write_splat<W1: Write, W2: Write>(
    world: &World,
    spec: &RasterSpec,
    weights_out: W1,
    water_out: W2,
    progress: Progress,
) -> Result<()> {
    spec.validate()?;
    png_stream(weights_out, spec.width, spec.height, PngKind::Rgba8, |wp| {
        png_stream(water_out, spec.width, spec.height, PngKind::Gray8, |mp| {
            let w = spec.width as usize;
            for (y0, y1) in row_chunks(spec.height) {
                let (hs, gs) = height_gradients(world, spec, y0, y1);
                let rows: Vec<(Vec<u8>, Vec<u8>)> = (y0..y1)
                    .into_par_iter()
                    .map(|py| {
                        let mut hint = None;
                        let mut rgba = Vec::with_capacity(w * 4);
                        let mut mask = Vec::with_capacity(w);
                        for px in 0..w {
                            let i = (py - y0) as usize * w + px;
                            match spec.point(px as f64, f64::from(py)) {
                                Some(p) if hs[i].is_finite() => {
                                    let s = splat_at(world, p, hs[i], gs[i], &mut hint);
                                    rgba.extend_from_slice(&quantize_weights(s.weights));
                                    mask.push((s.water * 255.0).round() as u8);
                                }
                                _ => {
                                    rgba.extend_from_slice(&[0, 0, 0, 0]);
                                    mask.push(0);
                                }
                            }
                        }
                        (rgba, mask)
                    })
                    .collect();
                for (rgba, mask) in rows {
                    wp.write_rows(&rgba)?;
                    mp.write_rows(&mask)?;
                }
                progress(f64::from(y0) / f64::from(spec.height));
            }
            Ok(())
        })
    })?;
    progress(1.0);
    Ok(())
}

/// Quantises weights to bytes that sum to exactly 255 (largest remainder).
fn quantize_weights(w: [f32; 4]) -> [u8; 4] {
    let scaled = w.map(|v| v.max(0.0) * 255.0);
    let mut q = scaled.map(|v| v.floor() as u32);
    let mut left = 255u32.saturating_sub(q.iter().sum());
    let mut order = [0usize, 1, 2, 3];
    order.sort_by(|&a, &b| {
        let (ra, rb) = (scaled[a] - q[a] as f32, scaled[b] - q[b] as f32);
        rb.total_cmp(&ra).then(a.cmp(&b))
    });
    for &i in order.iter().cycle() {
        if left == 0 {
            break;
        }
        q[i] += 1;
        left -= 1;
    }
    q.map(|v| v.min(255) as u8)
}

/// Writes the six cube-map faces of `layer` (`size × size` RGBA PNGs) through `open`,
/// called once per face in [`CubeFace::ALL`] order.
pub fn write_cube_map<W: Write>(
    world: &World,
    layer: Layer,
    size: u32,
    mut open: impl FnMut(CubeFace) -> Result<W>,
    progress: Progress,
) -> Result<()> {
    for (i, face) in CubeFace::ALL.iter().enumerate() {
        let spec = RasterSpec::new(Projection::CubeFace(*face), size, size);
        let out = open(*face)?;
        let base = i as f64 / 6.0;
        write_color_png(world, layer, &spec, out, &|f| progress(base + f / 6.0))?;
    }
    progress(1.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldcore::config::{Quality, WorldConfig};

    fn world() -> World {
        worldcore::terrain::noise_world(&WorldConfig {
            quality: Quality::Draft,
            ..Default::default()
        })
    }

    /// The splat map draws the class outlines of the biome map, not those of the cells.
    #[test]
    fn splat_ground_follows_the_outlines_of_the_biome_map() {
        use worldcore::biome::{biome_color, id};
        let mut w = world();
        w.elevation.fill(300.0);
        w.elevation_changed();
        let mut life = worldcore::biome::classify(&w, &worldcore::progress::Ctx::silent()).unwrap();
        life.biome = (0..w.mesh.len())
            .map(|c| [id::HOT_DESERT, id::TROPICAL_RAINFOREST][c % 2])
            .collect();
        w.life = Some(life);
        let mut map = worldcore::render::Sampler::new(&w);
        let mut beyond_cells = 0;
        for k in 0..4000 {
            let lat = f64::from(k % 61) - 30.0;
            let lon = f64::from(k) * 0.0893 - 178.0;
            let p = math::from_lat_lon(lat, lon);
            let pixel = map.pixel(worldcore::render::Layer::Biome, p);
            let desert = pixel[..3] == biome_color(id::HOT_DESERT);
            let splat = splat_at(&w, p, 300.0, [0.0; 2], &mut None);
            assert_eq!(splat.weights[1] > 0.1, desert, "{lat} {lon}");
            let cell = w.mesh.nearest(p, None) as usize;
            let cell_class = w.life.as_ref().unwrap().biome[cell];
            beyond_cells += usize::from((cell_class == id::HOT_DESERT) != desert);
        }
        assert!(beyond_cells > 20, "{beyond_cells}");
    }

    /// The exaggeration follows the ground size of a pixel: a crop and a full map with the
    /// same pixel size are shaded alike.
    #[test]
    fn crops_and_full_maps_with_equal_pixels_shade_alike() {
        let w = world();
        let full = RasterSpec::new(Projection::Equirectangular, 4096, 2048);
        let crop =
            raster::crop_from_bounds(Projection::Equirectangular, [10.0, -11.25, 55.0, 11.25])
                .expect("crop");
        let cropped = RasterSpec::new(Projection::Equirectangular, 512, 256).with_crop(Some(crop));
        let (a, b) = (hillshade(&w, &full), hillshade(&w, &cropped));
        assert!((full.pixel_km(&w).unwrap() / cropped.pixel_km(&w).unwrap() - 1.0).abs() < 1e-3);
        assert!(
            (a.exaggeration / b.exaggeration - 1.0).abs() < 1e-3,
            "{a:?} vs {b:?}"
        );
        assert_eq!(a.soft, b.soft);
    }

    /// A 62.5 m crop shows true slopes with the soft roll-off; full maps at usual sizes keep
    /// the exaggeration and clamp they always had, in every projection.
    #[test]
    fn fine_crops_use_true_slopes_and_full_maps_are_unchanged() {
        let w = world();
        let crop = raster::crop_from_bounds(Projection::Equirectangular, [10.0, 40.0, 10.2, 40.1])
            .expect("crop");
        let fine = RasterSpec::new(Projection::Equirectangular, 274, 178).with_crop(Some(crop));
        assert!(fine.pixel_km(&w).unwrap() < 0.07);
        assert_eq!(
            hillshade(&w, &fine),
            Hillshade {
                exaggeration: 1.0,
                soft: true
            }
        );
        let projections = [
            Projection::Equirectangular,
            Projection::Mercator,
            Projection::Robinson,
            Projection::Mollweide,
            Projection::Orthographic {
                lat0: 20.0,
                lon0: 30.0,
            },
            Projection::AzimuthalEquidistant {
                lat0: 0.0,
                lon0: 0.0,
                max_angle_deg: 180.0,
            },
            Projection::CubeFace(CubeFace::PosX),
        ];
        for projection in projections {
            for width in [512u32, 2048, 8192, 32768] {
                let spec = RasterSpec::new(projection, width, width / 2);
                let before = (3.0
                    * math::sqrt((2.0 * math::PI * w.radius_km() / f64::from(width)).max(1.0)))
                .clamp(3.0, 30.0);
                let now = hillshade(&w, &spec);
                assert!(
                    (now.exaggeration / before - 1.0).abs() < 1e-4 && !now.soft,
                    "{projection:?} {width}: {now:?}, was {before}"
                );
            }
        }
        for lambert in [-1.0, 0.2, 0.45, 0.8, 1.0, 1.2, 1.4] {
            assert_eq!(shade_factor(lambert, false), lambert.clamp(0.45, 1.25));
        }
    }

    /// The soft roll-off equals the clamp's light near flat ground and keeps steep slopes
    /// apart instead of crushing them onto one value.
    #[test]
    fn soft_shading_keeps_steep_slopes_apart() {
        assert_eq!(shade_factor(1.0, true), 1.0);
        assert!((shade_factor(0.95, true) - 0.95).abs() < 0.002);
        let (a, b) = (shade_factor(0.1, true), shade_factor(-0.5, true));
        assert!(a > b && b > 0.35, "{a} {b}");
        let (c, d) = (shade_factor(1.3, true), shade_factor(1.41, true));
        assert!(c < d && d < 1.3, "{c} {d}");
    }
}
