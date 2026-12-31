// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ply book as sheets to print: the table first, then a page for every ply
//! or piece with its pattern to scale, where it lies on the part, and its
//! values.

use super::patterns::pattern;
use crate::layup::{BookRow, Cut, Laid};
use crate::table::Table;
use glam::{DVec2, DVec3};
use kangal_kernel::draw2d::{Anchor, Pen, Prim, Sheet, Stroke};
use kangal_layup::area::Area;

/// A3 across, mm.
const PAPER: DVec2 = DVec2::new(420.0, 297.0);
const EDGE: f64 = 10.0;
/// The column with the values, on the right.
const COLUMN: f64 = 110.0;
/// Heights of the texts: of a title, and of the rest.
const TITLE: f64 = 5.0;
const TEXT: f64 = 3.0;
const LINE: f64 = 6.0;
/// The scales of ISO 5455 a pattern is drawn in, the size on paper over the
/// real one.
const SCALES: [(f64, &str); 11] = [
    (5.0, "5:1"),
    (2.0, "2:1"),
    (1.0, "1:1"),
    (0.5, "1:2"),
    (0.2, "1:5"),
    (0.1, "1:10"),
    (0.05, "1:20"),
    (0.02, "1:50"),
    (0.01, "1:100"),
    (0.005, "1:200"),
    (0.002, "1:500"),
];

/// Words that stand on every page.
pub struct Words {
    pub part: String,
    pub scale: String,
    /// "Sheet {} of {}".
    pub page: String,
}

fn ink(prim: Prim, width: f64) -> Stroke {
    let pen = Pen {
        width,
        ..Pen::default()
    };
    Stroke { prim, pen }
}

fn text(at: DVec2, height: f64, text: &str) -> Stroke {
    ink(
        Prim::Text {
            at,
            height,
            angle: 0.0,
            anchor: Anchor::BottomLeft,
            text: text.to_owned(),
        },
        0.25,
    )
}

fn line(a: DVec2, b: DVec2) -> Stroke {
    ink(Prim::Line { a, b }, 0.25)
}

/// A page with its frame, its title and its number.
fn page(words: &Words, title: &str, (number, of): (usize, usize)) -> Sheet {
    let high = PAPER - DVec2::splat(EDGE);
    let frame = [
        DVec2::splat(EDGE),
        DVec2::new(high.x, EDGE),
        high,
        DVec2::new(EDGE, high.y),
    ];
    let points = frame.to_vec();
    let mut strokes = vec![ink(
        Prim::Polyline {
            points,
            closed: true,
        },
        0.7,
    )];
    let top = high.y - 2.0 * TITLE;
    let from = DVec2::new(EDGE + 4.0, top + 0.6 * TITLE);
    strokes.push(text(from, TITLE, &format!("{}: {title}", words.part)));
    strokes.push(line(DVec2::new(EDGE, top), DVec2::new(high.x, top)));
    let count = [number, of];
    let mut page = words.page.clone();
    for n in count {
        page = page.replacen("{}", &n.to_string(), 1);
    }
    strokes.push(text(DVec2::new(high.x - 40.0, from.y), TEXT, &page));
    Sheet {
        size: PAPER,
        strokes,
    }
}

/// As many characters as fit into `width`; the last one says that more follow.
fn fitting(own: &str, width: f64) -> String {
    let count = (width / (0.6 * TEXT)).floor().max(1.0) as usize;
    if own.chars().count() <= count {
        return own.to_owned();
    }
    own.chars().take(count - 1).chain(['…']).collect()
}

/// Rows of the table a page takes.
fn rows_a_page() -> usize {
    ((PAPER.y - 2.0 * EDGE - 2.0 * TITLE) / LINE) as usize - 2
}

fn table_pages(table: &Table) -> usize {
    table.rows.len().div_ceil(rows_a_page()).max(1)
}

fn table_page(table: &Table, part: usize, sheet: &mut Sheet) {
    // The last column holds remarks: it is as wide as three others.
    let shares = (table.heads.len() + 2) as f64;
    let wide = (PAPER.x - 2.0 * EDGE - 8.0) / shares;
    let first = PAPER.y - EDGE - 2.0 * TITLE - LINE;
    let mut put = |row: usize, cells: Vec<&str>| {
        let last = cells.len().saturating_sub(1);
        for (n, cell) in cells.into_iter().enumerate() {
            let own = if n == last { 3.0 * wide } else { wide };
            let at = DVec2::new(EDGE + 4.0 + n as f64 * wide, first - row as f64 * LINE);
            sheet
                .strokes
                .push(text(at, TEXT, &fitting(cell, own - 2.0)));
        }
    };
    put(0, table.heads.iter().map(String::as_str).collect());
    let rows = table.rows.iter().skip(part * rows_a_page());
    for (n, row) in rows.take(rows_a_page()).enumerate() {
        put(n + 1, row.iter().map(|c| c.shown()).collect());
    }
}

/// The scale at which `size` fits into `room`.
fn scale(size: DVec2, room: DVec2) -> (f64, &'static str) {
    let fits = |s: &&(f64, &str)| size.x * s.0 <= room.x && size.y * s.0 <= room.y;
    *SCALES
        .iter()
        .find(fits)
        .unwrap_or(&SCALES[SCALES.len() - 1])
}

/// The whole layup from above with the piece filled.
fn place(laid: &Laid, own: &Area, low: DVec2, room: f64, out: &mut Vec<Stroke>) {
    let points = || laid.plies.iter().flat_map(|p| &p.area.loops);
    let normals = points()
        .flat_map(|l| l.points())
        .map(|p| laid.skin.at(p, None).normal);
    let up = normals.sum::<DVec3>().try_normalize().unwrap_or(DVec3::Z);
    let zero = laid.rosette.zero(&laid.skin.at(laid.start(), None));
    let along = zero.unwrap_or(DVec3::X).reject_from(up);
    let along = along.try_normalize().unwrap_or(up.any_orthonormal_vector());
    let across = up.cross(along);
    let flat = |p: DVec3| DVec2::new(p.dot(along), p.dot(across));
    let (mut a, mut b) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for p in points().flat_map(|l| l.points()).map(flat) {
        (a, b) = (a.min(p), b.max(p));
    }
    let by = room / (b - a).max_element().max(f64::MIN_POSITIVE);
    let on = |p: DVec3| (flat(p) - a) * by + low;
    let ring = |l: &kangal_layup::area::Loop| l.points().map(on).collect::<Vec<_>>();
    out.push(ink(
        Prim::Area {
            loops: own.loops.iter().map(ring).collect(),
            pattern: Some((std::f64::consts::FRAC_PI_4, 2.0)),
        },
        0.18,
    ));
    for l in points() {
        let points = ring(l);
        let closed = true;
        out.push(ink(Prim::Polyline { points, closed }, 0.25));
    }
}

/// The page of one piece.
fn piece_page(
    laid: &Laid,
    words: &Words,
    row: &BookRow,
    cut: &Cut,
    cells: &[(String, String)],
) -> Vec<Stroke> {
    let mut out = Vec::new();
    let top = PAPER.y - EDGE - 2.0 * TITLE;
    let side = PAPER.x - EDGE - COLUMN;
    out.push(line(DVec2::new(side, EDGE), DVec2::new(side, top)));
    let mut at = DVec2::new(side + 4.0, top - LINE);
    let [low, high] = cut.pattern.bounds();
    let size = high - low;
    let margin = 12.0;
    let room = DVec2::new(side - EDGE, top - EDGE) - DVec2::splat(2.0 * margin);
    let (by, said) = scale(size, room);
    let said = (words.scale.clone(), said.to_owned());
    for (name, value) in cells.iter().chain([&said]) {
        out.push(text(at, TEXT, &fitting(name, 40.0)));
        // A long remark goes on under itself.
        let letters: Vec<char> = value.chars().collect();
        let wide = ((COLUMN - 50.0) / (0.6 * TEXT)) as usize;
        for part in letters.chunks(wide) {
            let own: String = part.iter().collect();
            out.push(text(at + DVec2::X * 44.0, TEXT, &own));
            at.y -= LINE;
        }
        if letters.is_empty() {
            at.y -= LINE;
        }
    }
    let middle = DVec2::new(0.5 * (EDGE + side), 0.5 * (EDGE + top));
    let shift = middle - 0.5 * (low + high) * by;
    let mut drawn = Vec::new();
    pattern(cut, "", DVec2::ZERO, by, &mut drawn);
    // On paper nobody cuts by the kind of line: all of them are full.
    let full = drawn.into_iter().map(|s| Stroke {
        prim: s.prim.placed(by, shift),
        pen: Pen::default(),
    });
    out.extend(full);
    let own = &laid.pieces[row.ply][row.piece];
    let corner = DVec2::new(side + 8.0, EDGE + 8.0);
    place(laid, own, corner, COLUMN - 16.0, &mut out);
    out
}

/// All pages. `None` when a ply cannot be cut.
pub fn sheets(laid: &Laid, rows: &[BookRow], table: &Table, words: &Words) -> Option<Vec<Sheet>> {
    if rows.is_empty() {
        return None;
    }
    let cuts: Vec<&Cut> = rows
        .iter()
        .map(|r| r.laid.as_ref().ok())
        .collect::<Option<_>>()?;
    let first = table_pages(table);
    let of = first + rows.len();
    let mut out = Vec::new();
    for n in 0..first {
        let mut own = page(words, "", (n + 1, of));
        table_page(table, n, &mut own);
        out.push(own);
    }
    for (n, (row, cut)) in rows.iter().zip(cuts).enumerate() {
        let mut own = page(words, &row.name, (first + n + 1, of));
        let values = table.rows[n].iter().map(|c| c.shown().to_owned());
        let cells: Vec<(String, String)> = table.heads.iter().cloned().zip(values).collect();
        own.strokes
            .extend(piece_page(laid, words, row, cut, &cells));
        out.push(own);
    }
    Some(out)
}
