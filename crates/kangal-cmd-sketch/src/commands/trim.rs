// SPDX-License-Identifier: AGPL-3.0-or-later
//! Trim, Quick Trim and Break (Operation group): shorten, cut away
//! or split elements where they meet other elements.
//!
//! All three are driven by clicks on the sketch plane: where the click lands
//! matters (the part to keep, the piece to delete), so they take indicated
//! points and look for the curve under them (`Cx::pick_tol`), not whole
//! picked elements. Constraints follow as described at `modify::replace`.
//!
//! The mode rows: Trim has Trim All Elements (the default) and Trim First
//! Element, which leaves the second element whole; Quick Trim has Break and
//! Rubber In (the default: the clicked piece goes), Break and Rubber Out (only
//! the clicked piece stays) and Break and Keep (the element is split at every
//! crossing and every piece stays). The mode used last comes back.

use super::modify::{element_at, linked, replace, Piece};
use super::trim_many::Many;
use crate::auto_constraint;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Request, SelItem, ToolMemory, ToolSettings,
};
use crate::geom2::{self, End};
use crate::sketch::{ConstraintKind, ElementId, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Two elements: each keeps the part that was clicked, up to the other.
    Trim,
    /// One click: the piece between the nearest intersections is deleted.
    Quick,
    /// An element and a point or a limiting element: two pieces.
    Break,
}

/// Trim's mode row.
const TRIM_MODE: &str = "sk_trim_mode";
/// Trim's modes, in list order; the first is the default.
pub const TRIM_MODES: [&str; 2] = ["sk_trim_all", "sk_trim_first"];
/// Quick Trim's mode row.
const QUICK_MODE: &str = "sk_quick_trim_mode";
/// Quick Trim's modes, in list order; the first is the default.
pub const QUICK_MODES: [&str; 3] = ["sk_rubber_in", "sk_rubber_out", "sk_break_and_keep"];
const RUBBER_OUT: usize = 1;
const BREAK_AND_KEEP: usize = 2;

pub struct TrimTool {
    mode: Mode,
    /// The option of the mode row: an index into [`TRIM_MODES`] or
    /// [`QUICK_MODES`].
    option: usize,
    /// The first click of Trim and Break: the element and where it was hit.
    first: Option<(ElementId, DVec2)>,
    /// Trim of the elements that were selected before the tool.
    many: Option<Many>,
}

impl TrimTool {
    pub fn new(mode: Mode) -> Self {
        TrimTool {
            mode,
            option: 0,
            first: None,
            many: None,
        }
    }

    /// The tool in the option used last.
    pub fn remembered(mode: Mode, memory: &ToolMemory) -> Self {
        let option = match mode {
            Mode::Trim => memory.trim_mode.min(TRIM_MODES.len() - 1),
            Mode::Quick => memory.quick_trim_mode.min(QUICK_MODES.len() - 1),
            Mode::Break => 0,
        };
        TrimTool {
            option,
            ..Self::new(mode)
        }
    }

    fn row(&self) -> Option<(&'static str, &'static [&'static str])> {
        match self.mode {
            Mode::Trim => Some((TRIM_MODE, &TRIM_MODES)),
            Mode::Quick => Some((QUICK_MODE, &QUICK_MODES)),
            Mode::Break => None,
        }
    }
}

/// Every other element that can limit `id`, with its curve.
fn others(sketch: &Sketch, id: ElementId) -> Vec<(ElementId, SketchEntity)> {
    sketch
        .elements
        .iter()
        .filter(|e| e.id != id && !matches!(e.curve, SketchEntity::Point { .. }))
        .map(|e| (e.id, e.curve.clone()))
        .collect()
}

/// Joins the new end `end` of a trimmed piece, at `at`, to the element that
/// cut it there: to that element's end or point where one lies at `at`
/// (and a coincidence of that point with the piece's curve is dropped: the
/// joint implies it), else onto its curve. The joint goes through the
/// solver's check (auto-constraints.md).
pub(super) fn join(sketch: &mut Sketch, end: Ref, at: DVec2, cutters: &[(DVec2, ElementId)]) {
    let Some(piece) = end.element() else {
        return;
    };
    for (_, cutter) in cutters.iter().filter(|c| c.0.distance(at) < 1.0e-6) {
        let point = sketch.element(*cutter).and_then(|e| {
            e.points()
                .into_iter()
                .filter(|(r, _)| r.part != Part::Center)
                .find(|(_, q)| q.distance(at) < 1.0e-6)
                .map(|(r, _)| r)
        });
        let mut trial = sketch.clone();
        let kind = match point {
            Some(point) => {
                let on_piece = |r: &Ref| *r == Ref::curve(piece);
                trial.constraints.retain(|c| match c.kind {
                    ConstraintKind::Coincident { a, b } => {
                        !(a == point && on_piece(&b) || b == point && on_piece(&a))
                    }
                    _ => true,
                });
                ConstraintKind::Coincident { a: end, b: point }
            }
            None => ConstraintKind::Coincident {
                a: end,
                b: Ref::curve(*cutter),
            },
        };
        if auto_constraint::add(&mut trial, kind).is_some() {
            *sketch = trial;
            return;
        }
    }
}

/// The pieces of an element with the flags of an ordinary split, so that one
/// can be dropped: `(piece index, pieces)`.
fn pieces_of(curve: &SketchEntity, cuts: &[DVec2]) -> Vec<Piece> {
    Piece::split(curve, cuts)
}

/// Where the moved ends of a trimmed element are, as references.
pub(super) fn moved_ends(id: ElementId, piece: &Piece) -> Vec<(Ref, DVec2)> {
    let mut out = Vec::new();
    let (a, b) = match piece.curve {
        SketchEntity::Line { a, b } => (a, b),
        SketchEntity::Arc { start, end, .. }
        | SketchEntity::Ellipse {
            arc: Some([start, end]),
            ..
        } => (start, end),
        SketchEntity::Spline {
            ref points,
            closed: false,
            ..
        } if points.len() > 1 => (points[0], points[points.len() - 1]),
        _ => return out,
    };
    if !piece.start_original {
        out.push((Ref::start(id), a));
    }
    if !piece.end_original {
        out.push((Ref::end(id), b));
    }
    out
}

/// What Trim makes of `curve` clicked at `at`, limited by `other`: the piece
/// that was clicked, cut at the places the other curve crosses it; or, when it
/// does not reach, the element run on to meet the other's carrier: a line and
/// an arc along themselves, a spline straight on from its end.
fn trimmed(curve: &SketchEntity, other: &SketchEntity, at: DVec2) -> Option<Piece> {
    let meets = geom2::meets_run_on(curve, other, at);
    let on: Vec<DVec2> = meets
        .iter()
        .copied()
        .filter(|p| geom2::contains(curve, *p))
        .collect();
    if !on.is_empty() {
        let pieces = pieces_of(curve, &on);
        if pieces.len() < 2 {
            return None;
        }
        let k = geom2::piece_at(curve, &on, at);
        return pieces.get(k).cloned();
    }
    // It stops short: reach the other's carrier from the nearest end.
    let SketchEntity::Line { .. } = *curve else {
        let run_on = geom2::extended(curve, other, at)?;
        return Some(Piece {
            curve: run_on.curve,
            start_original: run_on.end == End::End,
            end_original: run_on.end == End::Start,
        });
    };
    let x = meets
        .iter()
        .copied()
        .min_by(|p, q| p.distance(at).total_cmp(&q.distance(at)))?;
    let t = geom2::param(curve, x);
    if t > 1.0 {
        Piece::cut_back(curve, End::Start, x)
    } else if t < 0.0 {
        Piece::cut_back(curve, End::End, x)
    } else {
        None
    }
}

/// The end of `piece` that was made longer than `curve`, if one was.
fn run_to(id: ElementId, curve: &SketchEntity, piece: &Piece) -> Option<DVec2> {
    let mut ends = moved_ends(id, piece).into_iter().map(|e| e.1);
    ends.find(|q| !geom2::contains(curve, *q))
}

/// `curve` cut at `corner`, a place on it, the part clicked at `at` kept;
/// `whole` when the corner is not on it or it has no ends to cut back to.
fn cut_at_corner(
    curve: &SketchEntity,
    corner: DVec2,
    at: DVec2,
    whole: Option<Piece>,
) -> Option<Piece> {
    if geom2::ends(curve).is_none() || !geom2::contains(curve, corner) {
        return whole;
    }
    let pieces = pieces_of(curve, &[corner]);
    if pieces.len() < 2 {
        return None;
    }
    pieces.get(geom2::piece_at(curve, &[corner], at)).cloned()
}

/// Trim of `first` and `second`, each with where it was clicked: what each
/// becomes. One that is run on meets the other at one place, and there the
/// other is cut too, though the whole circle of an arc crosses it twice: the
/// two make one corner.
fn trimmed_both(
    first: (ElementId, &SketchEntity, DVec2),
    second: (ElementId, &SketchEntity, DVec2),
) -> (Option<Piece>, Option<Piece>) {
    let (one, two) = (
        trimmed(first.1, second.1, first.2),
        trimmed(second.1, first.1, second.2),
    );
    let corner = |own: &Option<Piece>, of: (ElementId, &SketchEntity, DVec2)| {
        own.as_ref().and_then(|p| run_to(of.0, of.1, p))
    };
    if let Some(q) = corner(&one, first) {
        let two = cut_at_corner(second.1, q, second.2, two);
        return (one, two);
    }
    if let Some(q) = corner(&two, second) {
        let one = cut_at_corner(first.1, q, first.2, one);
        return (one, two);
    }
    (one, two)
}

impl TrimTool {
    fn quick(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let (Some(sketch_id), Some(id)) = (cx.active_sketch, element_at(cx, p)) else {
            return Flow::Continue;
        };
        let Some(curve) = cx
            .doc
            .sketch(sketch_id)
            .and_then(|s| s.element(id))
            .map(|e| e.curve.clone())
        else {
            return Flow::Continue;
        };
        // Where the others cut it, with the element that cuts there.
        let cutters: Vec<(DVec2, ElementId)> = match cx.doc.sketch(sketch_id) {
            Some(s) => others(s, id)
                .iter()
                .flat_map(|(o, c)| {
                    geom2::intersections(&curve, c)
                        .into_iter()
                        .map(move |q| (q, *o))
                })
                .collect(),
            None => return Flow::Continue,
        };
        let cuts: Vec<DVec2> = cutters.iter().map(|c| c.0).collect();
        let pieces = pieces_of(&curve, &cuts);
        if pieces.len() < 2 && self.option != 0 {
            // Nothing crosses it: Rubber Out and Break and Keep leave it.
            cx.selection.clear();
            return Flow::Finish;
        }
        cx.doc.checkpoint();
        let Some(s) = cx.doc.sketch_mut(sketch_id) else {
            return Flow::Finish;
        };
        let from = s.next_constraint;
        if pieces.len() < 2 {
            // Nothing limits it: the whole element goes.
            s.remove(id);
        } else {
            let k = geom2::piece_at(&curve, &cuts, p);
            let rest: Vec<Piece> = pieces
                .iter()
                .enumerate()
                .filter(|(i, _)| match self.option {
                    RUBBER_OUT => *i == k,
                    BREAK_AND_KEEP => true,
                    _ => *i != k,
                })
                .map(|(_, p)| p.clone())
                .collect();
            if rest.is_empty() {
                s.remove(id);
            } else {
                let ids = replace(s, id, &rest);
                // Every new end stays joined to what cut it there:
                // the outline holds when a dimension changes.
                for (piece_id, piece) in ids.iter().zip(&rest) {
                    for (end, at) in moved_ends(*piece_id, piece) {
                        join(s, end, at, &cutters);
                    }
                }
                linked::settle(s, from);
            }
        }
        cx.selection.clear();
        Flow::Finish
    }

    /// The next click of a Trim of several elements: the one that cuts them,
    /// then the side that stays.
    fn trim_many(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let (Some(many), Some(id)) = (&mut self.many, cx.active_sketch) else {
            return Flow::Finish;
        };
        if many.has_cutter() {
            cx.doc.checkpoint();
            if let Some(s) = cx.doc.sketch_mut(id) {
                many.cut(s, p);
            }
            cx.selection.clear();
            return Flow::Finish;
        }
        if let (Some(cutter), Some(s)) = (element_at(cx, p), cx.doc.sketch(id)) {
            if many.take_cutter(s, cutter) {
                many.hover(p);
            }
        }
        Flow::Continue
    }

    fn trim(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if self.many.is_some() {
            return self.trim_many(cx, p);
        }
        let Some(sketch_id) = cx.active_sketch else {
            return Flow::Finish;
        };
        let Some(id) = element_at(cx, p) else {
            return Flow::Continue;
        };
        let Some((first, at1)) = self.first else {
            self.first = Some((id, p));
            cx.selection = vec![SelItem::Element {
                sketch: sketch_id,
                id,
            }];
            return Flow::Continue;
        };
        if first == id {
            return Flow::Continue;
        }
        let curves = cx.doc.sketch(sketch_id).and_then(|s| {
            Some((
                s.element(first)?.curve.clone(),
                s.element(id)?.curve.clone(),
            ))
        });
        let Some((c1, c2)) = curves else {
            return Flow::Finish;
        };
        // Trim First Element leaves the second whole: the first's new end
        // lies on it.
        let first_only = self.option == 1;
        let (p1, p2) = if first_only {
            (trimmed(&c1, &c2, at1), None)
        } else {
            trimmed_both((first, &c1, at1), (id, &c2, p))
        };
        if p1.is_none() && p2.is_none() {
            return Flow::Continue;
        }
        cx.doc.checkpoint();
        let Some(s) = cx.doc.sketch_mut(sketch_id) else {
            return Flow::Finish;
        };
        let from = s.next_constraint;
        let mut ends = Vec::new();
        if let Some(piece) = p1 {
            ends.extend(moved_ends(first, &piece));
            replace(s, first, &[piece]);
        }
        if let Some(piece) = p2 {
            ends.extend(moved_ends(id, &piece));
            replace(s, id, &[piece]);
        }
        if first_only {
            let cutters: Vec<(DVec2, ElementId)> = ends.iter().map(|(_, q)| (*q, id)).collect();
            for (end, at) in ends.clone() {
                join(s, end, at, &cutters);
            }
            linked::settle(s, from);
            cx.selection.clear();
            return Flow::Finish;
        }
        // The two ends that now meet are joined.
        for (i, (r, q)) in ends.iter().enumerate() {
            for (s_ref, s_q) in &ends[i + 1..] {
                if r.element() != s_ref.element() && q.distance(*s_q) < 1.0e-7 {
                    s.constrain(ConstraintKind::Coincident { a: *r, b: *s_ref });
                }
            }
        }
        linked::settle(s, from);
        cx.selection.clear();
        Flow::Finish
    }

    fn break_at(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some(sketch_id) = cx.active_sketch else {
            return Flow::Finish;
        };
        let Some((id, _)) = self.first else {
            let Some(id) = element_at(cx, p) else {
                return Flow::Continue;
            };
            self.first = Some((id, p));
            cx.selection = vec![SelItem::Element {
                sketch: sketch_id,
                id,
            }];
            return Flow::Continue;
        };
        let Some(curve) = cx
            .doc
            .sketch(sketch_id)
            .and_then(|s| s.element(id))
            .map(|e| e.curve.clone())
        else {
            return Flow::Finish;
        };
        // A limiting element breaks it where they meet; otherwise the click
        // itself is the breaking point (projected onto the element).
        let limit = element_at(cx, p).filter(|o| *o != id);
        let mut cuts: Vec<DVec2> = limit
            .and_then(|o| {
                cx.doc
                    .sketch(sketch_id)?
                    .element(o)
                    .map(|e| e.curve.clone())
            })
            .map(|o| geom2::intersections(&curve, &o))
            .unwrap_or_default();
        if cuts.is_empty() && limit.is_none() {
            cuts.push(geom2::nearest_point(&curve, p));
        }
        let pieces = pieces_of(&curve, &cuts);
        if pieces.len() < 2 {
            return Flow::Continue;
        }
        cx.doc.checkpoint();
        let Some(s) = cx.doc.sketch_mut(sketch_id) else {
            return Flow::Finish;
        };
        let from = s.next_constraint;
        let ids = replace(s, id, &pieces);
        // The pieces stay joined where they were broken, through a
        // construction point there that both ends lie on.
        let n = ids.len();
        let circle = matches!(
            curve,
            SketchEntity::Circle { .. } | SketchEntity::Ellipse { arc: None, .. }
        );
        let joints = if circle { n } else { n - 1 };
        for i in 0..joints {
            let (end, start) = (Ref::end(ids[i]), Ref::start(ids[(i + 1) % n]));
            let Some(at) = s.point(&end) else {
                continue;
            };
            let point = s.add(SketchEntity::Point { p: at });
            s.set_role(point, crate::sketch::ElementRole::Construction);
            for r in [end, start] {
                s.constrain(ConstraintKind::Coincident {
                    a: r,
                    b: Ref::start(point),
                });
            }
        }
        linked::settle(s, from);
        cx.selection.clear();
        Flow::Finish
    }
}

impl Command for TrimTool {
    fn id(&self) -> &'static str {
        match self.mode {
            Mode::Trim => "trim",
            Mode::Quick => "quick_trim",
            Mode::Break => "break",
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // Several elements selected before are cut together.
        if let (Mode::Trim, Some(sketch)) = (self.mode, cx.active_sketch) {
            let ids: Vec<ElementId> = cx
                .selection
                .iter()
                .filter_map(|item| match item {
                    SelItem::Element { sketch: s, id } if *s == sketch => Some(*id),
                    _ => None,
                })
                .collect();
            self.many = cx.doc.sketch(sketch).and_then(|s| Many::of(s, &ids));
        }
        Ok(Flow::Continue)
    }

    fn hover(&mut self, p: DVec2) {
        if let Some(many) = &mut self.many {
            many.hover(p);
        }
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        self.many.as_ref().map_or_else(Vec::new, Many::preview)
    }

    fn prompt(&self) -> &'static str {
        if let Some(many) = &self.many {
            return if many.has_cutter() {
                "prompt_trim_side"
            } else {
                "prompt_trim_cutter"
            };
        }
        match (self.mode, self.first.is_some()) {
            (Mode::Trim, false) => "prompt_trim_first",
            (Mode::Trim, true) => "prompt_trim_second",
            (Mode::Quick, _) => "prompt_quick_trim",
            (Mode::Break, false) => "prompt_break_first",
            (Mode::Break, true) => "prompt_break_second",
        }
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn holds_pick(&self) -> bool {
        self.first.is_some() || self.many.is_some()
    }

    fn settings(&self) -> ToolSettings {
        let Some((key, options)) = self.row() else {
            return ToolSettings::default();
        };
        ToolSettings {
            rows: vec![Field {
                key,
                value: FieldValue::Choice {
                    options,
                    selected: self.option,
                },
            }],
            more: Vec::new(),
        }
    }

    fn set_setting(&mut self, key: &str, value: FieldValue) -> bool {
        match (self.row(), value) {
            (Some((row, options)), FieldValue::Choice { selected, .. })
                if row == key && selected < options.len() =>
            {
                self.option = selected;
                true
            }
            _ => false,
        }
    }

    fn remember(&self, memory: &mut ToolMemory) {
        match self.mode {
            Mode::Trim => memory.trim_mode = self.option,
            Mode::Quick => memory.quick_trim_mode = self.option,
            Mode::Break => {}
        }
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        match self.mode {
            Mode::Quick => self.quick(cx, p),
            Mode::Trim => self.trim(cx, p),
            Mode::Break => self.break_at(cx, p),
        }
    }
}
