// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conformance of sketch constraints with the usual CAD rules.

use super::*;

// ---- sketch constraints as they are usually treated -------------------------

#[test]
fn a_distance_between_two_lines_makes_them_parallel() {
    // Two lines that are not parallel, an offset between them, and after the
    // update the second is parallel to the first, with no Parallelism
    // constraint.
    let mut s = sketch();
    let a = line(&mut s, (0.0, 0.0), (40.0, 0.0));
    let b = line(&mut s, (0.0, 10.0), (40.0, 14.0));
    add(
        &mut s,
        ConstraintKind::Horizontal {
            line: Ref::curve(a),
        },
    );
    add(
        &mut s,
        ConstraintKind::Distance {
            a: Ref::curve(a),
            b: Ref::curve(b),
            value: 12.0,
            side: 1,
        },
    );
    let solved = solve(&mut s, &[]);
    assert_ne!(solved.status, Status::Inconsistent, "{solved:?}");
    let (p, q) = ends(&s, b);
    assert!((p.y - q.y).abs() < 1e-9, "{p} {q}");
    assert!((p.y.abs() - 12.0).abs() < 1e-9, "{p}");
    assert_eq!(s.constraints.len(), 2);
}

#[test]
fn an_over_constrained_sketch_fails_the_update() {
    // Two lengths on one line, equal or not, fail the update; with one length
    // the sketch is fine.
    let mut s = sketch();
    let l = line(&mut s, (0.0, 0.0), (40.0, 0.0));
    add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(l),
            value: 40.0,
        },
    );
    assert_eq!(unsolved(&s), None);
    let extra = add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(l),
            value: 40.0,
        },
    );
    let u = unsolved(&s).expect("over-constrained");
    assert!(u.over, "{u:?}");
    assert!(u.constraints.contains(&extra), "{u:?}");
}

#[test]
fn redundant_geometric_constraints_alone_do_not_fail_the_update() {
    // A point fixed and coincident with the origin, and a fixed line also
    // horizontal, update; the sample `parameters` holds the first. The Sketcher
    // still shows them redundant.
    let mut s = sketch();
    let l = line(&mut s, (0.0, 0.0), (45.0, 0.0));
    add(
        &mut s,
        ConstraintKind::Coincident {
            a: Ref {
                geom: Geom::Element(l),
                part: Part::Start,
            },
            b: Ref {
                geom: Geom::Origin,
                part: Part::Start,
            },
        },
    );
    add(
        &mut s,
        ConstraintKind::Fix {
            geom: Ref {
                geom: Geom::Element(l),
                part: Part::Start,
            },
            values: vec![0.0, 0.0],
        },
    );
    let mut copy = s.clone();
    assert_eq!(solve(&mut copy, &[]).status, Status::Over);
    assert_eq!(unsolved(&s), None);
    // A redundant dimension on top still fails it.
    add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(l),
            value: 45.0,
        },
    );
    add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(l),
            value: 45.0,
        },
    );
    assert!(unsolved(&s).is_some_and(|u| u.over));
}

#[test]
fn a_repeated_angle_fails_the_update_only_over_explicit_directions() {
    // A horizontal and a vertical line with an angle between them fail the
    // update; the same angle with the first line held horizontal by its points
    // (from the origin, its end on the H axis) updates. The sample
    // `placed_values` holds the second.
    let at = |l: ElementId, part: Part| Ref {
        geom: Geom::Element(l),
        part,
    };
    let angle = |a: ElementId, b: ElementId| ConstraintKind::Angle {
        a: Ref::curve(a),
        b: Ref::curve(b),
        value: FRAC_PI_2,
    };
    let mut s = sketch();
    let a = line(&mut s, (0.0, 0.0), (60.0, 0.0));
    let b = line(&mut s, (60.0, 0.0), (60.0, 20.0));
    add(
        &mut s,
        ConstraintKind::Horizontal {
            line: Ref::curve(a),
        },
    );
    add(
        &mut s,
        ConstraintKind::Vertical {
            line: Ref::curve(b),
        },
    );
    let k = add(&mut s, angle(a, b));
    let u = unsolved(&s).expect("a repeated angle");
    assert!(u.over && u.constraints == vec![k], "{u:?}");

    let mut s = sketch();
    let a = line(&mut s, (0.0, 0.0), (60.0, 0.0));
    let b = line(&mut s, (60.0, 0.0), (60.0, 20.0));
    let origin = Ref {
        geom: Geom::Origin,
        part: Part::Start,
    };
    let h_axis = Ref {
        geom: Geom::HAxis,
        part: Part::Curve,
    };
    let coincident = |a, b| ConstraintKind::Coincident { a, b };
    add(&mut s, coincident(at(a, Part::Start), origin));
    add(&mut s, coincident(at(a, Part::End), h_axis));
    add(&mut s, coincident(at(b, Part::Start), at(a, Part::End)));
    add(
        &mut s,
        ConstraintKind::Vertical {
            line: Ref::curve(b),
        },
    );
    add(&mut s, angle(a, b));
    let mut copy = s.clone();
    assert_eq!(solve(&mut copy, &[]).status, Status::Over);
    assert_eq!(unsolved(&s), None);
}

#[test]
fn a_distance_between_lines_held_parallel_does_not_fail_the_update() {
    // Two vertical lines with a distance between them update; the parallelism
    // the distance brings does not repeat theirs. The sample `placed_values`
    // holds such a distance.
    let mut s = sketch();
    let a = line(&mut s, (0.0, 0.0), (0.0, 20.0));
    let b = line(&mut s, (60.0, 0.0), (60.0, 20.0));
    add(
        &mut s,
        ConstraintKind::Vertical {
            line: Ref::curve(a),
        },
    );
    add(
        &mut s,
        ConstraintKind::Vertical {
            line: Ref::curve(b),
        },
    );
    add(
        &mut s,
        ConstraintKind::Distance {
            a: Ref::curve(a),
            b: Ref::curve(b),
            value: 60.0,
            side: 1,
        },
    );
    assert_eq!(unsolved(&s), None);
}

#[test]
fn constraints_have_their_usual_names() {
    // The names the tree and the update errors give.
    let r = Ref::curve(ElementId(1));
    let o = Ref::curve(ElementId(2));
    let id = ConstraintId(7);
    let name = |k: ConstraintKind| constraint_name(&k, id);
    assert_eq!(
        name(ConstraintKind::Horizontal { line: r }),
        "Parallelism.7"
    );
    assert_eq!(name(ConstraintKind::Vertical { line: r }), "Parallelism.7");
    assert_eq!(
        name(ConstraintKind::Distance {
            a: r,
            b: o,
            value: 1.0,
            side: 1
        }),
        "Offset.7"
    );
    assert_eq!(
        name(ConstraintKind::DirectedDistance {
            a: r,
            b: o,
            value: 1.0,
            side: 1,
            dir: Measure::Vertical,
        }),
        "Offset.7"
    );
    assert_eq!(
        name(ConstraintKind::Fix {
            geom: r,
            values: Vec::new()
        }),
        "Fixed.7"
    );
    assert_eq!(
        name(ConstraintKind::Coincident { a: r, b: o }),
        "Coincidence.7"
    );
}
