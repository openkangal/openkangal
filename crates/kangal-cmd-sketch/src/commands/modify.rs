// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Modify commands share: replacing an element by one or more pieces
//! of itself while its constraints follow sensibly, finding the element under
//! a click, and the multi-element selection box of the dialogs.

pub(super) mod linked;
mod spline_refs;

use crate::command::{Cx, Field, FieldValue, Pick, SelItem};
use crate::constrain::measure;
use crate::geom2;
use crate::sketch::{
    Constraint, ConstraintId, ConstraintKind, ElementId, ElementRole, Part, Ref, Sketch,
    SketchEntity,
};
use glam::DVec2;

/// One piece an element is replaced by, and which of the element's own end
/// points it still has (constraints on an end point follow the piece that has
/// it, and are dropped when none does).
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub curve: SketchEntity,
    pub start_original: bool,
    pub end_original: bool,
}

impl Piece {
    /// The piece of `old` that results from keeping the end `keep` and moving
    /// the other one to `p`.
    pub fn cut_back(old: &SketchEntity, keep: geom2::End, p: DVec2) -> Option<Piece> {
        let other = match keep {
            geom2::End::Start => geom2::End::End,
            geom2::End::End => geom2::End::Start,
        };
        Some(Piece {
            curve: geom2::with_end(old, other, p)?,
            start_original: keep == geom2::End::Start,
            end_original: keep == geom2::End::End,
        })
    }

    /// Pieces of `old` cut at `cuts`, with the flags of an ordinary split.
    pub fn split(old: &SketchEntity, cuts: &[DVec2]) -> Vec<Piece> {
        let curves = geom2::split(old, cuts);
        let n = curves.len();
        // A closed curve has no ends of its own.
        let circle = old.is_closed_curve();
        curves
            .into_iter()
            .enumerate()
            .map(|(i, curve)| Piece {
                curve,
                start_original: !circle && i == 0,
                end_original: !circle && i + 1 == n,
            })
            .collect()
    }
}

/// `kind` with every reference mapped through `f`.
pub(super) fn map_refs(kind: &ConstraintKind, f: impl Fn(Ref) -> Ref) -> ConstraintKind {
    use ConstraintKind::*;
    match kind.clone() {
        Coincident { a, b } => Coincident { a: f(a), b: f(b) },
        Horizontal { line } => Horizontal { line: f(line) },
        Vertical { line } => Vertical { line: f(line) },
        Parallel { a, b, reversed } => Parallel {
            a: f(a),
            b: f(b),
            reversed,
        },
        Perpendicular { a, b, ccw } => Perpendicular {
            a: f(a),
            b: f(b),
            ccw,
        },
        Tangent { a, b, side } => Tangent {
            a: f(a),
            b: f(b),
            side,
        },
        Concentric { a, b } => Concentric { a: f(a), b: f(b) },
        Equal { a, b } => Equal { a: f(a), b: f(b) },
        Midpoint { point, line } => Midpoint {
            point: f(point),
            line: f(line),
        },
        Symmetric { a, b, axis, ccw } => Symmetric {
            a: f(a),
            b: f(b),
            axis: f(axis),
            ccw,
        },
        Equidistant { point, a, b, side } => Equidistant {
            point: f(point),
            a: f(a),
            b: f(b),
            side,
        },
        Focus {
            point,
            ellipse,
            second,
        } => Focus {
            point: f(point),
            ellipse: f(ellipse),
            second,
        },
        SameCurvature { end, other } => SameCurvature {
            end: f(end),
            other: f(other),
        },
        Fix { geom, values } => Fix {
            geom: f(geom),
            values,
        },
        Distance { a, b, value, side } => Distance {
            a: f(a),
            b: f(b),
            value,
            side,
        },
        DirectedDistance {
            a,
            b,
            value,
            side,
            dir,
        } => DirectedDistance {
            a: f(a),
            b: f(b),
            value,
            side,
            dir,
        },
        Length { line, value } => Length {
            line: f(line),
            value,
        },
        ArcAngle { arc, value } => ArcAngle { arc: f(arc), value },
        ChainLength { elements, value } => ChainLength {
            elements: elements.into_iter().map(f).collect(),
            value,
        },
        Angle { a, b, value } => Angle {
            a: f(a),
            b: f(b),
            value,
        },
        Radius { circle, value } => Radius {
            circle: f(circle),
            value,
        },
        SemiMajor { ellipse, value } => SemiMajor {
            ellipse: f(ellipse),
            value,
        },
        SemiMinor { ellipse, value } => SemiMinor {
            ellipse: f(ellipse),
            value,
        },
        Pattern {
            source,
            copies,
            mut layout,
        } => {
            layout.map(|r| *r = f(*r));
            Pattern {
                source: source.into_iter().map(&f).collect(),
                copies: copies
                    .into_iter()
                    .map(|c| crate::sketch::PatternCopy {
                        elements: c.elements.into_iter().map(&f).collect(),
                        step: c.step,
                    })
                    .collect(),
                layout,
            }
        }
        FixTogether { elements, values } => FixTogether {
            elements: elements.into_iter().map(|r| f(r)).collect(),
            values,
        },
        Diameter { circle, value } => Diameter {
            circle: f(circle),
            value,
        },
        Offset { links, value } => Offset {
            links: links
                .into_iter()
                .map(|l| crate::sketch::OffsetLink {
                    source: f(l.source),
                    copy: f(l.copy),
                    ..l
                })
                .collect(),
            value,
        },
    }
}

/// Replaces the element `id` by `pieces` (the first keeps the id, the others
/// are new elements of the same role) and brings its constraints along:
///
/// - constraints on an end point follow the piece that still has that end, and
///   go when none does (the old corner's coincidence);
/// - constraints on the centre follow every piece (arcs of one circle);
/// - constraints on the curve that keep a direction or a radius follow every
///   piece; those about a line's length or its position as a whole (length,
///   equal length, midpoint, fix) are stale and go, except that a single
///   piece keeps its length dimension at the new measured value, so a fully
///   constrained sketch stays so;
/// - a Fix of a circle or an arc becomes, on every piece, a Fix of its
///   centre and a Radius dimension of the radius it had;
/// - a point-on-curve coincidence follows the pieces the point lies on.
///
/// An element that follows the 3D geometry is let go first and the pieces
/// are held on its projection ([`linked`]).
///
/// Returns the ids of the pieces, in order.
pub(super) fn replace(sketch: &mut Sketch, id: ElementId, pieces: &[Piece]) -> Vec<ElementId> {
    let Some(old) = sketch.element(id).cloned() else {
        return Vec::new();
    };
    if pieces.is_empty() {
        return Vec::new();
    }
    let whole = linked::release(sketch, id);
    if let Some(e) = sketch.elements.iter_mut().find(|e| e.id == id) {
        e.curve = pieces[0].curve.clone();
    }
    let mut ids = vec![id];
    for piece in &pieces[1..] {
        let new = sketch.add(piece.curve.clone());
        if let Some(e) = sketch.elements.iter_mut().find(|e| e.id == new) {
            e.role = old.role;
        }
        ids.push(new);
    }
    let was_line = matches!(old.curve, SketchEntity::Line { .. });
    let single = pieces.len() == 1;
    let mut next = sketch.next_constraint;
    let mut remeasure: Vec<ConstraintId> = Vec::new();
    let all = std::mem::take(&mut sketch.constraints);
    let mut out: Vec<Constraint> = Vec::with_capacity(all.len());
    for c in all {
        let refs = c.kind.refs();
        let on_id: Vec<Ref> = refs
            .iter()
            .filter(|r| r.element() == Some(id))
            .copied()
            .collect();
        if on_id.is_empty() {
            out.push(c);
            continue;
        }
        // A fixed circle or arc cut into arcs: each keeps its centre fixed
        // and its radius, so the pieces stay where the whole was.
        if let (ConstraintKind::Fix { geom, values }, Some((_, radius))) =
            (&c.kind, geom2::circle_of(&old.curve))
        {
            if geom.part == Part::Curve && values.len() >= 3 {
                for (n, &piece_id) in ids.iter().enumerate() {
                    let fix = ConstraintKind::Fix {
                        geom: Ref::center(piece_id),
                        values: values[..2].to_vec(),
                    };
                    let size = ConstraintKind::Radius {
                        circle: Ref::curve(piece_id),
                        value: radius,
                    };
                    for (k, kind) in [fix, size].into_iter().enumerate() {
                        let cid = if n == 0 && k == 0 {
                            c.id
                        } else {
                            next += 1;
                            ConstraintId(next - 1)
                        };
                        out.push(Constraint {
                            id: cid,
                            kind,
                            label: None,
                            mode: c.mode,
                            deactivated: c.deactivated,
                            number: if cid == c.id { c.number } else { 0 },
                            tolerance: None,
                            extra: c.extra.clone(),
                        });
                    }
                }
                continue;
            }
        }
        // The pieces take the place of the whole in the length of a chain,
        // which is then what they measure.
        if let ConstraintKind::ChainLength { elements, value } = &c.kind {
            let elements = elements
                .iter()
                .flat_map(|r| match r.element() == Some(id) {
                    true => ids.iter().map(|k| Ref::curve(*k)).collect(),
                    false => vec![*r],
                })
                .collect();
            let value = *value;
            let kind = ConstraintKind::ChainLength { elements, value };
            remeasure.push(c.id);
            out.push(Constraint { kind, ..c });
            continue;
        }
        // A cut element is no copy of the whole one: the pattern goes on
        // without it.
        if matches!(c.kind, ConstraintKind::Pattern { .. }) {
            if let Some(kind) = crate::sketch_pattern::without(&c.kind, id) {
                out.push(Constraint { kind, ..c });
            }
            continue;
        }
        // A spline's points go to the piece that has them.
        if spline_refs::names_points(&old.curve, &on_id) {
            out.extend(spline_refs::moved(c, &old.curve, id, &ids, pieces));
            continue;
        }
        let stale = match &c.kind {
            ConstraintKind::Length { .. } => !single,
            ConstraintKind::Equal { .. } => was_line,
            ConstraintKind::Midpoint { line, .. } => line.element() == Some(id),
            ConstraintKind::Fix { geom, .. } => geom.part == Part::Curve,
            // A piece of a curve is no mirror image of the whole other one.
            ConstraintKind::Symmetric { a, b, .. } => [a, b]
                .iter()
                .any(|r| r.part == Part::Curve && r.element() == Some(id)),
            _ => false,
        };
        if stale {
            continue;
        }
        let mut targets: Vec<usize> = (0..pieces.len()).collect();
        for r in &on_id {
            targets.retain(|&k| match r.part {
                Part::Start => pieces[k].start_original,
                Part::End => pieces[k].end_original,
                _ => true,
            });
        }
        // A point on the curve stays with the pieces it lies on. A curve only
        // cut back keeps it wherever it lies: the constraint holds the point
        // on the carrier (the line or circle), which the piece keeps, like the
        // corner point a Corner leaves.
        if let (ConstraintKind::Coincident { a, b }, false) = (&c.kind, single) {
            let other = if a.element() == Some(id) && a.part == Part::Curve {
                Some(b)
            } else if b.element() == Some(id) && b.part == Part::Curve {
                Some(a)
            } else {
                None
            };
            if let Some(p) = other
                .filter(|o| o.element() != Some(id))
                .and_then(|o| sketch.point(o))
            {
                targets.retain(|&k| geom2::distance(&pieces[k].curve, p) < 1.0e-6);
            }
        }
        for (n, &k) in targets.iter().enumerate() {
            let piece_id = ids[k];
            let kind = map_refs(&c.kind, |r| {
                if r.element() == Some(id) {
                    Ref {
                        geom: crate::sketch::Geom::Element(piece_id),
                        part: r.part,
                    }
                } else {
                    r
                }
            });
            let cid = if n == 0 {
                c.id
            } else {
                let cid = ConstraintId(next);
                next += 1;
                cid
            };
            if single && matches!(kind, ConstraintKind::Length { .. }) {
                remeasure.push(cid);
            }
            out.push(Constraint {
                id: cid,
                kind,
                label: c.label,
                mode: c.mode,
                deactivated: c.deactivated,
                number: if n == 0 { c.number } else { 0 },
                tolerance: c.tolerance,
                extra: c.extra.clone(),
            });
        }
    }
    sketch.constraints = out;
    sketch.next_constraint = next;
    for cid in remeasure {
        let Some(kind) = sketch.constraint(cid).map(|c| c.kind.clone()) else {
            continue;
        };
        if let Some(v) = measure(sketch, &kind) {
            if let Some(c) = sketch.constraints.iter_mut().find(|c| c.id == cid) {
                c.kind.set_value(v);
            }
        }
    }
    if let Some(whole) = whole {
        linked::follow(sketch, whole, &ids, pieces);
    }
    ids
}

/// The role a new element made from `from` gets: the same, but never the
/// axis (a sketch has one).
pub(super) fn derived_role(sketch: &Sketch, from: ElementId) -> ElementRole {
    match sketch.element(from).map(|e| e.role) {
        Some(ElementRole::Axis) | None => ElementRole::Standard,
        Some(role) => role,
    }
}

/// The element a click at `p` is on: the nearest line, circle or arc within
/// `tol` (never less than a hair so exact coordinates work), or `None`.
pub(super) fn element_at(cx: &Cx, p: DVec2) -> Option<ElementId> {
    let sketch = cx.doc.sketch(cx.active_sketch?)?;
    let reach = cx.pick_tol.max(1.0e-3);
    sketch
        .elements
        .iter()
        .filter(|e| !matches!(e.curve, SketchEntity::Point { .. }))
        .map(|e| (e.id, geom2::distance(&e.curve, p)))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// The elements (not points) of a sketch.
pub(super) fn curve_of(cx: &Cx, id: ElementId) -> Option<SketchEntity> {
    cx.doc
        .sketch(cx.active_sketch?)?
        .element(id)
        .map(|e| e.curve.clone())
}

/// The elements a dialog works on: filled by picking (and by the selection
/// when the command starts), emptied from the box.
#[derive(Default)]
pub(super) struct ElementBox {
    pub ids: Vec<ElementId>,
}

impl ElementBox {
    /// Takes the element of a picked item: adds it, or removes it when it was
    /// already in the box. Anything else is not for this box.
    pub fn pick(&mut self, item: &SelItem) -> bool {
        let SelItem::Element { id, .. } = item else {
            return false;
        };
        match self.ids.iter().position(|e| e == id) {
            Some(i) => {
                self.ids.remove(i);
            }
            None => self.ids.push(*id),
        }
        true
    }

    /// The selection box row, showing the first element.
    pub fn slot(&self, key: &'static str, active: bool) -> Field {
        Field {
            key,
            value: FieldValue::Slot {
                filled: self.ids.first().map(|id| Pick::Sketch(Ref::curve(*id))),
                active,
            },
        }
    }

    pub fn count(&self, key: &'static str) -> Field {
        Field {
            key,
            value: FieldValue::Count(self.ids.len()),
        }
    }
}
