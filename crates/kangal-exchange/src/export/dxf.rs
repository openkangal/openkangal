// SPDX-License-Identifier: AGPL-3.0-or-later
//! A drawing sheet as ASCII DXF, release 2000 (AC1015), in millimetres
//! (docs/design/drafting.md §5). Reading DXF back is [`super::dxf_import`].
//!
//! A DXF file is a list of pairs, a group code line and a value line. The
//! writer emits the parts a reader of release 2000 expects: a header with the
//! release, the units and the extents; the tables (line types, layers, a
//! text style, the application id and the two block records) with handles
//! and owners; the model and paper space blocks; the entities; and the
//! named-object dictionary. The sheet lies in model space at 1:1, its paper
//! corner at the origin.
//!
//! - Layers: `VISIBLE`, `HIDDEN`, `AXIS`, `PHANTOM` (by the pen's line type),
//!   `MARK` (lines on a sheet that are not cut), `HATCH` (areas) and `TEXT`. Each layer carries its line type, so
//!   entities draw `BYLAYER`.
//! - Line types `DASHED`, `CENTER` and `PHANTOM` are the ISO 128 patterns
//!   for a 0.5 mm pen ([`super::sheet2d::dash_pattern`]).
//! - Pen widths are lineweights (group 370, rounded to the standard set),
//!   colours other than black the nearest basic AutoCAD colour index.
//! - LINE, ARC, CIRCLE, LWPOLYLINE, TEXT, and HATCH (a user-defined pattern
//!   of one line family, or SOLID) with polyline boundary paths.
//! - Dimensions given as such ([`dims`]) are DIMENSION entities on the layer
//!   `DIMENSION`, each with its picture.
//! - The file is plain ASCII: text outside it is written as `\U+XXXX`.

pub mod cut;
pub mod dims;
mod outline;

pub use outline::{write_outline, Layer, Outline};

use super::sheet2d;
use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, LineType, Pen, Prim, Sheet};
use std::fmt::Write as _;

/// The layer of a stroke.
pub fn layer_of(prim: &Prim, pen: &Pen) -> &'static str {
    match prim {
        Prim::Text { .. } => "TEXT",
        Prim::Area { .. } => "HATCH",
        _ => match pen.line {
            LineType::Continuous => "VISIBLE",
            LineType::Dashed => "HIDDEN",
            LineType::Chain => "AXIS",
            LineType::Phantom => "PHANTOM",
            LineType::Mark => "MARK",
        },
    }
}

/// The layers: name, line type, default lineweight (1/100 mm).
const LAYERS: [(&str, &str, i32); 8] = [
    ("VISIBLE", "CONTINUOUS", 50),
    ("HIDDEN", "DASHED", 25),
    ("AXIS", "CENTER", 18),
    ("PHANTOM", "PHANTOM", 18),
    ("MARK", "CONTINUOUS", 18),
    ("HATCH", "CONTINUOUS", 18),
    ("TEXT", "CONTINUOUS", 25),
    (dims::LAYER, "CONTINUOUS", 25),
];

/// The lineweights DXF allows, in 1/100 mm.
const LINEWEIGHTS: [i32; 24] = [
    0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200,
    211,
];

/// The basic AutoCAD colour indices and their colours (7 is black on a
/// white sheet).
const COLOURS: [(i32, [u8; 3]); 9] = [
    (1, [255, 0, 0]),
    (2, [255, 255, 0]),
    (3, [0, 255, 0]),
    (4, [0, 255, 255]),
    (5, [0, 0, 255]),
    (6, [255, 0, 255]),
    (7, [0, 0, 0]),
    (8, [128, 128, 128]),
    (9, [192, 192, 192]),
];

/// The nearest basic colour index of `c`.
pub fn colour_index(c: [u8; 3]) -> i32 {
    let d = |a: [u8; 3]| -> i32 { (0..3).map(|i| (a[i] as i32 - c[i] as i32).pow(2)).sum() };
    COLOURS
        .iter()
        .min_by_key(|(_, rgb)| d(*rgb))
        .map_or(7, |(i, _)| *i)
}

/// The colour of a basic colour index (other indices as black).
pub fn index_colour(i: i32) -> [u8; 3] {
    COLOURS
        .iter()
        .find(|(n, _)| *n == i)
        .map_or([0, 0, 0], |(_, c)| *c)
}

fn lineweight(width: f64) -> i32 {
    let w = (width * 100.0).round() as i32;
    *LINEWEIGHTS
        .iter()
        .min_by_key(|l| (*l - w).abs())
        .unwrap_or(&25)
}

fn num(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    match s {
        "" | "-0" => "0".to_string(),
        s => s.to_string(),
    }
}

/// Text as DXF keeps it: ASCII, other characters as `\U+XXXX`.
fn dxf_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            ' '..='~' => out.push(c),
            c if (c as u32) < 0x10000 => {
                let _ = write!(out, "\\U+{:04X}", c as u32);
            }
            _ => out.push('?'),
        }
    }
    out
}

struct Writer {
    out: String,
    handle: u32,
}

impl Writer {
    fn pair(&mut self, code: i32, value: impl std::fmt::Display) {
        let _ = write!(self.out, "{code:>3}\r\n{value}\r\n");
    }

    fn real(&mut self, code: i32, v: f64) {
        self.pair(code, num(v));
    }

    /// A number without a unit (a knot, a weight, an angle in radians),
    /// where six decimals are too few.
    fn fine(&mut self, code: i32, v: f64) {
        self.pair(code, if v.is_finite() { v } else { 0.0 });
    }

    fn point(&mut self, code: i32, p: DVec2) {
        self.real(code, p.x);
        self.real(code + 10, p.y);
        self.real(code + 20, 0.0);
    }

    /// A new handle (hexadecimal).
    fn next(&mut self) -> String {
        self.handle += 1;
        format!("{:X}", self.handle)
    }

    /// Starts an object with a new handle and its owner; returns the handle.
    fn object(&mut self, kind: &str, owner: &str) -> String {
        let h = self.next();
        self.pair(0, kind);
        self.pair(5, &h);
        self.pair(330, owner);
        h
    }

    fn table(&mut self, name: &str, count: usize) -> String {
        let h = self.object("TABLE", "0");
        self.pair(2, name);
        self.pair(100, "AcDbSymbolTable");
        self.pair(70, count);
        h
    }

    fn record(&mut self, kind: &str, owner: &str, subclass: &str, name: &str) -> String {
        let h = self.object(kind, owner);
        self.pair(100, "AcDbSymbolTableRecord");
        self.pair(100, subclass);
        self.pair(2, name);
        self.pair(70, 0);
        h
    }

    fn entity(&mut self, kind: &str, owner: &str, layer: &str, pen: &Pen, paper: bool) {
        self.object(kind, owner);
        self.pair(100, "AcDbEntity");
        if paper {
            self.pair(67, 1);
        }
        self.pair(8, layer);
        if pen.color != [0, 0, 0] {
            self.pair(62, colour_index(pen.color));
        }
        self.pair(370, lineweight(pen.width));
    }
}

/// A line type's elements as DXF wants them: dashes positive, gaps negative,
/// dots as 0.
fn elements(line: LineType) -> Vec<f64> {
    sheet2d::dash_pattern(line, 0.5)
        .iter()
        .enumerate()
        .map(|(i, d)| {
            if i % 2 == 1 {
                -d
            } else if *d <= 0.25 {
                0.0
            } else {
                *d
            }
        })
        .collect()
}

/// The DXF of `sheet`.
pub fn write(sheet: &Sheet) -> String {
    write_with(sheet, &[])
}

/// The DXF of `sheet` with `dims` besides its strokes.
pub fn write_with(sheet: &Sheet, dims: &[dims::Dim]) -> String {
    let size = if sheet.size.x > 0.0 && sheet.size.y > 0.0 {
        sheet.size
    } else {
        DVec2::new(297.0, 210.0)
    };
    let frame = Frame {
        what: concat!(kangal_base::name::shown!(), " drawing sheet, millimetres"),
        layers: &LAYERS,
        units: 4,
        corners: [DVec2::ZERO, size],
    };
    let styles = dims::styles(dims);
    compose(&frame, dims, |w, model| {
        for s in &sheet.strokes {
            entity(w, model, &s.prim, &s.pen);
        }
        dims::write_entities(w, dims, &styles, model);
    })
}

/// What stands round the entities of a file.
struct Frame<'a> {
    /// The comment at its head.
    what: &'a str,
    /// Name, line type, lineweight (1/100 mm).
    layers: &'a [(&'a str, &'a str, i32)],
    /// The code of `$INSUNITS`.
    units: i32,
    /// The corners of the box round the entities.
    corners: [DVec2; 2],
}

/// A file with the entities that `fill` writes into model space, and what
/// `dims` need besides.
fn compose(frame: &Frame, dims: &[dims::Dim], fill: impl FnOnce(&mut Writer, &str)) -> String {
    let mut w = Writer {
        out: String::new(),
        handle: 0x10,
    };

    // Tables, blocks, entities and objects go into `body`; the header,
    // which needs the last handle, is written in front of it at the end.
    w.pair(0, "SECTION");
    w.pair(2, "CLASSES");
    w.pair(0, "ENDSEC");
    w.pair(0, "SECTION");
    w.pair(2, "TABLES");

    w.table("VPORT", 0);
    w.pair(0, "ENDTAB");

    let types = [
        ("BYBLOCK", "", LineType::Continuous),
        ("BYLAYER", "", LineType::Continuous),
        ("CONTINUOUS", "Solid line", LineType::Continuous),
        ("DASHED", "ISO dashed __ __ __", LineType::Dashed),
        ("CENTER", "ISO long dash dot ____ . ____", LineType::Chain),
        (
            "PHANTOM",
            "ISO long dash double dot ____ .. ____",
            LineType::Phantom,
        ),
    ];
    let t = w.table("LTYPE", types.len());
    for (name, description, line) in types {
        w.record("LTYPE", &t, "AcDbLinetypeTableRecord", name);
        w.pair(3, description);
        w.pair(72, 65);
        let e = elements(line);
        w.pair(73, e.len());
        w.real(40, e.iter().map(|x| x.abs()).sum());
        for x in e {
            w.real(49, x);
            w.pair(74, 0);
        }
    }
    w.pair(0, "ENDTAB");

    let t = w.table("LAYER", frame.layers.len() + 1);
    for (name, ltype, weight) in [("0", "CONTINUOUS", -3)].iter().chain(frame.layers) {
        w.record("LAYER", &t, "AcDbLayerTableRecord", name);
        w.pair(62, 7);
        w.pair(6, ltype);
        w.pair(370, weight);
    }
    w.pair(0, "ENDTAB");

    let t = w.table("STYLE", 1);
    let written_in = w.record("STYLE", &t, "AcDbTextStyleTableRecord", "STANDARD");
    w.real(40, 0.0);
    w.real(41, 1.0);
    w.real(50, 0.0);
    w.pair(71, 0);
    w.real(42, 2.5);
    w.pair(3, "txt");
    w.pair(4, "");
    w.pair(0, "ENDTAB");

    for name in ["VIEW", "UCS"] {
        w.table(name, 0);
        w.pair(0, "ENDTAB");
    }
    let t = w.table("APPID", 1);
    w.record("APPID", &t, "AcDbRegAppTableRecord", "ACAD");
    w.pair(0, "ENDTAB");

    dims::write_styles(&mut w, &dims::styles(dims), &written_in);

    let t = w.table("BLOCK_RECORD", 2 + dims.len());
    let model = w.record("BLOCK_RECORD", &t, "AcDbBlockTableRecord", "*Model_Space");
    let paper = w.record("BLOCK_RECORD", &t, "AcDbBlockTableRecord", "*Paper_Space");
    let mut pictures = Vec::with_capacity(dims.len());
    for k in 0..dims.len() {
        let name = dims::block_name(k);
        pictures.push(w.record("BLOCK_RECORD", &t, "AcDbBlockTableRecord", &name));
    }
    w.pair(0, "ENDTAB");
    w.pair(0, "ENDSEC");

    w.pair(0, "SECTION");
    w.pair(2, "BLOCKS");
    for (name, owner, in_paper) in [
        ("*Model_Space", &model, false),
        ("*Paper_Space", &paper, true),
    ] {
        w.object("BLOCK", owner);
        w.pair(100, "AcDbEntity");
        if in_paper {
            w.pair(67, 1);
        }
        w.pair(8, "0");
        w.pair(100, "AcDbBlockBegin");
        w.pair(2, name);
        w.pair(70, 0);
        w.point(10, DVec2::ZERO);
        w.pair(3, name);
        w.pair(1, "");
        w.object("ENDBLK", owner);
        w.pair(100, "AcDbEntity");
        if in_paper {
            w.pair(67, 1);
        }
        w.pair(8, "0");
        w.pair(100, "AcDbBlockEnd");
    }
    dims::write_pictures(&mut w, dims, &pictures);
    w.pair(0, "ENDSEC");

    w.pair(0, "SECTION");
    w.pair(2, "ENTITIES");
    fill(&mut w, &model);
    w.pair(0, "ENDSEC");

    w.pair(0, "SECTION");
    w.pair(2, "OBJECTS");
    let root = w.next();
    let group = w.next();
    w.pair(0, "DICTIONARY");
    w.pair(5, &root);
    w.pair(330, "0");
    w.pair(100, "AcDbDictionary");
    w.pair(281, 1);
    w.pair(3, "ACAD_GROUP");
    w.pair(350, &group);
    w.pair(0, "DICTIONARY");
    w.pair(5, &group);
    w.pair(330, &root);
    w.pair(100, "AcDbDictionary");
    w.pair(281, 1);
    w.pair(0, "ENDSEC");
    w.pair(0, "EOF");

    let body = std::mem::take(&mut w.out);
    w.pair(999, frame.what);
    w.pair(0, "SECTION");
    w.pair(2, "HEADER");
    w.pair(9, "$ACADVER");
    w.pair(1, "AC1015");
    w.pair(9, "$DWGCODEPAGE");
    w.pair(3, "ANSI_1252");
    w.pair(9, "$HANDSEED");
    w.pair(5, format!("{:X}", w.handle + 1));
    w.pair(9, "$INSUNITS");
    w.pair(70, frame.units);
    w.pair(9, "$MEASUREMENT");
    w.pair(70, i32::from(!matches!(frame.units, 1 | 2)));
    w.pair(9, "$LTSCALE");
    w.real(40, 1.0);
    for (name, p) in [
        ("$EXTMIN", frame.corners[0]),
        ("$EXTMAX", frame.corners[1]),
        ("$LIMMIN", frame.corners[0]),
        ("$LIMMAX", frame.corners[1]),
    ] {
        w.pair(9, name);
        if name.starts_with("$LIM") {
            w.real(10, p.x);
            w.real(20, p.y);
        } else {
            w.point(10, p);
        }
    }
    w.pair(0, "ENDSEC");
    w.out.push_str(&body);
    w.out
}

fn entity(w: &mut Writer, owner: &str, prim: &Prim, pen: &Pen) {
    entity_on(w, owner, layer_of(prim, pen), prim, pen);
}

fn entity_on(w: &mut Writer, owner: &str, layer: &str, prim: &Prim, pen: &Pen) {
    match prim {
        Prim::Line { a, b } => {
            w.entity("LINE", owner, layer, pen, false);
            w.pair(100, "AcDbLine");
            w.point(10, *a);
            w.point(11, *b);
        }
        Prim::Circle { center, radius } => {
            w.entity("CIRCLE", owner, layer, pen, false);
            w.pair(100, "AcDbCircle");
            w.point(10, *center);
            w.real(40, *radius);
        }
        Prim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            w.entity("ARC", owner, layer, pen, false);
            w.pair(100, "AcDbCircle");
            w.point(10, *center);
            w.real(40, *radius);
            w.pair(100, "AcDbArc");
            w.real(50, start.to_degrees().rem_euclid(360.0));
            w.real(51, end.to_degrees().rem_euclid(360.0));
        }
        Prim::Polyline { points, closed } => {
            if points.len() < 2 {
                return;
            }
            w.entity("LWPOLYLINE", owner, layer, pen, false);
            w.pair(100, "AcDbPolyline");
            w.pair(90, points.len());
            w.pair(70, if *closed { 1 } else { 0 });
            for p in points {
                w.real(10, p.x);
                w.real(20, p.y);
            }
        }
        Prim::Text {
            at,
            height,
            angle,
            anchor,
            text,
        } => {
            // 72 / 73: horizontal and vertical justification. A justified
            // text also needs its first point; readers recompute it, but
            // ours is the Helvetica estimate the layout uses.
            let (h, v) = match anchor {
                Anchor::BottomLeft => (0, 0),
                Anchor::BottomCenter => (1, 0),
                Anchor::Center => (1, 2),
                Anchor::TopLeft => (0, 3),
            };
            let width = sheet2d::text_width(text, *height);
            let first = sheet2d::text_origin(*at, *height, *angle, *anchor, width);
            w.entity("TEXT", owner, layer, pen, false);
            w.pair(100, "AcDbText");
            w.point(10, first);
            w.real(40, *height);
            w.pair(1, dxf_text(text));
            w.real(50, angle.to_degrees().rem_euclid(360.0));
            w.pair(7, "STANDARD");
            if (h, v) != (0, 0) {
                w.pair(72, h);
                w.point(11, *at);
            }
            w.pair(100, "AcDbText");
            if v != 0 {
                w.pair(73, v);
            }
        }
        Prim::Area { loops, pattern } => {
            let loops: Vec<&Vec<DVec2>> = loops.iter().filter(|l| l.len() >= 3).collect();
            if loops.is_empty() {
                return;
            }
            w.entity("HATCH", owner, layer, pen, false);
            w.pair(100, "AcDbHatch");
            w.point(10, DVec2::ZERO);
            w.real(210, 0.0);
            w.real(220, 0.0);
            w.real(230, 1.0);
            w.pair(2, if pattern.is_some() { "_USER" } else { "SOLID" });
            w.pair(70, if pattern.is_some() { 0 } else { 1 });
            w.pair(71, 0);
            w.pair(91, loops.len());
            for (i, l) in loops.iter().enumerate() {
                // 2: a polyline path; 1 and 16: the outer one.
                w.pair(92, if i == 0 { 2 | 1 | 16 } else { 2 });
                w.pair(72, 0);
                w.pair(73, 1);
                w.pair(93, l.len());
                for p in l.iter() {
                    w.real(10, p.x);
                    w.real(20, p.y);
                }
                w.pair(97, 0);
            }
            // Odd parity: holes stay open.
            w.pair(75, 0);
            match pattern {
                None => w.pair(76, 1),
                Some((angle, spacing)) => {
                    // A user-defined pattern: one family of lines at the
                    // angle, `spacing` apart.
                    w.pair(76, 0);
                    w.real(52, angle.to_degrees());
                    w.real(41, *spacing);
                    w.pair(77, 0);
                    w.pair(78, 1);
                    w.real(53, angle.to_degrees());
                    w.real(43, 0.0);
                    w.real(44, 0.0);
                    w.real(45, -angle.sin() * spacing);
                    w.real(46, angle.cos() * spacing);
                    w.pair(79, 0);
                }
            }
            w.pair(98, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::sheet2d::sample_sheet;

    fn pairs(text: &str) -> Vec<(i32, String)> {
        let lines: Vec<&str> = text.split("\r\n").collect();
        lines
            .chunks_exact(2)
            .map(|c| (c[0].trim().parse().unwrap(), c[1].to_string()))
            .collect()
    }

    #[test]
    fn a_sheet_is_a_release_2000_dxf_with_layers_and_line_types() {
        let s = write(&sample_sheet());
        let p = pairs(&s);
        assert_eq!(p.last().unwrap(), &(0, "EOF".to_string()));
        let has = |code: i32, v: &str| p.iter().any(|(c, x)| *c == code && x == v);
        assert!(has(1, "AC1015"));
        assert!(has(70, "4"));
        for layer in ["VISIBLE", "HIDDEN", "AXIS", "PHANTOM", "HATCH", "TEXT"] {
            assert!(has(2, layer), "{layer}");
        }
        for kind in ["LINE", "ARC", "CIRCLE", "LWPOLYLINE", "TEXT", "HATCH"] {
            assert!(has(0, kind), "{kind}");
        }
        assert!(has(2, "DASHED") && has(2, "CENTER"));
        // Handles are unique, and the seed (the first code 5, in the
        // header) is past the last one.
        let handles: Vec<u32> = p
            .iter()
            .filter(|(c, _)| *c == 5)
            .map(|(_, h)| u32::from_str_radix(h, 16).unwrap())
            .collect();
        let mut unique = handles.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), handles.len());
        assert_eq!(handles[0], *unique.last().unwrap());
        assert!(s.is_ascii());
        assert!(s.contains("\\U+00D8"));
    }

    #[test]
    fn pens_map_to_layers_weights_and_colours() {
        assert_eq!(lineweight(0.35), 35);
        assert_eq!(lineweight(0.7), 70);
        assert_eq!(lineweight(0.12), 13);
        assert_eq!(colour_index([0, 0, 160]), 5);
        assert_eq!(colour_index([10, 10, 10]), 7);
        let pen = Pen {
            line: LineType::Chain,
            ..Pen::default()
        };
        let line = Prim::Line {
            a: DVec2::ZERO,
            b: DVec2::X,
        };
        assert_eq!(layer_of(&line, &pen), "AXIS");
        assert_eq!(elements(LineType::Chain), vec![12.0, -1.5, 0.0, -1.5]);
    }
}
