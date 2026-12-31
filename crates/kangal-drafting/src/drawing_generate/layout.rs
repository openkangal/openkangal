// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where generated dimensions go around a view (docs/design/drafting.md,
//! section 12): lengths in rows outside it at even steps, the short ones
//! inside; radii, diameters, angles and chamfers where their text is free.
//! None goes over the frame, the title block, another view, the name of a
//! view, a table or another dimension; one that finds no place has none.

use super::marks::{Marks, Seen};
use crate::drawing::{CachedPrim, ItemId, View};
use crate::drawing_dim::{self as dd, DimKind, Dimension};
use crate::drawing_dim_box::prims_box;
use crate::drawing_view_label as name;
use crate::drawing_view_room::{joined, meets, Rect};
use glam::DVec2;
use kangal_kernel::draw2d::Prim;
use std::f64::consts::TAU;

/// The most rows on one side of a view.
const MOST_ROWS: usize = 40;
/// How far dimensions stay from the frame and from what is not of their
/// view, paper mm.
const CLEAR: f64 = 2.0;

/// The box around the edges of view `v`, view plane.
pub fn view_box(v: &View) -> Option<(DVec2, DVec2)> {
    let prims: Vec<Prim> = v.cache.edges.iter().map(|e| e.prim.prim()).collect();
    prims_box(&prims)
}

/// The sheet the views stand on: what their dimensions keep clear of.
#[derive(Clone, Debug, Default)]
pub struct Ground {
    /// Inside the frame, and the title block.
    pub frame: Option<Rect>,
    pub block: Option<Rect>,
    /// The views with what belongs to them, by id; tables, blocks, notes.
    pub taken: Vec<(Option<ItemId>, Rect)>,
}

impl Ground {
    /// The room on `sheet` beside the boxes `taken`.
    pub fn on(sheet: &crate::drawing::DrawingSheet, taken: Vec<(Option<ItemId>, Rect)>) -> Ground {
        use crate::drawing_pens::{MARGIN, MARGIN_LEFT};
        let (size, title) = (sheet.size(), crate::drawing_view::title_block_size(sheet));
        let foot = DVec2::new(size.x - MARGIN, MARGIN);
        Ground {
            frame: Some((DVec2::new(MARGIN_LEFT, MARGIN), size - DVec2::splat(MARGIN))),
            block: (title.min_element() > 0.0).then(|| {
                (
                    DVec2::new(foot.x - title.x, foot.y),
                    DVec2::new(foot.x, foot.y + title.y),
                )
            }),
            taken,
        }
    }

    /// Is `r`, something of view `own`, clear of all the rest?
    fn holds(&self, own: ItemId, r: Rect) -> bool {
        let inside = self.frame.is_none_or(|(lo, hi)| {
            r.0.cmpge(lo + DVec2::splat(CLEAR)).all() && r.1.cmple(hi - DVec2::splat(CLEAR)).all()
        });
        inside
            && !self.block.is_some_and(|b| meets(r, b, CLEAR))
            && !(self.taken.iter()).any(|(id, t)| *id != Some(own) && meets(r, *t, CLEAR))
    }

    /// `r` belongs to view `own` from now on.
    fn take(&mut self, own: ItemId, r: Rect) {
        match self.taken.iter_mut().find(|t| t.0 == Some(own)) {
            Some(t) => t.1 = joined(t.1, r),
            None => self.taken.push((Some(own), r)),
        }
    }
}

/// Where a dimension goes, its text along its line, and what it draws there.
type Place = (DVec2, Option<f64>, Seen);

/// The dimensions of one view while more are put round it.
pub struct Layout<'a> {
    view: &'a View,
    /// The box of its edges: view plane, and on the sheet.
    edges: (DVec2, DVec2),
    rect: Rect,
    spacing: dd::Spacing,
    /// What is drawn there.
    marks: Marks,
    /// What stands below the view, and so above its name.
    below: Vec<Rect>,
}

impl<'a> Layout<'a> {
    /// The layout of `view` with the dimensions and notes it has. `None`:
    /// nothing is drawn in it.
    pub fn of(view: &'a View, spacing: dd::Spacing) -> Option<Layout<'a>> {
        let edges = view_box(view)?;
        let (a, b) = (view.to_sheet(edges.0), view.to_sheet(edges.1));
        let mut out = Layout {
            view,
            edges,
            rect: (a.min(b), a.max(b)),
            spacing,
            marks: Marks::of_edges(view),
            below: Vec::new(),
        };
        for d in &view.dimensions {
            let seen = Seen::of(view, d);
            out.keep(d, seen);
        }
        for n in &view.gdt {
            out.marks.add(Seen::strokes(&dd::note_strokes(view, n)));
        }
        for a in &view.annotations {
            let strokes = crate::drawing_annot::view_strokes(view, a);
            out.marks.add(Seen::strokes(&strokes));
        }
        Some(out)
    }

    /// Does the name of the view keep clear of `d`?
    fn is_below(&self, d: &Dimension) -> bool {
        name::may_meet(self.view, self.rect, d)
    }

    fn keep(&mut self, d: &Dimension, seen: Seen) {
        if let Some(r) = seen.rect.filter(|_| self.is_below(d)) {
            self.below.push(r);
        }
        self.marks.add(seen);
    }

    /// Puts `d` where it is free and says so; `false`: there is no place.
    pub fn place(&mut self, ground: &mut Ground, d: &mut Dimension) -> bool {
        let found = match d.linear_frame() {
            Some(_) => self.in_rows(ground, d),
            None => self.beside(ground, d),
        };
        let Some((at, shift, seen)) = found else {
            return false;
        };
        d.at = at.to_array();
        d.text_shift = shift;
        if let Some(r) = seen.rect {
            ground.take(self.view.id, r);
        }
        self.keep(d, seen);
        if !self.view.look.no_label {
            // Its name has moved below it.
            let x = (self.rect.0.x + self.rect.1.x) / 2.0;
            let label = name::under(self.view, x, self.rect.0.y, &self.below);
            ground.take(self.view.id, label.rect);
        }
        true
    }

    /// `d` at `at`, if nothing is in its way, and how many lines it crosses.
    fn fits(&self, ground: &Ground, d: &Dimension, at: DVec2) -> Option<(usize, Seen)> {
        let mut there = d.clone();
        there.at = at.to_array();
        // Far enough out an automatic length would measure another way.
        let same = match (d.measured(), there.measured()) {
            (Some(a), Some(b)) => (a - b).abs() <= 1e-6 * (1.0 + a),
            _ => false,
        };
        if !same {
            return None;
        }
        let seen = Seen::of(self.view, &there);
        let rect = seen.rect?;
        if !ground.holds(self.view.id, rect) {
            return None;
        }
        if self.is_below(&there) && !self.view.look.no_label {
            // The name goes under it and needs its room too.
            let mut below = self.below.clone();
            below.push(rect);
            let x = (self.rect.0.x + self.rect.1.x) / 2.0;
            let label = name::under(self.view, x, self.rect.0.y, &below);
            if !ground.holds(self.view.id, label.rect) {
                return None;
            }
        }
        let crossed = self.marks.crossed(&seen, 0.9 * self.spacing.between)?;
        Some((crossed, seen))
    }

    /// A length: on the side nearest what it measures, in the first row
    /// that takes it and crosses the fewest lines; else on the other side.
    fn in_rows(&self, ground: &Ground, d: &Dimension) -> Option<Place> {
        let (p, q, dir) = d.linear_frame()?;
        let mid = (p + q) / 2.0;
        let near = self.side(mid, dir);
        let scale = self.view.scale.max(1e-9);
        let forms = self.forms(d, mid);
        for side in [near, -near] {
            let (lo, hi) = self.edges;
            let corners = [lo, hi, DVec2::new(lo.x, hi.y), DVec2::new(hi.x, lo.y)];
            let out = corners.map(|c| c.dot(side));
            let edge = out.into_iter().fold(f64::NEG_INFINITY, f64::max);
            let mut best: Option<(usize, Place)> = None;
            for row in 0..MOST_ROWS {
                let step = self.spacing.offset + row as f64 * self.spacing.between;
                let at = mid + side * (edge + step / scale - mid.dot(side));
                for form in &forms {
                    let Some((crossed, seen)) = self.fits(ground, form, at) else {
                        continue;
                    };
                    if best.as_ref().is_none_or(|b| crossed < b.0) {
                        best = Some((crossed, (at, form.text_shift, seen)));
                    }
                }
                if best.as_ref().is_some_and(|b| b.0 == 0) {
                    break;
                }
            }
            if let Some((_, place)) = best {
                return Some(place);
            }
        }
        None
    }

    /// `d`, and where it is too short for its text also with the text past
    /// its other end; the one that leads out of the view first.
    fn forms(&self, d: &Dimension, mid: DVec2) -> Vec<Dimension> {
        let mut out = vec![d.clone()];
        let Some((p, q, _)) = d.linear_frame().filter(|_| d.text_shift.is_none()) else {
            return out;
        };
        let on = |p: DVec2| self.view.to_sheet(p);
        let Some((dir, _)) = d.line_direction() else {
            return out;
        };
        let way = if (q - p).dot(dir) < 0.0 { -dir } else { dir };
        // The text of a dimension line through its own middle.
        let mut there = d.clone();
        there.at = mid.to_array();
        let beyond = Seen::of(self.view, &there).text_along(on(mid), way);
        if beyond.abs() < 1.0 {
            return out;
        }
        let mut other = d.clone();
        other.text_shift = Some(-beyond / self.view.scale.max(1e-9));
        let centre = (self.edges.0 + self.edges.1) / 2.0;
        if (mid - centre).dot(way) * beyond < 0.0 {
            out.insert(0, other);
        } else {
            out.push(other);
        }
        out
    }

    /// The side of the box nearest `mid`, outwards and square to `dir`. What
    /// lies in the middle goes to the right or on top, all of it.
    fn side(&self, mid: DVec2, dir: DVec2) -> DVec2 {
        let mut n = DVec2::new(-dir.y, dir.x);
        if n.x < -1e-6 || (n.x < 1e-6 && n.y < 0.0) {
            n = -n;
        }
        let (lo, hi) = self.edges;
        let middle = 1e-6 * (1.0 + lo.distance(hi));
        if (mid - (lo + hi) / 2.0).dot(n) >= -middle {
            n
        } else {
            -n
        }
    }

    /// A radius, a diameter, an angle or a chamfer: its own place, or the
    /// nearest one round what it measures where its text is free.
    fn beside(&self, ground: &Ground, d: &Dimension) -> Option<Place> {
        let step = self.spacing.between / self.view.scale.max(1e-9);
        let mut best: Option<(usize, DVec2, Seen)> = None;
        for at in places(d, step) {
            let Some((crossed, seen)) = self.fits(ground, d, at) else {
                continue;
            };
            if best.as_ref().is_none_or(|b| crossed < b.0) {
                best = Some((crossed, at, seen));
            }
            if crossed == 0 {
                break;
            }
        }
        best.map(|(_, at, seen)| (at, d.text_shift, seen))
    }
}

/// The places a dimension that is no length may have, its own first, then
/// farther out and round what it measures; `step` in the view plane.
fn places(d: &Dimension, step: f64) -> Vec<DVec2> {
    let at = d.at();
    let mut out = vec![at];
    let circle = d.refs.first().and_then(|r| Some((r.circle()?, &r.last)));
    if let (DimKind::Radius | DimKind::Diameter, Some(((c, _), last))) = (d.kind, circle) {
        let from = at - c;
        // An arc is pointed at from within its own angle.
        let reach = match last {
            CachedPrim::Arc { start, end, .. } => 0.45 * (end - start).rem_euclid(TAU),
            _ => TAU / 2.0,
        };
        for ring in 0..8 {
            let long = from.length() + ring as f64 * step;
            for k in 0..=12 {
                let turn = reach * f64::from(k) / 12.0;
                for turn in [turn, -turn] {
                    let u = DVec2::from_angle(turn).rotate(from.normalize_or_zero());
                    out.push(c + u * long);
                }
            }
        }
        return out;
    }
    // An angle grows from its corner, a chamfer goes out square to its edge.
    let from = match (d.refs.as_slice(), d.kind) {
        ([a, b], DimKind::Angle) => a.line().zip(b.line()).and_then(|(a, b)| corner(a, b)),
        ([a, ..], _) => a.line().map(|(p, q)| (p + q) / 2.0),
        _ => None,
    };
    let Some(way) = from.and_then(|f| (at - f).try_normalize()) else {
        return out;
    };
    let aside = if matches!(d.kind, DimKind::Angle) {
        0
    } else {
        6
    };
    for ring in 0..12 {
        for k in -aside..=aside {
            out.push(at + (way * f64::from(ring) + way.perp() * f64::from(k)) * step);
        }
    }
    out
}

/// Where two lines meet.
fn corner(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> Option<DVec2> {
    let (d, e) = (a.1 - a.0, b.1 - b.0);
    let den = d.perp_dot(e);
    (den.abs() > 1e-12).then(|| a.0 + d * ((b.0 - a.0).perp_dot(e) / den))
}
