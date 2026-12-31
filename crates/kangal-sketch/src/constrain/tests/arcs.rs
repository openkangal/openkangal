// SPDX-License-Identifier: AGPL-3.0-or-later
//! Constraints on arcs and points.

use super::*;

// ---- arcs and points ----------------------------------------------------

fn arc(s: &mut Sketch, c: (f64, f64), a: (f64, f64), b: (f64, f64)) -> ElementId {
    s.add(SketchEntity::Arc {
        center: DVec2::new(c.0, c.1),
        start: DVec2::new(a.0, a.1),
        end: DVec2::new(b.0, b.1),
    })
}

/// (centre, start, end, radius from the start, sweep).
fn arc_of(s: &Sketch, id: ElementId) -> (DVec2, DVec2, DVec2, f64, f64) {
    match s.element(id).unwrap().curve {
        SketchEntity::Arc { center, start, end } => (
            center,
            start,
            end,
            start.distance(center),
            kangal_kernel::profile::arc_sweep(center, start, end),
        ),
        _ => panic!("not an arc"),
    }
}

fn point_of(s: &Sketch, r: Ref) -> DVec2 {
    let m = Model::new(s);
    m.at(m.point(&r).unwrap())
}

#[test]
fn an_arc_keeps_both_ends_on_its_circle_and_has_five_freedoms() {
    let mut s = sketch();
    // The end is drawn a little off the circle.
    let a = arc(&mut s, (1.0, 2.0), (6.0, 2.0), (1.0, 7.3));
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Under);
    assert_eq!(solved.dof, 5);
    let (c, p, q, r, sweep) = arc_of(&s, a);
    assert!((q.distance(c) - r).abs() < 1e-9, "end on the circle");
    assert!((p.distance(c) - r).abs() < 1e-12);
    assert!((sweep - FRAC_PI_2).abs() < 0.05);
    // A point element has two.
    let mut s = sketch();
    point(&mut s, (3.0, 4.0));
    assert_eq!(solve(&mut s, &[]).dof, 2);
}

#[test]
fn constraints_on_arcs_land_where_they_should() {
    use ConstraintKind::*;
    let measured = |s: &Sketch, kind: ConstraintKind| measure(s, &kind).unwrap();
    // Radius and diameter.
    let mut s = sketch();
    let a = arc(&mut s, (0.0, 0.0), (5.0, 0.0), (0.0, 5.0));
    add(
        &mut s,
        Radius {
            circle: Ref::curve(a),
            value: 8.0,
        },
    );
    solve(&mut s, &[]);
    let (c, _, q, r, _) = arc_of(&s, a);
    assert!((r - 8.0).abs() < 1e-9 && (q.distance(c) - 8.0).abs() < 1e-9);
    let mut s = sketch();
    let a = arc(&mut s, (0.0, 0.0), (5.0, 0.0), (0.0, 5.0));
    add(
        &mut s,
        Diameter {
            circle: Ref::curve(a),
            value: 3.0,
        },
    );
    solve(&mut s, &[]);
    assert!((arc_of(&s, a).3 - 1.5).abs() < 1e-9);

    // Coincidences: an end on the origin, a line end on an arc end, a
    // point element on the arc's curve, the centre on the H axis.
    let mut s = sketch();
    let a = arc(&mut s, (5.0, 1.0), (0.5, 0.5), (5.0, -4.0));
    let l = line(&mut s, (5.2, -4.3), (12.0, -6.0));
    let p = point(&mut s, (9.0, 1.5));
    for kind in [
        Coincident {
            a: Ref::start(a),
            b: Ref::ORIGIN,
        },
        Coincident {
            a: Ref::start(l),
            b: Ref::end(a),
        },
        Coincident {
            a: Ref::start(p),
            b: Ref::curve(a),
        },
        Coincident {
            a: Ref::center(a),
            b: Ref::H_AXIS,
        },
    ] {
        add(&mut s, kind);
    }
    assert_ne!(solve(&mut s, &[]).status, Status::Inconsistent);
    let (c, start, end, r, _) = arc_of(&s, a);
    assert!(start.abs_diff_eq(DVec2::ZERO, 1e-9));
    assert!(ends(&s, l).0.abs_diff_eq(end, 1e-9));
    assert!((point_of(&s, Ref::start(p)).distance(c) - r).abs() < 1e-9);
    assert!(c.y.abs() < 1e-9);

    // Tangency: line–arc on the side it was drawn, arc–arc outside,
    // circle–arc inside, measured on the geometry.
    let mut s = sketch();
    let l = line(&mut s, (-10.0, 0.0), (10.0, 0.5));
    let a = arc(&mut s, (0.0, 4.0), (3.0, 4.0), (-3.0, 4.0));
    let b = arc(&mut s, (9.0, 6.0), (11.0, 6.0), (9.0, 8.0));
    let k = circle(&mut s, (0.0, 4.0), 9.0);
    for kind in [
        Tangent {
            a: Ref::curve(l),
            b: Ref::curve(a),
            side: 0,
        },
        Tangent {
            a: Ref::curve(a),
            b: Ref::curve(b),
            side: 0,
        },
        Tangent {
            a: Ref::curve(k),
            b: Ref::curve(a),
            side: 0,
        },
    ] {
        add(&mut s, kind);
    }
    assert_ne!(solve(&mut s, &[]).status, Status::Inconsistent);
    let (ca, _, _, ra, _) = arc_of(&s, a);
    let (cb, _, _, rb, _) = arc_of(&s, b);
    let (ck, rk) = circ(&s, k);
    let (p, q) = ends(&s, l);
    assert!(
        (side_of(ca, p, q) - ra).abs() < 1e-9,
        "above the line, touching"
    );
    assert!(
        (ca.distance(cb) - (ra + rb)).abs() < 1e-9,
        "outside each other"
    );
    assert!(
        (ca.distance(ck) - (rk - ra)).abs() < 1e-9,
        "inside the circle"
    );

    // Concentric, equal radius, distance from the centre and from an end,
    // midpoint and symmetry of its points.
    let mut s = sketch();
    let a = arc(&mut s, (0.0, 0.0), (4.0, 0.0), (0.0, 4.0));
    let b = arc(&mut s, (1.0, 1.0), (7.0, 1.0), (1.0, 7.0));
    let k = circle(&mut s, (3.0, 3.0), 2.0);
    let l = line(&mut s, (-10.0, -3.0), (10.0, -2.0));
    let axis = line(&mut s, (-1.0, -20.0), (-1.5, 20.0));
    for kind in [
        Concentric {
            a: Ref::curve(a),
            b: Ref::curve(k),
        },
        Equal {
            a: Ref::curve(a),
            b: Ref::curve(b),
        },
        Distance {
            a: Ref::center(a),
            b: Ref::center(b),
            value: 12.0,
            side: 1,
        },
        Distance {
            a: Ref::end(b),
            b: Ref::curve(l),
            value: 6.0,
            side: 1,
        },
        Midpoint {
            point: Ref::center(b),
            line: Ref::curve(l),
        },
        Symmetric {
            a: Ref::start(a),
            b: Ref::end(a),
            axis: Ref::curve(axis),
            ccw: true,
        },
    ] {
        add(&mut s, kind);
    }
    assert_ne!(solve(&mut s, &[]).status, Status::Inconsistent);
    let (ca, sa, ea, ra, _) = arc_of(&s, a);
    let (cb, _, eb, rb, _) = arc_of(&s, b);
    let (ck, _) = circ(&s, k);
    let (p, q) = ends(&s, l);
    let (x0, x1) = ends(&s, axis);
    assert!(ca.abs_diff_eq(ck, 1e-9));
    assert!((ra - rb).abs() < 1e-9);
    assert!((ca.distance(cb) - 12.0).abs() < 1e-9);
    assert!((side_of(eb, p, q).abs() - 6.0).abs() < 1e-9);
    assert!(cb.abs_diff_eq((p + q) / 2.0, 1e-9));
    assert!((side_of(sa, x0, x1) + side_of(ea, x0, x1)).abs() < 1e-9);
    assert!((x1 - x0).dot(ea - sa).abs() < 1e-9);
    assert!(
        (measured(
            &s,
            Radius {
                circle: Ref::curve(b),
                value: 0.0
            }
        ) - rb)
            .abs()
            < 1e-12
    );
}

#[test]
fn a_fixed_arc_is_fully_defined_and_does_not_follow_a_drag() {
    let mut s = sketch();
    let a = arc(&mut s, (1.0, 1.0), (6.0, 1.0), (1.0, 6.0));
    add(
        &mut s,
        ConstraintKind::Fix {
            geom: Ref::curve(a),
            values: vec![],
        },
    );
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Iso, "{solved:?}");
    assert_eq!(solved.element(a), Some(ElementStatus::Iso));
    let before = s.clone();
    solve(
        &mut s,
        &[Drag {
            point: Ref::end(a),
            to: DVec2::new(-4.0, 3.0),
        }],
    );
    for (x, y) in s.elements.iter().zip(&before.elements) {
        let (SketchEntity::Arc { end: p, .. }, SketchEntity::Arc { end: q, .. }) =
            (x.curve.clone(), y.curve.clone())
        else {
            unreachable!()
        };
        assert!(p.abs_diff_eq(q, 1e-9));
    }
}

#[test]
fn dragging_an_arc_never_flips_it_to_its_complement() {
    let mut s = sketch();
    let a = arc(&mut s, (0.0, 0.0), (10.0, 0.0), (0.0, 10.0));
    add(
        &mut s,
        ConstraintKind::Fix {
            geom: Ref::start(a),
            values: vec![],
        },
    );
    add(
        &mut s,
        ConstraintKind::Fix {
            geom: Ref::center(a),
            values: vec![],
        },
    );
    // Drag the end round, clockwise, towards the start and past it.
    let mut last = arc_of(&s, a).4;
    for k in 0..40 {
        let t = FRAC_PI_2 - k as f64 * 0.05;
        let to = DVec2::new(10.0 * t.cos(), 10.0 * t.sin());
        solve(
            &mut s,
            &[Drag {
                point: Ref::end(a),
                to,
            }],
        );
        let sweep = arc_of(&s, a).4;
        assert!((sweep - last).abs() < PI, "step {k}: {last} -> {sweep}");
        assert!(sweep > 0.0 && sweep < PI, "step {k}: sweep {sweep}");
        last = sweep;
    }
    // The end stopped before the start: the arc did not become a full turn.
    assert!(last < 0.2, "{last}");
    // Dragging the centre across the chord: the arc grows continuously
    // (the ends stay where they are when fixed).
    let mut s = sketch();
    let a = arc(&mut s, (0.0, 2.0), (-5.0, 0.0), (5.0, 0.0));
    for end in [Ref::start(a), Ref::end(a)] {
        add(
            &mut s,
            ConstraintKind::Fix {
                geom: end,
                values: vec![],
            },
        );
    }
    let before = arc_of(&s, a).4;
    let mut last = before;
    for k in 1..=20 {
        let to = DVec2::new(0.0, 2.0 - 0.2 * k as f64);
        solve(
            &mut s,
            &[Drag {
                point: Ref::center(a),
                to,
            }],
        );
        let sweep = arc_of(&s, a).4;
        assert!(sweep >= last - 1e-9, "the arc grows");
        last = sweep;
    }
    assert!(before < PI && last > PI);
}

#[test]
fn an_arc_that_would_close_or_collapse_is_refused() {
    let mut s = sketch();
    let a = arc(&mut s, (0.0, 0.0), (5.0, 0.0), (0.0, 5.0));
    let k = add(
        &mut s,
        ConstraintKind::Coincident {
            a: Ref::start(a),
            b: Ref::end(a),
        },
    );
    let before = s.clone();
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Inconsistent);
    assert_eq!(s, before);
    assert_eq!(solved.conflicting, vec![k]);
    assert_eq!(solved.element(a), Some(ElementStatus::Inconsistent));
}

#[test]
fn redundant_and_conflicting_constraints_on_arcs_are_named() {
    let mut s = sketch();
    let a = arc(&mut s, (0.0, 0.0), (5.0, 0.0), (0.0, 5.0));
    let r = add(
        &mut s,
        ConstraintKind::Radius {
            circle: Ref::curve(a),
            value: 5.0,
        },
    );
    let d = add(
        &mut s,
        ConstraintKind::Distance {
            a: Ref::center(a),
            b: Ref::end(a),
            value: 5.0,
            side: 1,
        },
    );
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Over, "{solved:?}");
    // The distance, made after the radius, is the one that repeats it, not
    // every constraint of the dependency.
    assert_eq!(solved.redundant, vec![d], "{r:?}");
    assert!(solved.redundant.iter().all(|c| c.0 != OWN));
    assert_eq!(solved.element(a), Some(ElementStatus::Over));

    let mut s = sketch();
    let a = arc(&mut s, (0.0, 0.0), (5.0, 0.0), (0.0, 5.0));
    add(
        &mut s,
        ConstraintKind::Radius {
            circle: Ref::curve(a),
            value: 5.0,
        },
    );
    add(
        &mut s,
        ConstraintKind::Distance {
            a: Ref::center(a),
            b: Ref::start(a),
            value: 7.0,
            side: 1,
        },
    );
    let before = s.clone();
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Inconsistent);
    assert_eq!(s, before);
    assert_eq!(solved.conflicting.len(), 2, "{solved:?}");
    assert!(solved.conflicting.iter().all(|c| c.0 != OWN));
}

/// A slot (two lines, two arcs) closed by coincidences and tangencies.
pub(crate) fn slot_sketch() -> (Sketch, [ElementId; 4]) {
    use ConstraintKind::*;
    let mut s = sketch();
    let e = [
        line(&mut s, (0.3, -5.2), (19.0, -4.7)),
        arc(&mut s, (20.0, 0.0), (20.0, -5.0), (20.5, 5.0)),
        line(&mut s, (20.0, 5.0), (0.0, 5.5)),
        arc(&mut s, (0.0, 0.0), (0.2, 5.0), (0.0, -5.0)),
    ];
    for i in 0..4 {
        add(
            &mut s,
            Coincident {
                a: Ref::end(e[i]),
                b: Ref::start(e[(i + 1) % 4]),
            },
        );
        add(
            &mut s,
            Tangent {
                a: Ref::curve(e[i]),
                b: Ref::curve(e[(i + 1) % 4]),
                side: 0,
            },
        );
    }
    (s, e)
}

#[test]
fn slot_d_shape_and_rounded_rectangle_become_fully_defined() {
    use ConstraintKind::*;
    // Slot: a tapered slot has 6 freedoms; equal ends, horizontal, centre
    // on the origin, radius and length leave none.
    let (mut s, e) = slot_sketch();
    let solved = solve(&mut s, &[]);
    assert_eq!(
        (solved.status, solved.dof),
        (Status::Under, 6),
        "{solved:?}"
    );
    for kind in [
        Equal {
            a: Ref::curve(e[1]),
            b: Ref::curve(e[3]),
        },
        Horizontal {
            line: Ref::curve(e[0]),
        },
        Coincident {
            a: Ref::center(e[3]),
            b: Ref::ORIGIN,
        },
        Radius {
            circle: Ref::curve(e[1]),
            value: 6.0,
        },
        Length {
            line: Ref::curve(e[0]),
            value: 30.0,
        },
    ] {
        add(&mut s, kind);
    }
    let solved = solve(&mut s, &[]);
    assert_eq!((solved.status, solved.dof), (Status::Iso, 0), "{solved:?}");
    assert!(solved.elements.iter().all(|x| x.1 == ElementStatus::Iso));
    let (c, _, _, r, sweep) = arc_of(&s, e[1]);
    assert!(
        c.abs_diff_eq(DVec2::new(30.0, 0.0), 1e-9) && (r - 6.0).abs() < 1e-9,
        "{c} {r} {:?}",
        s.elements
    );
    assert!((sweep - PI).abs() < 1e-9, "half circles");
    assert!(ends(&s, e[0]).0.abs_diff_eq(DVec2::new(0.0, -6.0), 1e-9));

    // D: an arc closed by a vertical line.
    let mut s = sketch();
    let a = arc(&mut s, (0.0, 0.0), (7.0, -7.0), (7.0, 7.5));
    let l = line(&mut s, (7.2, 7.4), (7.0, -7.0));
    for kind in [
        Coincident {
            a: Ref::end(a),
            b: Ref::start(l),
        },
        Coincident {
            a: Ref::end(l),
            b: Ref::start(a),
        },
        Coincident {
            a: Ref::center(a),
            b: Ref::ORIGIN,
        },
        Vertical {
            line: Ref::curve(l),
        },
        Radius {
            circle: Ref::curve(a),
            value: 10.0,
        },
        Length {
            line: Ref::curve(l),
            value: 12.0,
        },
    ] {
        add(&mut s, kind);
    }
    let solved = solve(&mut s, &[]);
    assert_eq!((solved.status, solved.dof), (Status::Iso, 0), "{solved:?}");
    let (_, p, q, _, _) = arc_of(&s, a);
    assert!((p.distance(q) - 12.0).abs() < 1e-9 && (p.x - 8.0).abs() < 1e-9);

    // Rounded rectangle: four lines, four quarter arcs.
    let mut s = sketch();
    let (w, h, r) = (40.0, 20.0, 4.0);
    let e = [
        line(&mut s, (r, 0.0), (w - r, 0.3)),
        arc(&mut s, (w - r, r), (w - r, 0.0), (w, r)),
        line(&mut s, (w, r), (w + 0.2, h - r)),
        arc(&mut s, (w - r, h - r), (w, h - r), (w - r, h)),
        line(&mut s, (w - r, h), (r, h)),
        arc(&mut s, (r, h - r), (r, h), (0.0, h - r)),
        line(&mut s, (0.0, h - r), (0.0, r)),
        arc(&mut s, (r, r), (0.0, r), (r, 0.0)),
    ];
    for i in 0..8 {
        add(
            &mut s,
            Coincident {
                a: Ref::end(e[i]),
                b: Ref::start(e[(i + 1) % 8]),
            },
        );
        add(
            &mut s,
            Tangent {
                a: Ref::curve(e[i]),
                b: Ref::curve(e[(i + 1) % 8]),
                side: 0,
            },
        );
    }
    for (i, k) in [0, 2, 4, 6].into_iter().enumerate() {
        let line = Ref::curve(e[k]);
        add(
            &mut s,
            if i % 2 == 0 {
                Horizontal { line }
            } else {
                Vertical { line }
            },
        );
    }
    for k in [3, 5, 7] {
        add(
            &mut s,
            Equal {
                a: Ref::curve(e[1]),
                b: Ref::curve(e[k]),
            },
        );
    }
    for kind in [
        Radius {
            circle: Ref::curve(e[1]),
            value: 5.0,
        },
        Coincident {
            a: Ref::center(e[7]),
            b: Ref::ORIGIN,
        },
        Length {
            line: Ref::curve(e[0]),
            value: 30.0,
        },
        Length {
            line: Ref::curve(e[2]),
            value: 10.0,
        },
    ] {
        add(&mut s, kind);
    }
    let solved = solve(&mut s, &[]);
    assert_eq!((solved.status, solved.dof), (Status::Iso, 0), "{solved:?}");
    let (c, _, _, _, sweep) = arc_of(&s, e[3]);
    assert!(c.abs_diff_eq(DVec2::new(30.0, 10.0), 1e-9), "{c}");
    assert!((sweep - FRAC_PI_2).abs() < 1e-9);
}
