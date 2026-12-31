// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every constraint kind, measuring and dragging.

use super::*;

#[test]
fn degeneracy_is_judged_by_an_absolute_tolerance() {
    assert!(is_degenerate(&line_curve((0.0, 0.0), (0.0, 0.0))));
    assert!(is_degenerate(&line_curve(
        (0.0, 0.0),
        (DEGENERATE_TOL, 0.0)
    )));
    assert!(!is_degenerate(&line_curve((0.0, 0.0), (1e-5, 0.0))));
    assert!(is_degenerate(&SketchEntity::Circle {
        center: DVec2::ZERO,
        radius: f64::NAN
    }));
    assert!(!is_degenerate(&SketchEntity::Circle {
        center: DVec2::ZERO,
        radius: 1e-3
    }));
}

#[test]
fn every_constraint_kind_is_satisfied_after_solving() {
    use ConstraintKind::*;
    type Build = Box<dyn Fn(&mut Sketch) -> Vec<ConstraintKind>>;
    let cases: Vec<Build> = vec![
        Box::new(|s| {
            let l = line(s, (1.0, 1.0), (9.0, 3.0));
            vec![Coincident {
                a: Ref::start(l),
                b: Ref::ORIGIN,
            }]
        }),
        Box::new(|s| {
            let l = line(s, (0.0, 0.0), (9.0, 3.0));
            let c = circle(s, (5.0, 8.0), 2.0);
            vec![Coincident {
                a: Ref::end(l),
                b: Ref::curve(c),
            }]
        }),
        Box::new(|s| {
            let l = line(s, (0.0, 0.0), (9.0, 3.0));
            let m = line(s, (2.0, 5.0), (3.0, 9.0));
            vec![Coincident {
                a: Ref::start(m),
                b: Ref::curve(l),
            }]
        }),
        Box::new(|s| {
            let l = line(s, (0.0, 0.0), (9.0, 3.0));
            let m = line(s, (2.0, 5.0), (3.0, 9.0));
            vec![Perpendicular {
                a: Ref::curve(l),
                b: Ref::curve(m),
                ccw: true,
            }]
        }),
        Box::new(|s| {
            let l = line(s, (0.0, 0.0), (9.0, 3.0));
            let c = circle(s, (4.0, 6.0), 2.0);
            vec![Tangent {
                a: Ref::curve(l),
                b: Ref::curve(c),
                side: 1,
            }]
        }),
        Box::new(|s| {
            let c = circle(s, (0.0, 0.0), 3.0);
            let d = circle(s, (8.0, 1.0), 2.0);
            vec![Tangent {
                a: Ref::curve(c),
                b: Ref::curve(d),
                side: 1,
            }]
        }),
        Box::new(|s| {
            let c = circle(s, (0.0, 0.0), 3.0);
            let d = circle(s, (1.0, 1.0), 9.0);
            vec![Concentric {
                a: Ref::curve(c),
                b: Ref::curve(d),
            }]
        }),
        Box::new(|s| {
            let l = line(s, (0.0, 0.0), (9.0, 3.0));
            let m = line(s, (2.0, 5.0), (3.0, 9.0));
            vec![Equal {
                a: Ref::curve(l),
                b: Ref::curve(m),
            }]
        }),
        Box::new(|s| {
            let c = circle(s, (0.0, 0.0), 3.0);
            let d = circle(s, (10.0, 1.0), 9.0);
            vec![Equal {
                a: Ref::curve(c),
                b: Ref::curve(d),
            }]
        }),
        Box::new(|s| {
            let l = line(s, (0.0, 0.0), (9.0, 3.0));
            let c = circle(s, (1.0, 7.0), 1.0);
            vec![Midpoint {
                point: Ref::center(c),
                line: Ref::curve(l),
            }]
        }),
        Box::new(|s| {
            let l = line(s, (0.0, 0.0), (9.0, 3.0));
            let m = line(s, (-4.0, 5.0), (3.0, 9.0));
            vec![Symmetric {
                a: Ref::start(m),
                b: Ref::end(m),
                axis: Ref::curve(l),
                ccw: true,
            }]
        }),
        Box::new(|s| {
            let l = line(s, (1.0, 1.0), (9.0, 3.0));
            vec![
                Fix {
                    geom: Ref::start(l),
                    values: vec![],
                },
                Length {
                    line: Ref::curve(l),
                    value: 4.0,
                },
            ]
        }),
        Box::new(|s| {
            let l = line(s, (1.0, 1.0), (9.0, 3.0));
            let c = circle(s, (3.0, 7.0), 1.0);
            vec![Distance {
                a: Ref::center(c),
                b: Ref::curve(l),
                value: 2.5,
                side: 1,
            }]
        }),
        Box::new(|s| {
            let l = line(s, (1.0, 1.0), (9.0, 3.0));
            let m = line(s, (2.0, 5.0), (3.0, 9.0));
            vec![Angle {
                a: Ref::curve(l),
                b: Ref::curve(m),
                value: 0.6,
            }]
        }),
        Box::new(|s| {
            let c = circle(s, (3.0, 7.0), 1.0);
            vec![Diameter {
                circle: Ref::curve(c),
                value: 9.0,
            }]
        }),
        Box::new(|s| {
            let l = line(s, (1.0, 1.0), (9.0, 3.5));
            vec![Horizontal {
                line: Ref::curve(l),
            }]
        }),
        Box::new(|s| {
            let l = line(s, (1.0, 1.0), (1.5, 3.5));
            vec![Coincident {
                a: Ref::start(l),
                b: Ref::V_AXIS,
            }]
        }),
    ];
    for (i, build) in cases.iter().enumerate() {
        let mut s = sketch();
        for kind in build(&mut s) {
            add(&mut s, kind);
        }
        let solved = solve(&mut s, &[]);
        assert!(
            matches!(solved.status, Status::Iso | Status::Under),
            "case {i}: {solved:?}"
        );
        // Re-solving finds nothing to do: every equation holds.
        let snapshot = s.clone();
        let again = solve(&mut s, &[]);
        assert_eq!(s, snapshot, "case {i} moved again");
        assert_eq!(again.status, solved.status);
    }
}

#[test]
fn tangent_and_symmetric_land_where_they_should() {
    let mut s = sketch();
    let l = line(&mut s, (0.0, 0.0), (10.0, 0.0));
    let c = circle(&mut s, (5.0, 3.0), 2.0);
    add(
        &mut s,
        ConstraintKind::Tangent {
            a: Ref::curve(l),
            b: Ref::curve(c),
            side: 0,
        },
    );
    solve(&mut s, &[]);
    let (centre, r) = circ(&s, c);
    let (a, b) = ends(&s, l);
    assert!(
        (side_of(centre, a, b) - r).abs() < 1e-9,
        "circle stays above, touching"
    );

    let mut s = sketch();
    let axis = line(&mut s, (0.0, 0.0), (0.0, 10.0));
    let m = line(&mut s, (-3.0, 4.0), (5.0, 6.0));
    add(
        &mut s,
        ConstraintKind::Symmetric {
            a: Ref::start(m),
            b: Ref::end(m),
            axis: Ref::curve(axis),
            ccw: false,
        },
    );
    solve(&mut s, &[]);
    let (p, q) = ends(&s, m);
    let (a0, a1) = ends(&s, axis);
    let (dp, dq) = (side_of(p, a0, a1), side_of(q, a0, a1));
    assert!((dp + dq).abs() < 1e-9 && dp.abs() > 1.0, "mirror images");
    assert!(
        (a1 - a0).dot(q - p).abs() < 1e-9,
        "segment perpendicular to the axis"
    );
}

#[test]
fn measuring_gives_the_value_a_new_dimension_should_have() {
    let mut s = sketch();
    let l = line(&mut s, (0.0, 0.0), (3.0, 4.0));
    let c = circle(&mut s, (10.0, 0.0), 2.5);
    assert_eq!(
        measure(
            &s,
            &ConstraintKind::Length {
                line: Ref::curve(l),
                value: 0.0
            }
        ),
        Some(5.0)
    );
    assert_eq!(
        measure(
            &s,
            &ConstraintKind::Diameter {
                circle: Ref::curve(c),
                value: 0.0
            }
        ),
        Some(5.0)
    );
    // A dimension at its measured value moves nothing.
    let before = s.clone();
    add(
        &mut s,
        ConstraintKind::Length {
            line: Ref::curve(l),
            value: 5.0,
        },
    );
    solve(&mut s, &[]);
    assert_eq!(s.elements, before.elements);
}

#[test]
fn dragging_moves_free_geometry_only() {
    let (mut s, l) = rectangle();
    let solved = solve(&mut s, &[]);
    assert_eq!(solved.status, Status::Under);
    // Drag the top right corner: width and height follow, the rectangle
    // stays a rectangle.
    solve(
        &mut s,
        &[Drag {
            point: Ref::end(l[1]),
            to: DVec2::new(60.0, 30.0),
        }],
    );
    let (a, b) = ends(&s, l[1]);
    assert!(b.abs_diff_eq(DVec2::new(60.0, 30.0), 1e-6), "{b}");
    assert!((a.x - b.x).abs() < 1e-9, "still vertical");
    let after = solve(&mut s, &[]);
    assert_eq!(after.status, Status::Under);
}

#[test]
fn deleting_an_element_deletes_its_constraints() {
    let (mut s, l) = rectangle();
    assert_eq!(s.constraints_of(l[1]).len(), 3);
    s.remove(l[1]);
    assert!(s
        .constraints
        .iter()
        .all(|c| !c.kind.refs().iter().any(|r| r.element() == Some(l[1]))));
    assert_eq!(s.constraints.len(), 8 - 3);
}
