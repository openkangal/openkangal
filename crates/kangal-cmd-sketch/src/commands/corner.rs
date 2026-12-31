// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corner and Chamfer (Operation group): round or bevel the place
//! where two elements meet, or would meet.
//!
//! Pick two elements (or the point where they meet), then move the mouse or
//! type the size and click to say which of the corners the picks make is
//! meant. Both elements are cut back to the new arc or line ("Trim All
//! Elements", the default), joined to it by coincidences, and the arc is
//! tangent to both. Typed sizes become dimensions.
//!
//! Chamfer has three modes: Angle and Hypotenuse (the default), First
//! and Second Length, Angle and First Length. The mode decides the fields and
//! the dimensions a typed chamfer gets, so what was typed is what is stored:
//! the lengths along the elements are measured from a construction point kept
//! at the corner.
//!
//! Both have six trim modes, Trim All Elements first: Trim First
//! Element cuts the first pick only, No Trim neither; Standard Lines Trim and
//! Construction Lines Trim cut both and keep the cut off parts as standard or
//! construction elements; Construction Lines No Trim cuts both and keeps the
//! whole elements as construction lines beside the kept parts. An element that
//! is not cut holds the new arc or line by a point on it. A circle has no end
//! to cut back, so it always stays whole.

mod chain;
mod on_arcs;
mod two_arcs;

use super::modify::{curve_of, derived_role, linked, map_refs, replace, Piece};
use super::sketch_tools::{typed_value, ANGLE, LENGTH, RADIUS};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, LiveField, Request, SelFilter, SelItem, ToolMemory,
    ToolSettings,
};
use crate::constrain::{measure, on_current_branch};
use crate::geom2::{self, End};
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;

/// The chamfer's distance along the first element.
const LENGTH1: &str = "lf_length1";
/// The chamfer's distance along the second element.
const LENGTH2: &str = "lf_length2";
/// The chamfer's mode row.
const MODE: &str = "sk_chamfer_mode";
/// The chamfer modes, in list order; the first is the default.
pub const CHAMFER_MODES: [&str; 3] = [
    "sk_chamfer_angle_hypotenuse",
    "sk_chamfer_two_lengths",
    "sk_chamfer_angle_length",
];
const HYPOTENUSE: usize = 0;
const TWO_LENGTHS: usize = 1;
/// The trim mode row of Corner and Chamfer.
const TRIM: &str = "sk_corner_trim";
/// Settings: the next corners take the size of the first.
const REPEAT: &str = "sk_corner_repeat";
/// Settings: the radius of a second arc in the corner of two lines.
const SECOND: &str = "sk_corner_second";
/// Settings of the tools of rectangles: the radius of their corners.
pub(super) const ROUNDED: &str = "sk_rectangle_radius";

/// The row of a rectangle's corner radius.
pub(super) fn rounded_row(radius: f64) -> Field {
    Field {
        key: ROUNDED,
        value: FieldValue::Length(radius),
    }
}

/// The radius a value of that row gives.
pub(super) fn rounded_value(value: &FieldValue) -> Option<f64> {
    match value {
        FieldValue::Length(v) | FieldValue::Number(v) if v.is_finite() => Some(v.max(0.0)),
        _ => None,
    }
}
/// The trim modes of Corner and Chamfer, in list order; the first is
/// the default.
pub const TRIM_MODES: [&str; 6] = [
    "sk_trim_all",
    "sk_trim_first",
    "sk_no_trim",
    "sk_trim_standard_lines",
    "sk_trim_construction_lines",
    "sk_construction_lines_no_trim",
];

/// What a trim mode does to each picked element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TrimRule {
    /// The first and the second element are cut back.
    cut: (bool, bool),
    /// The cut off part stays, with this role.
    rest: Option<ElementRole>,
    /// The whole element stays as a construction line beside its kept part.
    whole: bool,
}

fn trim_rule(mode: usize) -> TrimRule {
    let rule = |cut, rest, whole| TrimRule { cut, rest, whole };
    match mode {
        1 => rule((true, false), None, false),
        2 => rule((false, false), None, false),
        3 => rule((true, true), Some(ElementRole::Standard), false),
        4 => rule((true, true), Some(ElementRole::Construction), false),
        5 => rule((true, true), None, true),
        _ => rule((true, true), None, false),
    }
}

/// What joins the two cut back elements.
#[derive(Clone, Debug)]
struct Plan {
    t1: DVec2,
    t2: DVec2,
    keep1: End,
    keep2: End,
    /// The new arc or line, and whether `t1` is its start.
    joint: SketchEntity,
    /// A second arc from the first one to `t2`, travelled the same way.
    second: Option<SketchEntity>,
    t1_first: bool,
    /// The radius of the arc, or the two distances of the chamfer.
    size: (f64, f64),
}

impl Plan {
    /// The new elements.
    fn drawn(self) -> Vec<SketchEntity> {
        [Some(self.joint), self.second]
            .into_iter()
            .flatten()
            .collect()
    }
}

pub struct Corner {
    chamfer: bool,
    /// The chamfer mode, an index into [`CHAMFER_MODES`].
    mode: usize,
    /// The trim mode, an index into [`TRIM_MODES`].
    trim: usize,
    picked: Vec<(ElementId, SketchEntity)>,
    cursor: DVec2,
    /// Typed values: (field key, value).
    locks: Vec<(&'static str, f64)>,
    /// Go on after a corner with its size.
    repeat: bool,
    /// The radius of a second arc in the corner; 0: one arc makes it.
    second: f64,
    /// The first arc or line made so far, and whether its size was typed.
    first: Option<(ElementId, bool)>,
    /// The second arc of that corner.
    first_second: Option<ElementId>,
    /// The corners of the elements selected before the tool, made together.
    chain: Vec<chain::Joint>,
    /// The sketch the chain is in, for the preview.
    shown: Option<Box<Sketch>>,
    /// The undo step is taken already.
    held: bool,
    /// Whether the size counts as typed, where the locks do not say it.
    typed: Option<bool>,
}

/// The ends `corner` of the two picked elements are cut back to the new arc or
/// line. What else held on to that corner (the construction diagonal of a
/// Centered Rectangle, a dimension to it, another element's end) is not
/// dropped with it: a construction point stays at the corner, on
/// both elements' carriers, and those constraints move onto it. The
/// coincidence of the two ends with each other goes, since the point stands
/// for it. Nothing is added when only that coincidence held the corner, unless
/// `apex` asks for the point (a chamfer's lengths are measured from it): then
/// it stands there, where the two carriers cross. Returns the point.
fn keep_the_corner_point(
    s: &mut Sketch,
    corner: (Ref, Ref),
    apex: Option<DVec2>,
) -> Option<ElementId> {
    let at = |r: Ref| r == corner.0 || r == corner.1;
    let mutual =
        |k: &ConstraintKind| matches!(k, ConstraintKind::Coincident { a, b } if at(*a) && at(*b));
    let held = s
        .constraints
        .iter()
        .any(|c| !mutual(&c.kind) && c.kind.refs().iter().any(|r| at(*r)));
    let p = apex.or_else(|| s.point(&corner.0))?;
    s.constraints.retain(|c| !mutual(&c.kind));
    if !held && apex.is_none() {
        return None;
    }
    let point = s.add(SketchEntity::Point { p });
    s.set_role(point, ElementRole::Construction);
    let new = Ref {
        geom: crate::sketch::Geom::Element(point),
        part: Part::Start,
    };
    for c in &mut s.constraints {
        if c.kind.refs().iter().any(|r| at(*r)) {
            c.kind = map_refs(&c.kind, |r| if at(r) { new } else { r });
        }
    }
    for carrier in [corner.0, corner.1] {
        s.constrain(ConstraintKind::Coincident {
            a: new,
            b: Ref {
                geom: carrier.geom,
                part: Part::Curve,
            },
        });
    }
    Some(point)
}

/// Constraints on `from` (an end point going away) move to `to`, an end
/// point at the same place; a coincidence of the two goes.
fn move_refs(s: &mut Sketch, from: Ref, to: Ref) {
    let at = |r: Ref| r == from || r == to;
    s.constraints
        .retain(|c| !matches!(c.kind, ConstraintKind::Coincident { a, b } if at(a) && at(b)));
    for c in &mut s.constraints {
        if c.kind.refs().contains(&from) {
            c.kind = map_refs(&c.kind, |r| if r == from { to } else { r });
        }
    }
}

fn opposite(end: End) -> Part {
    match end {
        End::Start => Part::End,
        End::End => Part::Start,
    }
}

impl Corner {
    pub fn new(chamfer: bool) -> Self {
        Corner {
            chamfer,
            mode: HYPOTENUSE,
            trim: 0,
            picked: Vec::new(),
            cursor: DVec2::ZERO,
            locks: Vec::new(),
            repeat: false,
            second: 0.0,
            first: None,
            first_second: None,
            chain: Vec::new(),
            shown: None,
            held: false,
            typed: None,
        }
    }

    /// Corner in the trim mode used last.
    pub fn corner(memory: &ToolMemory) -> Self {
        Corner {
            trim: memory.corner_trim.min(TRIM_MODES.len() - 1),
            repeat: memory.corner_repeat,
            ..Self::new(false)
        }
    }

    /// Chamfer in the modes used last.
    pub fn chamfer(memory: &ToolMemory) -> Self {
        Corner {
            mode: memory.chamfer_mode.min(CHAMFER_MODES.len() - 1),
            trim: memory.chamfer_trim.min(TRIM_MODES.len() - 1),
            repeat: memory.corner_repeat,
            ..Self::new(true)
        }
    }

    fn lock(&self, key: &str) -> Option<f64> {
        self.locks.iter().find(|l| l.0 == key).map(|l| l.1)
    }

    fn keys(&self) -> &'static [&'static str] {
        if self.chamfer {
            match self.mode {
                HYPOTENUSE => &[LENGTH, ANGLE],
                TWO_LENGTHS => &[LENGTH1, LENGTH2],
                _ => &[LENGTH1, ANGLE],
            }
        } else {
            &[RADIUS]
        }
    }

    fn ready(&self) -> bool {
        self.picked.len() == 2 || !self.chain.is_empty()
    }

    /// Can `curve` be rounded (or bevelled)?
    fn fits(&self, curve: &SketchEntity) -> bool {
        match curve {
            SketchEntity::Line { .. } => true,
            SketchEntity::Arc { .. } => true,
            SketchEntity::Circle { .. } => !self.chamfer,
            _ => false,
        }
    }

    /// Every corner the picks and the typed values allow.
    fn candidates(&self) -> Vec<Plan> {
        let [(_, c1), (_, c2)] = self.picked.as_slice() else {
            return Vec::new();
        };
        let straight = [c1, c2].map(|c| geom2::direction(c).is_some()) == [true; 2];
        match (self.chamfer, straight) {
            (true, true) => self.chamfers(c1, c2),
            (true, false) => on_arcs::chamfers(self, c1, c2),
            (false, true) if self.second > 0.0 => (self.fillets(c1, c2).iter())
                .filter_map(|p| two_arcs::beside(p, [c1, c2], self.second))
                .collect(),
            (false, _) => self.fillets(c1, c2),
        }
    }

    fn fillets(&self, c1: &SketchEntity, c2: &SketchEntity) -> Vec<Plan> {
        let found: Vec<(f64, geom2::Fillet)> = match self.lock(RADIUS) {
            Some(r) => geom2::fillets(c1, c2, r)
                .into_iter()
                .map(|f| (r, f))
                .collect(),
            None => geom2::fillet_toward(c1, c2, self.cursor)
                .into_iter()
                .collect(),
        };
        found
            .into_iter()
            .map(|(r, f)| {
                let (joint, t1_first) = geom2::fillet_arc(&f);
                Plan {
                    t1: f.t1,
                    t2: f.t2,
                    keep1: f.keep1,
                    keep2: f.keep2,
                    joint,
                    second: None,
                    t1_first,
                    size: (r, r),
                }
            })
            .collect()
    }

    fn chamfers(&self, c1: &SketchEntity, c2: &SketchEntity) -> Vec<Plan> {
        let (Some(u), Some(v)) = (geom2::direction(c1), geom2::direction(c2)) else {
            return Vec::new();
        };
        let Some(corner) = geom2::carrier_intersections(c1, c2).first().copied() else {
            return Vec::new();
        };
        // The cursor in the frame of the two directions: how far along each.
        let w = self.cursor - corner;
        let den = u.perp_dot(v);
        let (alpha, beta) = (w.perp_dot(v) / den, u.perp_dot(w) / den);
        let (h, l1, l2, angle) = (
            self.lock(LENGTH),
            self.lock(LENGTH1),
            self.lock(LENGTH2),
            self.lock(ANGLE),
        );
        let mut out = Vec::new();
        for s1 in [1.0, -1.0] {
            for s2 in [1.0, -1.0] {
                let (e1, e2) = (u * s1, v * s2);
                let gamma = e1.dot(e2).clamp(-1.0, 1.0).acos();
                // The angle at the first point fixes the second distance from
                // the first (law of sines), or the reverse.
                let by_angle = |a: f64, from: f64, first: bool| {
                    let k = a.sin() / (gamma + a).sin();
                    if first {
                        from * k
                    } else {
                        from / k
                    }
                };
                let (a0, b0) = (alpha.abs(), beta.abs());
                let (d1, d2) = match self.mode {
                    // The hypotenuse h and the angle t at the first point:
                    // the triangle's other sides by the law of sines.
                    HYPOTENUSE => match (h, angle) {
                        (Some(h), Some(t)) => (
                            h * (gamma + t).sin() / gamma.sin(),
                            h * t.sin() / gamma.sin(),
                        ),
                        (Some(h), None) => {
                            let k = h / (e1 * a0 - e2 * b0).length();
                            (a0 * k, b0 * k)
                        }
                        (None, Some(t)) => (a0, by_angle(t, a0, true)),
                        (None, None) => (a0, b0),
                    },
                    TWO_LENGTHS => (l1.unwrap_or(a0), l2.unwrap_or(b0)),
                    _ => match (l1, angle) {
                        (Some(a), Some(t)) => (a, by_angle(t, a, true)),
                        (Some(a), None) => (a, b0),
                        (None, Some(t)) => (a0, by_angle(t, a0, true)),
                        (None, None) => (a0, b0),
                    },
                };
                if !(d1.is_finite() && d2.is_finite() && d1 > geom2::EPS && d2 > geom2::EPS) {
                    continue;
                }
                let (t1, t2) = (corner + e1 * d1, corner + e2 * d2);
                let (Some(keep1), Some(keep2)) = (
                    geom2::survivor(c1, corner, t1),
                    geom2::survivor(c2, corner, t2),
                ) else {
                    continue;
                };
                out.push(Plan {
                    t1,
                    t2,
                    keep1,
                    keep2,
                    joint: SketchEntity::Line { a: t1, b: t2 },
                    second: None,
                    t1_first: true,
                    size: (d1, d2),
                });
            }
        }
        out
    }

    /// Where the plan sits, for choosing the one nearest the cursor.
    fn anchor(plan: &Plan) -> DVec2 {
        match plan.joint {
            SketchEntity::Arc { center, .. } => center,
            _ => (plan.t1 + plan.t2) * 0.5,
        }
    }

    fn plan(&self) -> Option<Plan> {
        self.candidates().into_iter().min_by(|p, q| {
            Self::anchor(p)
                .distance(self.cursor)
                .total_cmp(&Self::anchor(q).distance(self.cursor))
        })
    }

    /// Do the typed values fix the size completely?
    fn determined(&self) -> bool {
        // Every field of the mode typed: two for a chamfer, the radius for
        // a corner.
        self.keys().iter().all(|k| self.lock(k).is_some())
    }

    fn commit(&mut self, cx: &mut Cx, plan: Plan) -> Flow {
        let (Some(sketch_id), [(id1, c1), (id2, c2)]) = (cx.active_sketch, self.picked.as_slice())
        else {
            return Flow::Finish;
        };
        let round = [c1, c2].map(|c| matches!(c, SketchEntity::Circle { .. }));
        let mut rule = trim_rule(self.trim);
        rule.cut.0 &= !round[0];
        rule.cut.1 &= !round[1];
        // What an element keeps, and its cut off part, from the new end to
        // the corner. One left whole has neither.
        let other = |end: End| match end {
            End::Start => End::End,
            End::End => End::Start,
        };
        let parts = |cut: bool, c: &SketchEntity, keep: End, t: DVec2| {
            if !cut {
                return Some(None);
            }
            Some(Some((
                Piece::cut_back(c, keep, t)?,
                Piece::cut_back(c, other(keep), t)?,
            )))
        };
        let (Some(parts1), Some(parts2)) = (
            parts(rule.cut.0, c1, plan.keep1, plan.t1),
            parts(rule.cut.1, c2, plan.keep2, plan.t2),
        ) else {
            return Flow::Continue;
        };
        let (id1, id2) = (*id1, *id2);
        // The corners after the first have its size; they repeat its
        // dimensions only when it has them.
        let typed_size = self.typed.unwrap_or_else(|| self.determined())
            && self.first.is_none_or(|(_, typed)| typed);
        let sizes: Vec<(&'static str, f64)> = self
            .live_fields()
            .into_iter()
            .filter_map(|f| match f.value {
                FieldValue::Length(v) | FieldValue::Angle(v) => Some((f.key, v)),
                _ => None,
            })
            .collect();
        if !self.held {
            cx.doc.checkpoint();
        }
        let Some(s) = cx.doc.sketch_mut(sketch_id) else {
            return Flow::Finish;
        };
        let role = derived_role(s, id1);
        let corner = (
            Ref {
                geom: crate::sketch::Geom::Element(id1),
                part: opposite(plan.keep1),
            },
            Ref {
                geom: crate::sketch::Geom::Element(id2),
                part: opposite(plan.keep2),
            },
        );
        // A typed chamfer measured along the elements needs the corner.
        let apex = (self.chamfer && typed_size && self.mode != HYPOTENUSE)
            .then(|| on_arcs::corner_at(c1, c2, plan.t1, plan.t2))
            .flatten();
        // The corner stays where an element is not cut: what held on to it
        // stays on that element's end.
        let corner_point = if rule.cut == (true, true) {
            keep_the_corner_point(s, corner, apex)
        } else {
            if rule.cut.0 && !round[1] {
                move_refs(s, corner.0, corner.1);
            }
            apex.and_then(|p| {
                let point = s.add(SketchEntity::Point { p });
                s.set_role(point, ElementRole::Construction);
                for carrier in [id1, id2] {
                    s.constrain(ConstraintKind::Coincident {
                        a: Ref::start(point),
                        b: Ref::curve(carrier),
                    });
                }
                Some(point)
            })
        };
        // The whole elements kept as construction lines (Construction Lines
        // No Trim), or the cut off parts kept (Standard / Construction Lines
        // Trim). Each kept curve is tied where its element now ends and
        // meets the other at the old corner, which lies on both carriers,
        // so the sketch stays as defined as before.
        let elem = |id: ElementId, part: Part| Ref {
            geom: crate::sketch::Geom::Element(id),
            part,
        };
        let end_ref = |id: ElementId, end: End| match end {
            End::Start => Ref::start(id),
            End::End => Ref::end(id),
        };
        // (kept curve, its end at the old corner, its tie to its element).
        let mut kept: Vec<(ElementId, Ref, ConstraintKind)> = Vec::new();
        for (parts, id, curve, keep) in [
            (&parts1, id1, c1, plan.keep1),
            (&parts2, id2, c2, plan.keep2),
        ] {
            let Some((_, rest)) = parts else {
                continue;
            };
            if rule.whole {
                let copy = s.add(curve.clone());
                s.set_role(copy, ElementRole::Construction);
                // The copy keeps the element's far end; the element's new
                // end lies on it.
                s.constrain(ConstraintKind::Coincident {
                    a: end_ref(copy, keep),
                    b: end_ref(id, keep),
                });
                let tie = ConstraintKind::Coincident {
                    a: elem(id, opposite(keep)),
                    b: Ref::curve(copy),
                };
                kept.push((copy, end_ref(copy, other(keep)), tie));
            } else if let Some(role) = rule.rest {
                let part = s.add(rest.curve.clone());
                s.set_role(part, role);
                // The part's moved end is the element's new end.
                let tie = ConstraintKind::Coincident {
                    a: end_ref(part, keep),
                    b: elem(id, opposite(keep)),
                };
                kept.push((part, end_ref(part, other(keep)), tie));
            }
        }
        let from = s.next_constraint;
        for (id, parts) in [(id1, parts1), (id2, parts2)] {
            if let Some((stays, _)) = parts {
                replace(s, id, &[stays]);
            }
        }
        for (_, _, tie) in &kept {
            s.constrain(tie.clone());
        }
        if let [(a, ca, _), (b, cb, _)] = kept.as_slice() {
            // The two kept curves meet at the old corner. Whole copies lie
            // on their elements' carriers already; cut off lines are put on
            // the other carrier, which places the corner.
            s.constrain(ConstraintKind::Coincident { a: *ca, b: *cb });
            let line = |id: &ElementId| {
                !rule.whole
                    && matches!(
                        s.element(*id).map(|e| &e.curve),
                        Some(SketchEntity::Line { .. })
                    )
            };
            if line(a) && line(b) {
                s.constrain(ConstraintKind::Coincident {
                    a: *ca,
                    b: Ref::curve(id2),
                });
                s.constrain(ConstraintKind::Coincident {
                    a: *cb,
                    b: Ref::curve(id1),
                });
            }
        }
        let joint = s.add(plan.joint);
        s.set_role(joint, role);
        // Where the new arc or line meets each element: the new end of a cut
        // element, a point on one left whole.
        let meet = |id: ElementId, keep: End, cut: bool| Ref {
            geom: crate::sketch::Geom::Element(id),
            part: if cut { opposite(keep) } else { Part::Curve },
        };
        let ends = (
            meet(id1, plan.keep1, rule.cut.0),
            meet(id2, plan.keep2, rule.cut.1),
        );
        let (own1, own2) = if plan.t1_first {
            (Ref::start(joint), Ref::end(joint))
        } else {
            (Ref::end(joint), Ref::start(joint))
        };
        let second = plan.second.map(|arc| {
            let id = s.add(arc);
            s.set_role(id, role);
            id
        });
        s.constrain(ConstraintKind::Coincident { a: own1, b: ends.0 });
        // The end that touches the second element is the second arc's.
        let last = second.map_or(own2, |id| {
            let (meets, last) = if plan.t1_first {
                (Ref::start(id), Ref::end(id))
            } else {
                (Ref::end(id), Ref::start(id))
            };
            s.constrain(ConstraintKind::Coincident { a: own2, b: meets });
            last
        });
        s.constrain(ConstraintKind::Coincident { a: last, b: ends.1 });
        if self.chamfer {
            // Typed sizes become the mode's dimensions: the length of the
            // new line, the distances from the corner along the elements,
            // the angle to the first element. Each pair pins both ends.
            if typed_size {
                let round = |c: &SketchEntity| matches!(c, SketchEntity::Arc { .. });
                let (round1, round2) = (round(c1), round(c2));
                let mut along = |id: ElementId, round: bool, end: Ref| {
                    let p = Ref::start(corner_point?);
                    if round {
                        return on_arcs::size_along(s, id, p, end);
                    }
                    Some(ConstraintKind::Distance {
                        a: p,
                        b: end,
                        value: 0.0,
                        side: 0,
                    })
                };
                // Against an arc the angle is not kept: it has no direction
                // of its own.
                let angle = (!round1).then(|| ConstraintKind::Angle {
                    a: Ref::curve(id1),
                    b: Ref::curve(joint),
                    value: 0.0,
                });
                let kinds: Vec<ConstraintKind> = match self.mode {
                    HYPOTENUSE => {
                        let line = Ref::curve(joint);
                        let own = ConstraintKind::Length { line, value: 0.0 };
                        [Some(own), angle].into_iter().flatten().collect()
                    }
                    TWO_LENGTHS => {
                        let both = [along(id1, round1, ends.0), along(id2, round2, ends.1)];
                        both.into_iter().flatten().collect()
                    }
                    _ => {
                        let first = along(id1, round1, ends.0);
                        [first, angle].into_iter().flatten().collect()
                    }
                };
                for kind in kinds {
                    let mut kind = on_current_branch(s, kind);
                    if let Some(v) = measure(s, &kind) {
                        kind.set_value(v);
                    }
                    // The angle reads positive: measured the
                    // other way round when it came out negative.
                    if let ConstraintKind::Angle { a, b, value } = kind {
                        if value < 0.0 {
                            kind = ConstraintKind::Angle {
                                a: b,
                                b: a,
                                value: -value,
                            };
                        }
                    }
                    s.constrain(kind);
                }
            }
        } else {
            let mut touching = vec![(id1, joint), (id2, second.unwrap_or(joint))];
            touching.extend(second.map(|arc| (joint, arc)));
            for (a, b) in touching {
                let (a, b) = (Ref::curve(a), Ref::curve(b));
                let kind = on_current_branch(s, ConstraintKind::Tangent { a, b, side: 1 });
                s.constrain(kind);
            }
            // The second radius is always typed: it is a size, of the first
            // corner alone when more follow.
            if let Some(arc) = second {
                let first = self.first_second.filter(|f| s.element(*f).is_some());
                let (a, circle) = (first.map(Ref::curve), Ref::curve(arc));
                s.constrain(match a {
                    Some(a) => ConstraintKind::Equal { a, b: circle },
                    None => {
                        let value = plan.size.1;
                        ConstraintKind::Radius { circle, value }
                    }
                });
            }
            if let Some((first, _)) = self.first.filter(|f| s.element(f.0).is_some()) {
                s.constrain(ConstraintKind::Equal {
                    a: Ref::curve(first),
                    b: Ref::curve(joint),
                });
            } else if self.typed.unwrap_or(self.lock(RADIUS).is_some()) {
                s.constrain(ConstraintKind::Radius {
                    circle: Ref::curve(joint),
                    value: plan.size.0,
                });
            }
        }
        linked::settle(s, from);
        cx.selection.clear();
        if self.repeat {
            self.first = self.first.or(Some((joint, typed_size)));
            self.first_second = self.first_second.or(second);
            self.locks = sizes;
            self.picked.clear();
            return Flow::Continue;
        }
        Flow::Finish
    }

    /// The element or elements a picked item stands for.
    fn resolve(&self, cx: &Cx, item: &SelItem) -> Vec<ElementId> {
        let Some(sketch) = cx.active_sketch.and_then(|s| cx.doc.sketch(s)) else {
            return Vec::new();
        };
        match item {
            SelItem::Element { id, .. } => vec![*id],
            // A point where elements meet stands for them.
            SelItem::Point { at, .. } => {
                let Some(p) = sketch.point(at) else {
                    return Vec::new();
                };
                sketch
                    .elements
                    .iter()
                    .filter(|e| self.fits(&e.curve))
                    .filter(|e| {
                        e.points().iter().any(|(r, q)| {
                            matches!(r.part, Part::Start | Part::End) && q.distance(p) < 1.0e-7
                        })
                    })
                    .map(|e| e.id)
                    .collect()
            }
            _ => Vec::new(),
        }
    }
}

impl Command for Corner {
    fn settings(&self) -> ToolSettings {
        let mut rows = vec![Field {
            key: TRIM,
            value: FieldValue::Choice {
                options: &TRIM_MODES,
                selected: self.trim,
            },
        }];
        if self.chamfer {
            rows.push(Field {
                key: MODE,
                value: FieldValue::Choice {
                    options: &CHAMFER_MODES,
                    selected: self.mode,
                },
            });
        }
        let mut more = vec![Field {
            key: REPEAT,
            value: FieldValue::Bool(self.repeat),
        }];
        if !self.chamfer {
            more.push(Field {
                key: SECOND,
                value: FieldValue::Length(self.second),
            });
        }
        ToolSettings { rows, more }
    }

    fn set_setting(&mut self, key: &str, value: FieldValue) -> bool {
        match (self.chamfer, key, value) {
            (_, REPEAT, FieldValue::Bool(on)) => {
                self.repeat = on;
                if !on {
                    self.first = None;
                    self.first_second = None;
                    self.locks.clear();
                }
                true
            }
            (false, SECOND, FieldValue::Length(r)) if r.is_finite() && r >= 0.0 => {
                self.second = r;
                true
            }
            (_, TRIM, FieldValue::Choice { selected, .. }) if selected < TRIM_MODES.len() => {
                self.trim = selected;
                true
            }
            (true, MODE, FieldValue::Choice { selected, .. }) if selected < CHAMFER_MODES.len() => {
                // The picks stay; values typed for fields the new mode does
                // not show go.
                self.mode = selected;
                let keys = self.keys();
                self.locks.retain(|l| keys.contains(&l.0));
                true
            }
            _ => false,
        }
    }

    fn remember(&self, memory: &mut ToolMemory) {
        memory.corner_repeat = self.repeat;
        if self.chamfer {
            memory.chamfer_mode = self.mode;
            memory.chamfer_trim = self.trim;
        } else {
            memory.corner_trim = self.trim;
        }
    }

    /// The picked elements are shown as the selection: a Corner or Chamfer
    /// ended without using them takes them back.
    fn holds_pick(&self) -> bool {
        !self.picked.is_empty()
    }

    fn id(&self) -> &'static str {
        if self.chamfer {
            "chamfer"
        } else {
            "corner"
        }
    }

    fn prompt(&self) -> &'static str {
        match (self.chamfer, self.picked.len()) {
            _ if !self.chain.is_empty() => "prompt_corner_chain",
            (false, 0) => "prompt_corner_first",
            (false, 1) => "prompt_corner_second",
            (false, _) => "prompt_corner_place",
            (true, 0) => "prompt_chamfer_first",
            (true, 1) => "prompt_chamfer_second",
            (true, _) => "prompt_chamfer_place",
        }
    }

    fn request(&self) -> Request {
        if self.ready() {
            Request {
                point: true,
                ..Default::default()
            }
        } else {
            Request {
                pick: Some(SelFilter::SketchGeometry),
                ..Default::default()
            }
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.take_chain(cx);
        self.follow_chain();
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        for id in self.resolve(cx, item) {
            if self.ready() || self.picked.iter().any(|(p, _)| *p == id) {
                continue;
            }
            if let Some(curve) = curve_of(cx, id).filter(|c| self.fits(c)) {
                self.picked.push((id, curve));
                if let Some(sketch) = cx.active_sketch {
                    let item = SelItem::Element { sketch, id };
                    if !cx.selection.contains(&item) {
                        cx.selection.push(item);
                    }
                }
            }
        }
        // The selection that is not part of the picks (a point) is dropped.
        let keep: Vec<_> = self.picked.iter().map(|p| p.0).collect();
        cx.selection
            .retain(|s| matches!(s, SelItem::Element { id, .. } if keep.contains(id)));
        // The size is known from the corner before.
        if self.first.is_some() && self.ready() {
            let mut all = self.candidates();
            if all.len() == 1 {
                let plan = all.remove(0);
                return self.commit(cx, plan);
            }
        }
        Flow::Continue
    }

    fn hover(&mut self, p: DVec2) {
        self.cursor = p;
        self.follow_chain();
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.cursor = p;
        if !self.chain.is_empty() {
            self.follow_chain();
            return self.commit_chain(cx);
        }
        match self.plan() {
            Some(plan) => self.commit(cx, plan),
            None => Flow::Continue,
        }
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        if !self.chain.is_empty() {
            return self.chain_preview();
        }
        if !self.ready() {
            return Vec::new();
        }
        self.plan().map(Plan::drawn).unwrap_or_default()
    }

    fn live_fields(&self) -> Vec<LiveField> {
        if !self.ready() {
            return Vec::new();
        }
        let plan = self.plan();
        self.keys()
            .iter()
            .map(|&key| {
                let from_plan = plan.as_ref().map(|p| match key {
                    RADIUS | LENGTH1 => FieldValue::Length(p.size.0),
                    LENGTH2 => FieldValue::Length(p.size.1),
                    // The chamfer's own length.
                    LENGTH => FieldValue::Length(p.t1.distance(p.t2)),
                    _ => {
                        // The angle at the first point of the chamfer.
                        let corner =
                            on_arcs::corner_at(&self.picked[0].1, &self.picked[1].1, p.t1, p.t2)
                                .unwrap_or(p.t1);
                        let back = on_arcs::back(&self.picked[0].1, p.t1, corner);
                        let (a, b) = (back, p.t2 - p.t1);
                        FieldValue::Angle(a.perp_dot(b).abs().atan2(a.dot(b)))
                    }
                });
                let locked = self.lock(key);
                LiveField {
                    key,
                    value: match (locked, key) {
                        (Some(v), ANGLE) => FieldValue::Angle(v),
                        (Some(v), _) => FieldValue::Length(v),
                        (None, _) => from_plan.unwrap_or(if key == ANGLE {
                            FieldValue::Angle(0.0)
                        } else {
                            FieldValue::Length(0.0)
                        }),
                    },
                    locked: locked.is_some(),
                }
            })
            .collect()
    }

    fn set_live(&mut self, cx: &mut Cx, key: &str, value: Option<FieldValue>) -> Flow {
        if !self.ready() {
            return Flow::Continue;
        }
        let Some(&key) = self.keys().iter().find(|k| **k == key) else {
            return Flow::Continue;
        };
        self.locks.retain(|l| l.0 != key);
        if let Some(v) = typed_value(value, false) {
            // An angle is between a flat line and a closed one.
            if key != ANGLE || v < std::f64::consts::PI {
                self.locks.push((key, v));
            }
        }
        // The typed values fix the corner when only one is possible; with
        // several (crossing lines) the click says which.
        if self.determined() && !cx.live_hold {
            if !self.chain.is_empty() {
                return self.commit_chain(cx);
            }
            let mut all = self.candidates();
            if all.len() == 1 {
                let plan = all.remove(0);
                return self.commit(cx, plan);
            }
        }
        Flow::Continue
    }
}
