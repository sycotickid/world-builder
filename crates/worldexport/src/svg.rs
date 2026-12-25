//! SVG output: elevation-step maps (filled bands + contours) and posters (embedded raster,
//! vector overlays, graticule, title, legend, scale bar, labels).
//!
//! Numbers are written with fixed precision, so output is byte-stable.

use std::fmt::Write as _;
use std::io::Write;

use serde::{Deserialize, Serialize};
use worldcore::math;
use worldcore::palette::{self, Rgb};
use worldcore::project::Projection;
use worldcore::render::Layer;
use worldcore::vector::{self, Polyline};
use worldcore::world::World;

use crate::features::{self, Label, LineStyle};
use crate::pngio::{self, PngKind};
use crate::raster::{self, RasterSpec};
use crate::{Progress, Result};

/// Formats a coordinate with two decimals, trimming trailing zeros.
fn n2(v: f64) -> String {
    let s = format!("{:.2}", if v == 0.0 { 0.0 } else { v });
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Writes standard base64 of `data` to `out` in bounded chunks (HOST-13: a poster's
/// raster is not held a second time as one large string).
pub fn write_base64<W: Write>(data: &[u8], mut out: W) -> std::io::Result<()> {
    const CHUNK: usize = 3 * 16 * 1024;
    for part in data.chunks(CHUNK) {
        out.write_all(base64(part).as_bytes())?;
    }
    Ok(())
}

/// Standard base64 (RFC 4648) with padding.
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let v = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        s.push(T[(v >> 18) as usize & 63] as char);
        s.push(T[(v >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 {
            T[(v >> 6) as usize & 63] as char
        } else {
            '='
        });
        s.push(if c.len() > 2 {
            T[v as usize & 63] as char
        } else {
            '='
        });
    }
    s
}

/// SVG path data for point sequences.
fn path_d(lines: impl IntoIterator<Item = (Vec<[f64; 2]>, bool)>) -> String {
    let mut d = String::new();
    for (pts, closed) in lines {
        if pts.len() < 2 {
            continue;
        }
        for (i, p) in pts.iter().enumerate() {
            d.push(if i == 0 { 'M' } else { 'L' });
            d.push_str(&n2(p[0]));
            d.push(' ');
            d.push_str(&n2(p[1]));
        }
        if closed {
            d.push('Z');
        }
    }
    d
}

fn band_color(level: f32, step: f32) -> Rgb {
    if level < 0.0 {
        palette::elevation(level + step * 0.5)
    } else {
        palette::elevation(level)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StepMapOptions {
    /// Band height in metres.
    pub step: f32,
    /// Stroke a contour at every band edge.
    pub contours: bool,
    /// Stroke the coastline (0 m) more heavily.
    pub coastline: bool,
    /// Width of the sampling grid for marching squares (capped at the output width).
    pub grid_width: u32,
    pub smooth: u32,
    /// Douglas–Peucker tolerance in grid pixels.
    pub simplify_px: f64,
}

impl Default for StepMapOptions {
    fn default() -> Self {
        Self {
            step: 500.0,
            contours: true,
            coastline: true,
            grid_width: 1536,
            smooth: 1,
            simplify_px: 0.3,
        }
    }
}

fn smooth_lines(lines: Vec<Polyline>, smooth: u32, tol: f64) -> Vec<Polyline> {
    lines
        .into_iter()
        .map(|l| vector::simplify(&vector::chaikin(&l, smooth), tol))
        .collect()
}

/// Writes an elevation-step map: bands filled bottom-up (each level's `>= level` region
/// painted over the previous one with the nonzero rule), plus optional contours.
/// The output is `spec.width × spec.height` user units.
pub fn write_step_map_svg<W: Write>(
    world: &World,
    spec: &RasterSpec,
    opts: &StepMapOptions,
    mut out: W,
    progress: Progress,
) -> Result<()> {
    spec.validate()?;
    let step = opts.step.max(1.0);
    let gw = opts.grid_width.clamp(16, spec.width.max(16));
    let gh =
        ((f64::from(gw) * f64::from(spec.height) / f64::from(spec.width)).round() as u32).max(8);
    let grid_spec = RasterSpec {
        width: gw,
        height: gh,
        ..spec.clone()
    };
    let mut grid = Vec::with_capacity(gw as usize * gh as usize);
    raster::sample_heights(world, &grid_spec, |y0, rows| {
        grid.extend_from_slice(rows);
        progress(0.7 * f64::from(y0) / f64::from(gh));
        Ok(())
    })?;
    let (w, h) = (gw as usize, gh as usize);
    let (sx, sy) = (
        f64::from(spec.width) / f64::from(gw),
        f64::from(spec.height) / f64::from(gh),
    );
    let to_out = |lines: Vec<Polyline>| -> Vec<(Vec<[f64; 2]>, bool)> {
        lines
            .into_iter()
            .map(|l| {
                (
                    l.points.iter().map(|p| [p[0] * sx, p[1] * sy]).collect(),
                    l.closed,
                )
            })
            .collect()
    };
    let (lo, hi) = grid
        .iter()
        .filter(|v| v.is_finite())
        .fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let mut s = String::new();
    let _ = writeln!(
        s,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"##,
        spec.width, spec.height, spec.width, spec.height
    );
    let _ = writeln!(s, r##"<title>Elevation steps ({step} m)</title>"##);
    if lo <= hi {
        let k0 = (lo / step).floor() as i64;
        let k1 = (hi / step).floor() as i64;
        let mask: Vec<f32> = grid
            .iter()
            .map(|v| if v.is_finite() { 1.0 } else { 0.0 })
            .collect();
        let domain = smooth_lines(
            vector::raster_isolines(&mask, w, h, 0.5, true),
            0,
            opts.simplify_px,
        );
        let _ = writeln!(s, r##"<g id="bands" stroke="none" fill-rule="nonzero">"##);
        let _ = writeln!(
            s,
            r##"<path data-min="{}" fill="{}" d="{}"/>"##,
            k0 as f32 * step,
            hex(band_color(k0 as f32 * step, step)),
            path_d(to_out(domain))
        );
        let mut levels = Vec::new();
        for k in k0 + 1..=k1 {
            let l = k as f32 * step;
            levels.push(l);
            let rings = smooth_lines(
                vector::raster_isolines(&grid, w, h, l, true),
                opts.smooth,
                opts.simplify_px,
            );
            let _ = writeln!(
                s,
                r##"<path data-min="{l}" fill="{}" d="{}"/>"##,
                hex(band_color(l, step)),
                path_d(to_out(rings))
            );
        }
        let _ = writeln!(s, "</g>");
        progress(0.85);
        if opts.contours || opts.coastline {
            let _ = writeln!(
                s,
                r##"<g id="contours" fill="none" stroke-linejoin="round" stroke-linecap="round">"##
            );
            for &l in &levels {
                let coast = l == 0.0;
                if !(opts.contours || coast && opts.coastline) {
                    continue;
                }
                let lines = smooth_lines(
                    vector::raster_isolines(&grid, w, h, l, false),
                    opts.smooth,
                    opts.simplify_px,
                );
                let (stroke, width) = if coast && opts.coastline {
                    ("#1d3557", 1.2)
                } else {
                    ("#000000", 0.35)
                };
                let _ = writeln!(
                    s,
                    r##"<path data-level="{l}" stroke="{stroke}" stroke-opacity="{}" stroke-width="{width}" d="{}"/>"##,
                    if coast { "0.9" } else { "0.35" },
                    path_d(to_out(lines))
                );
            }
            let _ = writeln!(s, "</g>");
        }
    }
    s.push_str("</svg>\n");
    out.write_all(s.as_bytes())?;
    out.flush()?;
    progress(1.0);
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Poster.

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PosterOptions {
    pub title: String,
    pub subtitle: String,
    /// Poster size in user units (≈ pixels).
    pub width: u32,
    pub height: u32,
    /// Embedded raster resolution relative to the map's on-poster size.
    pub raster_scale: f64,
    /// Graticule spacing in degrees (0 = off).
    pub graticule_deg: f64,
    pub coastlines: bool,
    pub rivers: bool,
    pub river_min_order: u8,
    pub lakes: bool,
    pub contour_step: Option<f32>,
    pub labels: Vec<Label>,
    /// Add the world's automatic map labels (continents, oceans, ranges, rivers …; the most
    /// prominent tiers only) to `labels`.
    pub auto_labels: bool,
    /// Add the largest living settlements (cities and towns) as labelled dots.
    pub settlements: bool,
    /// Multiply land in the embedded raster by a NW-lit hillshade.
    pub hillshade: bool,
    pub legend: bool,
    pub scale_bar: bool,
    pub line_style: LineStyle,
    /// The user's chronicle renames (settlements, regions), applied to labels.
    #[serde(skip)]
    pub names: worldcore::population::chronicle::NameOverrides,
    /// Extra line overlays supplied by the host (plate boundaries, routes, region
    /// outlines), drawn above contours and below lakes, rivers and coastlines.
    #[serde(skip)]
    pub overlays: Vec<Overlay>,
}

/// A named set of lines drawn on a poster.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    /// SVG element id (letters, digits, `-`).
    pub id: String,
    /// CSS colour.
    pub stroke: String,
    /// Line width relative to the poster's base line width.
    pub width: f64,
    pub opacity: f64,
    /// SVG `stroke-dasharray` in base line widths (empty = solid).
    pub dash: Vec<f64>,
    pub lines: Vec<Polyline>,
}

impl Default for PosterOptions {
    fn default() -> Self {
        Self {
            title: String::new(),
            subtitle: String::new(),
            width: 3000,
            height: 2000,
            raster_scale: 1.0,
            graticule_deg: 30.0,
            coastlines: true,
            rivers: true,
            river_min_order: 3,
            lakes: true,
            contour_step: None,
            labels: Vec::new(),
            auto_labels: false,
            settlements: false,
            hillshade: false,
            legend: true,
            scale_bar: true,
            line_style: LineStyle::default(),
            names: Default::default(),
            overlays: Vec::new(),
        }
    }
}

/// Maps lat/lon to poster coordinates inside the map box.
struct MapFrame {
    projection: Projection,
    crop: [f64; 4],
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl MapFrame {
    fn to_xy(&self, lat: f64, lon: f64) -> Option<[f64; 2]> {
        let (nx, ny) = self.projection.forward(lat, lon)?;
        let [x0, y0, x1, y1] = self.crop;
        // Lines cut at the 180° meridian end there; a crop against the image's east edge shows it.
        let nx = if lon == 180.0 && x0 > 0.0 && x1 >= 1.0 && self.projection.has_seam() {
            1.0 - nx
        } else {
            nx
        };
        Some([
            self.x + (nx - x0) / (x1 - x0) * self.w,
            self.y + (ny - y0) / (y1 - y0) * self.h,
        ])
    }

    /// Projects `[lat, lon]` lines, breaking at invisible points and seam jumps.
    fn project(&self, lines: &[Polyline]) -> Vec<(Vec<[f64; 2]>, bool)> {
        let mut out = Vec::new();
        for l in lines.iter().filter(|l| !l.points.is_empty()) {
            let mut cur: Vec<[f64; 2]> = Vec::new();
            let mut broke = false;
            let n = l.points.len();
            let count = if l.closed { n + 1 } else { n };
            for i in 0..count {
                let p = l.points[i % n];
                match self.to_xy(p[0], p[1]) {
                    Some(q) => {
                        if let Some(last) = cur.last()
                            && ((q[0] - last[0]).abs() > self.w * 0.3
                                || (q[1] - last[1]).abs() > self.h * 0.3)
                        {
                            out.push((std::mem::take(&mut cur), false));
                            broke = true;
                        }
                        cur.push(q);
                    }
                    None => {
                        if !cur.is_empty() {
                            out.push((std::mem::take(&mut cur), false));
                        }
                        broke = true;
                    }
                }
            }
            if l.closed && !broke {
                cur.pop();
                out.push((cur, true));
            } else if !cur.is_empty() {
                out.push((cur, false));
            }
        }
        out
    }
}

fn graticule(deg: f64) -> Vec<Polyline> {
    let mut lines = Vec::new();
    let deg = deg.clamp(1.0, 90.0);
    let mut lon = -180.0;
    while lon < 180.0 - 1e-9 {
        let lo = if lon <= -180.0 { -179.999_999 } else { lon };
        lines.push(Polyline {
            points: (0..=180).map(|i| [-90.0 + f64::from(i), lo]).collect(),
            closed: false,
        });
        lon += deg;
    }
    lines.push(Polyline {
        points: (0..=180)
            .map(|i| [-90.0 + f64::from(i), 179.999_999])
            .collect(),
        closed: false,
    });
    let mut lat = -90.0 + deg;
    while lat < 90.0 - 1e-9 {
        lines.push(Polyline {
            points: (0..=360)
                .map(|i| [lat, -180.0 + f64::from(i).min(359.999_999)])
                .collect(),
            closed: false,
        });
        lat += deg;
    }
    lines
}

fn legend_stops(layer: Layer) -> Option<(&'static str, Vec<(f32, Rgb)>)> {
    match layer {
        Layer::Elevation | Layer::ElevationSteps(_) | Layer::Dem | Layer::DemBathy => {
            let mut v: Vec<(f32, Rgb)> = palette::OCEAN
                .0
                .iter()
                .copied()
                .filter(|s| s.0 >= -6000.0)
                .collect();
            v.pop(); // the 0 m ocean stop; land starts at 0
            v.extend(palette::LAND.0.iter().copied());
            Some(("Elevation (m)", v))
        }
        Layer::Temperature(_) => Some(("Temperature (°C)", palette::TEMPERATURE.0.to_vec())),
        Layer::Precipitation(_) => Some(("Precipitation (mm/yr)", palette::PRECIP.0.to_vec())),
        // No ramp for satellite imagery (true colour, no quantitative scale; it used to
        // get the elevation ramp titled "Elevation (m)") or categorical layers.
        _ => None,
    }
}

fn nice_length(target: f64) -> f64 {
    if target <= 0.0 {
        return 0.0;
    }
    let p = math::pow(10.0, math::log10(target).floor());
    for m in [5.0, 2.0, 1.0] {
        if m * p <= target {
            return m * p;
        }
    }
    p
}

/// Most settlements a poster labels (largest first).
const POSTER_MAX_SETTLEMENTS: usize = 25;
/// Most automatic labels per kind (rivers, ranges, lakes, landforms …; highest rank first);
/// continents, oceans and seas are always labelled.
const POSTER_MAX_PER_KIND: usize = 8;

/// Explicit labels plus the optional automatic map labels and settlements.
fn poster_labels(world: &World, opts: &PosterOptions) -> Vec<Label> {
    let mut out = opts.labels.clone();
    if opts.auto_labels {
        let regions = world
            .people
            .as_ref()
            .map(|p| opts.names.region_text_map(p))
            .unwrap_or_default();
        let mut auto = worldcore::labels::auto_labels(world);
        for l in &mut auto {
            if l.kind == "region"
                && let Some(t) = regions.get(&l.text)
            {
                l.text = t.clone();
            }
        }
        auto.sort_by(|a, b| b.rank.total_cmp(&a.rank));
        let mut per_kind: Vec<(&'static str, usize)> = Vec::new();
        auto.retain(|l| {
            if matches!(l.kind, "continent" | "ocean" | "sea") {
                return true;
            }
            if l.kind == "landform" && l.tier > 1 {
                return false;
            }
            let n = match per_kind.iter_mut().find(|(k, _)| *k == l.kind) {
                Some((_, n)) => n,
                None => {
                    per_kind.push((l.kind, 0));
                    &mut per_kind.last_mut().expect("pushed").1
                }
            };
            *n += 1;
            *n <= POSTER_MAX_PER_KIND
        });
        out.extend(auto.into_iter().map(|l| {
            Label {
                lat: l.lat,
                lon: l.lon,
                text: l.text,
                kind: match l.kind {
                    "range" => "mountain",
                    "island" | "desert" | "region" => "region",
                    k => k,
                }
                .to_string(),
            }
        }));
    }
    if opts.settlements
        && let Some(p) = &world.people
    {
        let mut s: Vec<_> = p
            .settlements
            .iter()
            .filter(|s| {
                !s.ruin && !matches!(s.tier, worldcore::population::SettlementTier::Village)
            })
            .collect();
        s.sort_by(|a, b| b.population.total_cmp(&a.population));
        out.extend(s.into_iter().take(POSTER_MAX_SETTLEMENTS).map(|s| Label {
            lat: f64::from(s.lat),
            lon: f64::from(s.lon),
            text: opts.names.settlement(p, s.id).to_string(),
            kind: "settlement".into(),
        }));
    }
    out
}

/// Composes a poster SVG: embedded PNG raster of `layer`, vector overlays (coastlines,
/// lakes, rivers, contours), graticule, title, legend, scale bar and labels.
pub fn write_poster_svg<W: Write>(
    world: &World,
    layer: Layer,
    projection: Projection,
    crop: Option<[f64; 4]>,
    opts: &PosterOptions,
    mut out: W,
    progress: Progress,
) -> Result<()> {
    let (pw, ph) = (
        f64::from(opts.width.max(100)),
        f64::from(opts.height.max(100)),
    );
    let margin = 0.04 * pw.min(ph);
    let title_h = if opts.title.is_empty() && opts.subtitle.is_empty() {
        0.0
    } else {
        0.1 * ph
    };
    let foot_h = if opts.legend || opts.scale_bar {
        0.09 * ph
    } else {
        0.0
    };
    let crop_r = crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let aspect = projection.aspect() * (crop_r[2] - crop_r[0]) / (crop_r[3] - crop_r[1]);
    let (bx, by, bw, bh) = (
        margin,
        margin + title_h,
        pw - 2.0 * margin,
        ph - 2.0 * margin - title_h - foot_h,
    );
    let (mw, mh) = if bw / bh > aspect {
        (bh * aspect, bh)
    } else {
        (bw, bw / aspect)
    };
    let frame = MapFrame {
        projection,
        crop: crop_r,
        x: bx + (bw - mw) * 0.5,
        y: by + (bh - mh) * 0.5,
        w: mw,
        h: mh,
    };

    // Raster.
    let rs = opts.raster_scale.clamp(0.1, 4.0);
    let (rw, rh) = (
        ((mw * rs).round() as u32).max(1),
        ((mh * rs).round() as u32).max(1),
    );
    let spec = RasterSpec::new(projection, rw, rh).with_crop(crop);
    let mut rgba = Vec::with_capacity(raster::rgba_len(rw, rh)?);
    let shade = opts.hillshade.then(|| crate::maps::hillshade(world, &spec));
    raster::render_spec(world, layer, &spec, |y0, rows| {
        let start = rgba.len();
        rgba.extend_from_slice(rows);
        if let Some(z) = shade {
            crate::maps::shade_rows(world, &spec, y0, &mut rgba[start..], z);
        }
        progress(0.6 * f64::from(y0) / f64::from(rh));
        Ok(())
    })?;
    let png = pngio::encode(rw, rh, PngKind::Rgba8, &rgba)?;
    drop(rgba);
    progress(0.65);

    let mut s = String::new();
    let _ = writeln!(
        s,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}" font-family="Georgia, 'Times New Roman', serif">"##,
        opts.width, opts.height, opts.width, opts.height
    );
    let _ = writeln!(s, r##"<rect width="100%" height="100%" fill="#f4efe3"/>"##);
    let _ = writeln!(
        s,
        r##"<defs><clipPath id="map"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath></defs>"##,
        n2(frame.x),
        n2(frame.y),
        n2(mw),
        n2(mh)
    );
    if title_h > 0.0 {
        let _ = writeln!(
            s,
            r##"<text x="{}" y="{}" text-anchor="middle" font-size="{}" fill="#2b2b2b" letter-spacing="{}">{}</text>"##,
            n2(pw * 0.5),
            n2(margin + title_h * 0.55),
            n2(title_h * 0.5),
            n2(title_h * 0.05),
            esc(&opts.title)
        );
        if !opts.subtitle.is_empty() {
            let _ = writeln!(
                s,
                r##"<text x="{}" y="{}" text-anchor="middle" font-size="{}" fill="#555" font-style="italic">{}</text>"##,
                n2(pw * 0.5),
                n2(margin + title_h * 0.9),
                n2(title_h * 0.2),
                esc(&opts.subtitle)
            );
        }
    }
    let _ = write!(
        s,
        r##"<image x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none" href="data:image/png;base64,"##,
        n2(frame.x),
        n2(frame.y),
        n2(mw),
        n2(mh),
    );
    out.write_all(s.as_bytes())?;
    s.clear();
    write_base64(&png, &mut out)?;
    drop(png);
    let _ = writeln!(s, r##""/>"##);

    let _ = writeln!(
        s,
        r##"<g id="overlays" clip-path="url(#map)" fill="none" stroke-linejoin="round" stroke-linecap="round">"##
    );
    let lw = pw.min(ph) / 1500.0;
    if opts.graticule_deg > 0.0 {
        let _ = writeln!(
            s,
            r##"<path id="graticule" stroke="#ffffff" stroke-opacity="0.45" stroke-width="{}" d="{}"/>"##,
            n2(lw * 0.8),
            path_d(frame.project(&graticule(opts.graticule_deg)))
        );
    }
    if let Some(step) = opts.contour_step {
        let lines: Vec<Polyline> = features::contours(world, step, true, &opts.line_style)
            .into_iter()
            .flat_map(|(_, l)| l)
            .collect();
        let _ = writeln!(
            s,
            r##"<path id="contours" stroke="#3b2f2f" stroke-opacity="0.35" stroke-width="{}" d="{}"/>"##,
            n2(lw * 0.6),
            path_d(frame.project(&lines))
        );
    }
    for o in &opts.overlays {
        if o.lines.is_empty() {
            continue;
        }
        let id: String =
            o.id.chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect();
        let dash = if o.dash.is_empty() {
            String::new()
        } else {
            let d: Vec<String> = o.dash.iter().map(|x| n2(x * lw)).collect();
            format!(r#" stroke-dasharray="{}""#, d.join(" "))
        };
        let _ = writeln!(
            s,
            r##"<path id="{id}" stroke="{}" stroke-opacity="{}" stroke-width="{}"{dash} d="{}"/>"##,
            esc(&o.stroke),
            n2(o.opacity.clamp(0.0, 1.0)),
            n2(lw * o.width.max(0.0)),
            path_d(frame.project(&o.lines))
        );
    }
    if opts.lakes {
        let lines = features::lakes(world, &opts.line_style);
        if !lines.is_empty() {
            let _ = writeln!(
                s,
                r##"<path id="lakes" stroke="#2c5d8a" stroke-width="{}" d="{}"/>"##,
                n2(lw),
                path_d(frame.project(&lines))
            );
        }
    }
    if opts.rivers {
        let rivers = features::rivers(world, opts.river_min_order, &opts.line_style);
        let mut by_order: Vec<(u8, Vec<Polyline>)> = Vec::new();
        for (o, l) in rivers {
            match by_order.iter_mut().find(|(k, _)| *k == o) {
                Some((_, v)) => v.push(l),
                None => by_order.push((o, vec![l])),
            }
        }
        by_order.sort_by_key(|(o, _)| *o);
        for (o, lines) in by_order {
            let _ = writeln!(
                s,
                r##"<path class="river" data-order="{o}" stroke="#2c5d8a" stroke-width="{}" d="{}"/>"##,
                n2(lw * (0.4 + 0.25 * f64::from(o))),
                path_d(frame.project(&lines))
            );
        }
    }
    if opts.coastlines {
        let _ = writeln!(
            s,
            r##"<path id="coastlines" stroke="#1d3557" stroke-width="{}" d="{}"/>"##,
            n2(lw * 1.2),
            path_d(frame.project(&features::coastlines(world, &opts.line_style)))
        );
    }
    let _ = writeln!(s, "</g>");
    progress(0.85);

    // Map frame.
    match projection {
        Projection::Orthographic { .. } | Projection::AzimuthalEquidistant { .. }
            if crop.is_none() =>
        {
            let _ = writeln!(
                s,
                r##"<circle cx="{}" cy="{}" r="{}" fill="none" stroke="#2b2b2b" stroke-width="{}"/>"##,
                n2(frame.x + mw * 0.5),
                n2(frame.y + mh * 0.5),
                n2(mw.min(mh) * 0.5),
                n2(lw * 1.5)
            );
        }
        Projection::Robinson | Projection::Mollweide if crop.is_none() => {
            let edge = [-179.999_999, 179.999_999].map(|lon| Polyline {
                points: (0..=180).map(|i| [-90.0 + f64::from(i), lon]).collect(),
                closed: false,
            });
            let _ = writeln!(
                s,
                r##"<path fill="none" stroke="#2b2b2b" stroke-width="{}" d="{}"/>"##,
                n2(lw * 1.5),
                path_d(frame.project(&edge))
            );
        }
        _ => {
            let _ = writeln!(
                s,
                r##"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="#2b2b2b" stroke-width="{}"/>"##,
                n2(frame.x),
                n2(frame.y),
                n2(mw),
                n2(mh),
                n2(lw * 1.5)
            );
        }
    }

    // Labels.
    let labels = poster_labels(world, opts);
    if !labels.is_empty() {
        let _ = writeln!(
            s,
            r##"<g id="labels" text-anchor="middle" paint-order="stroke" stroke="#f4efe3" stroke-linejoin="round">"##
        );
        let base = pw.min(ph) / 90.0;
        for l in &labels {
            let Some([x, y]) = frame.to_xy(l.lat, l.lon) else {
                continue;
            };
            let (size, style, fill, spacing) = match l.kind.as_str() {
                "continent" => (base * 2.0, "normal", "#2b2b2b", base * 0.4),
                "ocean" => (base * 1.8, "italic", "#1d3557", base * 0.5),
                "sea" | "lake" | "river" => (base * 1.0, "italic", "#1d3557", base * 0.1),
                "mountain" => (base * 1.0, "normal", "#4a3b2a", base * 0.2),
                "settlement" => (base * 0.9, "normal", "#111111", 0.0),
                _ => (base * 1.1, "normal", "#2b2b2b", 0.0),
            };
            let _ = writeln!(
                s,
                r##"<text x="{}" y="{}" font-size="{}" font-style="{style}" fill="{fill}" stroke-width="{}" letter-spacing="{}" data-kind="{}">{}</text>"##,
                n2(x),
                n2(y),
                n2(size),
                n2(size * 0.2),
                n2(spacing),
                esc(&l.kind),
                esc(&l.text)
            );
            if l.kind == "settlement" {
                let _ = writeln!(
                    s,
                    r##"<circle cx="{}" cy="{}" r="{}" fill="#111111" stroke-width="{}"/>"##,
                    n2(x),
                    n2(y + size * 0.4),
                    n2(size * 0.18),
                    n2(size * 0.08)
                );
            }
        }
        let _ = writeln!(s, "</g>");
    }

    // Footer: legend (left) and scale bar (right).
    let fy = ph - margin - foot_h * 0.75;
    if opts.legend
        && let Some((title, stops)) = legend_stops(layer)
    {
        let (lx, lwid, lh) = (margin, (pw - 2.0 * margin) * 0.4, foot_h * 0.25);
        let (v0, v1) = (stops[0].0, stops[stops.len() - 1].0);
        let _ = writeln!(
            s,
            r##"<g id="legend" font-size="{}" fill="#2b2b2b">"##,
            n2(foot_h * 0.18)
        );
        let _ = writeln!(s, r##"<defs><linearGradient id="legend-ramp">"##);
        let stepped = matches!(layer, Layer::ElevationSteps(_));
        for (i, (v, c)) in stops.iter().enumerate() {
            let off = (v - v0) / (v1 - v0);
            if stepped && i > 0 {
                let _ = writeln!(
                    s,
                    r##"<stop offset="{off}" stop-color="{}"/>"##,
                    hex(stops[i - 1].1)
                );
            }
            let _ = writeln!(s, r##"<stop offset="{off}" stop-color="{}"/>"##, hex(*c));
        }
        let _ = writeln!(s, "</linearGradient></defs>");
        let _ = writeln!(
            s,
            r##"<text x="{}" y="{}">{}</text>"##,
            n2(lx),
            n2(fy - lh * 0.3),
            esc(title)
        );
        let _ = writeln!(
            s,
            r##"<rect x="{}" y="{}" width="{}" height="{}" fill="url(#legend-ramp)" stroke="#2b2b2b" stroke-width="{}"/>"##,
            n2(lx),
            n2(fy),
            n2(lwid),
            n2(lh),
            n2(lw)
        );
        // Round tick values (1, 2 or 5 × 10ⁿ), about five across the bar.
        let tick = nice_length(f64::from(v1 - v0) / 4.0).max(1e-6);
        let mut k = (f64::from(v0) / tick).ceil();
        while k * tick <= f64::from(v1) + 1e-9 {
            let v = k * tick;
            k += 1.0;
            let x = lx + lwid * (v - f64::from(v0)) / f64::from(v1 - v0);
            let _ = writeln!(
                s,
                r##"<text x="{}" y="{}" text-anchor="middle">{}</text>"##,
                n2(x),
                n2(fy + lh + foot_h * 0.22),
                v.round()
            );
        }
        let _ = writeln!(s, "</g>");
    }
    if opts.scale_bar {
        // Scale at the map centre along x.
        let [x0, y0, x1, y1] = crop_r;
        let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        let dx = (x1 - x0) / mw;
        if let (Some(a), Some(b)) = (
            projection.inverse_vec(cx - dx, cy),
            projection.inverse_vec(cx + dx, cy),
        ) {
            let km_per_unit = math::angle(a, b) * world.radius_km() * 0.5;
            let km = nice_length(0.2 * mw * km_per_unit);
            if km > 0.0 {
                let len = km / km_per_unit;
                let (sx, sy) = (pw - margin - len, fy);
                let bh2 = foot_h * 0.12;
                let _ = writeln!(
                    s,
                    r##"<g id="scale-bar" font-size="{}" fill="#2b2b2b">"##,
                    n2(foot_h * 0.18)
                );
                for k in 0..4 {
                    let _ = writeln!(
                        s,
                        r##"<rect x="{}" y="{}" width="{}" height="{}" fill="{}" stroke="#2b2b2b" stroke-width="{}"/>"##,
                        n2(sx + len * f64::from(k) / 4.0),
                        n2(sy),
                        n2(len / 4.0),
                        n2(bh2),
                        if k % 2 == 0 { "#2b2b2b" } else { "#f4efe3" },
                        n2(lw)
                    );
                }
                let _ = writeln!(
                    s,
                    r##"<text x="{}" y="{}" text-anchor="start">0</text>"##,
                    n2(sx),
                    n2(sy + bh2 + foot_h * 0.22)
                );
                let _ = writeln!(
                    s,
                    r##"<text x="{}" y="{}" text-anchor="end">{} km</text>"##,
                    n2(sx + len),
                    n2(sy + bh2 + foot_h * 0.22),
                    km
                );
                let _ = writeln!(
                    s,
                    r##"<text x="{}" y="{}" text-anchor="end" font-size="{}" fill="#555">scale at map centre</text>"##,
                    n2(sx + len),
                    n2(sy - bh2 * 0.6),
                    n2(foot_h * 0.13)
                );
                let _ = writeln!(s, "</g>");
            }
        }
    }
    s.push_str("</svg>\n");
    out.write_all(s.as_bytes())?;
    out.flush()?;
    progress(1.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streamed_base64_matches_whole_encoding() {
        for n in [
            0,
            1,
            2,
            3,
            4,
            3 * 16 * 1024 - 1,
            3 * 16 * 1024,
            3 * 16 * 1024 + 2,
            200_001,
        ] {
            let data: Vec<u8> = (0..n).map(|i| (i * 7 + i / 255) as u8).collect();
            let mut out = Vec::new();
            write_base64(&data, &mut out).unwrap();
            assert_eq!(out, base64(&data).into_bytes(), "length {n}");
        }
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
    }
}
