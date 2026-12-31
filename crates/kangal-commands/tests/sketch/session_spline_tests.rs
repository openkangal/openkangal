// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Sketcher's Spline tool driven like a user: clicks, double-click,
//! closing on the first point, constraints on its points, Pad and Pocket of
//! profiles with splines, save and open (docs/design/spline.md).

use crate::command::FieldValue;
use crate::doc::{Document, FeatureId};
use crate::session::Session;
use crate::sketch::{ConstraintKind, Geom, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn sketcher(s: &mut Session) {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
}

fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn click(s: &mut Session, pts: &[(f64, f64)]) {
    for &(x, y) in pts {
        s.point(v(x, y), 0.0);
    }
}

/// The points and closedness of the only spline of the sketch.
fn spline(sk: &Sketch) -> (Vec<DVec2>, bool) {
    let mut found = sk.elements.iter().filter_map(|e| match &e.curve {
        SketchEntity::Spline { points, closed, .. } => Some((points.clone(), *closed)),
        _ => None,
    });
    let one = found.next().expect("a spline");
    assert!(found.next().is_none(), "one spline");
    one
}

fn exact_volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let body = s.cx.doc.main_body().unwrap();
    let shape =
        s.cx.build
            .shapes
            .iter()
            .find(|sh| sh.feature == body)
            .unwrap();
    assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    crate::measure::solid_properties(&shape.solid)
        .unwrap()
        .volume
}

/// The exact area inside a closed spline through `points`.
fn spline_area(points: &[DVec2]) -> f64 {
    let curves = [SketchEntity::Spline {
        points: points.to_vec(),
        closed: true,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    }];
    kangal_kernel::profile::find_loops(&curves, 1e-6)[0]
        .exact_area()
        .abs()
}

fn extrude(s: &mut Session, command: &str, first: f64, second: f64) {
    assert!(s.run(command));
    s.set_field("f_length", FieldValue::Length(first));
    s.set_field("f_length2", FieldValue::Length(second));
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
}

const BLOB: [(f64, f64); 5] = [
    (8.0, 6.0),
    (22.0, 3.0),
    (33.0, 9.0),
    (27.0, 16.0),
    (12.0, 15.0),
];

#[test]
fn a_closed_spline_by_clicks_pads_to_the_exact_volume() {
    let mut s = Session::new();
    sketcher(&mut s);
    assert!(s.run("spline"));
    click(&mut s, &BLOB);
    assert!(s.active.is_some(), "still drawing");
    // Clicking the first point again closes the spline and ends the tool.
    click(&mut s, &[BLOB[0]]);
    assert!(s.active.is_none());
    let (points, closed) = spline(sketch(&s));
    assert!(closed);
    assert_eq!(points.len(), 5);
    // One undo step takes the whole spline back.
    assert!(s.run("undo"));
    assert!(sketch(&s).elements.is_empty());
    assert!(s.run("redo"));
    assert_eq!(spline(sketch(&s)).0.len(), 5);

    s.run("exit_sketch");
    extrude(&mut s, "pad", 7.0, 0.0);
    let pts: Vec<DVec2> = BLOB.iter().map(|&(x, y)| v(x, y)).collect();
    let want = 7.0 * spline_area(&pts);
    let got = exact_volume(&s);
    assert!((got - want).abs() < 1e-7 * want, "{got} vs {want}");

    // Saved and opened again, the part is the same.
    let text = s.cx.doc.to_json();
    assert!(text.contains("\"Spline\""));
    let doc = Document::from_json(&text).unwrap();
    assert_eq!(doc.state, s.cx.doc.state);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!((exact_volume(&t) - want).abs() < 1e-7 * want);
}

#[test]
fn a_spline_pocket_goes_through_a_block() {
    let mut s = Session::new();
    sketcher(&mut s);
    assert!(s.run("rectangle"));
    click(&mut s, &[(0.0, 0.0), (40.0, 20.0)]);
    s.run("exit_sketch");
    extrude(&mut s, "pad", 10.0, 0.0);
    let block = exact_volume(&s);
    assert!((block - 8000.0).abs() < 1e-6);
    sketcher(&mut s);
    assert!(s.run("spline"));
    click(&mut s, &BLOB);
    click(&mut s, &[BLOB[0]]);
    s.run("exit_sketch");
    extrude(&mut s, "pocket", 30.0, 30.0);
    let pts: Vec<DVec2> = BLOB.iter().map(|&(x, y)| v(x, y)).collect();
    let want = 8000.0 - 10.0 * spline_area(&pts);
    let got = exact_volume(&s);
    assert!((got - want).abs() < 1e-7 * want, "{got} vs {want}");
}

#[test]
fn an_open_spline_ends_on_double_click_and_its_points_take_constraints() {
    let mut s = Session::new();
    sketcher(&mut s);
    // A level line, then a spline from its end.
    assert!(s.run("line"));
    click(&mut s, &[(-10.0, 5.0), (0.0, 5.0)]);
    assert!(s.run("spline"));
    click(&mut s, &[(0.0, 5.0), (10.0, 11.0), (20.0, 7.0)]);
    // The double-click's first click lands on the last point.
    click(&mut s, &[(20.0, 7.0)]);
    s.double_click();
    assert!(s.active.is_none());
    let sk = sketch(&s);
    let (points, closed) = spline(sk);
    assert!(!closed);
    assert_eq!(points, vec![v(0.0, 5.0), v(10.0, 11.0), v(20.0, 7.0)]);
    let id = sk
        .elements
        .iter()
        .find(|e| matches!(e.curve, SketchEntity::Spline { .. }))
        .unwrap()
        .id;
    let line = sk.elements[0].id;
    // The first point snapped to the line's end.
    assert!(sk.constraints.iter().any(|c| matches!(
        c.kind,
        ConstraintKind::Coincident { a, b } if a == Ref::start(id) && b == Ref::end(line)
    )));

    // A distance on the middle point moves it, and the curve with it.
    let middle = Ref {
        geom: Geom::Element(id),
        part: Part::Through(1),
    };
    let sid = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(sid).unwrap();
    sk.constrain(ConstraintKind::DirectedDistance {
        a: middle,
        b: Ref::ORIGIN,
        value: 12.0,
        side: 1,
        dir: crate::sketch::Measure::Vertical,
    });
    let solved = crate::constrain::solve(sk, &[]);
    assert!(solved.conflicting.is_empty(), "{solved:?}");
    let (points, _) = spline(sk);
    assert!((points[1].y - 12.0).abs() < 1e-9, "{points:?}");
    assert!(points[0].distance(v(0.0, 5.0)) < 1e-9);

    // Tangency to the line at the joint makes the spline leave along it.
    sk.constrain(ConstraintKind::Tangent {
        a: Ref::curve(line),
        b: Ref::start(id),
        side: 1,
    });
    let solved = crate::constrain::solve(sk, &[]);
    assert!(solved.conflicting.is_empty(), "{solved:?}");
    let e = sk.element(id).unwrap();
    let SketchEntity::Spline { start_tangent, .. } = &e.curve else {
        unreachable!()
    };
    assert_eq!(*start_tangent, Some(DVec2::X));
    let c = e.curve.spline_curve().unwrap();
    let d = c.d1(c.domain()[0]).normalize();
    assert!(d.abs_diff_eq(DVec2::X, 1e-9), "{d}");

    // A point can lie on the curve itself (spline.md §8).
    let p = sk.add(SketchEntity::Point { p: v(5.0, 5.0) });
    sk.constrain(ConstraintKind::Coincident {
        a: Ref::start(p),
        b: Ref::curve(id),
    });
    let solved = crate::constrain::solve(sk, &[]);
    assert!(solved.conflicting.is_empty(), "{solved:?}");
    let on = sk.point(&Ref::start(p)).unwrap();
    let off = crate::geom2::distance(&sk.element(id).unwrap().curve, on);
    assert!(off < 1e-8, "{off}");
}

#[test]
fn esc_keeps_the_points_drawn_and_a_lone_click_draws_nothing() {
    let mut s = Session::new();
    sketcher(&mut s);
    assert!(s.run("spline"));
    click(&mut s, &[(0.0, 0.0)]);
    s.cancel();
    assert!(sketch(&s).elements.is_empty());
    assert!(s.run("spline"));
    click(&mut s, &[(0.0, 0.0), (5.0, 5.0), (10.0, 0.0)]);
    s.cancel();
    assert_eq!(spline(sketch(&s)).0.len(), 3);
}
