// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawing sheets as PDF 1.4 (docs/design/drafting.md §5).
//!
//! A small writer of our own: one page per sheet at its true paper size,
//! the page drawn in millimetres through one scaling matrix, uncompressed
//! content streams, and Roboto embedded as a subset of the glyphs the
//! drawing uses, so Turkish letters and the drafting signs (Ø, ±, °) print
//! on every reader.
//!
//! - Lines, polylines and circles are paths; arcs are cubic Bézier pieces of
//!   at most a quarter turn ([`sheet2d::arc_beziers`]).
//! - A pen sets the stroke colour, the line width in millimetres and the ISO
//!   128 dash pattern ([`sheet2d::dash_pattern`]). Continuous lines have
//!   round caps; dashed ones butt caps, so dashes keep their length.
//! - A solid area is filled by the even-odd rule (holes stay open); a
//!   hatched area is clipped to its loops and crossed by its hatch lines.
//! - Text is set in Roboto Regular (Apache License 2.0, bundled with the
//!   app: `crates/kangal-app/assets/fonts`), capitals as high as the text's
//!   height, turned by its angle about its anchor. The font is a Type 0 font
//!   with Identity-H encoding over a CIDFontType2 whose character ids are
//!   the glyph ids ([`super::ttf`] keeps them in the subset), with a
//!   ToUnicode map so the text can be searched and copied. The text is
//!   squeezed or widened (`Tz`) to the width the sheet's layout measured
//!   ([`sheet2d::text_width`]), so frames and leaders still fit it.

use super::sheet2d;
use super::ttf::Font;
use glam::DVec2;
use kangal_kernel::draw2d::{LineType, Pen, Prim, Sheet};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Roboto Regular 2.138, the app's UI font (Apache License 2.0; its
/// licence text is `crates/kangal-app/assets/fonts/LICENSE-Roboto.txt`).
pub(crate) const ROBOTO: &[u8] =
    include_bytes!("../../../kangal-app/assets/fonts/Roboto-Regular.ttf");

/// The PostScript name of the embedded font, after its subset tag.
const FONT_NAME: &str = "Roboto-Regular";

/// Points per millimetre (a point is 1/72 inch).
const PT_PER_MM: f64 = 72.0 / 25.4;

/// The paper of an empty or sizeless sheet: A4 landscape.
const DEFAULT_SIZE: DVec2 = DVec2::new(297.0, 210.0);

/// A number as PDF writes it: no exponent, at most four decimals, no
/// trailing zeros.
fn num(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    match s {
        "" | "-0" => "0".to_string(),
        s => s.to_string(),
    }
}

fn pt(p: DVec2) -> String {
    format!("{} {}", num(p.x), num(p.y))
}

/// A PDF text string (document information): a literal for ASCII, else
/// UTF-16 with its byte order mark, in hex.
fn text_string(text: &str) -> String {
    if text.is_ascii() {
        return literal(text);
    }
    let mut out = String::from("<FEFF");
    for u in text.encode_utf16() {
        let _ = write!(out, "{u:04X}");
    }
    out.push('>');
    out
}

/// The glyphs of the text written so far, for the subset and the maps.
struct Glyphs<'f> {
    font: Option<Font<'f>>,
    /// Glyph id to the character it was first used for.
    used: BTreeMap<u16, char>,
}

impl Glyphs<'_> {
    /// The glyph of `c`; a diameter sign the font lacks borrows Ø.
    fn of(&mut self, c: char) -> u16 {
        let Some(font) = &self.font else {
            return 0;
        };
        let mut g = font.glyph(c);
        if g == 0 && matches!(c, '⌀' | '∅') {
            g = font.glyph('Ø');
        }
        self.used.entry(g).or_insert(c);
        g
    }

    /// The font size giving capitals one unit high, per unit of height.
    fn size_per_height(&self) -> f64 {
        match &self.font {
            Some(f) => f.units_per_em() as f64 / f.cap_height().max(1) as f64,
            None => 1.0 / sheet2d::CAP_HEIGHT,
        }
    }

    /// The advance of glyph `g` as a fraction of the font size.
    fn width(&self, g: u16) -> f64 {
        match &self.font {
            Some(f) => f.advance(g) as f64 / f.units_per_em() as f64,
            None => 0.0,
        }
    }
}

/// A PDF literal string of `text` in WinAnsi: `(`, `)` and `\` escaped,
/// codes outside printable ASCII in octal.
fn literal(text: &str) -> String {
    let mut out = String::from("(");
    for c in text.chars() {
        let b = sheet2d::win_ansi(c);
        match b {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(b as char);
            }
            32..=126 => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out.push(')');
    out
}

/// The content stream state: the pen last set, so it is only written when
/// it changes.
struct Content<'g, 'f> {
    out: String,
    pen: Option<Pen>,
    fill: Option<[u8; 3]>,
    glyphs: &'g mut Glyphs<'f>,
}

impl Content<'_, '_> {
    fn colour(c: [u8; 3]) -> String {
        format!(
            "{} {} {}",
            num(c[0] as f64 / 255.0),
            num(c[1] as f64 / 255.0),
            num(c[2] as f64 / 255.0)
        )
    }

    fn set_pen(&mut self, pen: &Pen) {
        if self.pen.as_ref() == Some(pen) {
            return;
        }
        let dashes = sheet2d::dash_pattern(pen.line, pen.width);
        let dashes: Vec<String> = dashes.iter().map(|d| num(*d)).collect();
        let cap = if pen.line == LineType::Continuous {
            1
        } else {
            0
        };
        let _ = writeln!(
            self.out,
            "{} RG {} w {cap} J [{}] 0 d",
            Content::colour(pen.color),
            num(pen.width.max(0.0)),
            dashes.join(" ")
        );
        self.pen = Some(*pen);
    }

    fn set_fill(&mut self, c: [u8; 3]) {
        if self.fill != Some(c) {
            let _ = writeln!(self.out, "{} rg", Content::colour(c));
            self.fill = Some(c);
        }
    }

    fn ring(&mut self, points: &[DVec2], closed: bool) {
        let Some((first, rest)) = points.split_first() else {
            return;
        };
        let _ = writeln!(self.out, "{} m", pt(*first));
        for p in rest {
            let _ = writeln!(self.out, "{} l", pt(*p));
        }
        if closed {
            self.out.push_str("h\n");
        }
    }

    fn arc(&mut self, center: DVec2, radius: f64, start: f64, sweep: f64) {
        let pieces = sheet2d::arc_beziers(center, radius, start, sweep);
        if let Some(first) = pieces.first() {
            let _ = writeln!(self.out, "{} m", pt(first[0]));
        }
        for [_, c1, c2, p3] in pieces {
            let _ = writeln!(self.out, "{} {} {} c", pt(c1), pt(c2), pt(p3));
        }
    }

    fn prim(&mut self, prim: &Prim, pen: &Pen) {
        match prim {
            Prim::Line { a, b } => {
                self.set_pen(pen);
                let _ = writeln!(self.out, "{} m {} l S", pt(*a), pt(*b));
            }
            Prim::Arc {
                center,
                radius,
                start,
                end,
            } => {
                self.set_pen(pen);
                self.arc(*center, *radius, *start, sheet2d::sweep(*start, *end));
                self.out.push_str("S\n");
            }
            Prim::Circle { center, radius } => {
                self.set_pen(pen);
                self.arc(*center, *radius, 0.0, std::f64::consts::TAU);
                self.out.push_str("h S\n");
            }
            Prim::Polyline { points, closed } => {
                if points.len() >= 2 {
                    self.set_pen(pen);
                    self.ring(points, *closed);
                    self.out.push_str("S\n");
                }
            }
            Prim::Area { loops, pattern } => {
                let loops: Vec<&Vec<DVec2>> = loops.iter().filter(|l| l.len() >= 3).collect();
                if loops.is_empty() {
                    return;
                }
                match pattern {
                    None => {
                        self.set_fill(pen.color);
                        for l in &loops {
                            self.ring(l, true);
                        }
                        self.out.push_str("f*\n");
                    }
                    Some((angle, spacing)) => {
                        // Clipped to the area: the hatch ends exactly on its
                        // boundary, wherever the lines were cut.
                        self.out.push_str("q\n");
                        for l in &loops {
                            self.ring(l, true);
                        }
                        self.out.push_str("W* n\n");
                        // The pen is set inside q ... Q: forget it after.
                        let solid = Pen {
                            line: LineType::Continuous,
                            ..*pen
                        };
                        self.set_pen(&solid);
                        let owned: Vec<Vec<DVec2>> = loops.iter().map(|l| (*l).clone()).collect();
                        for (a, b) in sheet2d::hatch_lines(&owned, *angle, *spacing) {
                            let _ = writeln!(self.out, "{} m {} l", pt(a), pt(b));
                        }
                        self.out.push_str("S\nQ\n");
                        self.pen = None;
                        self.fill = None;
                    }
                }
            }
            Prim::Text {
                at,
                height,
                angle,
                anchor,
                text,
            } => {
                if text.is_empty() || *height <= 0.0 {
                    return;
                }
                self.set_fill(pen.color);
                let width = sheet2d::text_width(text, *height);
                let o = sheet2d::text_origin(*at, *height, *angle, *anchor, width);
                let (c, s) = (angle.cos(), angle.sin());
                let size = height * self.glyphs.size_per_height();
                let mut hex = String::from("<");
                let mut own = 0.0;
                for ch in text.chars() {
                    let g = self.glyphs.of(ch);
                    own += self.glyphs.width(g) * size;
                    let _ = write!(hex, "{g:04X}");
                }
                hex.push('>');
                // The layout measured the text: fit Roboto's width to it.
                let scale = if own > 1e-9 && width > 0.0 {
                    100.0 * width / own
                } else {
                    100.0
                };
                let _ = writeln!(
                    self.out,
                    "BT /F1 {} Tf {} Tz {} {} {} {} {} Tm {hex} Tj ET",
                    num(size),
                    num(scale),
                    num(c),
                    num(s),
                    num(-s),
                    num(c),
                    pt(o),
                );
            }
        }
    }
}

/// The content stream of one sheet, in millimetres (the page matrix scales
/// them to points).
fn content(sheet: &Sheet, glyphs: &mut Glyphs) -> String {
    let mut c = Content {
        out: String::new(),
        pen: None,
        fill: None,
        glyphs,
    };
    let _ = writeln!(c.out, "{0} 0 0 {0} 0 0 cm 1 j", num(PT_PER_MM));
    for s in &sheet.strokes {
        c.prim(&s.prim, &s.pen);
    }
    c.out
}

/// A stream object of `data` with `extra` entries in its dictionary.
fn stream_object(extra: &str, data: &[u8]) -> Vec<u8> {
    let mut obj = format!("<< /Length {}{extra} >>\nstream\n", data.len()).into_bytes();
    obj.extend_from_slice(data);
    obj.extend_from_slice(b"\nendstream");
    obj
}

/// Six capitals naming the subset (PDF 1.4, 5.5.3), from the glyphs in it.
fn subset_tag(used: &BTreeMap<u16, char>) -> String {
    let mut h: u32 = 2_166_136_261;
    for g in used.keys() {
        for b in g.to_be_bytes() {
            h = (h ^ b as u32).wrapping_mul(16_777_619);
        }
    }
    (0..6)
        .map(|i| (b'A' + ((h >> (5 * i)) % 26) as u8) as char)
        .collect()
}

/// The ToUnicode map: each glyph id to the character it stands for.
fn to_unicode(used: &BTreeMap<u16, char>) -> String {
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let pairs: Vec<(&u16, &char)> = used.iter().filter(|(g, _)| **g != 0).collect();
    for block in pairs.chunks(100) {
        let _ = writeln!(out, "{} beginbfchar", block.len());
        for (g, c) in block {
            let mut units = [0u16; 2];
            let hex: String = c
                .encode_utf16(&mut units)
                .iter()
                .map(|u| format!("{u:04X}"))
                .collect();
            let _ = writeln!(out, "<{g:04X}> <{hex}>");
        }
        out.push_str("endbfchar\n");
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    out
}

/// Objects 3 and 5 to 8: the Type 0 font, its CIDFontType2, the font
/// descriptor, the embedded subset and the ToUnicode map. Without the font
/// (the bundled one always parses: a safety net) Helvetica stands in and
/// 5 to 8 are null.
fn font_objects(glyphs: &Glyphs) -> Vec<Vec<u8>> {
    let Some(font) = &glyphs.font else {
        let mut out = vec![b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec()];
        out.extend(std::iter::repeat_n(b"null".to_vec(), 4));
        return out;
    };
    let name = format!("{}+{FONT_NAME}", subset_tag(&glyphs.used));
    let em = font.units_per_em() as f64;
    let thousandths = |v: i32| num((v as f64 * 1000.0 / em).round());
    let widths: Vec<String> = glyphs
        .used
        .keys()
        .map(|&g| format!("{g} [{}]", thousandths(font.advance(g) as i32)))
        .collect();
    let [x0, y0, x1, y1] = font.bbox().map(i32::from);
    let (ascent, descent) = font.ascent_descent();
    let used: BTreeSet<u16> = glyphs.used.keys().copied().collect();
    let program = font.subset(&used);
    vec![
        format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H \
             /DescendantFonts [5 0 R] /ToUnicode 8 0 R >>"
        )
        .into_bytes(),
        format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} \
             /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
             /FontDescriptor 6 0 R /DW {} /W [{}] /CIDToGIDMap /Identity >>",
            thousandths(font.advance(0) as i32),
            widths.join(" ")
        )
        .into_bytes(),
        format!(
            "<< /Type /FontDescriptor /FontName /{name} /Flags 32 \
             /FontBBox [{} {} {} {}] /ItalicAngle 0 /Ascent {} /Descent {} \
             /CapHeight {} /StemV 80 /FontFile2 7 0 R >>",
            thousandths(x0),
            thousandths(y0),
            thousandths(x1),
            thousandths(y1),
            thousandths(ascent as i32),
            thousandths(descent as i32),
            thousandths(font.cap_height() as i32),
        )
        .into_bytes(),
        stream_object(&format!(" /Length1 {}", program.len()), &program),
        stream_object("", to_unicode(&glyphs.used).as_bytes()),
    ]
}

/// `sheet` in black: every line, text and area. What is as good as white
/// stays white: it is there to cover what lies under it.
pub fn in_black(sheet: &Sheet) -> Sheet {
    let mut out = sheet.clone();
    for s in &mut out.strokes {
        let white = s.pen.color.iter().all(|c| *c >= 250);
        s.pen.color = if white { [255; 3] } else { [0; 3] };
    }
    out
}

/// The PDF of `sheets`, one page each, in order; `title` goes into the
/// document information. No sheets give one empty A4 landscape page.
pub fn write(sheets: &[Sheet], title: &str) -> Vec<u8> {
    write_about(sheets, title, "")
}

/// [`write`] with what the file is about besides its title (`""`: nothing).
pub fn write_about(sheets: &[Sheet], title: &str, subject: &str) -> Vec<u8> {
    let empty = [Sheet::default()];
    let sheets = if sheets.is_empty() {
        &empty[..]
    } else {
        sheets
    };
    // The content first: it decides which glyphs the font subset holds.
    let mut glyphs = Glyphs {
        font: Font::parse(ROBOTO).filter(Font::embeddable),
        used: BTreeMap::new(),
    };
    let contents: Vec<String> = sheets.iter().map(|s| content(s, &mut glyphs)).collect();

    // Objects: 1 catalog, 2 page tree, 3 font, 4 information, 5 to 8 the
    // font's parts, then a page and its content stream per sheet.
    const FIRST_PAGE: usize = 9;
    let mut objects: Vec<Vec<u8>> = Vec::new();
    let kids: Vec<String> = (0..sheets.len())
        .map(|i| format!("{} 0 R", FIRST_PAGE + 2 * i))
        .collect();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            sheets.len()
        )
        .into_bytes(),
    );
    let mut fonts = font_objects(&glyphs).into_iter();
    objects.extend(fonts.next());
    let subject = match subject {
        "" => String::new(),
        s => format!(" /Subject {}", text_string(s)),
    };
    objects.push(
        format!(
            "<< /Title {}{subject} /Producer {} >>",
            text_string(title),
            literal(&format!(
                "{} {}",
                kangal_base::name::SHOWN,
                env!("CARGO_PKG_VERSION")
            ))
        )
        .into_bytes(),
    );
    objects.extend(fonts);
    for (i, (sheet, stream)) in sheets.iter().zip(&contents).enumerate() {
        let size = if sheet.size.x > 0.0 && sheet.size.y > 0.0 {
            sheet.size
        } else {
            DEFAULT_SIZE
        };
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] \
                 /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                num(size.x * PT_PER_MM),
                num(size.y * PT_PER_MM),
                FIRST_PAGE + 1 + 2 * i
            )
            .into_bytes(),
        );
        objects.push(stream_object("", stream.as_bytes()));
    }

    // A binary comment on the second line tells transfer tools the file is
    // binary (PDF 1.4, 7.5.2).
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(obj);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for o in offsets {
        // Each entry is exactly 20 bytes, ending in space and line feed.
        let _ = write!(table, "{o:010} 00000 n \n");
    }
    let _ = write!(
        table,
        "trailer\n<< /Size {} /Root 1 0 R /Info 4 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.extend_from_slice(table.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::sheet2d::sample_sheet;

    #[test]
    fn a_sheet_in_black_has_no_other_colour() {
        let mut sheet = sample_sheet();
        sheet.strokes[0].pen.color = [200, 30, 0];
        sheet.strokes[1].pen.color = [255, 255, 255];
        let black = in_black(&sheet);
        assert_eq!(black.strokes[1].pen.color, [255; 3]);
        assert!((black.strokes.iter().enumerate()).all(|(i, s)| i == 1 || s.pen.color == [0; 3]));
        assert_eq!(black.strokes.len(), sheet.strokes.len());
        assert_eq!(black.strokes[0].pen.width, sheet.strokes[0].pen.width);
    }

    /// The file as text, one character per byte (non-ASCII bytes as `?`), so
    /// byte offsets index it.
    fn text(bytes: &[u8]) -> String {
        bytes
            .iter()
            .map(|&b| if b.is_ascii() { b as char } else { '?' })
            .collect()
    }

    #[test]
    fn a_sheet_becomes_one_page_at_paper_size_with_a_valid_xref() {
        let pdf = write(&[sample_sheet(), sample_sheet()], "Bracket");
        let s = text(&pdf);
        assert!(s.starts_with("%PDF-1.4"));
        assert!(s.ends_with("%%EOF\n"));
        assert!(s.contains("/Count 2"));
        // A4 landscape: 297 x 210 mm in points.
        assert!(s.contains("/MediaBox [0 0 841.8898 595.2756]"));
        // Every xref offset points at its object.
        let start: usize = s
            .rsplit("startxref\n")
            .next()
            .and_then(|t| t.lines().next())
            .and_then(|n| n.parse().ok())
            .unwrap();
        let table = &s[start..];
        assert!(table.starts_with("xref\n0 13\n"));
        for (i, line) in table.lines().skip(3).take(12).enumerate() {
            assert_eq!(line.len() + 1, 20);
            let at: usize = line[..10].parse().unwrap();
            assert!(
                s[at..].starts_with(&format!("{} 0 obj", i + 1)),
                "object {}",
                i + 1
            );
        }
        // Stream lengths are exact.
        for part in s.split("<< /Length ").skip(1) {
            let (n, rest) = part.split_once(" >>\nstream\n").unwrap();
            let n: usize = n.split(' ').next().unwrap().parse().unwrap();
            assert!(rest[n..].starts_with("\nendstream"));
        }
    }

    #[test]
    fn pens_text_and_areas_are_written() {
        let s = text(&write(&[sample_sheet()], "t"));
        // ISO dashes at 0.25 mm: 3 and 0.75; chain at 0.25 (thinner counts
        // as 0.25): 6 0.75 0.125 0.75.
        assert!(s.contains("[3 0.75] 0 d"));
        assert!(s.contains("[6 0.75 0.125 0.75] 0 d"));
        // Roboto embedded as a subset, with widths and a ToUnicode map.
        assert!(s.contains("+Roboto-Regular /Encoding /Identity-H"));
        assert!(s.contains("/Subtype /CIDFontType2"));
        assert!(s.contains("/FontFile2 7 0 R"));
        assert!(s.contains("/CIDToGIDMap /Identity"));
        assert!(!s.contains("/Helvetica"));
        let font = Font::parse(ROBOTO).unwrap();
        let hex: String = "Bracket"
            .chars()
            .map(|c| format!("{:04X}", font.glyph(c)))
            .collect();
        assert!(s.contains(&format!("<{hex}> Tj")));
        // Ø and ° are glyphs of the font, mapped back to their characters.
        for c in ['Ø', '°'] {
            let g = font.glyph(c);
            assert_ne!(g, 0);
            assert!(s.contains(&format!("<{g:04X}> <{:04X}>", c as u32)), "{c}");
        }
        assert!(s.contains("W* n"));
        assert!(s.contains("f*"));
        assert!(s.contains(" c\n"));
        assert_eq!(num(-0.00001), "0");
        assert_eq!(num(2.5), "2.5");
        assert_eq!(literal("a(b)\\"), "(a\\(b\\)\\\\)");
    }

    #[test]
    fn turkish_text_is_embedded_and_titles_are_unicode() {
        let mut sheet = Sheet::default();
        sheet.strokes.push(kangal_kernel::draw2d::Stroke {
            prim: Prim::Text {
                at: DVec2::new(10.0, 10.0),
                height: 3.5,
                angle: 0.0,
                anchor: kangal_kernel::draw2d::Anchor::BottomLeft,
                text: "Şaft Ğ İ ı ±0,1".into(),
            },
            pen: Pen::default(),
        });
        let s = text(&write(&[sheet], "Çizim"));
        assert!(s.contains("/Title <FEFF00C7"));
        let font = Font::parse(ROBOTO).unwrap();
        for c in "ŞĞİı±".chars() {
            let pair = format!("<{:04X}> <{:04X}>", font.glyph(c), c as u32);
            assert!(s.contains(&pair), "{c}");
        }
        // The embedded program is a subset, much smaller than the font.
        let at = s.find("/Length1 ").unwrap();
        let n: usize = s[at + 9..].split(' ').next().unwrap().parse().unwrap();
        assert!(n < ROBOTO.len() / 4, "{n}");
    }

    #[test]
    fn no_sheet_gives_an_empty_a4_page() {
        let s = text(&write(&[], ""));
        assert!(s.contains("/Count 1"));
        assert!(s.contains("/MediaBox [0 0 841.8898 595.2756]"));
    }
}
