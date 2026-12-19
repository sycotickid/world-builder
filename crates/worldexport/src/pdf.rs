//! Minimal, deterministic PDF 1.7 writer for the printable history book.
//!
//! Output bytes are a pure function of the calls made: no timestamps, no random IDs, no
//! hash-map iteration. Content streams, embedded fonts, the ToUnicode CMaps and image data
//! are Flate-compressed (`miniz_oxide`, fixed level 6); every other object (catalog, pages,
//! outlines, font dictionaries, annotations) is left uncompressed so tests can inspect it
//! ([`page_count_of`], [`outline_titles`]).
//!
//! # API
//!
//! ```text
//! pub enum FontId { Regular, Bold, Italic }
//! pub struct Font;   // parsed embedded Noto Sans (head/hhea/hmtx/maxp/cmap 4+12/OS2/post)
//! impl Font {
//!     pub fn get(id: FontId) -> &'static Font;
//!     pub fn units_per_em(&self) -> u16;
//!     pub fn text_width(&self, text: &str, size_pt: f32) -> f32;   // no kerning
//!     pub fn ascent(&self, size: f32) -> f32;      // positive, above baseline
//!     pub fn descent(&self, size: f32) -> f32;     // NEGATIVE, below baseline
//!     pub fn line_height(&self, size: f32) -> f32; // ascent - descent + line gap
//!     pub fn cap_height(&self, size: f32) -> f32;
//!     pub fn has_char(&self, c: char) -> bool;
//!     pub fn wrap(&self, text: &str, size: f32, max_width: f32) -> Vec<String>;
//! }
//! pub type Color = [u8; 3];
//! pub struct ImageId(pub usize);
//! pub struct Page;   // content builder, points, origin TOP-LEFT, y down
//! impl Page {
//!     pub fn width(&self) -> f32; pub fn height(&self) -> f32;
//!     pub fn text(&mut self, x, y_baseline, font: FontId, size, color: Color, s: &str);
//!     pub fn text_centered(&mut self, cx, y_baseline, font, size, color, s);
//!     pub fn text_right(&mut self, right_x, y_baseline, font, size, color, s);
//!     pub fn rect_fill(&mut self, x, y, w, h, color);
//!     pub fn rect_stroke(&mut self, x, y, w, h, color, width);
//!     pub fn polyline(&mut self, pts: &[[f32; 2]], color, width, dash: Option<(f32, f32)>);
//!     pub fn polygon_fill(&mut self, pts: &[[f32; 2]], color, opacity: f32);
//!     pub fn circle(&mut self, cx, cy, r, fill: Option<Color>, stroke: Option<(Color, f32)>);
//!     pub fn image(&mut self, img: ImageId, x, y, w, h);
//!     pub fn clip_rect(&mut self, x, y, w, h);   // `q … re W n`, pair with restore()
//!     pub fn restore(&mut self);                 // `Q` (ignored when nothing is open)
//!     pub fn link_to_page(&mut self, x, y, w, h, target_page: usize);
//! }
//! pub struct PdfDoc;
//! impl PdfDoc {
//!     pub fn new(width_pt: f32, height_pt: f32) -> Self;   // default page size
//!     pub fn set_info(&mut self, title: &str, author: &str, subject: &str);
//!     pub fn add_image_rgb(&mut self, width: u32, height: u32, rgb: &[u8]) -> ImageId;          // JPEG q85 4:2:0
//!     pub fn add_image_rgb_lossless(&mut self, width: u32, height: u32, rgb: &[u8]) -> ImageId; // Flate + PNG Sub predictor
//!     pub fn new_page(&mut self) -> usize;
//!     pub fn new_page_sized(&mut self, width_pt: f32, height_pt: f32) -> usize;
//!     pub fn page(&mut self, idx: usize) -> &mut Page;      // panics when out of range
//!     pub fn page_count(&self) -> usize;
//!     pub fn add_outline(&mut self, title: &str, page: usize, level: u8);
//!     pub fn finish(self) -> Vec<u8>;
//! }
//! pub fn page_count_of(pdf: &[u8]) -> usize;
//! pub fn outline_titles(pdf: &[u8]) -> Vec<String>;
//! pub const A4: (f32, f32);
//! ```
//!
//! Text is shown with Type0 / Identity-H fonts (glyph ids as hex strings), and each used
//! font carries a ToUnicode CMap so text is searchable. Characters missing from the font
//! are drawn (and measured) as `?`; control characters become spaces. Images whose sides
//! exceed 65535 px (JPEG limit) fall back to lossless encoding. Rotated text, kerning and
//! shaping are out of scope. Outline levels that skip a level (e.g. 0 → 2) are clamped to
//! one deeper than the previous item. Links and outlines pointing past the last page are
//! clamped to the last page. The trailer `/ID` is an FNV-1a hash of the file body.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::OnceLock;

/// A4 portrait in points.
pub const A4: (f32, f32) = (595.28, 841.89);

const PRODUCER: &str = "Terracana World Builder";
const FLATE_LEVEL: u8 = 6;
const JPEG_QUALITY: u8 = 85;
/// Bézier control-point factor for a quarter circle.
const KAPPA: f32 = 0.552_284_8;

/// One of the three embedded Noto Sans faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FontId {
    Regular,
    Bold,
    Italic,
}

impl FontId {
    const ALL: [FontId; 3] = [FontId::Regular, FontId::Bold, FontId::Italic];

    fn index(self) -> usize {
        match self {
            FontId::Regular => 0,
            FontId::Bold => 1,
            FontId::Italic => 2,
        }
    }

    fn base_name(self) -> &'static str {
        match self {
            FontId::Regular => "NotoSans-Regular",
            FontId::Bold => "NotoSans-Bold",
            FontId::Italic => "NotoSans-Italic",
        }
    }

    fn bytes(self) -> &'static [u8] {
        match self {
            FontId::Regular => include_bytes!("../fonts/NotoSans-Regular.ttf"),
            FontId::Bold => include_bytes!("../fonts/NotoSans-Bold.ttf"),
            FontId::Italic => include_bytes!("../fonts/NotoSans-Italic.ttf"),
        }
    }
}

/// RGB colour, 0–255 per channel.
pub type Color = [u8; 3];

/// Handle returned by [`PdfDoc::add_image_rgb`] / [`PdfDoc::add_image_rgb_lossless`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ImageId(pub usize);

// ---------------------------------------------------------------------------------------
// TrueType parsing
// ---------------------------------------------------------------------------------------

/// A parsed TrueType font (metrics + cmap only; the raw bytes are embedded as-is).
#[derive(Debug)]
pub struct Font {
    id: FontId,
    data: &'static [u8],
    units_per_em: u16,
    ascent: i16,
    descent: i16,
    line_gap: i16,
    cap_height: i16,
    bbox: [i16; 4],
    italic_angle: f32,
    advances: Vec<u16>,
    cmap: BTreeMap<u32, u16>,
    /// Glyph used for characters the font lacks (`?`, else `.notdef`).
    fallback_gid: u16,
}

fn rd_u16(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(o)?, *d.get(o + 1)?]))
}
fn rd_i16(d: &[u8], o: usize) -> Option<i16> {
    rd_u16(d, o).map(|v| v as i16)
}
fn rd_u32(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *d.get(o)?,
        *d.get(o + 1)?,
        *d.get(o + 2)?,
        *d.get(o + 3)?,
    ]))
}

fn find_table(d: &[u8], tag: &[u8; 4]) -> Option<(usize, usize)> {
    let n = rd_u16(d, 4)? as usize;
    (0..n).find_map(|i| {
        let rec = 12 + 16 * i;
        if d.get(rec..rec + 4)? == tag {
            let off = rd_u32(d, rec + 8)? as usize;
            let len = rd_u32(d, rec + 12)? as usize;
            (off + len <= d.len()).then_some((off, len))
        } else {
            None
        }
    })
}

fn parse_cmap_format4(d: &[u8], st: usize, map: &mut BTreeMap<u32, u16>) -> Option<()> {
    let seg_x2 = rd_u16(d, st + 6)? as usize;
    let ends = st + 14;
    let starts = ends + seg_x2 + 2;
    let deltas = starts + seg_x2;
    let ranges = deltas + seg_x2;
    for s in 0..seg_x2 / 2 {
        let end = rd_u16(d, ends + 2 * s)? as u32;
        let start = rd_u16(d, starts + 2 * s)? as u32;
        let delta = rd_u16(d, deltas + 2 * s)? as u32;
        let ro_pos = ranges + 2 * s;
        let ro = rd_u16(d, ro_pos)? as usize;
        if start > end {
            continue;
        }
        for c in start..=end {
            if c == 0xFFFF {
                continue;
            }
            let gid = if ro == 0 {
                (c + delta) & 0xFFFF
            } else {
                let addr = ro_pos + ro + 2 * (c - start) as usize;
                let g = rd_u16(d, addr)? as u32;
                if g == 0 { 0 } else { (g + delta) & 0xFFFF }
            };
            if gid != 0 {
                map.entry(c).or_insert(gid as u16);
            }
        }
    }
    Some(())
}

fn parse_cmap_format12(d: &[u8], st: usize, map: &mut BTreeMap<u32, u16>) -> Option<()> {
    let n = rd_u32(d, st + 12)? as usize;
    for i in 0..n {
        let g = st + 16 + 12 * i;
        let start = rd_u32(d, g)?;
        let end = rd_u32(d, g + 4)?.min(0x10FFFF);
        let gid0 = rd_u32(d, g + 8)?;
        if start > end {
            continue;
        }
        for c in start..=end {
            let gid = gid0 + (c - start);
            if gid != 0 && gid <= 0xFFFF {
                map.entry(c).or_insert(gid as u16);
            }
        }
    }
    Some(())
}

impl Font {
    fn parse(id: FontId) -> Option<Font> {
        let d = id.bytes();
        let (head, _) = find_table(d, b"head")?;
        let (hhea, _) = find_table(d, b"hhea")?;
        let (hmtx, hmtx_len) = find_table(d, b"hmtx")?;
        let (maxp, _) = find_table(d, b"maxp")?;
        let (cmap, _) = find_table(d, b"cmap")?;

        let units_per_em = rd_u16(d, head + 18)?.max(1);
        let bbox = [
            rd_i16(d, head + 36)?,
            rd_i16(d, head + 38)?,
            rd_i16(d, head + 40)?,
            rd_i16(d, head + 42)?,
        ];
        let ascent = rd_i16(d, hhea + 4)?;
        let descent = rd_i16(d, hhea + 6)?;
        let line_gap = rd_i16(d, hhea + 8)?;
        let n_hmetrics = rd_u16(d, hhea + 34)? as usize;
        let num_glyphs = rd_u16(d, maxp + 4)? as usize;

        let n_hmetrics = n_hmetrics.min(hmtx_len / 4).max(1);
        let mut advances = Vec::with_capacity(num_glyphs.max(n_hmetrics));
        for i in 0..n_hmetrics {
            advances.push(rd_u16(d, hmtx + 4 * i)?);
        }
        let last = *advances.last()?;
        while advances.len() < num_glyphs {
            advances.push(last);
        }

        let cap_height = find_table(d, b"OS/2")
            .and_then(|(os2, len)| {
                let ver = rd_u16(d, os2)?;
                (ver >= 2 && len >= 90)
                    .then(|| rd_i16(d, os2 + 88))
                    .flatten()
            })
            .unwrap_or((units_per_em as f32 * 0.7) as i16);
        let italic_angle = find_table(d, b"post")
            .and_then(|(post, _)| rd_u32(d, post + 4))
            .map(|v| v as i32 as f32 / 65536.0)
            .unwrap_or(0.0);

        // Prefer a full-Unicode format-12 subtable, then BMP format 4.
        let n_sub = rd_u16(d, cmap + 2)? as usize;
        let mut subs = Vec::new();
        for i in 0..n_sub {
            let rec = cmap + 4 + 8 * i;
            let plat = rd_u16(d, rec)?;
            let enc = rd_u16(d, rec + 2)?;
            let st = cmap + rd_u32(d, rec + 4)? as usize;
            let fmt = rd_u16(d, st)?;
            let unicode = plat == 0 || (plat == 3 && (enc == 1 || enc == 10));
            if unicode && (fmt == 4 || fmt == 12) {
                subs.push((if fmt == 12 { 0 } else { 1 }, st, fmt));
            }
        }
        subs.sort();
        let mut map = BTreeMap::new();
        for (_, st, fmt) in subs {
            if fmt == 12 {
                parse_cmap_format12(d, st, &mut map)?;
            } else {
                parse_cmap_format4(d, st, &mut map)?;
            }
        }
        let fallback_gid = map.get(&('?' as u32)).copied().unwrap_or(0);

        Some(Font {
            id,
            data: d,
            units_per_em,
            ascent,
            descent,
            line_gap,
            cap_height,
            bbox,
            italic_angle,
            advances,
            cmap: map,
            fallback_gid,
        })
    }

    /// The lazily parsed embedded font.
    pub fn get(id: FontId) -> &'static Font {
        static FONTS: OnceLock<[Font; 3]> = OnceLock::new();
        let all = FONTS.get_or_init(|| {
            FontId::ALL.map(|id| Font::parse(id).expect("embedded font must parse"))
        });
        &all[id.index()]
    }

    pub fn units_per_em(&self) -> u16 {
        self.units_per_em
    }

    /// Whether the font has a glyph for `c`.
    pub fn has_char(&self, c: char) -> bool {
        self.cmap.contains_key(&(c as u32))
    }

    /// Call `out(gid, char_it_represents)` for each glyph drawn for `c`. Characters the
    /// font lacks use an ASCII substitute (`→` → `->`, `−` → `-`, …) or `?`.
    fn glyphs_for(&self, c: char, mut out: impl FnMut(u16, char)) {
        let c = if (c as u32) < 0x20 || c == '\u{7f}' {
            ' '
        } else {
            c
        };
        if let Some(&g) = self.cmap.get(&(c as u32)) {
            out(g, c);
            return;
        }
        let sub: &str = match c {
            '→' | '⟶' => "->",
            '←' | '⟵' => "<-",
            '↔' => "<->",
            '⇒' => "=>",
            '−' | '‐' | '‑' | '‒' => "-",
            '\u{a0}' | '\u{2007}' | '\u{2009}' | '\u{200a}' | '\u{202f}' => " ",
            '≈' | '∼' => "~",
            '≤' => "<=",
            '≥' => ">=",
            _ => "?",
        };
        for s in sub.chars() {
            out(
                self.cmap
                    .get(&(s as u32))
                    .copied()
                    .unwrap_or(self.fallback_gid),
                s,
            );
        }
    }

    fn advance(&self, gid: u16) -> u16 {
        self.advances
            .get(gid as usize)
            .or(self.advances.last())
            .copied()
            .unwrap_or(0)
    }

    fn scale(&self, v: f32, size: f32) -> f32 {
        v * size / self.units_per_em as f32
    }

    fn to_1000(&self, v: f32) -> i32 {
        (v as f64 * 1000.0 / self.units_per_em as f64).round() as i32
    }

    /// Advance width of `text` at `size_pt` (no kerning).
    pub fn text_width(&self, text: &str, size_pt: f32) -> f32 {
        let mut units = 0u32;
        for c in text.chars() {
            self.glyphs_for(c, |g, _| units += self.advance(g) as u32);
        }
        self.scale(units as f32, size_pt)
    }

    /// Ascender above the baseline (positive).
    pub fn ascent(&self, size: f32) -> f32 {
        self.scale(self.ascent as f32, size)
    }

    /// Descender relative to the baseline — NEGATIVE (below the baseline).
    pub fn descent(&self, size: f32) -> f32 {
        self.scale(self.descent as f32, size)
    }

    /// Recommended baseline-to-baseline distance.
    pub fn line_height(&self, size: f32) -> f32 {
        self.scale(
            (self.ascent as i32 - self.descent as i32 + self.line_gap as i32) as f32,
            size,
        )
    }

    pub fn cap_height(&self, size: f32) -> f32 {
        self.scale(self.cap_height as f32, size)
    }

    /// Greedy word wrap at spaces; explicit `\n` forces a break. Words longer than
    /// `max_width` are broken by character.
    pub fn wrap(&self, text: &str, size: f32, max_width: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let space = self.text_width(" ", size);
        for para in text.split('\n') {
            let mut line = String::new();
            let mut w = 0.0f32;
            for word in para.split(' ').filter(|s| !s.is_empty()) {
                let ww = self.text_width(word, size);
                if !line.is_empty() && w + space + ww <= max_width {
                    line.push(' ');
                    line.push_str(word);
                    w += space + ww;
                    continue;
                }
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                if ww <= max_width {
                    line.push_str(word);
                    w = ww;
                } else {
                    w = 0.0;
                    for c in word.chars() {
                        let cw = self.text_width(c.encode_utf8(&mut [0; 4]), size);
                        if !line.is_empty() && w + cw > max_width {
                            lines.push(std::mem::take(&mut line));
                            w = 0.0;
                        }
                        line.push(c);
                        w += cw;
                    }
                }
            }
            lines.push(line);
        }
        lines
    }
}

// ---------------------------------------------------------------------------------------
// Formatting helpers
// ---------------------------------------------------------------------------------------

/// Compact deterministic number: ≤3 decimals, no trailing zeros, no exponent, no `-0`.
fn num(v: f32) -> String {
    let mut s = String::new();
    push_num(&mut s, v);
    s
}

fn push_num(s: &mut String, v: f32) {
    let v = if v.is_finite() { v as f64 } else { 0.0 };
    let r = (v * 1000.0).round().clamp(-9.0e15, 9.0e15) as i64;
    if r == 0 {
        s.push('0');
        return;
    }
    if r < 0 {
        s.push('-');
    }
    let a = r.unsigned_abs();
    let _ = write!(s, "{}", a / 1000);
    let mut frac = a % 1000;
    if frac != 0 {
        let mut digits = 3;
        while frac.is_multiple_of(10) {
            frac /= 10;
            digits -= 1;
        }
        let _ = write!(s, ".{frac:0digits$}");
    }
}

fn push_color(s: &mut String, c: Color, op: &str) {
    for ch in c {
        push_num(s, ch as f32 / 255.0);
        s.push(' ');
    }
    s.push_str(op);
    s.push('\n');
}

/// PDF text string: escaped literal for printable ASCII, UTF-16BE hex with BOM otherwise.
fn pdf_text_string(t: &str) -> String {
    if t.bytes().all(|b| (0x20..0x7F).contains(&b)) {
        let mut s = String::with_capacity(t.len() + 2);
        s.push('(');
        for c in t.chars() {
            if matches!(c, '\\' | '(' | ')') {
                s.push('\\');
            }
            s.push(c);
        }
        s.push(')');
        s
    } else {
        let mut s = String::from("<FEFF");
        for u in t.encode_utf16() {
            let _ = write!(s, "{u:04X}");
        }
        s.push('>');
        s
    }
}

fn flate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, FLATE_LEVEL)
}

// ---------------------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------------------

#[derive(Debug)]
struct Link {
    rect: [f32; 4],
    target: usize,
}

/// One page's content stream builder. Coordinates are PDF points with the origin at the
/// TOP-LEFT corner and y growing downward.
#[derive(Debug)]
pub struct Page {
    width: f32,
    height: f32,
    ops: String,
    /// Used glyphs per font: gid → the character it stands for (first seen wins).
    glyphs: [BTreeMap<u16, char>; 3],
    fonts: [bool; 3],
    images: BTreeSet<usize>,
    /// Opacity values used, in hundredths.
    alphas: BTreeSet<u8>,
    links: Vec<Link>,
    depth: u32,
}

impl Page {
    fn new(width: f32, height: f32) -> Self {
        Page {
            width,
            height,
            ops: String::new(),
            glyphs: Default::default(),
            fonts: [false; 3],
            images: BTreeSet::new(),
            alphas: BTreeSet::new(),
            links: Vec::new(),
            depth: 0,
        }
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    fn y(&self, y: f32) -> f32 {
        self.height - y
    }

    fn pt(&mut self, p: [f32; 2], op: &str) {
        push_num(&mut self.ops, p[0]);
        self.ops.push(' ');
        push_num(&mut self.ops, self.height - p[1]);
        self.ops.push(' ');
        self.ops.push_str(op);
        self.ops.push('\n');
    }

    /// Draw `s` with its baseline starting at (`x`, `y_baseline`).
    pub fn text(
        &mut self,
        x: f32,
        y_baseline: f32,
        font: FontId,
        size: f32,
        color: Color,
        s: &str,
    ) {
        if s.is_empty() {
            return;
        }
        let f = Font::get(font);
        let fi = font.index();
        self.fonts[fi] = true;
        push_color(&mut self.ops, color, "rg");
        let _ = write!(self.ops, "BT /F{fi} ");
        push_num(&mut self.ops, size);
        self.ops.push_str(" Tf ");
        push_num(&mut self.ops, x);
        self.ops.push(' ');
        push_num(&mut self.ops, self.height - y_baseline);
        self.ops.push_str(" Td <");
        let (glyphs, ops) = (&mut self.glyphs[fi], &mut self.ops);
        for c in s.chars() {
            f.glyphs_for(c, |gid, ch| {
                glyphs.entry(gid).or_insert(ch);
                let _ = write!(ops, "{gid:04X}");
            });
        }
        self.ops.push_str("> Tj ET\n");
    }

    /// Draw `s` horizontally centred on `cx`.
    pub fn text_centered(
        &mut self,
        cx: f32,
        y: f32,
        font: FontId,
        size: f32,
        color: Color,
        s: &str,
    ) {
        let w = Font::get(font).text_width(s, size);
        self.text(cx - w / 2.0, y, font, size, color, s);
    }

    /// Draw `s` so that it ends at `right_x`.
    pub fn text_right(
        &mut self,
        right_x: f32,
        y: f32,
        font: FontId,
        size: f32,
        color: Color,
        s: &str,
    ) {
        let w = Font::get(font).text_width(s, size);
        self.text(right_x - w, y, font, size, color, s);
    }

    fn rect_path(&mut self, x: f32, y: f32, w: f32, h: f32) {
        push_num(&mut self.ops, x);
        self.ops.push(' ');
        push_num(&mut self.ops, self.height - y - h);
        self.ops.push(' ');
        push_num(&mut self.ops, w);
        self.ops.push(' ');
        push_num(&mut self.ops, h);
        self.ops.push_str(" re\n");
    }

    pub fn rect_fill(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        push_color(&mut self.ops, color, "rg");
        self.rect_path(x, y, w, h);
        self.ops.push_str("f\n");
    }

    pub fn rect_stroke(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, width: f32) {
        push_color(&mut self.ops, color, "RG");
        push_num(&mut self.ops, width);
        self.ops.push_str(" w\n");
        self.rect_path(x, y, w, h);
        self.ops.push_str("S\n");
    }

    /// Open stroked path with round caps and joins; `dash` = (on, off) lengths.
    pub fn polyline(
        &mut self,
        pts: &[[f32; 2]],
        color: Color,
        width: f32,
        dash: Option<(f32, f32)>,
    ) {
        if pts.len() < 2 {
            return;
        }
        self.ops.push_str("q 1 J 1 j ");
        push_num(&mut self.ops, width);
        self.ops.push_str(" w ");
        if let Some((on, off)) = dash {
            self.ops.push('[');
            push_num(&mut self.ops, on);
            self.ops.push(' ');
            push_num(&mut self.ops, off);
            self.ops.push_str("] 0 d ");
        }
        push_color(&mut self.ops, color, "RG");
        self.pt(pts[0], "m");
        for &p in &pts[1..] {
            self.pt(p, "l");
        }
        self.ops.push_str("S Q\n");
    }

    /// Filled closed polygon (non-zero winding) with constant opacity 0–1.
    pub fn polygon_fill(&mut self, pts: &[[f32; 2]], color: Color, opacity: f32) {
        if pts.len() < 3 {
            return;
        }
        let a = (opacity.clamp(0.0, 1.0) as f64 * 100.0).round() as u8;
        if a == 0 {
            return;
        }
        self.ops.push_str("q ");
        if a < 100 {
            self.alphas.insert(a);
            let _ = write!(self.ops, "/GA{a} gs ");
        }
        push_color(&mut self.ops, color, "rg");
        self.pt(pts[0], "m");
        for &p in &pts[1..] {
            self.pt(p, "l");
        }
        self.ops.push_str("h f Q\n");
    }

    pub fn circle(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        fill: Option<Color>,
        stroke: Option<(Color, f32)>,
    ) {
        let op = match (fill, stroke) {
            (Some(_), Some(_)) => "B",
            (Some(_), None) => "f",
            (None, Some(_)) => "S",
            (None, None) => return,
        };
        self.ops.push_str("q ");
        if let Some(c) = fill {
            push_color(&mut self.ops, c, "rg");
        }
        if let Some((c, w)) = stroke {
            push_num(&mut self.ops, w);
            self.ops.push_str(" w ");
            push_color(&mut self.ops, c, "RG");
        }
        let k = r * KAPPA;
        let y = self.y(cy);
        let seg = |s: &mut String, pts: [f32; 6]| {
            for v in pts {
                push_num(s, v);
                s.push(' ');
            }
            s.push_str("c\n");
        };
        push_num(&mut self.ops, cx + r);
        self.ops.push(' ');
        push_num(&mut self.ops, y);
        self.ops.push_str(" m\n");
        seg(&mut self.ops, [cx + r, y + k, cx + k, y + r, cx, y + r]);
        seg(&mut self.ops, [cx - k, y + r, cx - r, y + k, cx - r, y]);
        seg(&mut self.ops, [cx - r, y - k, cx - k, y - r, cx, y - r]);
        seg(&mut self.ops, [cx + k, y - r, cx + r, y - k, cx + r, y]);
        let _ = writeln!(self.ops, "h {op} Q");
    }

    /// Place an image in the box with top-left (`x`, `y`) and size `w` × `h`.
    pub fn image(&mut self, img: ImageId, x: f32, y: f32, w: f32, h: f32) {
        self.images.insert(img.0);
        self.ops.push_str("q ");
        push_num(&mut self.ops, w);
        self.ops.push_str(" 0 0 ");
        push_num(&mut self.ops, h);
        self.ops.push(' ');
        push_num(&mut self.ops, x);
        self.ops.push(' ');
        push_num(&mut self.ops, self.height - y - h);
        let _ = writeln!(self.ops, " cm /Im{} Do Q", img.0);
    }

    /// Save state and clip to a rectangle; pair with [`Page::restore`].
    pub fn clip_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.depth += 1;
        self.ops.push_str("q\n");
        self.rect_path(x, y, w, h);
        self.ops.push_str("W n\n");
    }

    /// Restore the state saved by the matching [`Page::clip_rect`].
    pub fn restore(&mut self) {
        if self.depth > 0 {
            self.depth -= 1;
            self.ops.push_str("Q\n");
        }
    }

    /// Clickable area that jumps to page `target_page` (0-based).
    pub fn link_to_page(&mut self, x: f32, y: f32, w: f32, h: f32, target_page: usize) {
        let top = self.y(y);
        self.links.push(Link {
            rect: [x, top - h, x + w, top],
            target: target_page,
        });
    }
}

// ---------------------------------------------------------------------------------------
// Document
// ---------------------------------------------------------------------------------------

#[derive(Debug)]
enum ImageData {
    Jpeg(Vec<u8>),
    /// zlib data of rows each prefixed by PNG filter byte 1 (Sub).
    Flate(Vec<u8>),
}

#[derive(Debug)]
struct Image {
    width: u32,
    height: u32,
    data: ImageData,
}

#[derive(Debug)]
struct Outline {
    title: String,
    page: usize,
    level: u8,
}

/// A PDF document under construction.
#[derive(Debug)]
pub struct PdfDoc {
    width: f32,
    height: f32,
    info: Option<(String, String, String)>,
    images: Vec<Image>,
    pages: Vec<Page>,
    outlines: Vec<Outline>,
}

fn normalize_rgb(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let n = width as usize * height as usize * 3;
    let mut v = rgb[..n.min(rgb.len())].to_vec();
    v.resize(n, 0);
    v
}

impl PdfDoc {
    /// New document whose pages default to `width_pt` × `height_pt`.
    pub fn new(width_pt: f32, height_pt: f32) -> Self {
        PdfDoc {
            width: width_pt,
            height: height_pt,
            info: None,
            images: Vec::new(),
            pages: Vec::new(),
            outlines: Vec::new(),
        }
    }

    /// Document information (no dates are ever written).
    pub fn set_info(&mut self, title: &str, author: &str, subject: &str) {
        self.info = Some((title.into(), author.into(), subject.into()));
    }

    /// Add an RGB8 image (row-major, `width*height*3` bytes; short input is zero-padded)
    /// encoded as baseline JPEG, quality 85, 4:2:0.
    pub fn add_image_rgb(&mut self, width: u32, height: u32, rgb: &[u8]) -> ImageId {
        let (Ok(w), Ok(h)) = (u16::try_from(width), u16::try_from(height)) else {
            return self.add_image_rgb_lossless(width, height, rgb);
        };
        if w == 0 || h == 0 {
            return self.add_image_rgb_lossless(width, height, rgb);
        }
        let px = normalize_rgb(width, height, rgb);
        let mut out = Vec::new();
        let mut enc = jpeg_encoder::Encoder::new(&mut out, JPEG_QUALITY);
        enc.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
        if enc.encode(&px, w, h, jpeg_encoder::ColorType::Rgb).is_err() {
            return self.add_image_rgb_lossless(width, height, rgb);
        }
        self.images.push(Image {
            width,
            height,
            data: ImageData::Jpeg(out),
        });
        ImageId(self.images.len() - 1)
    }

    /// Add an RGB8 image stored losslessly (Flate with the PNG Sub predictor).
    pub fn add_image_rgb_lossless(&mut self, width: u32, height: u32, rgb: &[u8]) -> ImageId {
        let width = width.max(1);
        let height = height.max(1);
        let px = normalize_rgb(width, height, rgb);
        let row = width as usize * 3;
        let mut filtered = Vec::with_capacity((row + 1) * height as usize);
        for r in px.chunks_exact(row) {
            filtered.push(1u8);
            for i in 0..row {
                let left = if i >= 3 { r[i - 3] } else { 0 };
                filtered.push(r[i].wrapping_sub(left));
            }
        }
        self.images.push(Image {
            width,
            height,
            data: ImageData::Flate(flate(&filtered)),
        });
        ImageId(self.images.len() - 1)
    }

    /// Append a page of the default size; returns its index.
    pub fn new_page(&mut self) -> usize {
        self.new_page_sized(self.width, self.height)
    }

    /// Append a page of a specific size; returns its index.
    pub fn new_page_sized(&mut self, width_pt: f32, height_pt: f32) -> usize {
        self.pages.push(Page::new(width_pt, height_pt));
        self.pages.len() - 1
    }

    /// Access a page already created (panics when `idx >= page_count()`).
    pub fn page(&mut self, idx: usize) -> &mut Page {
        &mut self.pages[idx]
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Bookmark: level 0 is top-level, 1 nests under the previous level-0 entry, etc.
    pub fn add_outline(&mut self, title: &str, page: usize, level: u8) {
        self.outlines.push(Outline {
            title: title.into(),
            page,
            level,
        });
    }

    /// Serialize the complete file.
    pub fn finish(mut self) -> Vec<u8> {
        if self.pages.is_empty() {
            self.new_page();
        }
        let n_pages = self.pages.len();
        for p in &mut self.pages {
            while p.depth > 0 {
                p.restore();
            }
        }

        // ---- merge per-page usage ----
        let mut glyphs: [BTreeMap<u16, char>; 3] = Default::default();
        let mut font_used = [false; 3];
        let mut alphas = BTreeSet::new();
        for p in &self.pages {
            for fi in 0..3 {
                font_used[fi] |= p.fonts[fi];
                for (&g, &c) in &p.glyphs[fi] {
                    glyphs[fi].entry(g).or_insert(c);
                }
            }
            alphas.extend(p.alphas.iter().copied());
        }

        // ---- allocate object numbers ----
        let mut next = 4u32; // 1 catalog, 2 page tree, 3 info
        let mut alloc = |n: u32| {
            let v = next;
            next += n;
            v
        };
        let font_obj: [Option<u32>; 3] = std::array::from_fn(|fi| font_used[fi].then(|| alloc(5)));
        let alpha_obj: BTreeMap<u8, u32> = alphas.iter().map(|&a| (a, alloc(1))).collect();
        let image_base = alloc(self.images.len() as u32);
        let outline_root =
            (!self.outlines.is_empty()).then(|| alloc(1 + self.outlines.len() as u32));
        let page_base = alloc(2 * n_pages as u32);
        let size = next;
        let page_obj = |i: usize| page_base + 2 * i.min(n_pages - 1) as u32;

        let mut w = Writer::new();

        // 1: catalog
        let mut cat = String::from("<< /Type /Catalog /Pages 2 0 R");
        if let Some(r) = outline_root {
            let _ = write!(cat, " /Outlines {r} 0 R /PageMode /UseOutlines");
        }
        cat.push_str(" >>");
        w.obj(1, &cat);

        // 2: page tree
        let mut kids = String::from("<< /Type /Pages /Kids [");
        for i in 0..n_pages {
            if i > 0 {
                kids.push(' ');
            }
            let _ = write!(kids, "{} 0 R", page_obj(i));
        }
        let _ = write!(kids, "] /Count {n_pages} >>");
        w.obj(2, &kids);

        // 3: info
        let mut info = String::from("<<");
        if let Some((t, a, s)) = &self.info {
            for (k, v) in [("Title", t), ("Author", a), ("Subject", s)] {
                if !v.is_empty() {
                    let _ = write!(info, " /{k} {}", pdf_text_string(v));
                }
            }
        }
        let _ = write!(info, " /Producer {} >>", pdf_text_string(PRODUCER));
        w.obj(3, &info);

        // fonts
        for id in FontId::ALL {
            let Some(base) = font_obj[id.index()] else {
                continue;
            };
            write_font(&mut w, base, Font::get(id), &glyphs[id.index()]);
        }

        // ext graphics states
        for (&a, &n) in &alpha_obj {
            let v = num(a as f32 / 100.0);
            w.obj(n, &format!("<< /Type /ExtGState /ca {v} /CA {v} >>"));
        }

        // images
        for (i, img) in self.images.iter().enumerate() {
            let n = image_base + i as u32;
            let (filter, data) = match &img.data {
                ImageData::Jpeg(d) => ("/Filter /DCTDecode".to_string(), d),
                ImageData::Flate(d) => (
                    format!(
                        "/Filter /FlateDecode /DecodeParms << /Predictor 15 /Colors 3 /BitsPerComponent 8 /Columns {} >>",
                        img.width
                    ),
                    d,
                ),
            };
            let dict = format!(
                "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 {filter}",
                img.width, img.height
            );
            w.stream(n, &dict, data);
        }

        // outlines
        if let Some(root) = outline_root {
            write_outlines(&mut w, root, &self.outlines, &|p| page_obj(p));
        }

        // pages
        for (i, p) in self.pages.iter().enumerate() {
            let pn = page_obj(i);
            let mut d = format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources <<",
                num(p.width),
                num(p.height)
            );
            if p.fonts.iter().any(|&u| u) {
                d.push_str(" /Font <<");
                for (fi, (&used, &obj)) in p.fonts.iter().zip(font_obj.iter()).enumerate() {
                    if let (true, Some(n)) = (used, obj) {
                        let _ = write!(d, " /F{fi} {n} 0 R");
                    }
                }
                d.push_str(" >>");
            }
            let imgs: Vec<_> = p
                .images
                .iter()
                .filter(|&&i| i < self.images.len())
                .collect();
            if !imgs.is_empty() {
                d.push_str(" /XObject <<");
                for &i in imgs {
                    let _ = write!(d, " /Im{i} {} 0 R", image_base + i as u32);
                }
                d.push_str(" >>");
            }
            if !p.alphas.is_empty() {
                d.push_str(" /ExtGState <<");
                for a in &p.alphas {
                    let _ = write!(d, " /GA{a} {} 0 R", alpha_obj[a]);
                }
                d.push_str(" >>");
            }
            let _ = write!(d, " >> /Contents {} 0 R", pn + 1);
            if !p.links.is_empty() {
                d.push_str(" /Annots [");
                for l in &p.links {
                    let _ = write!(
                        d,
                        " << /Type /Annot /Subtype /Link /Rect [{} {} {} {}] /Border [0 0 0] /Dest [{} 0 R /Fit] >>",
                        num(l.rect[0]),
                        num(l.rect[1]),
                        num(l.rect[2]),
                        num(l.rect[3]),
                        page_obj(l.target)
                    );
                }
                d.push_str(" ]");
            }
            d.push_str(" >>");
            w.obj(pn, &d);
            w.stream(pn + 1, "/Filter /FlateDecode", &flate(p.ops.as_bytes()));
        }

        w.finish(size)
    }
}

fn write_font(w: &mut Writer, base: u32, f: &Font, used: &BTreeMap<u16, char>) {
    let name = f.id.base_name();
    let (type0, cid, desc, file, tounicode) = (base, base + 1, base + 2, base + 3, base + 4);
    w.obj(
        type0,
        &format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{cid} 0 R] /ToUnicode {tounicode} 0 R >>"
        ),
    );

    let mut warr = String::new();
    let mut prev: Option<u16> = None;
    for &g in used.keys() {
        let adv = f.to_1000(f.advance(g) as f32);
        match prev {
            Some(p) if p.checked_add(1) == Some(g) => {
                let _ = write!(warr, " {adv}");
            }
            _ => {
                if prev.is_some() {
                    warr.push_str("] ");
                }
                let _ = write!(warr, "{g} [{adv}");
            }
        }
        prev = Some(g);
    }
    if prev.is_some() {
        warr.push(']');
    }
    let dw = f.to_1000(f.advance(0) as f32);
    w.obj(
        cid,
        &format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {desc} 0 R /DW {dw} /W [{warr}] /CIDToGIDMap /Identity >>"
        ),
    );

    let flags = 32 | if f.id == FontId::Italic { 64 } else { 0 };
    let b = f.bbox.map(|v| f.to_1000(v as f32));
    w.obj(
        desc,
        &format!(
            "<< /Type /FontDescriptor /FontName /{name} /Flags {flags} /FontBBox [{} {} {} {}] /ItalicAngle {} /Ascent {} /Descent {} /CapHeight {} /StemV {} /FontFile2 {file} 0 R >>",
            b[0],
            b[1],
            b[2],
            b[3],
            num(f.italic_angle),
            f.to_1000(f.ascent as f32),
            f.to_1000(f.descent as f32),
            f.to_1000(f.cap_height as f32),
            if f.id == FontId::Bold { 120 } else { 80 },
        ),
    );
    w.stream(
        file,
        &format!("/Length1 {} /Filter /FlateDecode", f.data.len()),
        &flate(f.data),
    );

    let mut cmap = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let entries: Vec<_> = used.iter().collect();
    for chunk in entries.chunks(100) {
        let _ = writeln!(cmap, "{} beginbfchar", chunk.len());
        for &(&g, &c) in chunk {
            let _ = write!(cmap, "<{g:04X}> <");
            for u in c.encode_utf16(&mut [0; 2]) {
                let _ = write!(cmap, "{u:04X}");
            }
            cmap.push_str(">\n");
        }
        cmap.push_str("endbfchar\n");
    }
    cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    w.stream(tounicode, "/Filter /FlateDecode", &flate(cmap.as_bytes()));
}

fn write_outlines(w: &mut Writer, root: u32, items: &[Outline], page_obj: &dyn Fn(usize) -> u32) {
    let n = items.len();
    let obj = |i: usize| root + 1 + i as u32;
    // parent[i] = None for top level; children lists per item (+ root at index n).
    let mut parent: Vec<Option<usize>> = Vec::with_capacity(n);
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n + 1];
    let mut stack: Vec<usize> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let lvl = (it.level as usize).min(stack.len());
        stack.truncate(lvl);
        let p = stack.last().copied();
        parent.push(p);
        children[p.unwrap_or(n)].push(i);
        stack.push(i);
    }
    // All entries open: /Count = number of descendants. Items come in pre-order, so a
    // reverse pass accumulates children before parents.
    let mut desc = vec![0usize; n];
    for i in (0..n).rev() {
        if let Some(p) = parent[i] {
            desc[p] += 1 + desc[i];
        }
    }
    let top = &children[n];
    w.obj(
        root,
        &format!(
            "<< /Type /Outlines /First {} 0 R /Last {} 0 R /Count {n} >>",
            obj(top[0]),
            obj(top[top.len() - 1])
        ),
    );
    for (i, it) in items.iter().enumerate() {
        let par = parent[i];
        let sibs = &children[par.unwrap_or(n)];
        let pos = sibs.iter().position(|&s| s == i).unwrap_or(0);
        let mut d = format!(
            "<< /Title {} /Parent {} 0 R",
            pdf_text_string(&it.title),
            par.map_or(root, obj)
        );
        if pos > 0 {
            let _ = write!(d, " /Prev {} 0 R", obj(sibs[pos - 1]));
        }
        if pos + 1 < sibs.len() {
            let _ = write!(d, " /Next {} 0 R", obj(sibs[pos + 1]));
        }
        let ch = &children[i];
        if !ch.is_empty() {
            let _ = write!(
                d,
                " /First {} 0 R /Last {} 0 R /Count {}",
                obj(ch[0]),
                obj(ch[ch.len() - 1]),
                desc[i]
            );
        }
        let _ = write!(d, " /Dest [{} 0 R /Fit] >>", page_obj(it.page));
        w.obj(obj(i), &d);
    }
}

struct Writer {
    out: Vec<u8>,
    offsets: Vec<usize>,
}

impl Writer {
    fn new() -> Self {
        let mut out = Vec::with_capacity(1 << 16);
        out.extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");
        Writer {
            out,
            offsets: vec![0],
        }
    }

    fn begin(&mut self, n: u32) {
        assert_eq!(
            n as usize,
            self.offsets.len(),
            "objects must be written in order"
        );
        self.offsets.push(self.out.len());
        self.out
            .extend_from_slice(format!("{n} 0 obj\n").as_bytes());
    }

    fn obj(&mut self, n: u32, body: &str) {
        self.begin(n);
        self.out.extend_from_slice(body.as_bytes());
        self.out.extend_from_slice(b"\nendobj\n");
    }

    fn stream(&mut self, n: u32, dict: &str, data: &[u8]) {
        self.begin(n);
        self.out
            .extend_from_slice(format!("<< {dict} /Length {} >>\nstream\n", data.len()).as_bytes());
        self.out.extend_from_slice(data);
        self.out.extend_from_slice(b"\nendstream\nendobj\n");
    }

    fn finish(mut self, size: u32) -> Vec<u8> {
        assert_eq!(size as usize, self.offsets.len(), "object count mismatch");
        let id = {
            let a = fnv1a(&self.out, 0xcbf2_9ce4_8422_2325);
            let b = fnv1a(&self.out, 0x8422_2325_cbf2_9ce4);
            format!("{a:016X}{b:016X}")
        };
        let xref = self.out.len();
        let mut t = format!("xref\n0 {size}\n0000000000 65535 f \n");
        for &o in &self.offsets[1..] {
            let _ = writeln!(t, "{o:010} 00000 n ");
        }
        let _ = write!(
            t,
            "trailer\n<< /Size {size} /Root 1 0 R /Info 3 0 R /ID [<{id}> <{id}>] >>\nstartxref\n{xref}\n%%EOF\n"
        );
        self.out.extend_from_slice(t.as_bytes());
        self.out
    }
}

fn fnv1a(data: &[u8], seed: u64) -> u64 {
    data.iter().fold(seed, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

// ---------------------------------------------------------------------------------------
// Inspection helpers (usable from other crates' tests)
// ---------------------------------------------------------------------------------------

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > hay.len() {
        return None;
    }
    hay[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// Number of page objects (`/Type /Page`, not `/Pages`) in an uncompressed-object PDF.
pub fn page_count_of(pdf: &[u8]) -> usize {
    let pat = b"/Type /Page";
    let mut n = 0;
    let mut i = 0;
    while let Some(p) = find(pdf, pat, i) {
        let next = pdf.get(p + pat.len()).copied().unwrap_or(b' ');
        if !next.is_ascii_alphanumeric() {
            n += 1;
        }
        i = p + pat.len();
    }
    n
}

/// Titles of all outline items, in object order (= insertion order for files written
/// by [`PdfDoc`]). Decodes literal and `<FEFF…>` hex strings.
pub fn outline_titles(pdf: &[u8]) -> Vec<String> {
    let mut titles = Vec::new();
    let mut i = 0;
    while let Some(s) = find(pdf, b" 0 obj", i) {
        let Some(e) = find(pdf, b"endobj", s) else {
            break;
        };
        let span = &pdf[s..e];
        i = e + 6;
        if find(span, b"stream", 0).is_some() || find(span, b"/Parent", 0).is_none() {
            continue;
        }
        if let Some(t) = find(span, b"/Title", 0)
            && let Some(title) = parse_string(&span[t + 6..])
        {
            titles.push(title);
        }
    }
    titles
}

fn parse_string(b: &[u8]) -> Option<String> {
    let start = b.iter().position(|c| !c.is_ascii_whitespace())?;
    let b = &b[start..];
    match b.first()? {
        b'(' => {
            let mut out = Vec::new();
            let mut depth = 0;
            let mut k = 1;
            while k < b.len() {
                let c = b[k];
                match c {
                    b'\\' => {
                        k += 1;
                        let e = *b.get(k)?;
                        match e {
                            b'n' => out.push(b'\n'),
                            b'r' => out.push(b'\r'),
                            b't' => out.push(b'\t'),
                            b'b' => out.push(8),
                            b'f' => out.push(12),
                            b'0'..=b'7' => {
                                let mut v = 0u32;
                                let mut m = 0;
                                while m < 3 && matches!(b.get(k), Some(b'0'..=b'7')) {
                                    v = v * 8 + (b[k] - b'0') as u32;
                                    k += 1;
                                    m += 1;
                                }
                                k -= 1;
                                out.push(v as u8);
                            }
                            b'\n' | b'\r' => {}
                            other => out.push(other),
                        }
                    }
                    b'(' => {
                        depth += 1;
                        out.push(c);
                    }
                    b')' => {
                        if depth == 0 {
                            break;
                        }
                        depth -= 1;
                        out.push(c);
                    }
                    _ => out.push(c),
                }
                k += 1;
            }
            Some(out.iter().map(|&c| c as char).collect())
        }
        b'<' => {
            let end = b.iter().position(|&c| c == b'>')?;
            let hex: Vec<u8> = b[1..end]
                .iter()
                .copied()
                .filter(|c| c.is_ascii_hexdigit())
                .collect();
            let mut bytes = Vec::with_capacity(hex.len() / 2 + 1);
            for pair in hex.chunks(2) {
                let hi = (pair[0] as char).to_digit(16)?;
                let lo = pair.get(1).map_or(Some(0), |&c| (c as char).to_digit(16))?;
                bytes.push((hi * 16 + lo) as u8);
            }
            if bytes.starts_with(&[0xFE, 0xFF]) {
                let units: Vec<u16> = bytes[2..]
                    .chunks(2)
                    .map(|p| u16::from_be_bytes([p[0], *p.get(1).unwrap_or(&0)]))
                    .collect();
                Some(String::from_utf16_lossy(&units))
            } else {
                Some(bytes.iter().map(|&c| c as char).collect())
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: Color = [30, 30, 40];

    fn sample_doc() -> Vec<u8> {
        let mut doc = PdfDoc::new(A4.0, A4.1);
        doc.set_info("The Chronicle of Āvos", "Terracana", "History");
        let (w, h) = (64u32, 48u32);
        let mut rgb = Vec::new();
        for y in 0..h {
            for x in 0..w {
                rgb.extend_from_slice(&[(x * 4) as u8, (y * 5) as u8, ((x + y) * 2) as u8]);
            }
        }
        let jpg = doc.add_image_rgb(w, h, &rgb);
        let png = doc.add_image_rgb_lossless(w, h, &rgb);

        let p0 = doc.new_page();
        let p1 = doc.new_page();
        let p2 = doc.new_page();
        {
            let p = doc.page(p0);
            p.text_centered(
                297.64,
                120.0,
                FontId::Bold,
                28.0,
                INK,
                "The Chronicle of Āvos",
            );
            p.text(
                72.0,
                160.0,
                FontId::Regular,
                11.0,
                INK,
                "Āvos – the “old” road → Tîrn…",
            );
            p.text(
                72.0,
                180.0,
                FontId::Italic,
                11.0,
                [120, 40, 20],
                "as told by the archivists (1) \\ ok",
            );
            p.text(72.0, 200.0, FontId::Regular, 11.0, INK, "Missing glyph: 漢");
            p.link_to_page(72.0, 190.0, 200.0, 14.0, p2);
        }
        {
            let p = doc.page(p1);
            p.image(jpg, 72.0, 72.0, 200.0, 150.0);
            p.image(png, 300.0, 72.0, 200.0, 150.0);
            p.clip_rect(72.0, 72.0, 200.0, 150.0);
            p.polyline(
                &[[72.0, 72.0], [150.0, 120.0], [272.0, 222.0]],
                [200, 0, 0],
                1.5,
                Some((4.0, 2.0)),
            );
            p.polygon_fill(
                &[[80.0, 80.0], [160.0, 90.0], [120.0, 200.0]],
                [0, 80, 200],
                0.4,
            );
            p.restore();
            p.circle(
                400.0,
                400.0,
                20.0,
                Some([255, 220, 0]),
                Some(([0, 0, 0], 0.8)),
            );
            p.rect_fill(72.0, 500.0, 100.0, 40.0, [230, 230, 220]);
            p.rect_stroke(72.0, 500.0, 100.0, 40.0, INK, 0.5);
        }
        {
            let p = doc.page(p2);
            p.polygon_fill(
                &[[80.0, 80.0], [160.0, 90.0], [120.0, 200.0]],
                [0, 200, 80],
                0.25,
            );
            p.text_right(523.0, 800.0, FontId::Regular, 9.0, INK, "3");
        }
        doc.add_outline("Introduction", p0, 0);
        doc.add_outline("Maps of the Age", p1, 1);
        doc.add_outline("Āvos Ruins", p2, 0);
        doc.finish()
    }

    fn check_xref(pdf: &[u8]) {
        let sx = find(pdf, b"startxref\n", 0).expect("startxref") + 10;
        let end = find(pdf, b"\n", sx).unwrap();
        let off: usize = std::str::from_utf8(&pdf[sx..end]).unwrap().parse().unwrap();
        assert!(pdf[off..].starts_with(b"xref\n0 "));
        let hdr_end = find(pdf, b"\n", off + 5).unwrap();
        let count: usize = std::str::from_utf8(&pdf[off + 7..hdr_end])
            .unwrap()
            .parse()
            .unwrap();
        let entries = hdr_end + 1;
        for i in 1..count {
            let e = &pdf[entries + 20 * i..entries + 20 * (i + 1)];
            assert_eq!(&e[18..20], b" \n");
            let o: usize = std::str::from_utf8(&e[..10]).unwrap().parse().unwrap();
            assert!(
                pdf[o..].starts_with(format!("{i} 0 obj\n").as_bytes()),
                "xref entry {i} -> {o}"
            );
        }
    }

    #[test]
    fn pdf_three_page_document() {
        let pdf = sample_doc();
        assert!(pdf.starts_with(b"%PDF-1.7\n%"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        assert_eq!(page_count_of(&pdf), 3);
        assert!(find(&pdf, b"/Type /Pages", 0).is_some());
        let tree = find(&pdf, b"/Type /Pages", 0).unwrap();
        let tree_end = find(&pdf, b"endobj", tree).unwrap();
        assert!(find(&pdf[tree..tree_end], b"/Count 3", 0).is_some());
        assert!(find(&pdf, b"(Introduction)", 0).is_some());
        assert_eq!(
            outline_titles(&pdf),
            vec!["Introduction", "Maps of the Age", "Āvos Ruins"]
        );
        assert!(find(&pdf, b"/PageMode /UseOutlines", 0).is_some());
        assert!(find(&pdf, b"/Subtype /Link", 0).is_some());
        assert!(find(&pdf, b"/DCTDecode", 0).is_some());
        assert!(find(&pdf, b"/Predictor 15", 0).is_some());
        assert!(find(&pdf, b"/ca 0.4", 0).is_some());
        assert!(find(&pdf, b"/ca 0.25", 0).is_some());
        assert_eq!(pdf.windows(11).filter(|w| w == b"/Type0 /Bas").count(), 3);
        assert!(find(&pdf, b"CreationDate", 0).is_none());
        check_xref(&pdf);
        assert_eq!(pdf, sample_doc(), "output must be deterministic");
    }

    #[test]
    fn pdf_font_metrics() {
        for id in FontId::ALL {
            let f = Font::get(id);
            assert!(f.text_width("M", 10.0) > f.text_width("i", 10.0));
            let a = f.text_width("Hello world", 10.0);
            let b = f.text_width("Hello world", 20.0);
            assert!((b - 2.0 * a).abs() < 1e-3);
            for c in ' '..='~' {
                assert!(f.has_char(c), "{id:?} missing {c:?}");
            }
            for c in [
                'é', '–', '—', '“', '”', '‘', '’', '…', '•', '·', '×', 'Ā', 'ŵ',
            ] {
                assert!(f.has_char(c), "{id:?} missing {c:?}");
            }
            // The vendored subset lacks arrows and U+2212: drawn as ASCII substitutes.
            assert_eq!(f.text_width("→", 10.0), f.text_width("->", 10.0));
            assert_eq!(f.text_width("−", 10.0), f.text_width("-", 10.0));
            assert!(f.ascent(10.0) > 0.0 && f.descent(10.0) < 0.0);
            assert!(f.cap_height(10.0) > 5.0 && f.cap_height(10.0) < f.ascent(10.0));
            // missing chars measure as '?'
            assert_eq!(f.text_width("漢", 10.0), f.text_width("?", 10.0));
        }
        assert!(Font::get(FontId::Italic).italic_angle < 0.0);
        let lines = Font::get(FontId::Regular).wrap(
            "the quick brown fox jumps over the lazy dog",
            10.0,
            80.0,
        );
        assert!(lines.len() > 1);
        for l in &lines {
            assert!(Font::get(FontId::Regular).text_width(l, 10.0) <= 80.0);
        }
    }

    #[test]
    fn pdf_number_and_string_formatting() {
        assert_eq!(num(0.0), "0");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(1.5), "1.5");
        assert_eq!(num(-2.25), "-2.25");
        assert_eq!(num(841.89), "841.89");
        assert_eq!(num(0.0005), "0.001");
        assert_eq!(num(1e20), "9000000000000");
        assert_eq!(pdf_text_string("a(b)\\"), "(a\\(b\\)\\\\)");
        assert_eq!(pdf_text_string("é"), "<FEFF00E9>");
        assert_eq!(parse_string(b" (a\\(b\\)\\\\)").unwrap(), "a(b)\\");
        assert_eq!(parse_string(b"<FEFF00E9>").unwrap(), "é");
    }

    #[test]
    fn pdf_nested_outlines() {
        let mut doc = PdfDoc::new(A4.0, A4.1);
        for _ in 0..3 {
            doc.new_page();
        }
        doc.add_outline("A", 0, 0);
        doc.add_outline("A1", 0, 1);
        doc.add_outline("A1a", 1, 2);
        doc.add_outline("A2", 1, 1);
        doc.add_outline("B", 2, 0);
        doc.add_outline("Skip", 9, 2); // clamped to level 1, page clamped to last
        let pdf = doc.finish();
        assert_eq!(
            outline_titles(&pdf),
            vec!["A", "A1", "A1a", "A2", "B", "Skip"]
        );
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.contains("/Type /Outlines /First"));
        assert!(s.contains("/Count 6 >>"));
        check_xref(&pdf);
    }

    #[test]
    #[ignore]
    fn pdf_write_sample() {
        let dir = std::env::var("PDF_SAMPLE_DIR").unwrap_or_else(|_| ".".into());
        let path = std::path::Path::new(&dir).join("pdf-sample.pdf");
        std::fs::write(&path, sample_doc()).unwrap();
        eprintln!("wrote {}", path.display());
    }
}
