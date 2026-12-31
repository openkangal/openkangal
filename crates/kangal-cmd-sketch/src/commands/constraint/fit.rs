// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which constraints fit the picked geometry, and which of them it has.

use super::pick::centre;
use crate::sketch::{ConstraintId, ConstraintKind, Geom, Measure, Part, Ref, Sketch, SketchEntity};
use std::mem::discriminant;

/// What a reference is, for deciding which constraints fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::commands) enum Class {
    Point,
    Line,
    Circle,
    /// An ellipse or elliptic arc (its curve).
    Ellipse,
    /// A spline (its curve): points lie on it, lines and circles touch it.
    Spline,
}

pub(in crate::commands) fn class(sketch: &Sketch, r: &Ref) -> Option<Class> {
    match (r.geom, r.part) {
        (Geom::Origin, _) => Some(Class::Point),
        (Geom::HAxis | Geom::VAxis, _) => Some(Class::Line),
        (Geom::Element(id), part) => {
            let curve = sketch.element(id)?.curve.clone();
            Some(match (curve, part) {
                (SketchEntity::Line { .. }, Part::Curve) => Class::Line,
                // Constraints on an arc's curve act on its circle.
                (SketchEntity::Circle { .. } | SketchEntity::Arc { .. }, Part::Curve) => {
                    Class::Circle
                }
                (SketchEntity::Ellipse { .. }, Part::Curve) => Class::Ellipse,
                (SketchEntity::Spline { .. }, Part::Curve) => Class::Spline,
                // Ends and centres, and point elements whichever part.
                _ => Class::Point,
            })
        }
    }
}

/// The row of the length of a chain.
pub(in crate::commands) const CHAIN: &str = "c_chain_length";

/// The constraints that fit `refs`, as (dialog key, kind with placeholder
/// values), in the order the dialog lists them.
pub(in crate::commands) fn applicable(
    sketch: &Sketch,
    refs: &[Ref],
) -> Vec<(&'static str, ConstraintKind)> {
    use Class::*;
    use ConstraintKind::*;
    let classes: Option<Vec<Class>> = refs.iter().map(|r| class(sketch, r)).collect();
    let Some(classes) = classes else {
        return Vec::new();
    };
    let r = refs;
    let mut out: Vec<(&'static str, ConstraintKind)> = Vec::new();
    match classes.as_slice() {
        [Point] => out.push((
            "c_fix",
            Fix {
                geom: r[0],
                values: Vec::new(),
            },
        )),
        [Line] => {
            // An infinite line has no length.
            if !r[0].element().is_some_and(|id| sketch.is_infinite(id)) {
                out.push((
                    "c_length",
                    Length {
                        line: r[0],
                        value: 0.0,
                    },
                ));
            }
            out.push(("c_horizontal", Horizontal { line: r[0] }));
            out.push(("c_vertical", Vertical { line: r[0] }));
            out.push((
                "c_fix",
                Fix {
                    geom: r[0],
                    values: Vec::new(),
                },
            ));
        }
        [Circle] => {
            out.push((
                "c_radius",
                Radius {
                    circle: r[0],
                    value: 0.0,
                },
            ));
            out.push((
                "c_diameter",
                Diameter {
                    circle: r[0],
                    value: 0.0,
                },
            ));
            // An arc also has its length and the angle it spans (as
            // Length and Angle on one arc).
            if is_arc(sketch, &r[0]) {
                out.push((
                    "c_length",
                    Length {
                        line: r[0],
                        value: 0.0,
                    },
                ));
                out.push((
                    "c_arc_angle",
                    ArcAngle {
                        arc: r[0],
                        value: 0.0,
                    },
                ));
            }
            out.push((
                "c_fix",
                Fix {
                    geom: r[0],
                    values: Vec::new(),
                },
            ));
        }
        [Ellipse] => {
            out.push((
                "c_semimajor",
                SemiMajor {
                    ellipse: r[0],
                    value: 0.0,
                },
            ));
            out.push((
                "c_semiminor",
                SemiMinor {
                    ellipse: r[0],
                    value: 0.0,
                },
            ));
            // Horizontal and Vertical act on its major axis.
            out.push(("c_horizontal", Horizontal { line: r[0] }));
            out.push(("c_vertical", Vertical { line: r[0] }));
            out.push((
                "c_fix",
                Fix {
                    geom: r[0],
                    values: Vec::new(),
                },
            ));
        }
        [Point, Spline] | [Spline, Point] => {
            out.push(("c_coincident", Coincident { a: r[0], b: r[1] }));
        }
        [Line | Circle, Spline]
        | [Spline, Line | Circle]
        | [Spline, Spline | Ellipse]
        | [Ellipse, Spline] => {
            // Free curves are tangent to each other where their ends meet.
            let round = classes.iter().any(|c| matches!(c, Line | Circle));
            let joint = crate::constrain::joint(sketch, &r[0], &r[1]);
            if round || joint.is_some() {
                out.push((
                    "c_tangent",
                    Tangent {
                        a: r[0],
                        b: r[1],
                        side: 1,
                    },
                ));
            }
            if let Some(kind) = joint.and_then(|at| same_curvature(sketch, [r[0], r[1]], at)) {
                out.push(("c_curvature", kind));
            }
        }
        [Point, Ellipse] | [Ellipse, Point] => {
            out.push(("c_coincident", Coincident { a: r[0], b: r[1] }));
            out.push(("c_concentric", Concentric { a: r[0], b: r[1] }));
            let (point, ellipse) = if classes[0] == Point {
                (r[0], r[1])
            } else {
                (r[1], r[0])
            };
            out.push((
                "c_focus",
                Focus {
                    point,
                    ellipse,
                    second: false,
                },
            ));
        }
        [Line, Ellipse] | [Ellipse, Line] => {
            out.push((
                "c_tangent",
                Tangent {
                    a: r[0],
                    b: r[1],
                    side: 1,
                },
            ));
            out.push((
                "c_angle",
                Angle {
                    a: r[0],
                    b: r[1],
                    value: 0.0,
                },
            ));
            out.push((
                "c_parallel",
                Parallel {
                    a: r[0],
                    b: r[1],
                    reversed: false,
                },
            ));
            out.push((
                "c_perpendicular",
                Perpendicular {
                    a: r[0],
                    b: r[1],
                    ccw: true,
                },
            ));
        }
        [Circle, Ellipse] | [Ellipse, Circle] => {
            out.push((
                "c_tangent",
                Tangent {
                    a: r[0],
                    b: r[1],
                    side: 1,
                },
            ));
            out.push(("c_concentric", Concentric { a: r[0], b: r[1] }));
        }
        [Ellipse, Ellipse] => {
            let (a, b) = (r[0], r[1]);
            out.push(("c_concentric", Concentric { a, b }));
            // Equal semi-axes; the directions of the first ones.
            out.push(("c_equal", Equal { a, b }));
            let reversed = false;
            out.push(("c_parallel", Parallel { a, b, reversed }));
            out.push(("c_perpendicular", Perpendicular { a, b, ccw: true }));
        }
        [Point, Point] => {
            out.push((
                "c_distance",
                Distance {
                    a: r[0],
                    b: r[1],
                    value: 0.0,
                    side: 1,
                },
            ));
            for (key, dir) in [
                ("c_distance_h", Measure::Horizontal),
                ("c_distance_v", Measure::Vertical),
            ] {
                out.push((
                    key,
                    DirectedDistance {
                        a: r[0],
                        b: r[1],
                        value: 0.0,
                        side: 1,
                        dir,
                    },
                ));
            }
            out.push(("c_coincident", Coincident { a: r[0], b: r[1] }));
        }
        [Point, Line] | [Line, Point] => {
            let (p, l) = if classes[0] == Point {
                (r[0], r[1])
            } else {
                (r[1], r[0])
            };
            out.push((
                "c_distance",
                Distance {
                    a: p,
                    b: l,
                    value: 0.0,
                    side: 1,
                },
            ));
            out.push(("c_coincident", Coincident { a: p, b: l }));
            // An axis has no middle.
            if l.element().is_some() {
                out.push(("c_midpoint", Midpoint { point: p, line: l }));
            }
        }
        [Point, Circle] | [Circle, Point] => {
            let (p, c) = if classes[0] == Point {
                (r[0], r[1])
            } else {
                (r[1], r[0])
            };
            // Measured from the centre, as is usual for a circle.
            out.push((
                "c_distance",
                Distance {
                    a: p,
                    b: centre(sketch, &c),
                    value: 0.0,
                    side: 1,
                },
            ));
            out.push(("c_coincident", Coincident { a: p, b: c }));
            out.push(("c_concentric", Concentric { a: p, b: c }));
        }
        [Line, Line] => {
            // A distance between lines only for parallel ones only; it
            // keeps them parallel (`line_distance_parallel`). One made
            // before that rule is still listed, so it can be removed.
            let distance = Distance {
                a: r[0],
                b: r[1],
                value: 0.0,
                side: 1,
            };
            if parallel(sketch, &r[0], &r[1]) || existing(sketch, &distance).is_some() {
                out.push(("c_distance", distance));
            }
            out.push((
                "c_angle",
                Angle {
                    a: r[0],
                    b: r[1],
                    value: 0.0,
                },
            ));
            // A line on another line or on an axis.
            out.push(("c_coincident", Coincident { a: r[0], b: r[1] }));
            out.push((
                "c_parallel",
                Parallel {
                    a: r[0],
                    b: r[1],
                    reversed: false,
                },
            ));
            out.push((
                "c_perpendicular",
                Perpendicular {
                    a: r[0],
                    b: r[1],
                    ccw: true,
                },
            ));
            // An axis has no length to be equal to.
            if r[0].element().is_some() && r[1].element().is_some() {
                out.push(("c_equal", Equal { a: r[0], b: r[1] }));
            }
        }
        [Line, Circle] | [Circle, Line] => {
            let (l, c) = if classes[0] == Line {
                (r[0], r[1])
            } else {
                (r[1], r[0])
            };
            out.push((
                "c_distance",
                Distance {
                    a: centre(sketch, &c),
                    b: l,
                    value: 0.0,
                    side: 1,
                },
            ));
            out.push((
                "c_tangent",
                Tangent {
                    a: r[0],
                    b: r[1],
                    side: 1,
                },
            ));
        }
        [Circle, Circle] => {
            out.push((
                "c_distance",
                Distance {
                    a: centre(sketch, &r[0]),
                    b: centre(sketch, &r[1]),
                    value: 0.0,
                    side: 1,
                },
            ));
            out.push((
                "c_tangent",
                Tangent {
                    a: r[0],
                    b: r[1],
                    side: 1,
                },
            ));
            out.push(("c_concentric", Concentric { a: r[0], b: r[1] }));
            out.push(("c_equal", Equal { a: r[0], b: r[1] }));
        }
        // Three points: the last picked is as far from the first as from
        // the second.
        [Point, Point, Point] => out.push((
            "c_equidistant",
            Equidistant {
                point: r[2],
                a: r[0],
                b: r[1],
                side: 1,
            },
        )),
        // Three items: two points or two curves of a kind and the axis of their
        // symmetry, picked last. A point and a line in any order before
        // the axis are not symmetric to each other.
        [Point, Point, Line]
        | [Line, Line, Line]
        | [Circle, Circle, Line]
        | [Ellipse, Ellipse, Line]
        | [Spline, Spline, Line] => out.push((
            "c_symmetric",
            Symmetric {
                a: r[0],
                b: r[1],
                axis: r[2],
                ccw: true,
            },
        )),
        _ => {}
    }
    // Elements that run from end to end have a length together.
    if crate::constrain::is_chain(sketch, refs) {
        let chain = ChainLength {
            elements: refs.to_vec(),
            value: 0.0,
        };
        out.push((CHAIN, chain));
    }
    out
}

/// The curvature continuity of the curves `r` that meet with their ends `at`:
/// of the one that is a spline through points.
fn same_curvature(sketch: &Sketch, r: [Ref; 2], at: (Ref, Ref)) -> Option<ConstraintKind> {
    let through = |end: &Ref| {
        let curve = &sketch.element(end.element()?)?.curve;
        matches!(curve, SketchEntity::Spline { shape, .. }
            if shape.form == crate::kernel::spline_shape::SplineForm::Through)
        .then_some(*end)
    };
    if let Some(end) = through(&at.0) {
        return Some(ConstraintKind::SameCurvature { end, other: r[1] });
    }
    let end = through(&at.1)?;
    Some(ConstraintKind::SameCurvature { end, other: r[0] })
}

/// Are two lines (or axes) parallel as they stand? A distance between
/// lines is offered only then, by the Constraint tool and the dialog alike.
pub(in crate::commands) fn parallel(sketch: &Sketch, a: &Ref, b: &Ref) -> bool {
    let dir = |r: &Ref| match r.element().and_then(|id| sketch.element(id)) {
        Some(e) => match e.curve {
            SketchEntity::Line { a, b } => b - a,
            _ => glam::DVec2::X,
        },
        None if r.geom == Geom::VAxis => glam::DVec2::Y,
        None => glam::DVec2::X,
    };
    let (u, v) = (dir(a), dir(b));
    u.perp_dot(v).abs() <= 1e-9 * u.length() * v.length()
}

/// The parallelism a new distance from a line to an axis implies, for
/// `auto_constraint::add`: left out when other constraints keep them parallel
/// already. Between two sketch lines the distance itself holds them parallel,
/// as an offset does, and nothing is added.
pub(in crate::commands) fn line_distance_parallel(
    sketch: &Sketch,
    kind: &ConstraintKind,
) -> Option<ConstraintKind> {
    let ConstraintKind::Distance { a, b, .. } = kind else {
        return None;
    };
    let line = |r: &Ref| class(sketch, r) == Some(Class::Line);
    let axis = matches!(
        b.geom,
        crate::sketch::Geom::HAxis | crate::sketch::Geom::VAxis
    );
    (line(a) && line(b) && axis).then_some(ConstraintKind::Parallel {
        a: *a,
        b: *b,
        reversed: false,
    })
}

/// The measure direction of a directed distance.
fn measure_of(kind: &ConstraintKind) -> Option<Measure> {
    match kind {
        ConstraintKind::DirectedDistance { dir, .. } => Some(*dir),
        _ => None,
    }
}

/// A constraint the sketch keeps as two, so the file needs no new kind: a
/// coincidence of two lines (a line on an axis or on another line, a
/// coincidence of lines) is both ends of the line element on the other line.
pub(in crate::commands) fn as_pair(
    sketch: &Sketch,
    kind: &ConstraintKind,
) -> Option<[ConstraintKind; 2]> {
    let ConstraintKind::Coincident { a, b } = kind else {
        return None;
    };
    if class(sketch, a) != Some(Class::Line) || class(sketch, b) != Some(Class::Line) {
        return None;
    }
    let (line, on) = match a.element() {
        Some(id) => (id, *b),
        None => (b.element()?, *a),
    };
    Some([
        ConstraintKind::Coincident {
            a: Ref::start(line),
            b: on,
        },
        ConstraintKind::Coincident {
            a: Ref::end(line),
            b: on,
        },
    ])
}

/// The two point-on-line coincidences that make a coincidence of lines,
/// when both are there.
pub(in crate::commands) fn existing_pair(
    sketch: &Sketch,
    template: &ConstraintKind,
) -> Option<[ConstraintId; 2]> {
    let [s, e] = as_pair(sketch, template)?;
    Some([existing(sketch, &s)?, existing(sketch, &e)?])
}

/// An existing constraint of the same kind on the same references.
pub(in crate::commands) fn existing(
    sketch: &Sketch,
    template: &ConstraintKind,
) -> Option<ConstraintId> {
    if as_pair(sketch, template).is_some() {
        return existing_pair(sketch, template).map(|ids| ids[0]);
    }
    // An angle is the same dimension in whichever sector.
    let angle = matches!(template, ConstraintKind::Angle { .. });
    let refs_of = |kind: &ConstraintKind| {
        let mut refs = kind.refs();
        if angle {
            for r in &mut refs {
                *r = crate::constrain::angle_sector::curve_of(*r);
            }
        }
        refs.sort_by_key(|r| format!("{r:?}"));
        refs
    };
    let want = refs_of(template);
    sketch
        .constraints
        .iter()
        .find(|c| {
            discriminant(&c.kind) == discriminant(template)
                && measure_of(&c.kind) == measure_of(template)
                && refs_of(&c.kind) == want
        })
        .map(|c| c.id)
}

/// A reference picked by a command, from a selection item.
pub(in crate::commands) fn picked_ref(item: &crate::command::SelItem) -> Option<Ref> {
    match item {
        crate::command::SelItem::Element { id, .. } => Some(Ref::curve(*id)),
        crate::command::SelItem::Point { at, .. } => Some(*at),
        _ => None,
    }
}

/// Whether `r` is the curve of a circular arc.
pub(super) fn is_arc(sketch: &Sketch, r: &Ref) -> bool {
    r.part == Part::Curve
        && r.element()
            .and_then(|id| sketch.element(id))
            .is_some_and(|e| matches!(e.curve, SketchEntity::Arc { .. }))
}
