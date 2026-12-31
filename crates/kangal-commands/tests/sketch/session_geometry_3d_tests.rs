// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketching on a housing with a bore, driven like a user: sections of every
//! kind of face and edge, elements of other sketches, and the Modify tools
//! on projected elements (docs/design/sketch-projection.md).

use crate::command::FieldValue;
use crate::common::products::{circle, id_of, pad, rectangle};
use crate::doc::FeatureId;
use crate::geom2;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::{ElementId, ElementRole, Sketch, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Surface;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn sketch_on(s: &mut Session, plane: &str) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let plane = id_of(s, plane);
    s.click(plane, false);
    s.cx.active_sketch.expect("in the Sketcher")
}

fn sketch(s: &Session, id: FeatureId) -> &Sketch {
    s.cx.doc.sketch(id).expect("a sketch")
}

/// A plate 80 x 50 x 20 about the origin with a bore of radius 8 through it.
fn housing(s: &mut Session) {
    pad(s, false, rectangle(v(-40.0, -25.0), v(40.0, 25.0)), 20.0);
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    circle(v(0.0, 0.0), 8.0)(s);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(30.0));
    s.set_field("f_length2", FieldValue::Length(30.0));
    s.ok();
    assert_eq!(s.error, None);
}

fn face(s: &Session, test: impl Fn(&Surface) -> bool) -> (FeatureId, SubRef) {
    let shape = &s.cx.build.shapes[0];
    let f = shape.solid.faces.iter().position(|f| test(&f.surface));
    (shape.feature, SubRef::Face(f.expect("the face")))
}

fn is_top(z: f64) -> impl Fn(&Surface) -> bool {
    move |s| matches!(s, Surface::Plane(p) if p.normal().z.abs() > 0.99 && (p.origin.z - z).abs() < 1e-9)
}

fn pick(s: &mut Session, (feature, sub): (FeatureId, SubRef)) {
    s.click_sub(feature, sub, false);
}

fn lines(sk: &Sketch) -> Vec<[DVec2; 2]> {
    sk.elements
        .iter()
        .filter_map(|e| match e.curve {
            SketchEntity::Line { a, b } => Some([a, b]),
            _ => None,
        })
        .collect()
}

/// The points of the sketch elements in space.
fn in_space(s: &Session, id: FeatureId) -> Vec<DVec3> {
    let plane = s.cx.sketch_plane(id).unwrap();
    lines(sketch(s, id))
        .iter()
        .flatten()
        .map(|p| plane.point(*p, 0.0))
        .collect()
}

fn count(points: &[DVec3], x: f64, z: f64) -> usize {
    let at = DVec3::new(x, 0.0, z);
    points.iter().filter(|p| p.distance(at) < 1e-6).count()
}

#[test]
fn a_bore_cut_along_its_axis_gives_both_its_lines_and_they_follow_the_part() {
    let mut s = Session::new();
    housing(&mut s);
    let sk = sketch_on(&mut s, "zx plane");
    assert!(s.run("intersect_3d"));
    let bore = face(&s, |f| matches!(f, Surface::Cylinder(_)));
    pick(&mut s, bore);
    // The top face is crossed twice, on either side of the bore.
    let top = face(&s, is_top(20.0));
    pick(&mut s, top);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(sketch(&s, sk).links.len(), 4);
    let points = in_space(&s, sk);
    for (x, z, n) in [
        (-8.0, 0.0, 1),
        (8.0, 0.0, 1),
        (-8.0, 20.0, 2),
        (8.0, 20.0, 2),
        (-40.0, 20.0, 1),
        (40.0, 20.0, 1),
    ] {
        assert_eq!(count(&points, x, z), n, "{x} {z}: {points:?}");
    }
    let before = sketch(&s, sk).elements.clone();
    assert!(s.run("exit_sketch"));
    s.click_empty();
    let plate = id_of(&s, "Pad.1");
    s.activate(plate);
    s.set_field("f_length", FieldValue::Length(26.0));
    s.ok();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let points = in_space(&s, sk);
    assert_eq!(count(&points, -8.0, 26.0), 2);
    assert_eq!(count(&points, 40.0, 26.0), 1);
    // Each element stayed on its side.
    for (old, new) in before.iter().zip(&sketch(&s, sk).elements) {
        let middle = |c: &SketchEntity| geom2::point_at(c, 0.5);
        assert!(middle(&old.curve).distance(middle(&new.curve)) < 7.0);
    }
}

#[test]
fn an_edge_that_lies_in_the_sketch_plane_is_taken_whole() {
    let mut s = Session::new();
    housing(&mut s);
    let sk = sketch_on(&mut s, "xy plane");
    assert!(s.run("intersect_3d"));
    // The rim of the bore lies in the sketch plane: the whole circle.
    let shape = &s.cx.build.shapes[0];
    let rim = shape
        .solid
        .edges
        .iter()
        .position(|e| e.is_closed() && e.eval(e.t0).z.abs() < 1e-9)
        .expect("the lower rim");
    let feature = shape.feature;
    pick(&mut s, (feature, SubRef::Edge(rim)));
    s.ok();
    match sketch(&s, sk).elements[0].curve {
        SketchEntity::Circle { center, radius } => {
            assert!(center.length() < 1e-9 && (radius - 8.0).abs() < 1e-9)
        }
        ref other => panic!("a circle: {other:?}"),
    }
}

#[test]
fn a_round_edge_cut_by_the_sketch_gives_its_points() {
    let mut s = Session::new();
    housing(&mut s);
    let sk = sketch_on(&mut s, "zx plane");
    assert!(s.run("intersect_3d"));
    let shape = &s.cx.build.shapes[0];
    let rim = shape
        .solid
        .edges
        .iter()
        .position(|e| e.is_closed() && (e.eval(e.t0).z - 20.0).abs() < 1e-9)
        .expect("the upper rim");
    let feature = shape.feature;
    pick(&mut s, (feature, SubRef::Edge(rim)));
    s.ok();
    let plane = s.cx.sketch_plane(sk).unwrap();
    let mut xs: Vec<f64> = sketch(&s, sk)
        .elements
        .iter()
        .map(|e| match e.curve {
            SketchEntity::Point { p } => plane.point(p, 0.0),
            ref other => panic!("a point: {other:?}"),
        })
        .map(|p| {
            assert!(p.y.abs() < 1e-9 && (p.z - 20.0).abs() < 1e-9);
            p.x
        })
        .collect();
    xs.sort_by(f64::total_cmp);
    assert_eq!(xs.len(), 2);
    assert!((xs[0] + 8.0).abs() < 1e-7 && (xs[1] - 8.0).abs() < 1e-7);
}

#[test]
fn a_whole_sketch_and_one_of_its_elements_are_projected_and_follow_it() {
    let mut s = Session::new();
    housing(&mut s);
    let outline = id_of(&s, "Sketch.1");
    let bore = id_of(&s, "Sketch.2");
    let circle_id = sketch(&s, bore)
        .elements
        .iter()
        .find(|e| matches!(e.curve, SketchEntity::Circle { .. }))
        .unwrap()
        .id;
    let sk = sketch_on(&mut s, "xy plane");
    assert!(s.run("project_3d"));
    s.click(outline, false);
    s.click_sketch_element(bore, circle_id, false);
    s.ok();
    assert_eq!(s.error, None);
    let made = sketch(&s, sk);
    assert_eq!(lines(made).len(), 4);
    assert!(made.elements.iter().any(
        |e| matches!(e.curve, SketchEntity::Circle { radius, .. } if (radius - 8.0).abs() < 1e-9)
    ));
    assert!(s.run("exit_sketch"));
    // The bore's sketch gets a larger circle; the projection follows.
    s.activate(bore);
    assert_eq!(s.cx.active_sketch, Some(bore));
    s.click_element(circle_id, false);
    assert!(s.run("constraint"));
    if s.active_id().is_some() {
        s.point(v(15.0, 15.0), 0.0);
    }
    let dimension = sketch(&s, bore).constraints.last().unwrap().id;
    s.edit_constraint(dimension);
    s.set_field("f_value", FieldValue::Length(24.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.run("exit_sketch"));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let radius = |sk: &Sketch| {
        sk.elements.iter().find_map(|e| match e.curve {
            SketchEntity::Circle { radius, .. } => Some(radius),
            _ => None,
        })
    };
    assert_eq!(radius(sketch(&s, bore)), Some(12.0));
    assert!((radius(sketch(&s, sk)).unwrap() - 12.0).abs() < 1e-9);
    // The part saves, opens and gives the same sketch.
    let text = s.document_text();
    let mut again = Session::new();
    assert!(again.opened(&text, None));
    assert_eq!(sketch(&again, sk).elements, sketch(&s, sk).elements);
}

#[test]
fn a_sketch_made_later_cannot_be_projected() {
    let mut s = Session::new();
    housing(&mut s);
    let bore = id_of(&s, "Sketch.2");
    let outline = id_of(&s, "Sketch.1");
    s.click_empty();
    s.activate(outline);
    assert!(s.run("project_3d"));
    s.click(bore, false);
    let note = s.dialog().unwrap();
    let note = note.iter().find(|f| f.key == "f_p3d_state").unwrap();
    assert_eq!(note.value, FieldValue::Info("err_p3d_after"));
}

/// The outline of the top face projected into a sketch on the xy plane:
/// four lines (and the bore's circle).
fn projected_top(s: &mut Session) -> FeatureId {
    housing(s);
    let sk = sketch_on(s, "xy plane");
    assert!(s.run("project_3d"));
    let top = face(s, is_top(20.0));
    pick(s, top);
    s.ok();
    assert_eq!(s.error, None);
    sk
}

/// The drawn element nearest to `p`.
fn at(sk: &Sketch, p: DVec2) -> ElementId {
    sk.elements
        .iter()
        .filter(|e| e.role == ElementRole::Standard)
        .min_by(|a, b| geom2::distance(&a.curve, p).total_cmp(&geom2::distance(&b.curve, p)))
        .unwrap()
        .id
}

fn healthy(s: &mut Session, sk: FeatureId) {
    let mut trial = sketch(s, sk).clone();
    let solved = crate::constrain::solve(&mut trial, &[]);
    assert!(solved.redundant.is_empty(), "{:?}", solved.redundant);
    assert!(solved.conflicting.is_empty(), "{:?}", solved.conflicting);
}

#[test]
fn a_projected_edge_is_trimmed_and_still_follows_the_part() {
    let mut s = Session::new();
    let sk = projected_top(&mut s);
    assert!(s.run("line"));
    s.point(v(10.0, -60.0), 0.0);
    s.point(v(10.0, 60.0), 0.0);
    // Quick Trim takes the part right of the line off the upper edge.
    assert!(s.run("quick_trim"));
    s.point(v(25.0, 25.0), 0.1);
    let now = sketch(&s, sk);
    let id = at(now, v(-10.0, 25.0));
    assert!(!now.is_linked(id), "the piece is an ordinary element");
    let SketchEntity::Line { a, b } = now.element(id).unwrap().curve else {
        panic!("a line")
    };
    assert!((a.distance(b) - 50.0).abs() < 1e-9, "{a} {b}");
    // The projection stays whole, as construction.
    let whole = now
        .elements
        .iter()
        .find(|e| {
            e.role == ElementRole::Construction && geom2::distance(&e.curve, v(25.0, 25.0)) < 1e-9
        })
        .expect("the projection");
    assert!(now.is_linked(whole.id));
    healthy(&mut s, sk);
    assert!(s.run("exit_sketch"));
    // A deeper plate: the piece goes along and still ends on the line.
    let sketch_1 = id_of(&s, "Sketch.1");
    for e in &mut s.cx.doc.sketch_mut(sketch_1).unwrap().elements {
        if let SketchEntity::Line { a, b } = &mut e.curve {
            for p in [a, b] {
                p.y *= 1.2;
            }
        }
    }
    assert!(s.run("compute_again"));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let SketchEntity::Line { a, b } = sketch(&s, sk).element(id).unwrap().curve else {
        panic!("a line")
    };
    assert!(
        (a.y - 30.0).abs() < 1e-7 && (b.y - 30.0).abs() < 1e-7,
        "{a} {b}"
    );
    assert!((a.x.max(b.x) - 10.0).abs() < 1e-7, "{a} {b}");
}

#[test]
fn trim_corner_break_and_close_work_on_projected_elements() {
    // Corner between two projected edges.
    let mut s = Session::new();
    let sk = projected_top(&mut s);
    assert!(s.run("corner"));
    let (upper, right) = {
        let k = sketch(&s, sk);
        (at(k, v(0.0, 25.0)), at(k, v(40.0, 0.0)))
    };
    s.click_element(upper, false);
    s.click_element(right, false);
    s.set_live("lf_radius", Some(FieldValue::Length(5.0)));
    s.point(v(34.0, 19.0), 0.0);
    let now = sketch(&s, sk);
    assert!(now
        .elements
        .iter()
        .any(|e| matches!(e.curve, SketchEntity::Arc { center, .. } if center.distance(v(35.0, 20.0)) < 1e-6)));
    healthy(&mut s, sk);

    // Break of the projected circle by a line through it, then Close.
    assert!(s.run("line"));
    s.point(v(-20.0, 0.0), 0.0);
    s.point(v(20.0, 0.0), 0.0);
    assert!(s.run("break"));
    s.point(v(0.0, 8.0), 0.1);
    s.point(v(15.0, 0.0), 0.1);
    let arc = at(sketch(&s, sk), v(0.0, 8.0));
    assert!(matches!(
        sketch(&s, sk).element(arc).unwrap().curve,
        SketchEntity::Arc { .. }
    ));
    healthy(&mut s, sk);
    assert!(s.run("close_arc"));
    if s.active_id().is_some() {
        s.point(v(0.0, 8.0), 0.1);
    }
    healthy(&mut s, sk);
}

#[test]
fn moving_a_projected_element_says_why_not_and_a_copy_is_made() {
    let mut s = Session::new();
    let sk = projected_top(&mut s);
    let upper = at(sketch(&s, sk), v(0.0, 25.0));
    let elements = sketch(&s, sk).elements.len();
    s.click_element(upper, false);
    assert!(s.run("translate"));
    s.set_field("f_duplicate", FieldValue::Bool(false));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, Some("err_linked_move"));
    assert_eq!(sketch(&s, sk).elements.len(), elements);
    s.set_field("f_duplicate", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(sketch(&s, sk).elements.len(), elements + 1);
}

/// Both outlines of the bore from the side, as lines, and why a flat face
/// and the bore from above have none.
#[test]
fn the_outlines_of_a_bore_seen_from_the_side_follow_it() {
    let mut s = Session::new();
    housing(&mut s);
    let bore = face(&s, |s| matches!(s, Surface::Cylinder(_)));
    let top = face(&s, is_top(20.0));
    sketch_on(&mut s, "xy plane");
    assert!(s.run("silhouette_3d"));
    pick(&mut s, bore);
    let note = |s: &Session| s.dialog_row("f_p3d_state").map(|f| f.value);
    assert_eq!(note(&s), Some(FieldValue::Info("err_s3d_none")));
    s.cancel();
    s.run("exit_sketch");
    let sk = sketch_on(&mut s, "zx plane");
    assert!(s.run("silhouette_3d"));
    pick(&mut s, top);
    assert_eq!(note(&s), Some(FieldValue::Info("err_s3d_flat")));
    pick(&mut s, bore);
    s.ok();
    assert_eq!(s.error, None);
    // Where the two lines stand across the axis, in the part.
    let across = |s: &Session| {
        let plane = s.cx.sketch_plane(sk).unwrap();
        let mut out: Vec<f64> = Vec::new();
        for e in &sketch(s, sk).elements {
            let SketchEntity::Line { a, b } = e.curve else {
                panic!("a line, not {:?}", e.curve);
            };
            let (a, b) = (plane.point(a, 0.0), plane.point(b, 0.0));
            assert!(((a.z - b.z).abs() - 20.0).abs() < 1e-6, "{a} {b}");
            assert!((a.x - b.x).abs() < 1e-9);
            out.push(a.x);
        }
        out.sort_by(f64::total_cmp);
        out
    };
    let near = |a: Vec<f64>, r: f64| {
        assert!(
            a.len() == 2 && (a[0] + r).abs() < 1e-6 && (a[1] - r).abs() < 1e-6,
            "{a:?}"
        );
    };
    near(across(&s), 8.0);
    s.run("exit_sketch");
    // The bore is made wider: the outlines go with it.
    let hole = s.cx.doc.state.features.iter().map(|f| f.id);
    let round = |id: &FeatureId| {
        let sk = s.cx.doc.sketch(*id);
        sk.is_some_and(|s| {
            matches!(
                s.elements.first().map(|e| &e.curve),
                Some(SketchEntity::Circle { .. })
            )
        })
    };
    let hole = hole.clone().find(round).expect("the bore's sketch");
    s.cx.doc.checkpoint();
    if let Some(sk) = s.cx.doc.sketch_mut(hole) {
        sk.constraints.clear();
        if let SketchEntity::Circle { radius, .. } = &mut sk.elements[0].curve {
            *radius = 11.0;
        }
    }
    // Update runs by itself after a change (it is greyed out then).
    s.refresh();
    near(across(&s), 11.0);
}
