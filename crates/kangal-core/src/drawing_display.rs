// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the app's sheet canvas and the PDF / DXF writers read from the session
//! while a drawing is active (docs/design/drafting.md).
//!
//! The contract between the drawing document (core) and the canvas and
//! writers: the active sheet, laid out in sheet millimetres as
//! [`kangal_kernel::draw2d::Sheet`]. Everything here is generated, nothing is
//! stored: the ISO 5457 frame with its grid references and centring marks,
//! an ISO 7200-like title block filled from the document's properties, and
//! each view's cached strokes scaled and placed, with its label and the
//! callouts of the views made from it (section lines, detail circles,
//! auxiliary arrows). Pens follow ISO 128: visible edges 0.5 continuous,
//! hidden 0.35 dashed, axes 0.25 chain, hatching 0.25.
//!
//! The canvas reports back clicks on views (`drawing_pick`) and drags of
//! them (`drawing_move_view`, `drawing_move_end`: one undo step). A view
//! drags the views aligned with it along; a projection, section or
//! auxiliary view moves only along its alignment with its parent.

use crate::drawing::{self, DrawingSheet, View, ViewKind};
use crate::drawing_annot;
use crate::drawing_cut::CutLine;
use crate::drawing_dim;
pub use crate::drawing_pens::*;
use crate::drawing_shape::Drawn;
use crate::drawing_source::Sources;
use crate::drawing_style::{enlarged, Pens};
use crate::drawing_view;
use crate::drawing_view_look::TangentEdges;
use crate::export::dxf::dims::Dim;
use crate::hatch_looks;
use crate::session::Session;
pub use crate::sheet_lists::grid_letter;
use crate::view_rules::EdgePen;
use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, ClipRegion, LineType, Pen, Prim, Sheet, Stroke};

#[derive(Default)]
struct Out {
    strokes: Vec<Stroke>,
    /// Dimensions are gathered here instead of drawn.
    apart: Option<Apart>,
    /// Which strokes are those of a view and its label.
    views: Vec<(drawing::ItemId, std::ops::Range<usize>)>,
    /// What the sheet is drawn with, and how much larger than usual its
    /// letters are.
    pens: Pens,
    big: f64,
}

/// The dimensions of a sheet, for a file that keeps them as such.
#[derive(Clone, Debug, Default)]
pub struct Apart {
    pub dims: Vec<Dim>,
    /// How many are strokes all the same.
    pub drawn: usize,
}

impl Out {
    fn add(&mut self, prim: Prim, pen: Pen) {
        self.strokes.push(Stroke { prim, pen });
    }

    fn all(&mut self, prims: Vec<Prim>, pen: Pen) {
        for prim in prims {
            self.add(prim, pen);
        }
    }

    fn line(&mut self, a: DVec2, b: DVec2, pen: Pen) {
        self.add(Prim::Line { a, b }, pen);
    }

    fn rect(&mut self, lo: DVec2, hi: DVec2, pen: Pen) {
        self.add(
            Prim::Polyline {
                points: vec![lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)],
                closed: true,
            },
            pen,
        );
    }

    fn text(&mut self, at: DVec2, height: f64, anchor: Anchor, text: impl Into<String>) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        self.add(
            Prim::Text {
                at,
                height,
                angle: 0.0,
                anchor,
                text,
            },
            self.pens.thin,
        );
    }

    /// A filled arrow head at `tip` pointing along `dir` (unit).
    fn arrow_head(&mut self, tip: DVec2, dir: DVec2, len: f64) {
        let side = DVec2::new(-dir.y, dir.x) * len * 0.3;
        let base = tip - dir * len;
        self.add(
            Prim::Area {
                loops: vec![vec![tip, base + side, base - side]],
                pattern: None,
            },
            self.pens.thin,
        );
    }
}

/// The frame, its grid references and its centring marks.
fn frame(out: &mut Out, sheet: &DrawingSheet) {
    let size = sheet.size();
    let lo = DVec2::new(MARGIN_LEFT, MARGIN);
    let hi = size - DVec2::splat(MARGIN);
    out.rect(lo, hi, out.pens.frame);
    // Centring marks: from the paper's edge into the frame by 5 mm.
    let mid = size / 2.0;
    out.line(
        DVec2::new(0.0, mid.y),
        DVec2::new(lo.x + 5.0, mid.y),
        out.pens.frame,
    );
    out.line(
        DVec2::new(size.x, mid.y),
        DVec2::new(hi.x - 5.0, mid.y),
        out.pens.frame,
    );
    out.line(
        DVec2::new(mid.x, 0.0),
        DVec2::new(mid.x, lo.y + 5.0),
        out.pens.frame,
    );
    out.line(
        DVec2::new(mid.x, size.y),
        DVec2::new(mid.x, hi.y - 5.0),
        out.pens.frame,
    );
    // Grid references: numbers along the top and bottom, from the left;
    // letters along the sides, from the top.
    let (long, short) = sheet.grid();
    let (cols, rows) = match sheet.orientation {
        drawing::Orientation::Landscape => (long, short),
        drawing::Orientation::Portrait => (short, long),
    };
    let w = (hi.x - lo.x) / cols as f64;
    let h = (hi.y - lo.y) / rows as f64;
    for i in 0..=cols {
        let x = lo.x + w * i as f64;
        if i > 0 && i < cols {
            out.line(
                DVec2::new(x, hi.y),
                DVec2::new(x, hi.y + 5.0),
                out.pens.thin,
            );
            out.line(
                DVec2::new(x, lo.y),
                DVec2::new(x, lo.y - 5.0),
                out.pens.thin,
            );
        }
        if i < cols {
            let c = x + w / 2.0;
            let n = (i + 1).to_string();
            out.text(
                DVec2::new(c, hi.y + MARGIN / 2.0),
                3.5,
                Anchor::Center,
                n.clone(),
            );
            out.text(DVec2::new(c, lo.y - MARGIN / 2.0), 3.5, Anchor::Center, n);
        }
    }
    for j in 0..=rows {
        let y = hi.y - h * j as f64;
        if j > 0 && j < rows {
            out.line(
                DVec2::new(lo.x, y),
                DVec2::new(lo.x - 5.0, y),
                out.pens.thin,
            );
            out.line(
                DVec2::new(hi.x, y),
                DVec2::new(hi.x + 5.0, y),
                out.pens.thin,
            );
        }
        if j < rows {
            let c = y - h / 2.0;
            let l = grid_letter(j);
            out.text(
                DVec2::new(lo.x - MARGIN / 2.0, c),
                3.5,
                Anchor::Center,
                l.clone(),
            );
            out.text(DVec2::new(hi.x + MARGIN / 2.0, c), 3.5, Anchor::Center, l);
        }
    }
}

/// The properties (`drawing_annot::link_values`) of the document a sheet
/// shows: the source of its first view that is open, else of the
/// drawing's first such view on any sheet.
fn shown_document<'a>(
    d: &drawing::Drawing,
    sheet: &DrawingSheet,
    sources: &'a Sources,
) -> Option<&'a std::collections::BTreeMap<String, String>> {
    let first = |views: &[View]| {
        views
            .iter()
            .filter_map(|v| sources.get(v.source.as_deref()?))
            .map(|r| &*r.links)
            .next()
    };
    first(&sheet.views).or_else(|| d.sheets.iter().find_map(|s| first(&s.views)))
}

/// The title block at the lower right corner of the frame, written with
/// `values` (`drawing_template::field_values`: a field the drawing leaves
/// empty takes the shown part's or product's, the way a new drawing's
/// title block is filled from the document it shows).
fn title_block(
    out: &mut Out,
    sheet: &DrawingSheet,
    values: &std::collections::BTreeMap<String, String>,
) {
    let size = sheet.size();
    let right = size.x - MARGIN;
    let x0 = right - TITLE_BLOCK.x;
    let y0 = MARGIN;
    let row = TITLE_BLOCK.y / 3.0;
    out.rect(
        DVec2::new(x0, y0),
        DVec2::new(right, y0 + TITLE_BLOCK.y),
        out.pens.frame,
    );
    for k in 1..3 {
        let y = y0 + row * k as f64;
        out.line(DVec2::new(x0, y), DVec2::new(right, y), out.pens.thin);
    }
    // (row from the bottom, from x, label, field, value height)
    let cells: [(usize, f64, &str, &str, f64); 12] = [
        (2, 0.0, "Title", "Title", 5.0),
        (2, 110.0, "Created by", "Created by", 2.5),
        (2, 145.0, "Approved by", "Approved by", 2.5),
        (1, 0.0, "Drawing number", "DrawingNumber", 3.5),
        (1, 90.0, "Rev", "Revision", 3.5),
        (1, 110.0, "Projection", "", 2.5),
        (0, 0.0, "Scale", "Scale", 3.5),
        (0, 25.0, "Format", "Format", 3.5),
        (0, 52.0, "Sheet", "Sheet", 3.5),
        (0, 72.0, "Date", "Date", 3.5),
        (0, 103.0, "Mass", "Mass", 3.5),
        (0, 130.0, "Material", "Material", 2.5),
    ];
    for (r, a, label, field, height) in cells {
        let lo = DVec2::new(x0 + a, y0 + row * r as f64);
        if a > 0.0 {
            out.line(lo, lo + DVec2::new(0.0, row), out.pens.thin);
        }
        out.text(lo + DVec2::new(1.5, row - 1.0), 1.8, Anchor::TopLeft, label);
        let of = |f: &str| values.get(f).cloned().unwrap_or_default();
        let value = match field {
            "Sheet" => format!("{} / {}", of("Sheet"), of("Sheets")),
            f => of(f),
        };
        out.text(lo + DVec2::new(1.5, 1.5), height, Anchor::BottomLeft, value);
    }
    // The state, of a paper made from the vault only.
    if let Some(state) = values.get("State").filter(|s| !s.is_empty()) {
        let lo = DVec2::new(x0 + 158.0, y0 + row);
        out.line(lo, lo + DVec2::new(0.0, row), out.pens.thin);
        let head = lo + DVec2::new(1.5, row - 1.0);
        out.text(head, 1.8, Anchor::TopLeft, "State");
        let value = lo + DVec2::new(1.5, 1.5);
        out.text(value, 2.5, Anchor::BottomLeft, state.clone());
    }
    // The projection symbol (ISO 5456-2), in its cell.
    let c = DVec2::new(x0 + 145.0, y0 + row * 1.5);
    projection_symbol(out, c, sheet.projection);
}

/// The truncated cone and its end view: the cone on the left of the circles
/// for first angle, on the right for third angle.
fn projection_symbol(out: &mut Out, c: DVec2, method: drawing::Projection) {
    let (cone, circles) = match method {
        drawing::Projection::FirstAngle => (c - DVec2::new(7.0, 0.0), c + DVec2::new(8.0, 0.0)),
        drawing::Projection::ThirdAngle => (c + DVec2::new(8.0, 0.0), c - DVec2::new(7.0, 0.0)),
    };
    let (big, small, len) = (3.5, 1.75, 7.0);
    // The cone seen from the side: its large end towards the circles in
    // first angle (seen from the small end, drawn on the other side).
    let toward = (circles.x - cone.x).signum();
    let near = cone.x + toward * len / 2.0;
    let far = cone.x - toward * len / 2.0;
    out.add(
        Prim::Polyline {
            points: vec![
                DVec2::new(far, cone.y - small),
                DVec2::new(near, cone.y - big),
                DVec2::new(near, cone.y + big),
                DVec2::new(far, cone.y + small),
            ],
            closed: true,
        },
        out.pens.thin,
    );
    out.line(
        DVec2::new(far - 1.5 * toward, cone.y),
        DVec2::new(near + 1.5 * toward, cone.y),
        out.pens.axis,
    );
    out.add(
        Prim::Circle {
            center: circles,
            radius: big,
        },
        out.pens.thin,
    );
    out.add(
        Prim::Circle {
            center: circles,
            radius: small,
        },
        out.pens.thin,
    );
}

/// The sheet rectangle of every view of `sheet` (by index).
fn rects(sheet: &DrawingSheet, sources: &Sources) -> Vec<(DVec2, DVec2)> {
    sheet.views.iter().map(|v| view_rect(v, sources)).collect()
}

/// The sheet rectangle of view `v` (its frame on the canvas).
#[doc(hidden)]
pub fn view_rect(v: &View, sources: &Sources) -> (DVec2, DVec2) {
    let bounds = v
        .source
        .as_deref()
        .and_then(|id| sources.get(id))
        .and_then(|r| r.shown(v.look.unfolded).bounds);
    drawing_view::sheet_rect(v, drawing_view::extent(v, bounds))
}

/// The outline of a detail's region.
fn outline(region: &ClipRegion) -> Prim {
    match region {
        ClipRegion::Circle { center, radius } => Prim::Circle {
            center: *center,
            radius: *radius,
        },
        ClipRegion::Polygon(points) => Prim::Polyline {
            points: points.clone(),
            closed: true,
        },
    }
}

/// The height of what is written at a bend line, paper mm.
const BEND_TEXT: f64 = 2.5;

/// What is bent, written along its line in the middle of it.
fn bend_note(out: &mut Out, v: &View, m: &drawing::CachedMark, note: &drawing::BendNote) {
    let along = m.lines.iter().find_map(|l| match l {
        drawing::CachedPrim::Line { a, b } => {
            let ends = [a, b].map(|p| v.to_sheet(DVec2::from_array(*p)));
            Some(ends[1] - ends[0])
        }
        _ => None,
    });
    let Some(mut along) = along.and_then(|d| d.try_normalize()) else {
        return;
    };
    // Read from below or from the right.
    if along.x < -1e-9 || (along.x.abs() <= 1e-9 && along.y < 0.0) {
        along = -along;
    }
    let at = v.to_sheet(DVec2::from_array(m.center)) + along.perp();
    out.add(
        Prim::Text {
            at,
            height: BEND_TEXT * out.big,
            angle: along.to_angle(),
            anchor: Anchor::BottomCenter,
            text: note.text(),
        },
        out.pens.thin,
    );
}

/// The pen of an edge that is not drawn as those of its kind.
fn other_pen(pens: &Pens, pen: EdgePen) -> Option<Pen> {
    let line = match pen {
        EdgePen::Own | EdgePen::Off => return None,
        EdgePen::Thin => LineType::Continuous,
        EdgePen::Dashed => LineType::Dashed,
        EdgePen::Phantom => LineType::Phantom,
    };
    Some(Pen { line, ..pens.thin })
}

/// A view's strokes: its cache placed, the axis lines, centre marks and
/// threads its properties ask for, hatching of its cut faces, a detail's
/// circle.
fn view_strokes(out: &mut Out, v: &View) {
    let on = Drawn::of(v);
    let mut shown = Vec::new();
    for e in &v.cache.edges {
        // An edge between tangent faces: as any other, thin, or not drawn.
        let smooth = e.kind == drawing::CachedKind::Smooth;
        if smooth && v.look.tangent == TangentEdges::Hidden {
            continue;
        }
        if e.pen == EdgePen::Off {
            continue;
        }
        let prim = e.prim.prim();
        let pen = if let Some(pen) = other_pen(&out.pens, e.pen) {
            pen
        } else if e.visible && smooth && v.look.tangent == TangentEdges::Thin {
            out.pens.thin
        } else if e.visible {
            out.pens.visible
        } else {
            out.pens.hidden
        };
        out.all(on.place(&prim), pen);
        shown.push(prim);
    }
    let ringed = drawing_annot::ring_centres(v);
    for m in &v.cache.marks {
        // A hole on a ring has the ring and a stroke across it instead.
        let at = DVec2::from_array(m.center);
        if m.kind == drawing::CachedMarkKind::Center
            && ringed
                .iter()
                .any(|c| c.distance(at) <= 1e-6 * (1.0 + at.length()))
        {
            continue;
        }
        for l in &m.lines {
            out.all(on.place(&l.prim()), out.pens.axis);
        }
        if let Some(note) = &m.bend {
            bend_note(out, v, m, note);
        }
    }
    // Cosmetic threads: thin (ISO 6410), dashed where hidden.
    for e in &v.cache.threads {
        let pen = if e.visible {
            out.pens.thin
        } else {
            Pen {
                line: LineType::Dashed,
                ..out.pens.thin
            }
        };
        out.all(on.place(&e.prim.prim()), pen);
    }
    for (i, face) in v.cache.hatch.iter().enumerate() {
        let loops = face
            .iter()
            .map(|l| l.iter().map(|p| DVec2::from_array(*p)).collect())
            .collect();
        let area = Prim::Area {
            loops,
            pattern: match v.look.hatch.thin_black && hatch_looks::is_thin(face, v.scale) {
                true => None,
                false => Some(v.look.hatch.of_face(&v.cache, i)),
            },
        };
        out.all(on.place(&area), out.pens.thin);
    }
    for b in &v.cache.borders {
        let half = v.shape.halved_along(b);
        out.all(
            on.place(&b.prim()),
            if half { out.pens.axis } else { out.pens.thin },
        );
    }
    let (thin, axis) = on.outlines(v, &shown);
    out.all(thin, out.pens.thin);
    out.all(axis, out.pens.axis);
    if let Some((_, _, region)) = v.kind.detail() {
        out.all(on.place_whole(&outline(&region)), out.pens.thin);
    }
    for d in &v.dimensions {
        if let Some(apart) = &mut out.apart {
            if let Some(dim) = drawing_dim::as_dxf(v, d) {
                apart.dims.push(dim);
                continue;
            }
            apart.drawn += 1;
        }
        out.strokes.extend(drawing_dim::dimension_strokes(v, d));
    }
    for n in &v.gdt {
        out.strokes.extend(drawing_dim::note_strokes(v, n));
    }
    for a in &v.annotations {
        out.strokes.extend(drawing_annot::view_strokes(v, a));
    }
}

/// The dimensions, notes and annotations of `sheet`'s views, then its own
/// annotations and tables: (id, name, sheet box).
fn annotations(sheet: &DrawingSheet) -> Vec<(drawing::ItemId, String, (DVec2, DVec2))> {
    let mut out = Vec::new();
    for v in &sheet.views {
        for a in &v.annotations {
            if let Some(b) = drawing_dim::bounds(&drawing_annot::view_strokes(v, a)) {
                out.push((a.id, a.label(), b));
            }
        }
    }
    for a in &sheet.annotations {
        if let Some(b) = drawing_dim::bounds(&drawing_annot::sheet_strokes(sheet, a)) {
            out.push((a.id, a.label(), b));
        }
    }
    for t in &sheet.tables {
        out.push((t.id, t.label(), t.rect(&sheet.style())));
    }
    for v in &sheet.views {
        for d in &v.dimensions {
            if let Some(b) = drawing_dim::bounds(&drawing_dim::dimension_strokes(v, d)) {
                out.push((d.id, d.label_with(v.words()), b));
            }
        }
        for n in &v.gdt {
            if let Some(b) = drawing_dim::bounds(&drawing_dim::note_strokes(v, n)) {
                out.push((n.id, n.label(), b));
            }
        }
    }
    out
}

/// `(2)` behind a name: it is on sheet 2.
fn on_sheet(number: Option<usize>) -> String {
    number.map_or_else(String::new, |n| format!(" ({n})"))
}

/// The label under a view: its name, with the number of the sheet it is made
/// from when that is another one, then its scale.
fn label(out: &mut Out, v: &View, rect: (DVec2, DVec2), from: Option<usize>) {
    use crate::drawing_view_label::{heights, label};
    let [mut name, scale] = v.label();
    name.push_str(&on_sheet(from));
    let [high, low] = heights(v);
    let at = label(v, rect);
    out.text(at.name, high, Anchor::BottomCenter, name);
    out.text(at.scale, low, Anchor::BottomCenter, scale);
}

/// The callout of `child` drawn in its parent `parent` (whose sheet
/// rectangle is `rect`): a section's cut line, a detail's circle, an
/// auxiliary view's arrow; `on` is the number of the sheet `child` is on, when
/// that is another one.
fn callout(out: &mut Out, parent: &View, rect: (DVec2, DVec2), child: &View, on: Option<usize>) {
    let letter = format!("{}{}", child.ident, on_sheet(on));
    match &child.kind {
        ViewKind::Section { flip, .. } => {
            let Some(cut) = CutLine::of(&child.kind) else {
                return;
            };
            let corners: Vec<DVec2> = cut
                .corners()
                .into_iter()
                .map(|p| parent.to_sheet(p))
                .collect();
            let n = corners.len();
            let (a, b) = (corners[0], corners[n - 1]);
            let (Some(d), Some(last)) = (
                (corners[1] - a).try_normalize(),
                (b - corners[n - 2]).try_normalize(),
            ) else {
                return;
            };
            for w in corners.windows(2) {
                out.line(w[0], w[1], out.pens.axis);
            }
            // Where a stepped cut turns, short thick strokes (ISO 128-40).
            for w in corners.windows(3) {
                let (u, v) = ((w[0] - w[1]), (w[2] - w[1]));
                for e in [u, v] {
                    let e = e.normalize_or_zero() * e.length().min(3.0);
                    out.line(w[1], w[1] + e, out.pens.frame);
                }
            }
            for (p, inward, along) in [(a, d, d), (b, -last, last)] {
                let look = drawing_view::across_look(along, *flip);
                // A thick stroke at each end, the arrow looking along the
                // view, the letter behind it.
                out.line(p, p + inward * 6.0, out.pens.frame);
                let tail = p - inward * 2.0;
                out.line(tail, tail + look * 8.0, out.pens.thin);
                out.arrow_head(tail + look * 8.0, look, 3.0);
                out.text(
                    tail + look * 12.0,
                    5.0 * out.big,
                    Anchor::Center,
                    letter.clone(),
                );
            }
        }
        ViewKind::Detail { .. } => {
            let Some((c, half, region)) = child.kind.detail() else {
                return;
            };
            out.add(
                outline(&region).placed(parent.scale, parent.to_sheet(c) - c * parent.scale),
                out.pens.thin,
            );
            let diagonal = DVec2::new(1.0, 1.0).normalize();
            let corner = match region {
                ClipRegion::Circle { .. } => diagonal * half.x,
                ClipRegion::Polygon(_) => half,
            };
            let at = parent.to_sheet(c + corner) + diagonal * 4.0;
            out.text(at, 5.0 * out.big, Anchor::Center, letter);
        }
        ViewKind::Auxiliary { angle, flip, .. } => {
            let look = drawing_view::across_look(drawing_view::angle_dir(*angle), *flip);
            let mid = (rect.0 + rect.1) / 2.0;
            let half = (rect.1 - rect.0) / 2.0;
            let reach = half.x * look.x.abs() + half.y * look.y.abs();
            let tail = mid - look * (reach + 18.0);
            out.line(tail, tail + look * 10.0, out.pens.thin);
            out.arrow_head(tail + look * 10.0, look, 3.0);
            out.text(tail - look * 4.0, 5.0 * out.big, Anchor::Center, letter);
        }
        _ => {}
    }
}

/// The whole active sheet of `doc`, laid out.
pub fn layout(doc: &crate::doc::Document, sources: &Sources) -> Option<Sheet> {
    layout_sheet(doc, sources, doc.drawing()?.active_sheet)
}

/// What the title block of sheet `id` of `doc` says, by field
/// (`drawing_template::FIELDS`).
pub fn title_values(
    doc: &crate::doc::Document,
    sources: &Sources,
    id: drawing::ItemId,
) -> Option<std::collections::BTreeMap<String, String>> {
    let d = doc.drawing()?;
    let at = d.sheets.iter().position(|s| s.id == id)?;
    let sheet = &d.sheets[at];
    let shown = shown_document(d, sheet, sources);
    let number = (at + 1, d.sheets.len());
    Some(crate::drawing_template::field_values(
        doc, sheet, number, shown,
    ))
}

/// Sheet `id` of `doc`, laid out.
pub fn layout_sheet(
    doc: &crate::doc::Document,
    sources: &Sources,
    id: drawing::ItemId,
) -> Option<Sheet> {
    lay_out(doc, sources, id, Out::default()).map(|(sheet, _)| sheet)
}

/// Sheet `id` of `doc`, laid out, and which of its strokes are those of each
/// view.
#[allow(clippy::type_complexity)]
pub fn layout_by_view(
    doc: &crate::doc::Document,
    sources: &Sources,
    id: drawing::ItemId,
) -> Option<(Sheet, Vec<(drawing::ItemId, std::ops::Range<usize>)>)> {
    let (sheet, out) = lay_out(doc, sources, id, Out::default())?;
    Some((sheet, out.views))
}

/// Sheet `id` of `doc`, laid out without the dimensions a DXF file can keep,
/// and these.
pub fn layout_sheet_apart(
    doc: &crate::doc::Document,
    sources: &Sources,
    id: drawing::ItemId,
) -> Option<(Sheet, Apart)> {
    let out = Out {
        apart: Some(Apart::default()),
        ..Out::default()
    };
    let (sheet, out) = lay_out(doc, sources, id, out)?;
    Some((sheet, out.apart.unwrap_or_default()))
}

fn lay_out(
    doc: &crate::doc::Document,
    sources: &Sources,
    id: drawing::ItemId,
    mut out: Out,
) -> Option<(Sheet, Out)> {
    let d = doc.drawing()?;
    let sheet = d.sheet(id)?;
    out.pens = Pens::of(sheet.common.style.as_ref());
    out.big = enlarged(sheet.common.style.as_ref());
    let own_frame = sheet.template.as_ref().is_some_and(|t| t.whole);
    if !sheet.no_frame && !own_frame {
        frame(&mut out, sheet);
    }
    let number = d.sheets.iter().position(|s| s.id == sheet.id).unwrap_or(0) + 1;
    let shown = shown_document(d, sheet, sources);
    if !sheet.no_title_block {
        let values =
            crate::drawing_template::field_values(doc, sheet, (number, d.sheets.len()), shown);
        match &sheet.template {
            Some(t) => out.strokes.extend(t.strokes_on(sheet.size(), &values)),
            None => title_block(&mut out, sheet, &values),
        }
    }
    out.strokes.extend(sheet.list_strokes());
    let rects = rects(sheet, sources);
    for (v, rect) in sheet.views.iter().zip(&rects) {
        let first = out.strokes.len();
        view_strokes(&mut out, v);
        if !v.look.no_label {
            let from = v.kind.parent().and_then(|p| d.elsewhere(p, sheet.id));
            label(&mut out, v, *rect, from);
        }
        out.views.push((v.id, first..out.strokes.len()));
    }
    for b in &sheet.blocks {
        out.strokes.extend(b.sheet_strokes());
    }
    for a in &sheet.annotations {
        out.strokes.extend(drawing_annot::sheet_strokes(sheet, a));
    }
    for t in &sheet.tables {
        out.strokes.extend(t.strokes(doc.units(), &sheet.style()));
        // A hole or point table tags what it lists in its view.
        if let Some((_, v)) = t.content.view().and_then(|id| d.view(id)) {
            out.strokes.extend(t.tag_strokes(v));
        }
    }
    // Callouts of the views made from views of this sheet (on any sheet).
    for child in d.views() {
        let Some(p) = child.kind.parent() else {
            continue;
        };
        if let Some(i) = sheet.views.iter().position(|v| v.id == p) {
            let on = d.elsewhere(child.id, sheet.id);
            callout(&mut out, &sheet.views[i], rects[i], child, on);
        }
    }
    let laid = Sheet {
        size: sheet.size(),
        strokes: std::mem::take(&mut out.strokes),
    };
    Some((laid, out))
}

/// Something on the active sheet the canvas picks and moves by its box: a
/// view, then a 2D block. Its name and its box in sheet millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetView {
    pub name: String,
    pub min: DVec2,
    pub max: DVec2,
    /// The canvas draws its box (a view's frame) even when it is not
    /// selected.
    pub framed: bool,
}

impl Session {
    /// The active drawing sheet, frame, title block, views and annotations
    /// placed, or `None` when the active document is not a drawing.
    pub fn drawing_sheet(&self) -> Option<Sheet> {
        let mut sheet = layout(&self.cx.doc, &self.cx.drawing)?;
        // What the running command shows: a dimension following the cursor.
        if let Some(cmd) = self.active.as_ref() {
            if let Some(other) = cmd.sheet_instead() {
                return Some(other.clone());
            }
            sheet.strokes.extend(cmd.sheet_preview(&self.cx));
        }
        Some(sheet)
    }

    /// Every sheet of the active drawing, in order (File > Export PDF
    /// writes one page each).
    pub fn drawing_sheets(&self) -> Vec<Sheet> {
        let Some(d) = self.cx.doc.drawing() else {
            return Vec::new();
        };
        d.sheets
            .iter()
            .filter_map(|s| layout_sheet(&self.cx.doc, &self.cx.drawing, s.id))
            .collect()
    }

    /// The views of the active sheet, then its 2D blocks, in the order
    /// the canvas indexes them in [`Session::drawing_pick`] and
    /// [`Session::drawing_move_view`].
    pub fn drawing_views(&self) -> Vec<SheetView> {
        let Some(d) = self.cx.doc.drawing() else {
            return Vec::new();
        };
        let sheet = d.active();
        let views =
            sheet
                .views
                .iter()
                .zip(rects(sheet, &self.cx.drawing))
                .map(|(v, (min, max))| SheetView {
                    name: v.name.clone(),
                    min,
                    max,
                    framed: true,
                });
        let blocks = sheet.blocks.iter().map(|b| {
            let (min, max) = b.rect();
            SheetView {
                name: b.name.clone(),
                min,
                max,
                framed: false,
            }
        });
        let notes = annotations(sheet)
            .into_iter()
            .map(|(_, name, (min, max))| SheetView {
                name,
                min,
                max,
                framed: false,
            });
        views.chain(blocks).chain(notes).collect()
    }

    /// The ids of [`Session::drawing_views`], in its order.
    pub(crate) fn sheet_view_ids(&self) -> Vec<drawing::ItemId> {
        let Some(d) = self.cx.doc.drawing() else {
            return Vec::new();
        };
        let sheet = d.active();
        let ids = sheet.views.iter().map(|v| v.id);
        ids.chain(sheet.blocks.iter().map(|b| b.id))
            .chain(annotations(sheet).into_iter().map(|(id, _, _)| id))
            .collect()
    }

    /// The id of thing `index` of [`Session::drawing_views`].
    pub(crate) fn sheet_view_id(&self, index: usize) -> Option<drawing::ItemId> {
        self.sheet_view_ids().get(index).copied()
    }

    /// The selected thing of the active sheet (its index in
    /// [`Session::drawing_views`]); the canvas draws its box highlighted.
    pub fn drawing_selected_view(&self) -> Option<usize> {
        self.sheet_view_ids().into_iter().position(|id| {
            self.cx
                .selection
                .contains(&crate::command::SelItem::Feature(drawing::item(id)))
        })
    }

    /// A double-click on thing `index` of [`Session::drawing_views`] with
    /// no command running: opens what edits it: a view's
    /// properties, a dimension's properties, a note's text.
    pub fn drawing_edit(&mut self, index: usize) -> bool {
        if self.active.is_some() {
            return false;
        }
        let id = self.sheet_view_id(index);
        id.is_some_and(|id| self.open_drawing_item(id))
    }

    /// [`Self::drawing_edit`] of the view, dimension or note `id`.
    pub(crate) fn open_drawing_item(&mut self, id: drawing::ItemId) -> bool {
        let Some(d) = self.cx.doc.drawing() else {
            return false;
        };
        let command = if d.view(id).is_some() {
            "drw_view_properties"
        } else if d
            .annotation_view(id)
            .is_some_and(|v| v.dimensions.iter().any(|x| x.id == id))
        {
            "drw_dim_properties"
        } else if d.has_note(id) {
            "drw_note_properties"
        } else if d.table(id).is_some() {
            // It takes the table that is selected.
            self.cx.selection = vec![crate::command::SelItem::Feature(drawing::item(id))];
            return self.run("drw_table_properties");
        } else {
            return false;
        };
        // The command takes the thing clicked.
        if !self.run(command) {
            return false;
        }
        self.click(drawing::item(id), false);
        true
    }

    /// The box (sheet mm, lower left and upper right) of every thing on sheet
    /// `id`, in front or not.
    pub fn drawing_boxes(&self, id: drawing::ItemId) -> Vec<(drawing::ItemId, (DVec2, DVec2))> {
        let Some(sheet) = self.cx.doc.drawing().and_then(|d| d.sheet(id)) else {
            return Vec::new();
        };
        let views = sheet.views.iter().map(|v| v.id);
        let blocks = sheet.blocks.iter().map(|b| (b.id, b.rect()));
        let notes = annotations(sheet).into_iter().map(|(id, _, at)| (id, at));
        (views.zip(rects(sheet, &self.cx.drawing)))
            .chain(blocks)
            .chain(notes)
            .collect()
    }

    /// The sheet rectangle (mm, lower left and upper right) of each view of
    /// the active sheet, by view id: for the canvas to pick and frame
    /// views.
    pub fn drawing_view_rects(&self) -> Vec<(drawing::ItemId, DVec2, DVec2)> {
        let Some(d) = self.cx.doc.drawing() else {
            return Vec::new();
        };
        let sheet = d.active();
        sheet
            .views
            .iter()
            .zip(rects(sheet, &self.cx.drawing))
            .map(|(v, (lo, hi))| (v.id, lo, hi))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_drawing_shows_its_frame_and_title_block() {
        let doc = crate::doc::Document::new_drawing("Drawing1".into());
        let sheet = layout(&doc, &Sources::default()).unwrap();
        assert_eq!(sheet.size, DVec2::new(1189.0, 841.0));
        let texts: Vec<&str> = sheet
            .strokes
            .iter()
            .filter_map(|s| match &s.prim {
                Prim::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        for want in [
            "1", "24", "A", "R", "Title", "Drawing1", "1:1", "A0", "1 / 1",
        ] {
            assert!(texts.contains(&want), "{want} on the sheet: {texts:?}");
        }
        // The frame is the thick first stroke.
        assert_eq!(sheet.strokes[0].pen.width, 0.7);
        assert_eq!(grid_letter(15), "R");
    }
}
