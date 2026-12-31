// SPDX-License-Identifier: AGPL-3.0-or-later
//! Under- and over-constrained sketches, conflicts, degenerate results.

use super::*;

#[test]
fn a_rectangle_closed_by_coincidences_is_under_constrained_until_dimensioned() {
    let (mut s, l) = rectangle();
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Under);
    // Position (2) and size (2) are free.
    assert_eq!(solved.dof, 4);
    assert!(solved.elements.iter().all(|e| e.1 == ElementStatus::Under));

    add(
        &mut s,
        ConstraintKind::Coincident {
            a: Ref::start(l[0]),
            b: Ref::ORIGIN,
        },
    );
    add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(l[0]),
            value: 40.0,
        },
    );
    add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(l[1]),
            value: 20.0,
        },
    );
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Iso, "{solved:?}");
    assert_eq!(solved.dof, 0);
    assert!(solved.elements.iter().all(|e| e.1 == ElementStatus::Iso));
    let (a, b) = ends(&s, l[1]);
    assert!(
        a.abs_diff_eq(DVec2::new(40.0, 0.0), 1e-9) && b.abs_diff_eq(DVec2::new(40.0, 20.0), 1e-9)
    );
    // The profile still closes for the pad (coincident ends).
    assert!(ends(&s, l[3]).1.abs_diff_eq(DVec2::ZERO, 1e-9));
}

#[test]
fn a_redundant_constraint_is_reported_and_colours_its_elements() {
    let (mut s, l) = rectangle();
    let extra = add(
        &mut s,
        ConstraintKind::Parallel {
            a: Ref::curve(l[0]),
            b: Ref::curve(l[2]),
            reversed: false,
        },
    );
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Over);
    assert!(solved.redundant.contains(&extra));
    assert_eq!(solved.element(l[0]), Some(ElementStatus::Over));
    // Drawn in opposite directions: the parallel was created reversed.
    assert!(matches!(
        s.constraint(extra).unwrap().kind,
        ConstraintKind::Parallel { reversed: true, .. }
    ));
}

#[test]
fn conflicting_dimensions_move_nothing_and_are_named() {
    let mut s = sketch();
    let l = line(&mut s, (0.0, 0.0), (10.0, 0.0));
    let a = add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(l),
            value: 40.0,
        },
    );
    let b = add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(l),
            value: 50.0,
        },
    );
    let before = s.clone();
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Inconsistent);
    assert_eq!(solved.conflicting, vec![a, b]);
    assert_eq!(solved.element(l), Some(ElementStatus::Inconsistent));
    assert_eq!(s, before, "nothing moved");
}

/// A line joined to a conflicting one could not follow it: brown "not changed";
/// a line not tied to it keeps its status.
#[test]
fn elements_tied_to_a_conflict_are_not_changed() {
    let mut s = sketch();
    let l = line(&mut s, (0.0, 0.0), (10.0, 0.0));
    let joined = line(&mut s, (10.0, 0.0), (10.0, 10.0));
    let apart = line(&mut s, (30.0, 0.0), (30.0, 10.0));
    add(
        &mut s,
        ConstraintKind::Coincident {
            a: Ref::end(l),
            b: Ref::start(joined),
        },
    );
    for value in [40.0, 50.0] {
        add(
            &mut s,
            ConstraintKind::Length {
                line: Ref::curve(l),
                value,
            },
        );
    }
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Inconsistent);
    assert_eq!(solved.element(l), Some(ElementStatus::Inconsistent));
    assert_eq!(solved.element(joined), Some(ElementStatus::NotChanged));
    assert_eq!(solved.element(apart), Some(ElementStatus::Under));
}

/// A deactivated constraint is not solved; a reference dimension reads the
/// geometry.
#[test]
fn deactivated_and_reference_constraints_do_not_drive() {
    let mut s = sketch();
    let l = line(&mut s, (0.0, 0.0), (10.0, 0.0));
    let off = add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(l),
            value: 40.0,
        },
    );
    let read = add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(l),
            value: 99.0,
        },
    );
    for c in &mut s.constraints {
        if c.id == off {
            c.deactivated = true;
        } else if c.id == read {
            c.mode = crate::sketch::ConstraintMode::Reference;
        }
    }
    let solved = solve(&mut s, &[]);
    assert!(solved.conflicting.is_empty() && solved.redundant.is_empty());
    assert_eq!(s.constraint(read).unwrap().kind.value(), Some(10.0));
    match s.element(l).unwrap().curve {
        SketchEntity::Line { a, b } => assert!((a.distance(b) - 10.0).abs() < 1e-9),
        _ => unreachable!(),
    }
}

#[test]
fn a_line_that_would_shrink_to_a_point_is_reported_and_nothing_moves() {
    let (mut s, l) = rectangle();
    // l[0] is horizontal; asking it to be vertical too can only be met by
    // a point.
    let extra = add(
        &mut s,
        ConstraintKind::Vertical {
            line: Ref::curve(l[0]),
        },
    );
    let before = s.clone();
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Inconsistent, "{solved:?}");
    assert_eq!(s, before, "the degenerate solution is not written back");
    assert_eq!(solved.element(l[0]), Some(ElementStatus::Inconsistent));
    assert!(solved.conflicting.contains(&extra));
    // The opposite side (horizontal, joined to two vertical sides) must
    // collapse with it; the vertical sides keep their length.
    assert_eq!(solved.element(l[2]), Some(ElementStatus::Inconsistent));
    // Every conflicting constraint refers to a collapsed line.
    for c in &solved.conflicting {
        let kind = &s.constraint(*c).unwrap().kind;
        assert!(kind
            .refs()
            .iter()
            .any(|r| r.element() == Some(l[0]) || r.element() == Some(l[2])));
    }
    // Neighbours that did not collapse keep the status they had.
    assert_eq!(solved.element(l[1]), Some(ElementStatus::Under));
    assert_eq!(solved.element(l[3]), Some(ElementStatus::Under));
}

#[test]
fn a_circle_that_would_vanish_is_reported_and_nothing_moves() {
    for value in [0.0, -3.0, DEGENERATE_TOL / 2.0] {
        let mut s = sketch();
        let c = circle(&mut s, (1.0, 2.0), 5.0);
        let k = add(
            &mut s,
            ConstraintKind::Radius {
                circle: Ref::curve(c),
                value,
            },
        );
        let before = s.clone();
        let solved = solve(&mut s, &[]);
        assert_eq!(solved.status, Status::Inconsistent, "radius {value}");
        assert_eq!(s, before, "radius {value}: nothing moved");
        assert_eq!(solved.element(c), Some(ElementStatus::Inconsistent));
        assert_eq!(solved.conflicting, vec![k]);
    }
    // A small but real radius is fine.
    let mut s = sketch();
    let c = circle(&mut s, (0.0, 0.0), 5.0);
    add(
        &mut s,
        ConstraintKind::Radius {
            circle: Ref::curve(c),
            value: 0.01,
        },
    );
    assert_eq!(solve(&mut s, &[]).dof, 2, "the centre is still free");
    assert!((circ(&s, c).1 - 0.01).abs() < 1e-9);
}

#[test]
fn geometry_that_was_already_degenerate_does_not_break_later_solves() {
    let mut s = sketch();
    let point = line(&mut s, (3.0, 3.0), (3.0, 3.0));
    let flat = circle(&mut s, (0.0, 0.0), 0.0);
    let other = line(&mut s, (0.0, 0.0), (9.0, 1.0));
    add(
        &mut s,
        ConstraintKind::Horizontal {
            line: Ref::curve(other),
        },
    );
    add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(other),
            value: 10.0,
        },
    );
    let solved = solve(&mut s, &[]);
    assert_ne!(solved.status, Status::Inconsistent, "{solved:?}");
    let (a, b) = ends(&s, other);
    assert!((b.x - a.x - 10.0).abs() < 1e-9 && (b.y - a.y).abs() < 1e-9);
    assert_eq!(
        s.element(point).unwrap().curve,
        line_curve((3.0, 3.0), (3.0, 3.0))
    );
    assert_eq!(circ(&s, flat).1, 0.0);
    // A constraint on the old point that it can keep is tolerated too.
    add(
        &mut s,
        ConstraintKind::Horizontal {
            line: Ref::curve(point),
        },
    );
    assert_ne!(solve(&mut s, &[]).status, Status::Inconsistent);
}
