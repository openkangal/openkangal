// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch ellipses (docs/design/sketch-ellipse.md): the Ellipse tool, its
//! dimensions, constraints on ellipses, trimming them and padding profiles
//! that hold them.

use super::modify_tests::{
    assert_consistent, count, elements, ids, lock, pad, rectangle, sketch, sketcher, solved, v,
    volume,
};
use crate::command::FieldValue;
use crate::constrain::{on_current_branch, solve};
use crate::doc::FeatureId;
use crate::geom2;
use crate::sketch::{ConstraintKind, Ref, Sketch, SketchEntity, Support};
use glam::DVec2;
use kangal_kernel::profile::EllipseFrame;
use kangal_solve::Status;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn ellipses(s: &crate::session::Session) -> Vec<EllipseFrame> {
    elements(s)
        .iter()
        .filter_map(|e| e.curve.ellipse_frame())
        .collect()
}

fn semi_axes(s: &crate::session::Session) -> (usize, usize) {
    (
        count(s, |k| matches!(k, ConstraintKind::SemiMajor { .. })),
        count(s, |k| matches!(k, ConstraintKind::SemiMinor { .. })),
    )
}

/// A gasket: a 60 x 40 plate with two elliptic windows, one drawn with typed
/// semi-axes and angle, one by three clicks; padded, its volume is the
/// plate's less the two ellipses' (pi a b each).
#[test]
fn an_ellipse_by_clicks_with_typed_axes_is_dimensioned_and_pads() {
    let mut s = sketcher();
    rectangle(&mut s, 60.0, 40.0);
    let (_, plate_dof) = solved(&s);

    assert!(s.run("ellipse"));
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate the center of the ellipse"
    );
    s.point(v(15.0, 20.0), 0.0);
    assert_eq!(
        s.prompt(),
        "Select a point or click to define the major semi-axis"
    );
    lock(&mut s, "lf_major", FieldValue::Length(8.0));
    lock(&mut s, "lf_angle", FieldValue::Angle(FRAC_PI_2));
    assert_eq!(
        s.prompt(),
        "Select a point or click to define the minor semi-axis"
    );
    s.hover(v(20.0, 20.0), 0.0);
    assert!(matches!(s.rubber()[..], [SketchEntity::Ellipse { .. }]));
    lock(&mut s, "lf_minor", FieldValue::Length(5.0));
    assert_eq!(s.active_id(), None);
    assert_eq!(semi_axes(&s), (1, 1));

    // By clicks: the third point lies on the ellipse.
    assert!(s.run("ellipse"));
    s.point(v(45.0, 20.0), 0.0);
    s.point(v(53.0, 20.0), 0.0);
    s.point(v(45.0 + 4.0, 20.0 + 5.0 * (1.0f64 - 0.25).sqrt()), 0.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(semi_axes(&s), (1, 1), "clicks make no dimensions");

    let e = ellipses(&s);
    assert_eq!(e.len(), 2);
    assert!(e[0].center.distance(v(15.0, 20.0)) < 1e-9);
    assert!((e[0].a - 8.0).abs() < 1e-9 && (e[0].b - 5.0).abs() < 1e-9);
    assert!(
        e[0].u.distance(DVec2::Y) < 1e-9,
        "major axis along the typed angle"
    );
    assert!((e[1].a - 8.0).abs() < 1e-9 && (e[1].b - 5.0).abs() < 1e-9);

    // Each ellipse has five degrees of freedom; the typed one's semi-axes
    // and the typed angle of its major axis take three.
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Angle { value, .. } if (*value - FRAC_PI_2).abs() < 1e-9)
        ),
        1
    );
    let (status, dof) = solved(&s);
    assert_ne!(status, Status::Inconsistent);
    assert_eq!(dof, plate_dof + 2 + 5);
    assert_consistent(&s);
    assert_eq!(
        crate::commands::summarize(sketch(&s)).closed_profiles,
        3,
        "the plate and two windows"
    );

    let id = pad(&mut s, 5.0);
    let want = (60.0 * 40.0 - 2.0 * PI * 8.0 * 5.0) * 5.0;
    let got = volume(&s, id);
    assert!(
        (got - want).abs() < 2e-3 * want,
        "volume {got}, expected {want}"
    );
}

/// The dimension of a semi-axis drives it, and a point on the ellipse,
/// the centre and the major axis's direction can be held.
#[test]
fn semi_axis_dimensions_drive_the_ellipse_and_its_centre_and_axis_can_be_held() {
    let mut sk = Sketch::new(Support::Plane(FeatureId(1)));
    let e = sk.add(SketchEntity::Ellipse {
        center: v(1.0, 2.0),
        major: v(10.0, 1.0),
        minor: 4.0,
        arc: None,
    });
    let c = Ref::curve(e);
    sk.constrain(ConstraintKind::Coincident {
        a: Ref::center(e),
        b: Ref::ORIGIN,
    });
    sk.constrain(ConstraintKind::Horizontal { line: c });
    sk.constrain(ConstraintKind::SemiMajor {
        ellipse: c,
        value: 12.0,
    });
    sk.constrain(ConstraintKind::SemiMinor {
        ellipse: c,
        value: 3.0,
    });
    let solved = solve(&mut sk, &[]);
    assert_eq!(solved.status, Status::Iso, "{solved:?}");
    let f = sk.element(e).unwrap().curve.ellipse_frame().unwrap();
    assert!(f.center.length() < 1e-9);
    assert!(f.u.y.abs() < 1e-9);
    assert!((f.a - 12.0).abs() < 1e-9 && (f.b - 3.0).abs() < 1e-9);
}

/// A line tangent to an ellipse (a cam profile's flat on its lobe): the
/// line touches the ellipse wherever the semi-axes go.
#[test]
fn a_line_stays_tangent_to_an_ellipse_when_its_axes_change() {
    let mut sk = Sketch::new(Support::Plane(FeatureId(1)));
    let e = sk.add(SketchEntity::Ellipse {
        center: v(0.0, 0.0),
        major: DVec2::from_angle(0.3) * 10.0,
        minor: 5.0,
        arc: None,
    });
    let l = sk.add(SketchEntity::Line {
        a: v(-20.0, 9.0),
        b: v(20.0, 10.0),
    });
    let kind = on_current_branch(
        &sk,
        ConstraintKind::Tangent {
            a: Ref::curve(l),
            b: Ref::curve(e),
            side: 1,
        },
    );
    sk.constrain(kind);
    let touches = |sk: &Sketch| {
        let f = sk.element(e).unwrap().curve.ellipse_frame().unwrap();
        let SketchEntity::Line { a, b } = sk.element(l).unwrap().curve else {
            panic!()
        };
        // The support distance of the ellipse along the line's normal
        // equals the centre's distance from the line.
        let n = (b - a).normalize().perp();
        let support = (f.a * f.a * n.dot(f.u).powi(2) + f.b * f.b * n.dot(f.v()).powi(2)).sqrt();
        ((f.center - a).dot(n).abs() - support).abs()
    };
    let solved = solve(&mut sk, &[]);
    assert_ne!(solved.status, Status::Inconsistent);
    assert!(touches(&sk) < 1e-7, "{}", touches(&sk));
    for value in [7.0, 3.0] {
        sk.constrain(ConstraintKind::SemiMinor {
            ellipse: Ref::curve(e),
            value,
        });
        let solved = solve(&mut sk, &[]);
        assert!(solved.conflicting.is_empty(), "{solved:?}");
        assert!(touches(&sk) < 1e-7, "{}", touches(&sk));
        let id = sk.constraints.last().unwrap().id;
        sk.unconstrain(id);
    }
}

/// A line across an ellipse cuts it into two elliptic arcs that cover it,
/// and the pieces keep the ellipse.
#[test]
fn a_line_cuts_an_ellipse_into_elliptic_arcs() {
    let ellipse = SketchEntity::Ellipse {
        center: v(0.0, 0.0),
        major: DVec2::from_angle(0.4) * 10.0,
        minor: 4.0,
        arc: None,
    };
    let line = SketchEntity::Line {
        a: v(-20.0, 1.0),
        b: v(20.0, 2.0),
    };
    let hits = geom2::intersections(&ellipse, &line);
    assert_eq!(hits.len(), 2, "{hits:?}");
    let f = ellipse.ellipse_frame().unwrap();
    for p in &hits {
        assert!((f.level(*p) - 1.0).abs() < 1e-9);
    }
    let pieces = geom2::split(&ellipse, &hits);
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    let total: f64 = pieces.iter().map(geom2::param_span).sum();
    assert!((total - TAU).abs() < 1e-9, "{total}");
    for piece in &pieces {
        let SketchEntity::Ellipse { arc: Some(_), .. } = piece else {
            panic!("{piece:?}")
        };
        let g = piece.ellipse_frame().unwrap();
        assert!(g.center.distance(f.center) < 1e-12 && (g.a - f.a).abs() < 1e-12);
    }
}

/// A slot outline: an elliptic arc closed by a line through its ends pads to
/// the elliptic segment's area.
#[test]
fn an_elliptic_arc_closed_by_a_line_pads() {
    let mut s = sketcher();
    let id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    // The upper half of an ellipse with semi-axes 10 and 4, closed by its
    // major axis.
    let arc = sk.add(SketchEntity::Ellipse {
        center: v(0.0, 0.0),
        major: v(10.0, 0.0),
        minor: 4.0,
        arc: Some([v(10.0, 0.0), v(-10.0, 0.0)]),
    });
    let line = sk.add(SketchEntity::Line {
        a: v(-10.0, 0.0),
        b: v(10.0, 0.0),
    });
    sk.constrain(ConstraintKind::Coincident {
        a: Ref::end(arc),
        b: Ref::start(line),
    });
    sk.constrain(ConstraintKind::Coincident {
        a: Ref::end(line),
        b: Ref::start(arc),
    });
    assert_eq!(ids(&s).len(), 2);
    let id = pad(&mut s, 3.0);
    let want = PI * 10.0 * 4.0 / 2.0 * 3.0;
    let got = volume(&s, id);
    assert!(
        (got - want).abs() < 2e-3 * want,
        "volume {got}, expected {want}"
    );
}

/// Close and Complement: on arcs selected first, or on the arc clicked;
/// nothing selected and a click on a line do nothing.
#[test]
fn close_and_complement_act_on_the_selection_or_the_clicked_arc() {
    let mut s = sketcher();
    let id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let arc = sk.add(SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(10.0, 0.0),
        end: v(0.0, 10.0),
    });
    let elliptic = sk.add(SketchEntity::Ellipse {
        center: v(40.0, 0.0),
        major: v(8.0, 0.0),
        minor: 4.0,
        arc: Some([v(48.0, 0.0), v(40.0, 4.0)]),
    });
    let line = sk.add(SketchEntity::Line {
        a: v(0.0, -20.0),
        b: v(30.0, -20.0),
    });
    // Nothing selected: the tool waits; a click on the line does nothing.
    assert!(s.run("complement"));
    assert_eq!(s.active_id(), Some("complement"));
    s.point(v(15.0, -20.0), 0.0);
    assert_eq!(s.active_id(), Some("complement"));
    // A click on the arc complements it.
    let on_arc = v(10.0, 0.0).rotate(DVec2::from_angle(PI / 4.0));
    s.point(on_arc, 0.0);
    assert_eq!(s.active_id(), None);
    match sketch(&s).element(arc).unwrap().curve {
        SketchEntity::Arc { start, end, .. } => {
            assert!(start.distance(v(0.0, 10.0)) < 1e-9 && end.distance(v(10.0, 0.0)) < 1e-9)
        }
        ref other => panic!("{other:?}"),
    }
    // Both arcs selected, then Close.
    s.click_element(arc, false);
    s.click_element(elliptic, true);
    assert!(s.run("close_arc"));
    assert_eq!(s.active_id(), None);
    assert!(matches!(
        sketch(&s).element(arc).unwrap().curve,
        SketchEntity::Circle { radius, .. } if (radius - 10.0).abs() < 1e-9
    ));
    assert!(matches!(
        sketch(&s).element(elliptic).unwrap().curve,
        SketchEntity::Ellipse { arc: None, .. }
    ));
    assert!(matches!(
        sketch(&s).element(line).unwrap().curve,
        SketchEntity::Line { .. }
    ));
    // One undo step each.
    s.run("undo");
    assert!(matches!(
        sketch(&s).element(arc).unwrap().curve,
        SketchEntity::Arc { .. }
    ));
}

/// Parallelogram: three clicks, the fourth corner closing it, the opposite
/// sides parallel; a typed length dimensions the first side; it pads to base
/// times height.
#[test]
fn a_parallelogram_is_closed_with_parallel_sides_and_pads() {
    let mut s = sketcher();
    assert!(s.run("parallelogram"));
    s.point(v(0.0, 0.0), 0.0);
    lock(&mut s, "lf_length", FieldValue::Length(30.0));
    lock(&mut s, "lf_angle", FieldValue::Angle(0.0));
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate the third corner"
    );
    // On the line of the first side: no parallelogram, the click is ignored.
    s.point(v(50.0, 0.0), 0.0);
    assert_eq!(s.active_id(), Some("parallelogram"));
    s.point(v(40.0, 12.0), 0.0);
    assert_eq!(s.active_id(), None);
    let lines: Vec<(DVec2, DVec2)> = elements(&s)
        .iter()
        .filter_map(|e| match e.curve {
            SketchEntity::Line { a, b } => Some((a, b)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 4);
    assert!(
        lines[3].0.distance(v(10.0, 12.0)) < 1e-9,
        "the fourth corner"
    );
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Parallel { .. })),
        2
    );
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Length { value, .. } if (*value - 30.0).abs() < 1e-9)
        ),
        1
    );
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Angle { .. })), 1);
    let (status, _) = solved(&s);
    assert_ne!(status, Status::Inconsistent);
    assert!(s.sketch_solved.as_ref().unwrap().redundant.is_empty());
    assert_consistent(&s);
    let id = pad(&mut s, 2.0);
    let want = 30.0 * 12.0 * 2.0;
    assert!((volume(&s, id) - want).abs() < 1e-6 * want);
}

/// Circle Using Coordinates: the centre at typed H, V from the origin, a typed
/// radius; dimensioned so the solve keeps it there.
#[test]
fn circle_using_coordinates_makes_a_dimensioned_circle() {
    let mut s = sketcher();
    assert!(s.run("circle_coordinates"));
    assert!(s.dialog().is_some());
    s.set_field("pc_h", FieldValue::Length(20.0));
    s.set_field("pc_v", FieldValue::Length(-5.0));
    s.set_field("cc_radius", FieldValue::Length(7.5));
    // Zero is no radius: the field keeps 7.5.
    s.set_field("cc_radius", FieldValue::Length(0.0));
    assert_eq!(s.rubber().len(), 2);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    let circles: Vec<(DVec2, f64)> = elements(&s)
        .iter()
        .filter_map(|e| match e.curve {
            SketchEntity::Circle { center, radius } => Some((center, radius)),
            _ => None,
        })
        .collect();
    assert_eq!(circles.len(), 1);
    assert!(circles[0].0.distance(v(20.0, -5.0)) < 1e-9);
    assert!((circles[0].1 - 7.5).abs() < 1e-9);
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Radius { .. })), 1);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Distance { .. })),
        2
    );
    let (status, dof) = solved(&s);
    assert_eq!((status, dof), (Status::Iso, 0));
    assert!(s.run("undo"));
    assert!(elements(&s).is_empty());
}

/// Tri-Tangent Circle: three clicks on a triangle give its incircle, held by
/// three tangencies; the triangle does not move; a click on empty space does
/// nothing.
#[test]
fn a_tri_tangent_circle_touches_three_elements_that_stay() {
    let mut s = sketcher();
    let id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    sk.add(SketchEntity::Line {
        a: v(0.0, 0.0),
        b: v(40.0, 0.0),
    });
    sk.add(SketchEntity::Line {
        a: v(40.0, 0.0),
        b: v(0.0, 30.0),
    });
    sk.add(SketchEntity::Line {
        a: v(0.0, 30.0),
        b: v(0.0, 0.0),
    });
    assert!(s.run("circle_tritangent"));
    assert_eq!(s.prompt(), "Click the first element the circle touches");
    s.point(v(100.0, 100.0), 0.0);
    assert_eq!(s.prompt(), "Click the first element the circle touches");
    s.point(v(10.0, 0.0), 0.0);
    s.point(v(0.0, 10.0), 0.0);
    s.point(v(16.0, 18.0), 0.0);
    assert_eq!(s.active_id(), None);
    let circles: Vec<(DVec2, f64)> = elements(&s)
        .iter()
        .filter_map(|e| match e.curve {
            SketchEntity::Circle { center, radius } => Some((center, radius)),
            _ => None,
        })
        .collect();
    assert_eq!(circles.len(), 1);
    assert!(circles[0].0.distance(v(10.0, 10.0)) < 1e-6);
    assert!((circles[0].1 - 10.0).abs() < 1e-6);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        3
    );
    let (status, _) = solved(&s);
    assert_ne!(status, Status::Inconsistent);
    assert!(matches!(
        elements(&s)[1].curve,
        SketchEntity::Line { b, .. } if b.distance(v(0.0, 30.0)) < 1e-9
    ));
    assert!(s.run("undo"));
    assert_eq!(elements(&s).len(), 3);
}

/// Auto Constraint: the selection fills the box at once; OK ties the joints of
/// a free outline and holds its level sides, in one undo step; an empty box
/// does nothing.
#[test]
fn auto_constraint_ties_a_selected_outline_in_one_undo_step() {
    let mut s = sketcher();
    let id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let corners = [v(0.0, 0.0), v(30.0, 0.0), v(30.0, 20.0), v(0.0, 20.0)];
    let mut lines = Vec::new();
    for i in 0..4 {
        lines.push(sk.add(SketchEntity::Line {
            a: corners[i],
            b: corners[(i + 1) % 4],
        }));
    }
    // An empty box: OK does nothing, no error.
    assert!(s.run("auto_constraint"));
    assert!(s.dialog().is_some());
    s.ok();
    assert_eq!(s.error, None);
    assert!(sketch(&s).constraints.is_empty());
    for (i, l) in lines.iter().enumerate() {
        s.click_element(*l, i > 0);
    }
    assert!(s.run("auto_constraint"));
    s.ok();
    assert_eq!(s.active_id(), None);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Coincident { .. })),
        4
    );
    assert_eq!(
        count(&s, |k| matches!(
            k,
            ConstraintKind::Horizontal { .. } | ConstraintKind::Vertical { .. }
        )),
        4
    );
    let (status, dof) = solved(&s);
    assert_eq!(status, Status::Under);
    assert_eq!(dof, 4, "position and size remain free");
    assert!(s.run("undo"));
    assert!(sketch(&s).constraints.is_empty());
}

/// Bi-Tangent Line and Line Normal To Curve on a cam: a hub and a nose circle
/// joined by the two outer tangents, and a normal from a point onto the hub.
/// Nothing drawn before moves.
#[test]
fn a_cam_profile_of_bi_tangent_lines_and_normals() {
    let mut s = sketcher();
    let id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let hub = sk.add(SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 20.0,
    });
    sk.add(SketchEntity::Circle {
        center: v(60.0, 0.0),
        radius: 10.0,
    });
    for side in [1.0, -1.0] {
        assert!(s.run("line_bitangent"));
        assert_eq!(
            s.prompt(),
            "Click the first circle, arc or ellipse the line touches"
        );
        s.point(v(0.0, 20.0 * side), 0.0);
        s.point(v(60.0, 10.0 * side), 0.0);
        assert_eq!(s.active_id(), None);
    }
    let lines: Vec<(DVec2, DVec2)> = elements(&s)
        .iter()
        .filter_map(|e| match e.curve {
            SketchEntity::Line { a, b } => Some((a, b)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 2);
    for (a, b) in &lines {
        assert!((a.length() - 20.0).abs() < 1e-6);
        assert!((b.distance(v(60.0, 0.0)) - 10.0).abs() < 1e-6);
        // Tangent: the radius at each end is square to the line.
        assert!(a.dot(*b - *a).abs() < 1e-6 * a.distance(*b) * 20.0);
    }
    assert!(lines[0].0.y > 0.0 && lines[1].0.y < 0.0);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        4
    );
    // A normal from (30, 40) onto the hub runs towards its centre.
    assert!(s.run("line_normal"));
    s.point(v(30.0, 40.0), 0.0);
    assert_eq!(
        s.prompt(),
        "Click the line, circle or arc the line is normal to"
    );
    s.point(v(12.0, 16.0), 0.0);
    assert_eq!(s.active_id(), None);
    let normal = elements(&s).last().unwrap().curve.clone();
    let SketchEntity::Line { a, b } = normal else {
        panic!("{normal:?}")
    };
    assert!(a.distance(v(30.0, 40.0)) < 1e-6 && b.distance(v(12.0, 16.0)) < 1e-6);
    let (status, _) = solved(&s);
    assert_ne!(status, Status::Inconsistent);
    assert!(s.sketch_solved.as_ref().unwrap().redundant.is_empty());
    assert!(matches!(
        sketch(&s).element(hub).unwrap().curve,
        SketchEntity::Circle { center, radius } if center.length() < 1e-9 && (radius - 20.0).abs() < 1e-9
    ));
}
