// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading an ASCII DXF file into `draw2d` strokes (docs/design/drafting.md
//! §5), for inserting a DXF drawing into a sheet: a frame and title block drawn
//! elsewhere, a logo, a 2D profile.
//!
//! What is read: LINE, ARC, CIRCLE, LWPOLYLINE and POLYLINE (with bulges, as
//! lines and arcs), TEXT, MTEXT (its plain text, one stroke per line), and
//! INSERT of blocks (scaled, turned, arrayed, nested up to 16 deep); in
//! `shapes`, ELLIPSE, SPLINE, SOLID, HATCH, LEADER and DIMENSION. A drawing
//! that has all its entities in paper space is read from there.
//! Everything is flattened into the XY plane in millimetres (the header's
//! `$INSUNITS`); an entity seen from below (extrusion `-Z`) is mirrored. The
//! pen comes from the entity or its layer: line type by name, lineweight,
//! basic colour. Other entities are counted in [`DxfDrawing::skipped`].

mod shapes;

use super::dxf::index_colour;
use crate::import::drawn::{conic_piece, Drawn, Line2, Unit};
use crate::import::legacy;
use glam::{DAffine2, DVec2};
use kangal_kernel::draw2d::{Anchor, LineType, Pen, Prim, Stroke};
use kangal_kernel::profile::Curve2;
use std::collections::HashMap;
use std::f64::consts::TAU;

/// Why a file could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DxfError {
    /// A binary DXF, which is not read.
    Binary,
    /// Not a list of group code and value pairs ending in `EOF`.
    NotDxf,
    /// Blocks repeated in blocks draw more than can be held.
    TooMuch,
}

/// The most pairs a drawing may be of, each counted as often as its block is
/// placed: half a million lines.
const MOST_PAIRS: usize = 4_000_000;

impl std::fmt::Display for DxfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DxfError::Binary => write!(
                f,
                "a binary DXF file, which is not read; save it as ASCII DXF"
            ),
            DxfError::NotDxf => write!(f, "not a DXF file"),
            DxfError::TooMuch => write!(
                f,
                "a drawing whose blocks repeat each other too often to be read; \
                 write it with its blocks resolved and without their arrays"
            ),
        }
    }
}

/// A DXF file as strokes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DxfDrawing {
    pub strokes: Vec<Stroke>,
    /// The corners of the box round the strokes (zero when there are none).
    pub min: DVec2,
    pub max: DVec2,
    /// Entity kinds not read, with how many there were.
    pub skipped: Vec<(String, usize)>,
}

/// One entity: its kind and its pairs.
#[derive(Clone, Debug, Default)]
struct Record {
    kind: String,
    pairs: Vec<(i32, String)>,
}

impl Record {
    fn str(&self, code: i32) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, v)| v.as_str())
    }

    fn real(&self, code: i32) -> Option<f64> {
        // `nan` and `inf` are numbers to the reader of the language, not to a drawing.
        let own = self.str(code).and_then(|v| v.trim().parse().ok());
        own.filter(|v: &f64| v.is_finite())
    }

    fn real_or(&self, code: i32, default: f64) -> f64 {
        self.real(code).unwrap_or(default)
    }

    fn int(&self, code: i32) -> Option<i64> {
        self.str(code)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .map(|v| v as i64)
    }

    fn point(&self, code: i32) -> DVec2 {
        DVec2::new(self.real_or(code, 0.0), self.real_or(code + 10, 0.0))
    }

    fn mirrored(&self) -> bool {
        self.real_or(230, 1.0) < 0.0
    }
}

/// A layer's pen parts.
#[derive(Clone, Debug, Default)]
struct Layer {
    ltype: String,
    colour: i64,
    weight: i64,
}

#[derive(Default)]
struct Block {
    base: DVec2,
    records: Vec<Record>,
}

struct Reader {
    layers: HashMap<String, Layer>,
    blocks: HashMap<String, Block>,
    out: Vec<Stroke>,
    skipped: HashMap<String, usize>,
    /// The pairs that may still be drawn; `None` when there were more.
    left: Option<usize>,
    /// For a sketch: the curves a stroke cannot hold as they are.
    exact: Option<Vec<Line2>>,
}

/// The pairs of a text, or why it is no DXF.
fn pairs(text: &str) -> Result<Vec<(i32, String)>, DxfError> {
    let mut lines = text.lines();
    let mut out = Vec::new();
    while let Some(code) = lines.next() {
        let code = code.trim();
        if code.is_empty() && out.is_empty() {
            continue;
        }
        let code: i32 = code.parse().map_err(|_| DxfError::NotDxf)?;
        let value = lines.next().ok_or(DxfError::NotDxf)?;
        let value = value.trim_end_matches('\r');
        // Text values keep their spaces; others are trimmed.
        let value = if matches!(code, 1 | 3) {
            value.to_string()
        } else {
            value.trim().to_string()
        };
        let end = code == 0 && value == "EOF";
        out.push((code, value));
        if end {
            return Ok(out);
        }
    }
    // A file cut off after its entities is still read.
    if out.iter().any(|(c, v)| *c == 0 && v == "SECTION") {
        Ok(out)
    } else {
        Err(DxfError::NotDxf)
    }
}

/// The records of the pairs between two code-0 pairs, by section name.
fn sections(pairs: &[(i32, String)]) -> Vec<(String, Vec<Record>)> {
    let mut out: Vec<(String, Vec<Record>)> = Vec::new();
    let mut i = 0;
    while i < pairs.len() {
        if pairs[i] == (0, "SECTION".to_string()) {
            let name = pairs.get(i + 1).map(|(_, v)| v.clone()).unwrap_or_default();
            i += 2;
            let mut records = Vec::new();
            while i < pairs.len() && !(pairs[i].0 == 0 && pairs[i].1 == "ENDSEC") {
                if pairs[i].0 == 0 {
                    records.push(Record {
                        kind: pairs[i].1.clone(),
                        pairs: Vec::new(),
                    });
                } else if let Some(r) = records.last_mut() {
                    r.pairs.push(pairs[i].clone());
                } else {
                    records.push(Record {
                        kind: String::new(),
                        pairs: vec![pairs[i].clone()],
                    });
                }
                i += 1;
            }
            out.push((name, records));
        }
        i += 1;
    }
    out
}

/// Millimetres per drawing unit of `$INSUNITS`.
/// The millimetres of a unit of the drawing, when its header says them.
fn stated_unit(header: &[Record]) -> Option<f64> {
    let units = header.iter().flat_map(|r| {
        r.pairs
            .windows(2)
            .filter(|w| w[0] == (9, "$INSUNITS".to_string()))
            .filter_map(|w| w[1].1.trim().parse::<i64>().ok())
            .collect::<Vec<_>>()
    });
    // The header is one record of 9 / value pairs (it has no code 0 inside).
    Some(match units.last()? {
        1 => 25.4,
        2 => 304.8,
        3 => 1_609_344.0,
        4 => 1.0,
        5 => 10.0,
        6 => 1000.0,
        7 => 1_000_000.0,
        8 => 0.0000254,
        9 => 0.0254,
        10 => 914.4,
        13 => 0.001,
        14 => 100.0,
        _ => return None,
    })
}

fn line_type(name: &str) -> Option<LineType> {
    let n = name.to_ascii_uppercase();
    if n.is_empty() || n == "BYLAYER" || n == "BYBLOCK" {
        None
    } else if n.contains("PHANTOM") || n.contains("DIVIDE") || n.contains("ISO05") {
        Some(LineType::Phantom)
    } else if n.contains("CENTER")
        || n.contains("CENTRE")
        || n.contains("DASHDOT")
        || n.contains("CHAIN")
        || n.contains("ISO04")
        || n.contains("ISO10")
    {
        Some(LineType::Chain)
    } else if n.contains("DASH") || n.contains("HIDDEN") || n.contains("ISO02") || n.contains("DOT")
    {
        Some(LineType::Dashed)
    } else {
        Some(LineType::Continuous)
    }
}

/// `%%d` °, `%%p` ±, `%%c` Ø, `%%%` %, `%%u` and `%%o` (under- and
/// overline) dropped, `\U+XXXX` the character.
fn decode(text: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' && chars.get(i + 1) == Some(&'%') && i + 2 < chars.len() {
            match chars[i + 2].to_ascii_lowercase() {
                'd' => out.push('°'),
                'p' => out.push('±'),
                'c' => out.push('Ø'),
                '%' => out.push('%'),
                'u' | 'o' | 'k' => {}
                c => {
                    out.push_str("%%");
                    out.push(c);
                }
            }
            i += 3;
            continue;
        }
        if chars[i] == '\\'
            && matches!(chars.get(i + 1), Some('U') | Some('u'))
            && chars.get(i + 2) == Some(&'+')
        {
            let hex: String = chars[i + 3..].iter().take(4).collect();
            if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                out.push(c);
                i += 7;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// The plain lines of an MTEXT string: formatting codes removed, `\P` a new
/// line, `\S a^b;` stacked as `a/b`.
fn mtext_lines(raw: &str) -> Vec<String> {
    let chars: Vec<char> = raw.chars().collect();
    let mut lines = vec![String::new()];
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '{' | '}' => i += 1,
            '\\' if i + 1 < chars.len() => {
                let code = chars[i + 1];
                i += 2;
                match code {
                    'P' => lines.push(String::new()),
                    '~' => lines.last_mut().unwrap().push(' '),
                    '\\' | '{' | '}' => lines.last_mut().unwrap().push(code),
                    'S' => {
                        while i < chars.len() && chars[i] != ';' {
                            let s = match chars[i] {
                                '^' | '#' => '/',
                                c => c,
                            };
                            lines.last_mut().unwrap().push(s);
                            i += 1;
                        }
                        i += 1;
                    }
                    'U' | 'u' if chars.get(i) == Some(&'+') => {
                        let hex: String = chars[i + 1..].iter().take(4).collect();
                        if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                        {
                            lines.last_mut().unwrap().push(c);
                        }
                        i += 5;
                    }
                    // Codes with a value up to ';': font, height, colour,
                    // width, tracking, oblique, alignment.
                    'f' | 'F' | 'H' | 'C' | 'c' | 'W' | 'T' | 'Q' | 'A' | 'p' => {
                        while i < chars.len() && chars[i] != ';' {
                            i += 1;
                        }
                        i += 1;
                    }
                    // Switches without a value: under-, overline, strike.
                    _ => {}
                }
            }
            _ => {
                lines.last_mut().unwrap().push(c);
                i += 1;
            }
        }
    }
    lines.into_iter().map(|l| decode(&l)).collect()
}

/// Is `m` a similarity (no shear, the same scale both ways)?
fn similar(m: &DAffine2) -> bool {
    let (a, b) = (m.matrix2.x_axis, m.matrix2.y_axis);
    (a.length() - b.length()).abs() <= 1e-9 * a.length().max(1.0)
        && a.dot(b).abs() <= 1e-9 * a.length_squared().max(1.0)
}

impl Reader {
    fn pen(&self, r: &Record, inherited: &Pen) -> Pen {
        let layer = self.layers.get(r.str(8).unwrap_or("0"));
        let line = r
            .str(6)
            .and_then(line_type)
            .or_else(|| layer.and_then(|l| line_type(&l.ltype)))
            .unwrap_or(match r.str(6).map(str::to_ascii_uppercase).as_deref() {
                Some("BYBLOCK") => inherited.line,
                _ => LineType::Continuous,
            });
        let weight = match r.int(370) {
            Some(w) if w >= 0 => Some(w),
            Some(-2) => None,
            _ => layer.map(|l| l.weight).filter(|w| *w >= 0),
        };
        let width = weight.map_or(inherited.width, |w| w as f64 / 100.0);
        let colour = match r.int(62) {
            Some(0) => None,
            Some(c) if (1..=255).contains(&c) => Some(c),
            _ => layer
                .map(|l| l.colour.saturating_abs())
                .filter(|c| (1..=255).contains(c)),
        };
        Pen {
            line,
            width,
            color: colour.map_or(inherited.color, |c| index_colour(c as i32)),
        }
    }

    fn push(&mut self, prim: Prim, pen: Pen) {
        // Scales of blocks in blocks can go beyond every number.
        if corners(&prim).iter().any(|p| !p.is_finite()) {
            *self.skipped.entry("no place".into()).or_default() += 1;
            return;
        }
        self.out.push(Stroke { prim, pen });
    }

    fn push_exact(&mut self, curve: Option<Curve2>, pen: Pen) {
        let help = pen.line != LineType::Continuous;
        if let Some(all) = self.exact.as_mut() {
            all.extend(curve.map(|curve| Line2 { curve, help }));
        }
    }

    /// An arc (or a whole circle when `sweep` is a turn) through `m`.
    fn arc(&mut self, m: &DAffine2, center: DVec2, radius: f64, start: f64, sweep: f64, pen: Pen) {
        let whole = sweep >= TAU - 1e-12;
        if similar(m) {
            let c = m.transform_point2(center);
            let r = radius * m.matrix2.x_axis.length();
            if whole {
                return self.push(
                    Prim::Circle {
                        center: c,
                        radius: r,
                    },
                    pen,
                );
            }
            let dir = |a: f64| {
                let d = m.transform_vector2(DVec2::new(a.cos(), a.sin()));
                d.y.atan2(d.x)
            };
            let (a, b) = (dir(start), dir(start + sweep));
            let (start, end) = if m.matrix2.determinant() < 0.0 {
                (b, a)
            } else {
                (a, b)
            };
            return self.push(
                Prim::Arc {
                    center: c,
                    radius: r,
                    start,
                    end,
                },
                pen,
            );
        }
        // Scaled unevenly: an ellipse, drawn as a polyline.
        if self.exact.is_some() {
            let turn = |v: DVec2| m.transform_vector2(v * radius);
            let (p, q) = (turn(DVec2::X), turn(DVec2::Y));
            let curve = conic_piece(m.transform_point2(center), p, q, start, sweep);
            return self.push_exact(curve, pen);
        }
        let n = super::sheet2d::arc_segments(radius, sweep, radius * 1e-3).max(16);
        let points = super::sheet2d::arc_points(center, radius, start, sweep, n)
            .into_iter()
            .map(|p| m.transform_point2(p))
            .collect::<Vec<_>>();
        let points = if whole {
            points[..points.len() - 1].to_vec()
        } else {
            points
        };
        self.push(
            Prim::Polyline {
                points,
                closed: whole,
            },
            pen,
        );
    }

    /// The vertices with bulges of a polyline, as lines and arcs (one
    /// polyline when it has no bulge).
    fn vertices(&mut self, m: &DAffine2, vertices: &[(DVec2, f64)], closed: bool, pen: Pen) {
        if vertices.len() < 2 {
            return;
        }
        if vertices.iter().all(|(_, b)| b.abs() < 1e-12) {
            let points = vertices
                .iter()
                .map(|(p, _)| m.transform_point2(*p))
                .collect();
            return self.push(Prim::Polyline { points, closed }, pen);
        }
        let n = vertices.len();
        let segments = if closed { n } else { n - 1 };
        for i in 0..segments {
            let (p, bulge) = vertices[i];
            let q = vertices[(i + 1) % n].0;
            if bulge.abs() < 1e-12 || p.distance(q) < 1e-12 {
                self.push(
                    Prim::Line {
                        a: m.transform_point2(p),
                        b: m.transform_point2(q),
                    },
                    pen,
                );
                continue;
            }
            // The bulge is tan(θ/4) of the included angle θ, positive
            // counter-clockwise.
            let theta = 4.0 * bulge.atan();
            let chord = q - p;
            let h = chord.length() / 2.0 / (theta / 2.0).tan();
            let center = (p + q) / 2.0 + chord.normalize().perp() * h;
            let radius = center.distance(p);
            let angle = |v: DVec2| (v - center).y.atan2((v - center).x);
            let (start, sweep) = if theta > 0.0 {
                (angle(p), theta)
            } else {
                (angle(q), -theta)
            };
            self.arc(m, center, radius, start, sweep, pen);
        }
    }

    fn text(
        &mut self,
        m: &DAffine2,
        at: DVec2,
        height: f64,
        angle: f64,
        anchor: Anchor,
        text: String,
        pen: Pen,
    ) {
        if text.trim().is_empty() {
            return;
        }
        let d = m.transform_vector2(DVec2::new(angle.cos(), angle.sin()));
        self.push(
            Prim::Text {
                at: m.transform_point2(at),
                height: height * m.matrix2.determinant().abs().sqrt(),
                angle: d.y.atan2(d.x),
                anchor,
                text,
            },
            pen,
        );
    }

    /// The records of one space or block, through `m`.
    fn records(&mut self, records: &[Record], m: DAffine2, inherited: Pen, depth: usize) {
        let mut i = 0;
        while i < records.len() {
            let r = &records[i];
            i += 1;
            self.left = self.left.and_then(|n| n.checked_sub(1 + r.pairs.len()));
            if self.left.is_none() {
                return;
            }
            let pen = self.pen(r, &inherited);
            // Seen from below: mirrored in x.
            let m = if r.mirrored() {
                m * DAffine2::from_scale(DVec2::new(-1.0, 1.0))
            } else {
                m
            };
            match r.kind.as_str() {
                "LINE" => self.push(
                    Prim::Line {
                        a: m.transform_point2(r.point(10)),
                        b: m.transform_point2(r.point(11)),
                    },
                    pen,
                ),
                "CIRCLE" => self.arc(&m, r.point(10), r.real_or(40, 0.0), 0.0, TAU, pen),
                "ARC" => {
                    let start = r.real_or(50, 0.0).to_radians();
                    let end = r.real_or(51, 360.0).to_radians();
                    self.arc(
                        &m,
                        r.point(10),
                        r.real_or(40, 0.0),
                        start,
                        super::sheet2d::sweep(start, end),
                        pen,
                    );
                }
                "LWPOLYLINE" => {
                    let mut vertices: Vec<(DVec2, f64)> = Vec::new();
                    let mut x = None;
                    for (code, value) in &r.pairs {
                        let v: f64 = value.trim().parse().unwrap_or(0.0);
                        match code {
                            10 => x = Some(v),
                            20 => {
                                if let Some(x) = x.take() {
                                    vertices.push((DVec2::new(x, v), 0.0));
                                }
                            }
                            42 => {
                                if let Some(last) = vertices.last_mut() {
                                    last.1 = v;
                                }
                            }
                            _ => {}
                        }
                    }
                    let closed = r.int(70).unwrap_or(0) & 1 == 1;
                    self.vertices(&m, &vertices, closed, pen);
                }
                "POLYLINE" => {
                    let flags = r.int(70).unwrap_or(0);
                    let mut vertices = Vec::new();
                    while i < records.len() && records[i].kind == "VERTEX" {
                        let v = &records[i];
                        // Spline frame points (16) are not on the curve.
                        if v.int(70).unwrap_or(0) & 16 == 0 {
                            vertices.push((v.point(10), v.real_or(42, 0.0)));
                        }
                        i += 1;
                    }
                    if i < records.len() && records[i].kind == "SEQEND" {
                        i += 1;
                    }
                    // Polyface and polygon meshes (64, 16) are not drawings.
                    if flags & (16 | 64) == 0 {
                        self.vertices(&m, &vertices, flags & 1 == 1, pen);
                    } else {
                        *self.skipped.entry("POLYLINE mesh".into()).or_default() += 1;
                    }
                }
                "TEXT" | "ATTRIB" => {
                    let h = r.int(72).unwrap_or(0);
                    let v = r.int(73).unwrap_or(0);
                    let anchor = match (h, v) {
                        (1, 0) | (1, 1) => Some(Anchor::BottomCenter),
                        (1, 2) | (4, _) => Some(Anchor::Center),
                        (0, 3) => Some(Anchor::TopLeft),
                        _ => None,
                    };
                    // The second point holds a justified text; the first one
                    // the start of the baseline.
                    let (at, anchor) = match anchor {
                        Some(a) if r.str(11).is_some() => (r.point(11), a),
                        _ => (r.point(10), Anchor::BottomLeft),
                    };
                    let text = decode(r.str(1).unwrap_or(""));
                    self.text(
                        &m,
                        at,
                        r.real_or(40, 2.5),
                        r.real_or(50, 0.0).to_radians(),
                        anchor,
                        text,
                        pen,
                    );
                }
                "MTEXT" => {
                    let raw: String = r
                        .pairs
                        .iter()
                        .filter(|(c, _)| *c == 3)
                        .map(|(_, v)| v.as_str())
                        .chain(r.str(1))
                        .collect();
                    let height = r.real_or(40, 2.5);
                    let angle = match (r.real(11), r.real(21)) {
                        (Some(x), Some(y)) => y.atan2(x),
                        _ => r.real_or(50, 0.0).to_radians(),
                    };
                    let lines = mtext_lines(&raw);
                    let attach = r.int(71).unwrap_or(1);
                    // Lines are 5/3 of the height apart (the default spacing).
                    let pitch = height * 5.0 / 3.0;
                    let n = lines.len() as f64;
                    let (anchor, first) = match attach {
                        1..=3 => (Anchor::TopLeft, 0.0),
                        4..=6 => (Anchor::Center, (n - 1.0) * pitch / 2.0),
                        8 => (Anchor::BottomCenter, (n - 1.0) * pitch),
                        _ => (Anchor::BottomLeft, (n - 1.0) * pitch),
                    };
                    let down = DVec2::from_angle(angle).rotate(DVec2::new(0.0, -1.0));
                    let at = r.point(10);
                    for (k, line) in lines.into_iter().enumerate() {
                        let p = at + down * (k as f64 * pitch - first);
                        self.text(&m, p, height, angle, anchor, line, pen);
                    }
                }
                "INSERT" if depth < 16 => {
                    let name = r.str(2).unwrap_or("").to_string();
                    let Some(block) = self.blocks.get(&name) else {
                        continue;
                    };
                    let (base, block_records) = (block.base, block.records.clone());
                    let sx = r.real_or(41, 1.0);
                    let sy = r.real_or(42, 1.0);
                    let turn = r.real_or(50, 0.0).to_radians();
                    let columns = r.int(70).unwrap_or(1).clamp(1, 1000);
                    let rows = r.int(71).unwrap_or(1).clamp(1, 1000);
                    let (dx, dy) = (r.real_or(44, 0.0), r.real_or(45, 0.0));
                    for row in 0..rows {
                        for column in 0..columns {
                            // An array of an empty block takes its time too.
                            self.left = self.left.and_then(|n| n.checked_sub(1));
                            if self.left.is_none() {
                                return;
                            }
                            let cell = DVec2::new(column as f64 * dx, row as f64 * dy);
                            let place = DAffine2::from_translation(r.point(10))
                                * DAffine2::from_angle(turn)
                                * DAffine2::from_translation(cell)
                                * DAffine2::from_scale(DVec2::new(sx, sy))
                                * DAffine2::from_translation(-base);
                            self.records(&block_records, m * place, pen, depth + 1);
                        }
                    }
                }
                "SEQEND" | "VERTEX" | "ENDBLK" | "BLOCK" | "" => {}
                _ if self.shape(r, &m, pen, depth) => {}
                other => *self.skipped.entry(other.to_string()).or_default() += 1,
            }
        }
    }
}

/// Everything of a file drawn, in its own units, or in millimetres for
/// strokes (`exact` false); and what its unit is, when it says so.
fn load(bytes: &[u8], exact: bool) -> Result<(Reader, Option<f64>), DxfError> {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(DxfError::Binary);
    }
    let turkish = bytes.windows(9).any(|w| w == b"ANSI_1254");
    let text = legacy::text_of(bytes, turkish);
    let text = text.trim_start_matches('\u{feff}');
    let pairs = pairs(text)?;
    let sections = sections(&pairs);
    let get = |name: &str| {
        sections
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.as_slice())
            .unwrap_or(&[])
    };
    let stated = stated_unit(get("HEADER"));
    let scale = if exact { 1.0 } else { stated.unwrap_or(1.0) };
    let mut reader = Reader {
        layers: HashMap::new(),
        blocks: HashMap::new(),
        out: Vec::new(),
        skipped: HashMap::new(),
        left: Some(MOST_PAIRS.saturating_add(pairs.len())),
        exact: exact.then(Vec::new),
    };
    for r in get("TABLES").iter().filter(|r| r.kind == "LAYER") {
        if let Some(name) = r.str(2) {
            reader.layers.insert(
                name.to_string(),
                Layer {
                    ltype: r.str(6).unwrap_or("").to_string(),
                    colour: r.int(62).unwrap_or(7),
                    weight: r.int(370).unwrap_or(-3),
                },
            );
        }
    }
    let mut current: Option<(String, Block)> = None;
    for r in get("BLOCKS") {
        match r.kind.as_str() {
            "BLOCK" => {
                current = Some((
                    r.str(2).unwrap_or("").to_string(),
                    Block {
                        base: r.point(10),
                        records: Vec::new(),
                    },
                ))
            }
            "ENDBLK" => {
                if let Some((name, block)) = current.take() {
                    reader.blocks.insert(name, block);
                }
            }
            _ => {
                if let Some((_, block)) = current.as_mut() {
                    block.records.push(r.clone());
                }
            }
        }
    }
    // Paper space entities (67 = 1) are left out, the model is the drawing;
    // unless there is nothing else.
    let space = |paper: i64| {
        let all = get("ENTITIES").iter();
        let own = all.filter(move |r| r.int(67).unwrap_or(0) == paper);
        own.cloned().collect::<Vec<Record>>()
    };
    let mut entities = space(0);
    if entities.is_empty() {
        entities = space(1);
    }
    reader.records(
        &entities,
        DAffine2::from_scale(DVec2::splat(scale)),
        Pen::default(),
        0,
    );
    if reader.left.is_none() {
        return Err(DxfError::TooMuch);
    }
    Ok((reader, stated))
}

fn sorted(skipped: HashMap<String, usize>) -> Vec<(String, usize)> {
    let mut skipped: Vec<(String, usize)> = skipped.into_iter().collect();
    skipped.sort();
    skipped
}

/// The outlines of a DXF file as curves for a sketch, in the units of the
/// file; dashed and centre lines are help lines. Texts and areas are counted
/// with what is not read.
pub fn read_curves(bytes: &[u8]) -> Result<Drawn, DxfError> {
    let (reader, stated) = load(bytes, true)?;
    let mut lines = reader.exact.unwrap_or_default();
    let mut skipped = reader.skipped;
    for Stroke { prim, pen } in reader.out {
        let help = pen.line != LineType::Continuous;
        let mut put = |curve| lines.push(Line2 { curve, help });
        match prim {
            Prim::Line { a, b } => put(Curve2::Line { a, b }),
            Prim::Circle { center, radius } => put(Curve2::Circle { center, radius }),
            Prim::Arc {
                center,
                radius,
                start,
                end,
            } => put(Curve2::Arc {
                center,
                start: center + DVec2::from_angle(start) * radius,
                end: center + DVec2::from_angle(end) * radius,
            }),
            Prim::Polyline { points, closed } => {
                for w in points.windows(2) {
                    put(Curve2::Line { a: w[0], b: w[1] });
                }
                if let ([first, _, .., last], true) = (&points[..], closed) {
                    put(Curve2::Line {
                        a: *last,
                        b: *first,
                    });
                }
            }
            Prim::Text { .. } => *skipped.entry("TEXT".into()).or_default() += 1,
            Prim::Area { .. } => *skipped.entry("HATCH".into()).or_default() += 1,
        }
    }
    Ok(Drawn {
        lines,
        unit: stated.map_or(Unit::Guessed(1.0), Unit::Stated),
        skipped: sorted(skipped),
    })
}

/// Reads a DXF file: its bytes (UTF-8, or else Windows-1252 read as
/// Latin-1).
pub fn read(bytes: &[u8]) -> Result<DxfDrawing, DxfError> {
    let (reader, _) = load(bytes, false)?;
    let mut min = DVec2::splat(f64::INFINITY);
    let mut max = DVec2::splat(f64::NEG_INFINITY);
    for s in &reader.out {
        for p in corners(&s.prim) {
            min = min.min(p);
            max = max.max(p);
        }
    }
    if !min.is_finite() {
        (min, max) = (DVec2::ZERO, DVec2::ZERO);
    }
    Ok(DxfDrawing {
        strokes: reader.out,
        min,
        max,
        skipped: sorted(reader.skipped),
    })
}

/// Points whose box holds the primitive.
fn corners(prim: &Prim) -> Vec<DVec2> {
    match prim {
        Prim::Line { a, b } => vec![*a, *b],
        Prim::Arc { center, radius, .. } | Prim::Circle { center, radius } => {
            vec![
                *center - DVec2::splat(*radius),
                *center + DVec2::splat(*radius),
            ]
        }
        Prim::Polyline { points, .. } => points.clone(),
        Prim::Text {
            at,
            height,
            angle,
            anchor,
            text,
        } => super::sheet2d::text_box(*at, *height, *angle, *anchor, text).to_vec(),
        Prim::Area { loops, .. } => loops.iter().flatten().copied().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{dxf, sheet2d::sample_sheet};

    fn file(entities: &str) -> String {
        let body: String = entities
            .split('¦')
            .map(|s| format!("{}\n", s.trim()))
            .collect();
        format!(
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n\
             0\nBLOCK\n2\nB\n10\n1\n20\n0\n0\nLINE\n8\n0\n10\n1\n20\n0\n11\n2\n21\n0\n0\nENDBLK\n\
             0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n0\nEOF\n"
        )
    }

    #[test]
    fn our_own_sheet_reads_back() {
        let sheet = sample_sheet();
        let d = read(dxf::write(&sheet).as_bytes()).unwrap();
        let count = |f: fn(&Prim) -> bool| d.strokes.iter().filter(|s| f(&s.prim)).count();
        let lines = |p: &Prim| matches!(p, Prim::Line { .. });
        assert_eq!(
            count(lines),
            sheet.strokes.iter().filter(|s| lines(&s.prim)).count()
        );
        assert_eq!(count(|p| matches!(p, Prim::Arc { .. })), 1);
        assert_eq!(count(|p| matches!(p, Prim::Circle { .. })), 1);
        assert_eq!(count(|p| matches!(p, Prim::Text { .. })), 5);
        assert!(d.skipped.is_empty(), "{:?}", d.skipped);
        let areas = |s: &Vec<Stroke>| -> Vec<_> {
            let pattern = |s: &Stroke| match &s.prim {
                Prim::Area { loops, pattern } => Some((loops.len(), *pattern)),
                _ => None,
            };
            s.iter().filter_map(pattern).collect()
        };
        let (back, sent) = (areas(&d.strokes), areas(&sheet.strokes));
        assert_eq!(back.len(), sent.len());
        for ((n, p), (m, q)) in back.into_iter().zip(sent) {
            assert_eq!((n, p.is_some()), (m, q.is_some()));
            if let (Some(p), Some(q)) = (p, q) {
                assert!((p.0 - q.0).abs() < 1e-5 && (p.1 - q.1).abs() < 1e-5);
            }
        }
        // Pens come back from the layers and the lineweights.
        assert!(d.strokes.iter().any(|s| s.pen.line == LineType::Dashed));
        assert!(d.strokes.iter().any(|s| s.pen.line == LineType::Chain));
        let ring = d
            .strokes
            .iter()
            .find_map(|s| match &s.prim {
                Prim::Text { text, .. } if text.starts_with('Ø') => Some(text.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(ring, "Ø16 ±0.1 40°");
        assert!(d.max.x <= 297.0 + 1e-9 && d.min.x >= 0.0);
    }

    #[test]
    fn inches_bulges_blocks_and_mtext() {
        let text = file(
            "0¦LWPOLYLINE¦8¦0¦90¦2¦70¦0¦10¦0¦20¦0¦42¦1¦10¦2¦20¦0\
             ¦0¦INSERT¦2¦B¦10¦10¦20¦10¦41¦2¦42¦2¦50¦90\
             ¦0¦MTEXT¦10¦0¦20¦5¦40¦1¦71¦1¦1¦{\\fArial|b0;Hole}\\P%%c5 \\S1^2;",
        );
        let d = read(text.as_bytes()).unwrap();
        // A bulge of 1 is a half circle, counter-clockwise from (0,0) to
        // (2,0) inch: centre (1,0) inch, under the chord.
        let Prim::Arc {
            center,
            radius,
            start,
            end,
        } = &d.strokes[0].prim
        else {
            panic!("{:?}", d.strokes[0]);
        };
        assert!((center.x - 25.4).abs() < 1e-9 && center.y.abs() < 1e-9);
        assert!((radius - 25.4).abs() < 1e-9);
        assert!((sheet2d_sweep(*start, *end) - std::f64::consts::PI).abs() < 1e-9);
        // The block line (1,0)-(2,0) about base (1,0): scaled by 2, turned a
        // quarter, at (10,10) inch.
        let Prim::Line { a, b } = &d.strokes[1].prim else {
            panic!();
        };
        assert!(a.distance(DVec2::new(254.0, 254.0)) < 1e-9);
        assert!(b.distance(DVec2::new(254.0, 254.0 + 50.8)) < 1e-9);
        let texts: Vec<&str> = d.strokes[2..]
            .iter()
            .filter_map(|s| match &s.prim {
                Prim::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["Hole", "Ø5 1/2"]);
    }

    fn sheet2d_sweep(a: f64, b: f64) -> f64 {
        crate::export::sheet2d::sweep(a, b)
    }

    #[test]
    fn a_binary_or_foreign_file_is_refused() {
        assert_eq!(read(b"AutoCAD Binary DXF\r\n\x1a\0"), Err(DxfError::Binary));
        assert_eq!(read(b"hello"), Err(DxfError::NotDxf));
    }

    #[test]
    fn a_place_that_is_no_number_does_not_reach_the_drawing() {
        let d = read(file("0¦LINE¦8¦0¦10¦nan¦20¦1e999¦11¦2¦21¦0").as_bytes()).unwrap();
        let far = |p: &DVec2| p.is_finite();
        assert!(d
            .strokes
            .iter()
            .flat_map(|s| corners(&s.prim))
            .all(|p| far(&p)));
        let far = "0¦INSERT¦2¦B¦41¦1e300¦42¦1e300¦0¦CIRCLE¦10¦1e308¦20¦0¦40¦1e308";
        let d = read(file(far).as_bytes()).unwrap();
        assert!(d.min.is_finite() && d.max.is_finite());
    }

    /// Eight blocks, each an array of a thousand by a thousand of the next.
    #[test]
    fn blocks_that_multiply_are_refused() {
        let mut text = "0\nSECTION\n2\nBLOCKS\n".to_owned();
        for k in 0..8 {
            let next = k + 1;
            text += &format!(
                "0\nBLOCK\n2\nB{k}\n0\nINSERT\n2\nB{next}\n70\n1000\n71\n1000\n0\nENDBLK\n"
            );
        }
        text += "0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n2\nB0\n0\nENDSEC\n0\nEOF\n";
        assert_eq!(read(text.as_bytes()), Err(DxfError::TooMuch));
    }
}
