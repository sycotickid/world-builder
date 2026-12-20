//! The printable history book (SPEC §8): a PDF of the chronicle grouped by region /
//! civilization, with era maps.
//!
//! Layout: title page with a world map, contents, the historian's foreword and the
//! geological backdrop, the ages of the world (one world map per era: the paleo-coastline
//! at that era's sea level, ice, past population density as a heat map, settlements, ruins,
//! routes and migrations), one part per civilization (or land) with a chapter per region
//! and an era map per era section, the great migrations, and an index of places with page
//! numbers. Maps are rendered with `worldcore::render` (the same pixels as the map tiles)
//! and the overlays are vector graphics; text uses the bundled Noto Sans (OFL). The bytes
//! are a pure function of the world, the chronicle and the edits.

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;

use worldcore::math;
use worldcore::population::chronicle::{Chronicle, ChronicleEdits, Span};
use worldcore::population::{People, RouteKind, SettlementTier};
use worldcore::render::{Layer, Sampler};
use worldcore::world::World;

use crate::pdf::{A4, Color, Font, FontId, PdfDoc};

const MARGIN: f32 = 56.0;
const BODY: f32 = 10.5;
const INK: Color = [34, 30, 26];
const MUTED: Color = [110, 100, 90];
const ACCENT: Color = [120, 60, 30];

/// Pixels per point for map rasters (≈ 115 dpi).
const MAP_SCALE: f32 = 1.6;

struct Book<'a> {
    pdf: PdfDoc,
    world: &'a World,
    doc: &'a Chronicle,
    edits: &'a ChronicleEdits,
    page: usize,
    y: f32,
    /// (title, level, page) for the contents and outlines.
    toc: Vec<(String, u8, usize)>,
    /// Place key → pages mentioning it.
    index: BTreeMap<String, BTreeSet<usize>>,
    running: String,
}

fn width() -> f32 {
    A4.0 - 2.0 * MARGIN
}

impl<'a> Book<'a> {
    fn bottom(&self) -> f32 {
        A4.1 - MARGIN - 8.0
    }

    fn new_page(&mut self) {
        self.page = self.pdf.new_page();
        self.y = MARGIN;
        let n = self.page + 1;
        let running = self.running.clone();
        let p = self.pdf.page(self.page);
        if n > 1 {
            p.text_centered(
                A4.0 / 2.0,
                A4.1 - 30.0,
                FontId::Regular,
                8.5,
                MUTED,
                &n.to_string(),
            );
            if !running.is_empty() {
                p.text_centered(A4.0 / 2.0, 32.0, FontId::Italic, 8.0, MUTED, &running);
            }
        }
    }

    fn ensure(&mut self, h: f32) {
        if self.y + h > self.bottom() {
            self.new_page();
        }
    }

    fn plain(&self, t: &str) -> String {
        self.doc.plain(self.edits, t)
    }

    fn note_index(&mut self, t: &str) {
        for s in self.doc.resolve(self.edits, t) {
            if let Span::Ref { key, .. } = s
                && key.starts_with("s:")
            {
                self.index.entry(key).or_default().insert(self.page);
            }
        }
    }

    fn heading(&mut self, text: &str, size: f32, level: u8, new_page: bool) {
        if new_page {
            self.new_page();
        } else {
            self.ensure(size * 3.5);
            self.y += size * 0.6;
        }
        let f = Font::get(FontId::Bold);
        for line in f.wrap(text, size, width()) {
            self.y += f.ascent(size);
            let (page, y) = (self.page, self.y);
            self.pdf.page(page).text(
                MARGIN,
                y,
                FontId::Bold,
                size,
                if level == 0 { ACCENT } else { INK },
                &line,
            );
            self.y += size * 0.45;
        }
        self.y += size * 0.35;
        self.toc.push((text.to_string(), level, self.page));
        self.pdf.add_outline(text, self.page, level);
    }

    fn para_styled(&mut self, text: &str, font: FontId, size: f32, color: Color, indent: f32) {
        let f = Font::get(font);
        let lh = size * 1.38;
        let lines = f.wrap(text, size, width() - indent);
        for line in lines {
            self.ensure(lh);
            self.y += lh;
            let (page, y) = (self.page, self.y);
            self.pdf
                .page(page)
                .text(MARGIN + indent, y - lh * 0.25, font, size, color, &line);
        }
        self.y += size * 0.55;
    }

    fn para(&mut self, tokens: &str) {
        self.note_index(tokens);
        let t = self.plain(tokens);
        self.para_styled(&t, FontId::Regular, BODY, INK, 0.0);
    }

    fn note(&mut self, key: &str) {
        if let Some(n) = self.edits.note(key) {
            let n = format!("Note: {n}");
            self.para_styled(&n, FontId::Italic, 9.5, ACCENT, 12.0);
        }
    }

    fn bullet(&mut self, lead: &str, text: &str) {
        let f = Font::get(FontId::Regular);
        let size = 9.5;
        let lh = size * 1.35;
        let lw = Font::get(FontId::Bold).text_width(lead, size) + 6.0;
        let lines = f.wrap(text, size, width() - 12.0 - lw);
        for (i, line) in lines.iter().enumerate() {
            self.ensure(lh);
            self.y += lh;
            let (page, y) = (self.page, self.y - lh * 0.25);
            let p = self.pdf.page(page);
            if i == 0 {
                p.text(MARGIN + 4.0, y, FontId::Regular, size, MUTED, "•");
                p.text(MARGIN + 12.0, y, FontId::Bold, size, INK, lead);
            }
            p.text(MARGIN + 12.0 + lw, y, FontId::Regular, size, INK, line);
        }
        self.y += 1.5;
    }

    fn event_bullet(&mut self, key: &str) {
        let Some(ev) = self.doc.events.iter().find(|e| e.key == key) else {
            return;
        };
        self.note_index(&ev.text);
        let mut text = self.doc.event_line(self.edits, ev);
        if let Some(n) = self.edits.note(key) {
            text.push_str(&format!(" — Note: {n}"));
        }
        self.bullet(&kyr(ev.kyr_bp), &text);
    }

    /// A map block: raster + vector overlays + caption.
    fn map(&mut self, bbox: [f32; 4], kyr: f32, w_pt: f32, caption: &str, labels: usize) {
        let (bbox, h_pt) = fit_box(bbox, w_pt);
        self.ensure(h_pt + 26.0);
        let x = MARGIN + (width() - w_pt) / 2.0;
        let y = self.y + 4.0;
        let (wp, hp) = ((w_pt * MAP_SCALE) as u32, (h_pt * MAP_SCALE) as u32);
        let rgb = render_map(self.world, bbox, wp, hp, kyr);
        let img = self.pdf.add_image_rgb(wp, hp, &rgb);
        let page = self.page;
        let proj = Proj {
            bbox,
            x,
            y,
            w: w_pt,
            h: h_pt,
        };
        {
            let p = self.pdf.page(page);
            p.image(img, x, y, w_pt, h_pt);
            p.clip_rect(x, y, w_pt, h_pt);
        }
        if let Some(people) = &self.world.people {
            self.overlays(people, &proj, kyr, labels);
        }
        let p = self.pdf.page(page);
        p.restore();
        p.rect_stroke(x, y, w_pt, h_pt, MUTED, 0.5);
        self.y = y + h_pt + 4.0;
        let cap = caption.to_string();
        self.para_styled(&cap, FontId::Italic, 8.5, MUTED, 0.0);
    }

    fn overlays(&mut self, p: &People, proj: &Proj, kyr: f32, labels: usize) {
        let page = self.page;
        // Routes active at the time.
        for r in &p.routes {
            if r.kind == RouteKind::Track
                || r.active_from_kyr_bp < kyr - 1e-4
                || r.active_to_kyr_bp.unwrap_or(0.0) > kyr + 1e-4
            {
                continue;
            }
            let (color, w, dash) = match r.kind {
                RouteKind::SeaLane => ([40, 90, 150], 0.5, Some((2.0, 1.5))),
                RouteKind::TradeRoute => ([130, 70, 30], 0.9, None),
                _ => ([150, 100, 60], 0.5, None),
            };
            for run in proj.runs(r.path.iter().map(|q| [q[0], q[1]])) {
                self.pdf.page(page).polyline(&run, color, w, dash);
            }
        }
        // Migrations under way or completed by then.
        for m in &self.doc.migrations {
            if m.start_kyr_bp < kyr - 1e-4 {
                continue;
            }
            let pts: Vec<[f32; 2]> = m
                .path
                .iter()
                .filter(|q| q[2] >= kyr - 1e-4)
                .map(|q| [q[0], q[1]])
                .collect();
            for run in proj.runs(pts.into_iter()) {
                self.pdf
                    .page(page)
                    .polyline(&run, [180, 30, 40], 1.0, Some((3.0, 2.0)));
            }
        }
        // Settlements and ruins at the time.
        let mut named: Vec<(f32, [f32; 2], String)> = Vec::new();
        for s in &p.settlements {
            if s.founded_kyr_bp < kyr - 1e-4 {
                continue;
            }
            let alive = s.occupied.iter().any(|sp| sp[0] >= kyr && sp[1] <= kyr);
            let Some(xy) = proj.at(s.lat, s.lon) else {
                continue;
            };
            let pg = self.pdf.page(page);
            if !alive {
                if s.tier != SettlementTier::Village {
                    pg.circle(xy[0], xy[1], 1.4, None, Some(([90, 80, 70], 0.5)));
                }
                continue;
            }
            let size = size_at(p, s, kyr);
            // Regional maps label the largest places whatever their size.
            let regional = proj.bbox[3] - proj.bbox[1] < 300.0;
            let (r, show) = if size >= 20_000.0 {
                (2.2, true)
            } else if size >= 2_000.0 {
                (1.5, true)
            } else {
                (0.9, regional)
            };
            pg.circle(
                xy[0],
                xy[1],
                r,
                Some([30, 25, 20]),
                Some(([255, 255, 255], 0.4)),
            );
            if show {
                let key = format!("s:{}", s.id);
                let era = self
                    .doc
                    .eras
                    .iter()
                    .position(|e| kyr <= e.start_kyr_bp + 1e-4 && kyr >= e.end_kyr_bp - 1e-4);
                let name = match era {
                    Some(e) => self.doc.name_in_era(self.edits, &key, e).to_string(),
                    None => self.doc.name_of(self.edits, &key).to_string(),
                };
                named.push((size, xy, name));
            }
        }
        named.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.2.cmp(&b.2)));
        let mut boxes: Vec<[f32; 4]> = Vec::new();
        let f = Font::get(FontId::Bold);
        for (_, xy, name) in named.into_iter() {
            if boxes.len() >= labels {
                break;
            }
            let w = f.text_width(&name, 6.5);
            let b = [xy[0] + 3.0, xy[1] - 6.0, xy[0] + 3.0 + w, xy[1] + 1.5];
            if b[2] > proj.x + proj.w
                || boxes
                    .iter()
                    .any(|o| b[0] < o[2] && b[2] > o[0] && b[1] < o[3] && b[3] > o[1])
            {
                continue;
            }
            boxes.push(b);
            let pg = self.pdf.page(page);
            pg.rect_fill(b[0] - 0.8, b[1] - 0.3, w + 1.6, 8.0, [255, 252, 244]);
            pg.text(b[0], xy[1], FontId::Bold, 6.5, INK, &name);
        }
    }
}

/// Expands a lat/lon box to a printable shape (true proportions at its mid-latitude, at
/// least 24° of longitude) and returns it with the map height for `w_pt`.
fn fit_box(b: [f32; 4], w_pt: f32) -> ([f32; 4], f32) {
    let mut b = b;
    let full = b[3] - b[1] >= 300.0;
    if full {
        let h = (w_pt * (b[2] - b[0]) / (b[3] - b[1])).clamp(90.0, 330.0);
        return (b, h);
    }
    let pad_lon = ((24.0 - (b[3] - b[1])) / 2.0).max(0.0);
    b[1] -= pad_lon;
    b[3] += pad_lon;
    let mid = ((b[0] + b[2]) / 2.0).clamp(-70.0, 70.0);
    let k = worldcore::math::cosf(mid.to_radians()).max(0.2);
    // Height/width ratio on paper = Δlat / (Δlon · cos φ), kept within 0.45–0.8.
    let ratio = (b[2] - b[0]) / ((b[3] - b[1]) * k);
    let target = ratio.clamp(0.45, 0.8);
    if ratio < target {
        let dlat = target * (b[3] - b[1]) * k;
        let c = (b[0] + b[2]) / 2.0;
        b[0] = c - dlat / 2.0;
        b[2] = c + dlat / 2.0;
    } else if ratio > target {
        let dlon = (b[2] - b[0]) / (target * k);
        let c = (b[1] + b[3]) / 2.0;
        b[1] = c - dlon / 2.0;
        b[3] = c + dlon / 2.0;
    }
    if b[2] > 89.0 {
        let d = b[2] - 89.0;
        b[2] -= d;
        b[0] -= d;
    }
    if b[0] < -89.0 {
        let d = -89.0 - b[0];
        b[0] += d;
        b[2] += d;
    }
    (b, w_pt * target)
}

fn size_at(p: &People, s: &worldcore::population::Settlement, kyr: f32) -> f32 {
    p.snapshot_kyr
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - kyr).abs().total_cmp(&(b.1 - kyr).abs()))
        .and_then(|(i, _)| s.size_history.get(i).copied())
        .unwrap_or(s.population)
}

/// Equirectangular projection of a lat/lon box onto a page rectangle.
struct Proj {
    bbox: [f32; 4],
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Proj {
    fn lon_in(&self, lon: f32) -> f32 {
        let mut l = lon;
        // Far-off or non-finite values are returned as they are: stepping them by 360°
        // would never reach the box.
        let near_box = (l - self.bbox[1]).abs() < 1.0e6;
        if !near_box {
            return l;
        }
        while l < self.bbox[1] - 1e-3 {
            l += 360.0;
        }
        while l > self.bbox[1] + 360.0 {
            l -= 360.0;
        }
        l
    }

    fn xy(&self, lat: f32, lon: f32) -> [f32; 2] {
        let l = self.lon_in(lon);
        [
            self.x + (l - self.bbox[1]) / (self.bbox[3] - self.bbox[1]) * self.w,
            self.y + (self.bbox[2] - lat) / (self.bbox[2] - self.bbox[0]) * self.h,
        ]
    }

    fn at(&self, lat: f32, lon: f32) -> Option<[f32; 2]> {
        let p = self.xy(lat, lon);
        (p[0] >= self.x && p[0] <= self.x + self.w && p[1] >= self.y && p[1] <= self.y + self.h)
            .then_some(p)
    }

    /// Polyline runs, split where consecutive points jump across the map (wrap).
    fn runs(&self, pts: impl Iterator<Item = [f32; 2]>) -> Vec<Vec<[f32; 2]>> {
        let mut out: Vec<Vec<[f32; 2]>> = vec![Vec::new()];
        let mut prev: Option<[f32; 2]> = None;
        for q in pts {
            let p = self.xy(q[0], q[1]);
            if let Some(pp) = prev
                && (p[0] - pp[0]).abs() > self.w * 0.5
            {
                out.push(Vec::new());
            }
            out.last_mut().expect("non-empty").push(p);
            prev = Some(p);
        }
        out.retain(|r| r.len() >= 2);
        out
    }
}

fn blend(base: [u8; 3], over: [u8; 4]) -> [u8; 3] {
    let a = f32::from(over[3]) / 255.0;
    [0, 1, 2].map(|i| (f32::from(base[i]) * (1.0 - a) + f32::from(over[i]) * a).round() as u8)
}

/// RGB raster of a lat/lon box at time `kyr`: the satellite view (elevation tint before
/// the biome stage), the paleogeography of that time and its population heat map.
pub fn render_map(world: &World, bbox: [f32; 4], w: u32, h: u32, kyr: f32) -> Vec<u8> {
    let base = if world.life.is_some() {
        Layer::Satellite
    } else {
        Layer::Elevation
    };
    let dec = (kyr * 100.0).round().max(0.0) as u32;
    // One sampler per band of rows (its location hint is reused); the heat-map scale is
    // computed once, from the cells inside the map.
    const BAND: u32 = 32;
    let scale = world
        .people
        .as_ref()
        .map(|pe| worldcore::render::HeatScale::of_area(world, pe, dec, bbox));
    let bands: Vec<Vec<u8>> = (0..h.div_ceil(BAND))
        .into_par_iter()
        .map(|band| {
            let mut s = Sampler::new(world);
            if let Some(r) = &scale {
                s.set_heat_scale(dec, r.clone());
            }
            let mut out = Vec::with_capacity((w * BAND * 3) as usize);
            for j in band * BAND..((band + 1) * BAND).min(h) {
                let lat = f64::from(bbox[2])
                    - (f64::from(j) + 0.5) / f64::from(h) * f64::from(bbox[2] - bbox[0]);
                for i in 0..w {
                    let lon = f64::from(bbox[1])
                        + (f64::from(i) + 0.5) / f64::from(w) * f64::from(bbox[3] - bbox[1]);
                    let p = math::from_lat_lon(lat, lon);
                    let b = s.pixel(base, p);
                    let mut c = [b[0], b[1], b[2]];
                    if dec > 0 {
                        c = blend(c, s.pixel(Layer::Paleo(dec), p));
                    }
                    c = blend(c, s.pixel(Layer::PopulationAt(dec), p));
                    out.extend_from_slice(&c);
                }
            }
            out
        })
        .collect();
    bands.concat()
}

fn kyr(t: f32) -> String {
    worldcore::population::chronicle::markdown::kyr(t)
}

const WORLD_BOX: [f32; 4] = [-62.0, -180.0, 82.0, 180.0];

/// Renders the history book. `progress` receives 0–1.
pub fn render(
    world: &World,
    doc: &Chronicle,
    edits: &ChronicleEdits,
    progress: &(dyn Fn(f64) + Sync),
) -> Vec<u8> {
    let mut pdf = PdfDoc::new(A4.0, A4.1);
    pdf.set_info(
        &doc.title,
        &doc.plain(edits, &doc.historian),
        "A history generated by Terracana World Builder",
    );
    let mut b = Book {
        pdf,
        world,
        doc,
        edits,
        page: 0,
        y: MARGIN,
        toc: Vec::new(),
        index: BTreeMap::new(),
        running: String::new(),
    };
    let chapters: usize = doc.parts.iter().map(|p| p.chapters.len()).sum();
    let total = (2 + doc.eras.len() + chapters).max(1) as f64;
    let mut done = 0.0;
    let mut tick = |b: &Book| {
        let _ = b;
        done += 1.0;
        progress((done / total).min(0.99));
    };

    // Title page.
    b.new_page();
    b.y = 150.0;
    let title = doc.title.clone();
    let f = Font::get(FontId::Bold);
    for line in f.wrap(&title, 30.0, width()) {
        let y = b.y;
        b.pdf
            .page(0)
            .text_centered(A4.0 / 2.0, y, FontId::Bold, 30.0, ACCENT, &line);
        b.y += 38.0;
    }
    let by = format!("as set down by {}", b.plain(&doc.historian));
    for line in Font::get(FontId::Italic).wrap(&by, 13.0, width()) {
        let y = b.y;
        b.pdf
            .page(0)
            .text_centered(A4.0 / 2.0, y, FontId::Italic, 13.0, INK, &line);
        b.y += 18.0;
    }
    b.y += 20.0;
    b.map(WORLD_BOX, 0.0, width(), "The world in our own day.", 12);
    let facts = format!(
        "{} years of history · {} people today · {} ages",
        crate_grouped(((doc.start_kyr_bp * 1000.0).round() as u64 / 100) * 100),
        crate_grouped(doc.population.round().max(0.0) as u64),
        doc.eras.len()
    );
    let y = b.y + 14.0;
    b.pdf
        .page(0)
        .text_centered(A4.0 / 2.0, y, FontId::Regular, 10.0, MUTED, &facts);
    b.pdf.page(0).text_centered(
        A4.0 / 2.0,
        A4.1 - 50.0,
        FontId::Regular,
        8.0,
        MUTED,
        &format!(
            "Generated by Terracana World Builder · seed {}",
            world.config.seed
        ),
    );
    tick(&b);

    // Contents placeholder (filled at the end).
    b.new_page();
    let contents_page = b.page;
    b.pdf.add_outline("Contents", contents_page, 0);

    // Foreword and backdrop.
    b.running = doc.title.clone();
    b.heading("Foreword", 18.0, 0, true);
    for p in &doc.preface {
        b.para(p);
    }
    b.note("preface");
    if !doc.backdrop.paragraphs.is_empty() {
        b.heading("The Making of the World", 18.0, 0, false);
        // The opening, the story told by groups, then the present face of the world.
        let (first, rest) = doc.backdrop.paragraphs.split_at(1);
        for p in first {
            b.para_styled(p, FontId::Regular, BODY, INK, 0.0);
        }
        for g in &doc.backdrop.groups {
            b.ensure(60.0);
            b.para_styled(&g.title, FontId::Bold, 11.0, INK, 0.0);
            b.para_styled(&g.text, FontId::Regular, BODY, INK, 0.0);
            for k in &g.events {
                b.note(k);
            }
        }
        for p in rest {
            b.para_styled(p, FontId::Regular, BODY, INK, 0.0);
        }
        b.note("backdrop");
    }
    tick(&b);

    // The ages.
    if !doc.eras.is_empty() {
        b.heading("The Ages of the World", 20.0, 0, true);
    }
    for e in &doc.eras {
        let name = doc.name_of(edits, &e.key).to_string();
        b.running = name.clone();
        b.heading(
            &format!("{name} ({} – {})", kyr(e.start_kyr_bp), kyr(e.end_kyr_bp)),
            14.0,
            1,
            b.y > 120.0,
        );
        let ice = if e.ice_km2 > 1e5 {
            format!(
                ", ice over {} km²",
                crate_grouped((e.ice_km2 / 1e4).round() as u64 * 10_000)
            )
        } else {
            String::new()
        };
        let caption = format!(
            "The world at the close of {name} ({}): sea level {:+.0} m{ice}. Shading: dry land of that age (pale) and people per km² (yellow → red); dots: towns and cities; rings: ruins; red dashes: migrations.",
            kyr(e.snapshot_kyr_bp),
            e.sea_level_m
        );
        let caption = worldcore::population::chronicle::edits::lower_inner_the(&caption);
        b.map(WORLD_BOX, e.snapshot_kyr_bp, width(), &caption, 10);
        for p in &e.paragraphs {
            b.para(p);
        }
        b.note(&e.key);
        for p in &e.summary {
            b.para(p);
        }
        if !e.notable.is_empty() {
            b.ensure(30.0);
            b.para_styled("Notable events", FontId::Bold, 10.0, INK, 0.0);
            for k in &e.notable {
                b.event_bullet(k);
            }
        }
        tick(&b);
    }

    // Parts and chapters.
    for (part, chapters) in doc.merged_parts(edits) {
        let t = b.plain(&part.title);
        b.running = t.clone();
        b.heading(&t, 20.0, 0, true);
        if part.key.starts_with("c:")
            && let Some(d) = edits.note(&part.key)
        {
            // A civilization's description, quoted by the historian.
            let q = format!("Of them it is written: “{}”", d.replace('\n', " "));
            b.para_styled(&q, FontId::Italic, BODY, ACCENT, 12.0);
        }
        for p in &part.intro {
            b.para(p);
        }
        if !part.key.starts_with("c:") {
            b.note(&part.key);
        }
        for ch in chapters {
            let t = b.plain(&ch.title);
            b.running = t.clone();
            b.heading(&t, 15.0, 1, true);
            b.map(ch.bbox, 0.0, width(), &format!("{t} in our own day."), 14);
            for p in &ch.intro {
                b.para(p);
            }
            b.note(&ch.key);
            for s in &ch.sections {
                let ek = format!("era:{}", s.era);
                let en = doc.name_of(edits, &ek).to_string();
                b.ensure(fit_box(ch.bbox, width() * 0.62).1 + 60.0);
                b.heading(&en, 12.0, 2, false);
                let snap = doc
                    .eras
                    .get(s.era as usize)
                    .map_or(0.0, |e| e.snapshot_kyr_bp);
                b.map(
                    ch.bbox,
                    snap,
                    width() * 0.62,
                    &worldcore::population::chronicle::edits::lower_inner_the(&format!(
                        "{t} at the close of {en} ({}).",
                        kyr(snap)
                    )),
                    8,
                );
                for p in s.paragraphs.iter().chain(&s.summary) {
                    b.para(p);
                }
                for k in &s.notable {
                    b.event_bullet(k);
                }
            }
            tick(&b);
        }
    }

    // Migrations.
    if !doc.migrations.is_empty() {
        b.running = "The Great Migrations".into();
        b.heading("The Great Migrations", 18.0, 0, true);
        b.map(
            WORLD_BOX,
            0.0,
            width(),
            "Paths of the great migrations (red dashes).",
            6,
        );
        for m in &doc.migrations {
            let name = doc.name_of(edits, &m.key).to_string();
            let mut text = format!(
                "{:.0} km, {} – {}{}.",
                m.distance_km,
                kyr(m.start_kyr_bp),
                kyr(m.end_kyr_bp),
                if m.sea_crossing {
                    ", across the sea"
                } else {
                    ""
                }
            );
            if let Some(n) = edits.note(&m.key) {
                text.push_str(&format!(" Note: {n}"));
            }
            b.bullet(&name, &text);
        }
    }

    // Appendix: the full annals, per civilization.
    let annals = worldcore::population::chronicle::annals::appendix(doc, edits);
    if !annals.is_empty() {
        b.running = "The Annals".into();
        b.heading("Appendix: The Annals", 18.0, 0, true);
        b.para_styled(
            "Every event the historian recorded, age by age, for those who would read the years one by one.",
            FontId::Italic,
            BODY,
            MUTED,
            0.0,
        );
        for (title, runs) in &annals {
            b.running = title.clone();
            b.heading(title, 14.0, 1, b.y > 160.0);
            for (era, keys) in runs {
                let en = doc.name_of(edits, &format!("era:{era}")).to_string();
                b.ensure(40.0);
                b.para_styled(&en, FontId::Bold, 10.0, INK, 0.0);
                for k in keys {
                    b.event_bullet(k);
                }
            }
        }
        tick(&b);
    }

    // Index of places.
    if !doc.places.is_empty() {
        b.running = "Index of Places".into();
        b.heading("Index of Places", 18.0, 0, true);
        let mut rows: Vec<(String, String)> = doc
            .places
            .iter()
            .map(|p| {
                let name = doc.name_of(edits, &p.key).to_string();
                let pages: Vec<String> = b
                    .index
                    .get(&p.key)
                    .map(|s| s.iter().map(|x| (x + 1).to_string()).collect())
                    .unwrap_or_default();
                let mut desc = format!("{}, founded {}", p.kind, kyr(p.founded_kyr_bp));
                if let Some(a) = p.abandoned_kyr_bp {
                    desc.push_str(&format!(", abandoned {}", kyr(a)));
                }
                if !pages.is_empty() {
                    desc.push_str(&format!(" — p. {}", pages.join(", ")));
                }
                (name, desc)
            })
            .collect();
        rows.sort_by(|a, b| {
            a.0.to_lowercase()
                .cmp(&b.0.to_lowercase())
                .then(a.1.cmp(&b.1))
        });
        for (name, desc) in rows {
            b.bullet(&name, &desc);
        }
    }

    // Contents.
    let toc = b.toc.clone();
    let mut y = MARGIN + 24.0;
    b.pdf
        .page(contents_page)
        .text(MARGIN, y, FontId::Bold, 20.0, ACCENT, "Contents");
    y += 22.0;
    for (title, level, page) in toc.iter().filter(|t| t.1 <= 1) {
        if y > A4.1 - MARGIN {
            break; // very long contents: the outline (bookmarks) has every entry
        }
        let indent = f32::from(*level) * 14.0;
        let size = if *level == 0 { 10.5 } else { 9.5 };
        let font = if *level == 0 {
            FontId::Bold
        } else {
            FontId::Regular
        };
        let mut t = title.clone();
        let maxw = width() - indent - 40.0;
        while Font::get(font).text_width(&t, size) > maxw && t.chars().count() > 4 {
            t.pop();
        }
        let pg = b.pdf.page(contents_page);
        pg.text(MARGIN + indent, y, font, size, INK, &t);
        pg.text_right(A4.0 - MARGIN, y, font, size, INK, &(page + 1).to_string());
        pg.link_to_page(MARGIN, y - size, width(), size + 3.0, *page);
        y += size * 1.55;
    }
    progress(1.0);
    b.pdf.finish()
}

fn crate_grouped(n: u64) -> String {
    worldcore::population::chronicle::prose::grouped(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_wraps_longitudes() {
        let p = Proj {
            bbox: [0.0, 170.0, 10.0, 200.0],
            x: 0.0,
            y: 0.0,
            w: 300.0,
            h: 100.0,
        };
        let a = p.at(5.0, -170.0).unwrap(); // = 190°E
        assert!((a[0] - 200.0).abs() < 1e-3 && (a[1] - 50.0).abs() < 1e-3);
        assert!(p.lon_in(f32::NAN).is_nan());
        assert_eq!(p.lon_in(f32::INFINITY), f32::INFINITY);
        let unbounded = Proj {
            bbox: [0.0, f32::INFINITY, 10.0, f32::INFINITY],
            x: 0.0,
            y: 0.0,
            w: 300.0,
            h: 100.0,
        };
        assert_eq!(unbounded.lon_in(5.0), 5.0);
        assert!(p.at(5.0, 0.0).is_none());
    }
}
