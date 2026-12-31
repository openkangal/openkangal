// SPDX-License-Identifier: AGPL-3.0-or-later
//! Project 3D Elements, Intersect 3D Elements and snapping to the solid
//! (docs/design/sketch-projection.md): the geometry of every case and its
//! refusals, associativity through the update, lost sources, Isolate, the
//! dependencies, the snap-made projections with their undo step, the palette
//! toggle and the journal.

use crate::command::{FieldValue, SelItem};
use crate::doc::{Document, FeatureId, FeatureKind, Reference, FORMAT_VERSION};
use crate::naming::{SubName, SubRef};
use crate::session::Session;
use crate::sketch::{ConstraintKind, LinkKind, Ref, Sketch, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;

const EPS: f64 = 1e-9;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn p3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

fn near(a: DVec2, b: DVec2) -> bool {
    a.abs_diff_eq(b, 1e-7)
}

/// A rectangle sketch on plane feature `on`, padded `length`.
fn block_on(s: &mut Session, on: FeatureId, a: DVec2, b: DVec2, length: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(on, false);
    assert!(s.run("rectangle"));
    s.point(a, 0.0);
    s.point(b, 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// The block [-20, 20] x [-10, 10] x [0, 10].
fn block() -> (Session, FeatureId) {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    let pad = block_on(&mut s, xy, v(-20.0, -10.0), v(20.0, 10.0), 10.0);
    (s, pad)
}

/// A cylinder of radius 5 about the z axis, 10 high.
fn cylinder() -> (Session, FeatureId) {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    assert!(s.run("sketch"));
    s.click(xy, false);
    assert!(s.run("circle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(5.0, 0.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    let pad = last(&s);
    (s, pad)
}

/// Starts a new sketch on plane `name` (after everything there is).
fn sketch_on(s: &mut Session, name: &str) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(id_of(s, name), false);
    s.cx.active_sketch.expect("in the Sketcher")
}

fn plane_of(s: &Session, sketch: FeatureId) -> Plane {
    s.cx.sketch_plane(sketch).expect("the sketch's plane")
}

fn sketch(s: &Session, id: FeatureId) -> &Sketch {
    s.cx.doc.sketch(id).expect("a sketch")
}

/// The straight edge of `pad`'s body from `a` to `b` (either way).
fn edge_between(s: &Session, pad: FeatureId, a: DVec3, b: DVec3) -> SubRef {
    let solid = &s.cx.build.shape(pad).unwrap().solid;
    let e = solid
        .edges
        .iter()
        .position(|e| {
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            matches!(e.curve, Curve::Line(_))
                && ((p.abs_diff_eq(a, EPS) && q.abs_diff_eq(b, EPS))
                    || (p.abs_diff_eq(b, EPS) && q.abs_diff_eq(a, EPS)))
        })
        .unwrap_or_else(|| panic!("no edge {a} {b}"));
    SubRef::Edge(e)
}

/// The circular edge of `pad`'s body at height `z`.
fn circle_at(s: &Session, pad: FeatureId, z: f64) -> SubRef {
    let solid = &s.cx.build.shape(pad).unwrap().solid;
    let e = solid
        .edges
        .iter()
        .position(|e| matches!(e.curve, Curve::Circle(c) if (c.center.z - z).abs() < EPS))
        .expect("a circular edge");
    SubRef::Edge(e)
}

fn vertex_at(s: &Session, pad: FeatureId, p: DVec3) -> SubRef {
    let solid = &s.cx.build.shape(pad).unwrap().solid;
    SubRef::Vertex(
        solid
            .vertices
            .iter()
            .position(|q| q.abs_diff_eq(p, EPS))
            .expect("a vertex"),
    )
}

/// The face of `pad`'s body whose surface is planar with normal `n` through
/// `p`, or a cylinder when `n` is zero.
fn face_where(s: &Session, pad: FeatureId, n: DVec3, p: DVec3) -> SubRef {
    let solid = &s.cx.build.shape(pad).unwrap().solid;
    let f = solid
        .faces
        .iter()
        .position(|f| match f.plane() {
            Some(pl) => {
                n != DVec3::ZERO
                    && pl.normal().abs_diff_eq(n, EPS)
                    && (p - pl.origin).dot(n).abs() < EPS
            }
            None => n == DVec3::ZERO,
        })
        .expect("the face");
    SubRef::Face(f)
}

fn note(s: &Session) -> FieldValue {
    s.dialog()
        .expect("the dialog")
        .iter()
        .find(|f| f.key == "f_p3d_state")
        .expect("the note row")
        .value
}

fn slot(s: &Session) -> FieldValue {
    s.dialog()
        .expect("the dialog")
        .iter()
        .find(|f| f.key == "f_p3d_elements")
        .expect("the box")
        .value
}

/// Sets the length of `pad` by redefining it.
fn set_length(s: &mut Session, pad: FeatureId, length: f64) {
    s.click_empty();
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
}

// ---- Project 3D Elements -----------------------------------------------------

#[test]
fn a_straight_edge_projects_to_a_fixed_line_that_follows_the_pad() {
    let (mut s, pad) = block();
    let sk = sketch_on(&mut s, "zx plane");
    assert!(s.run("project_3d"));
    // The dialog opens at once, its box empty: not an error.
    assert_eq!(
        slot(&s),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    assert_eq!(note(&s), FieldValue::Info("p3d_select"));
    let (a, b) = (p3(-20.0, -10.0, 10.0), p3(20.0, -10.0, 10.0));
    s.click_sub(pad, edge_between(&s, pad, a, b), false);
    assert_eq!(note(&s), FieldValue::Info("p3d_ready"));
    assert_eq!(s.rubber().len(), 1, "the preview is the line");
    s.ok();
    assert!(s.active_id().is_none());
    let plane = plane_of(&s, sk);
    let sketch_now = sketch(&s, sk);
    assert_eq!(sketch_now.elements.len(), 1);
    let e = sketch_now.elements[0].clone();
    let SketchEntity::Line { a: la, b: lb } = e.curve else {
        panic!("a line: {:?}", e.curve)
    };
    assert!(near(la, plane.project(a)) && near(lb, plane.project(b)));
    let link = sketch_now.link(e.id).expect("linked");
    assert_eq!(link.kind, LinkKind::Projection);
    assert!(matches!(link.source, Reference::Sub(SubName::Edge(_))));
    // Fixed for the solver: fully defined without a constraint.
    let solved = s.sketch_solved.as_ref().unwrap();
    assert_eq!(
        solved.element(e.id),
        Some(crate::constrain::ElementStatus::Iso)
    );
    // A drag does not move it.
    assert!(s.drag_start());
    s.drag(&[crate::constrain::Drag {
        point: Ref::start(e.id),
        to: la + v(5.0, 5.0),
    }]);
    s.drag_end();
    assert_eq!(sketch(&s, sk).elements[0].curve, e.curve);
    // The sketch depends on the pad.
    assert!(s.cx.doc.parents(sk).contains(&pad));
    assert!(s.cx.doc.children(pad).contains(&sk));
    assert!(s.run("exit_sketch"));
    // Associative: a longer pad moves the line, written back into the sketch.
    set_length(&mut s, pad, 25.0);
    let SketchEntity::Line { a: la, b: lb } = sketch(&s, sk).elements[0].curve else {
        panic!("a line")
    };
    assert!(near(la, plane.project(p3(-20.0, -10.0, 25.0))), "{la}");
    assert!(near(lb, plane.project(p3(20.0, -10.0, 25.0))));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    // Undo goes back to the short pad and the line with it.
    assert!(s.run("undo"));
    let SketchEntity::Line { a: la, .. } = sketch(&s, sk).elements[0].curve else {
        panic!("a line")
    };
    assert!(near(la, plane.project(a)));
}

#[test]
fn a_vertex_and_a_reference_point_project_to_points() {
    let (mut s, pad) = block();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(3.0));
    s.set_field("f_pt_y", FieldValue::Length(4.0));
    s.set_field("f_pt_z", FieldValue::Length(30.0));
    s.ok();
    let point = last(&s);
    let sk = sketch_on(&mut s, "xy plane");
    assert!(s.run("project_3d"));
    s.click_sub(pad, vertex_at(&s, pad, p3(20.0, 10.0, 10.0)), false);
    s.click(point, true);
    assert_eq!(
        slot(&s),
        FieldValue::Slot {
            filled: Some(crate::command::Pick::Several(2)),
            active: true
        }
    );
    s.ok();
    let points: Vec<DVec2> = sketch(&s, sk)
        .elements
        .iter()
        .map(|e| match e.curve.clone() {
            SketchEntity::Point { p } => p,
            other => panic!("a point: {other:?}"),
        })
        .collect();
    let plane = plane_of(&s, sk);
    assert!(near(points[0], plane.project(p3(20.0, 10.0, 10.0))));
    assert!(near(points[1], plane.project(p3(3.0, 4.0, 30.0))));
    assert!(s.cx.doc.parents(sk).contains(&point));
}

#[test]
fn a_face_projects_its_boundary_edges() {
    let (mut s, pad) = block();
    let sk = sketch_on(&mut s, "xy plane");
    assert!(s.run("project_3d"));
    let top = face_where(&s, pad, DVec3::Z, p3(0.0, 0.0, 10.0));
    s.click_sub(pad, top, false);
    s.ok();
    let sketch_now = sketch(&s, sk);
    assert_eq!(sketch_now.elements.len(), 4);
    assert_eq!(sketch_now.links.len(), 4);
    assert!(sketch_now
        .elements
        .iter()
        .all(|e| matches!(e.curve, SketchEntity::Line { .. })));
    // A closed profile of standard elements: it can be padded.
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.ok();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
}

#[test]
fn a_parallel_circle_projects_to_a_circle_and_an_edge_on_one_to_a_line() {
    let (mut s, pad) = cylinder();
    let sk = sketch_on(&mut s, "xy plane");
    assert!(s.run("project_3d"));
    s.click_sub(pad, circle_at(&s, pad, 10.0), false);
    s.ok();
    match sketch(&s, sk).elements[0].curve.clone() {
        SketchEntity::Circle { center, radius } => {
            assert!(near(center, v(0.0, 0.0)));
            assert!((radius - 5.0).abs() < EPS);
        }
        other => panic!("a circle: {other:?}"),
    }
    assert!(s.run("exit_sketch"));
    // Seen from the side the circle stands edge-on: a line across its diameter.
    let side = sketch_on(&mut s, "zx plane");
    assert!(s.run("project_3d"));
    s.click_sub(pad, circle_at(&s, pad, 10.0), false);
    s.ok();
    match sketch(&s, side).elements[0].curve.clone() {
        SketchEntity::Line { a, b } => assert!((a.distance(b) - 10.0).abs() < EPS),
        other => panic!("a line: {other:?}"),
    }
}

/// A circle on a plane tilted by 60 degrees to the sketch projects to an
/// ellipse with semi-axes r and r cos 60; an arc of it to an elliptic arc whose
/// ends are the projected ends, counter-clockwise.
#[test]
fn a_tilted_circle_projects_to_an_ellipse_and_an_arc_to_an_elliptic_arc() {
    use kangal_kernel::curve::Circle;
    use kangal_kernel::geom::Plane;
    let plane = Plane {
        origin: glam::DVec3::ZERO,
        x: glam::DVec3::X,
        y: glam::DVec3::Y,
    };
    let tilt = std::f64::consts::FRAC_PI_3;
    let circle = Circle {
        center: glam::DVec3::new(3.0, 4.0, 7.0),
        x: glam::DVec3::new(0.0, tilt.cos(), tilt.sin()),
        y: glam::DVec3::new(-1.0, 0.0, 0.0),
        radius: 6.0,
    };
    let whole =
        crate::projection::project_arc(&plane, &circle, 0.0, std::f64::consts::TAU, true).unwrap();
    let f = whole.ellipse_frame().expect("an ellipse");
    assert!(near(f.center, v(3.0, 4.0)));
    assert!((f.a - 6.0).abs() < EPS && (f.b - 3.0).abs() < EPS, "{f:?}");
    assert!(
        f.u.x.abs() > 1.0 - EPS,
        "the major axis is the untilted one"
    );
    // Every projected point of the circle lies on it.
    for k in 0..12 {
        let p = plane.project(circle.eval(k as f64 * 0.5));
        assert!((f.level(p) - 1.0).abs() < 1e-9);
    }
    let (t0, t1) = (0.3, 2.0);
    let part = crate::projection::project_arc(&plane, &circle, t0, t1, false).unwrap();
    let SketchEntity::Ellipse {
        arc: Some([s, e]), ..
    } = part
    else {
        panic!("an elliptic arc: {part:?}");
    };
    let (ps, pe) = (
        plane.project(circle.eval(t0)),
        plane.project(circle.eval(t1)),
    );
    // The circle's normal leans towards the sketch's: the arc runs the
    // same way round in the sketch; flipped, it runs from the other end.
    assert!(circle.normal().dot(plane.normal()) > 0.0);
    assert!(near(s, ps) && near(e, pe));
    let flipped = Circle {
        y: -circle.y,
        ..circle
    };
    let back = crate::projection::project_arc(&plane, &flipped, -t1, -t0, false).unwrap();
    let SketchEntity::Ellipse {
        arc: Some([s2, e2]),
        ..
    } = back
    else {
        panic!("an elliptic arc: {back:?}");
    };
    assert!(near(s2, ps) && near(e2, pe), "the same arc");
    let span = crate::geom2::param_span(&part);
    assert!(
        (span - (t1 - t0)).abs() < 1e-9,
        "eccentric angles keep the sweep: {span}"
    );
}

#[test]
fn an_element_made_after_the_sketch_is_refused() {
    let (mut s, _) = block();
    let early = sketch_on(&mut s, "zx plane");
    assert!(s.run("exit_sketch"));
    // A second pad after the sketch.
    let yz = id_of(&s, "yz plane");
    let later = block_on(&mut s, yz, v(30.0, 0.0), v(40.0, 5.0), 3.0);
    s.click_empty();
    s.activate(early);
    assert_eq!(s.cx.active_sketch, Some(early));
    assert!(s.run("project_3d"));
    let face = s.cx.build.shape(later).unwrap().faces_of(later)[0];
    s.click_sub(later, SubRef::Face(face), false);
    assert_eq!(note(&s), FieldValue::Info("err_p3d_after"));
    s.ok();
    assert!(sketch(&s, early).elements.is_empty());
}

// ---- Lost sources and Isolate ------------------------------------------------

/// The block, a sketch on the zx plane projecting its top front edge.
fn projected_edge() -> (Session, FeatureId, FeatureId) {
    let (mut s, pad) = block();
    let sk = sketch_on(&mut s, "zx plane");
    assert!(s.run("project_3d"));
    let e = edge_between(&s, pad, p3(-20.0, -10.0, 10.0), p3(20.0, -10.0, 10.0));
    s.click_sub(pad, e, false);
    s.ok();
    (s, pad, sk)
}

#[test]
fn a_failed_source_stops_the_update_before_the_sketch() {
    let (mut s, pad, sk) = projected_edge();
    assert!(s.run("exit_sketch"));
    let before = sketch(&s, sk).elements[0].clone();
    // Break the pad's profile: the pad fails and the update stops there: the
    // sketch that projects its edge is not updated, and its element stays where
    // it was.
    let profile = id_of(&s, "Sketch.1");
    s.cx.doc.checkpoint();
    let first = sketch(&s, profile).elements[0].id;
    s.cx.doc.sketch_mut(profile).unwrap().remove(first);
    assert!(s.run("fit_all"));
    assert!(s.cx.build.error(pad).is_some(), "the pad fails");
    assert_eq!(s.cx.build.error(sk), None);
    assert!(s.cx.build.not_updated.contains(&sk));
    assert_eq!(
        sketch(&s, sk).elements,
        vec![before.clone()],
        "kept where it was"
    );
    // Undo: the pad is back, the sketch updates and follows it again.
    assert!(s.run("undo"));
    assert_eq!(s.cx.build.error(sk), None);
    assert!(s.cx.build.not_updated.is_empty());
    assert_eq!(s.link_state(sk, before.id).unwrap().broken, None);
}

#[test]
fn a_lost_source_keeps_the_element_and_reports_the_sketch() {
    let (mut s, pad, sk) = projected_edge();
    assert!(s.run("exit_sketch"));
    let before = sketch(&s, sk).elements[0].clone();
    // The pad deleted with its children kept: the source is gone (not
    // failed), the sketch keeps its element and reports the loss.
    s.cx.doc.checkpoint();
    s.cx.doc.delete_with(pad, false);
    assert!(s.run("fit_all"));
    assert_eq!(
        sketch(&s, sk).elements,
        vec![before.clone()],
        "kept where it was"
    );
    assert_eq!(s.cx.build.error(sk), Some("err_p3d_lost"));
    assert!(s.failed_features().contains(&sk));
    let state = s.link_state(sk, before.id).unwrap();
    assert!(state.broken.is_some());
    // The sketch still gives its plane: a kept result, the update goes on.
    assert!(crate::build::sketch_plane(&s.cx.doc, &s.cx.build, sk).is_ok());
    assert!(!s.cx.build.not_updated.contains(&sk));
    // Update Diagnosis offers Isolate on it: the element stays as ordinary
    // geometry and the sketch no longer fails.
    if s.update_diagnosis().is_none() {
        assert!(s.run("update_diagnosis"));
    }
    assert!(s.diagnosis_select(sk));
    let row = s
        .diagnosis_rows()
        .into_iter()
        .find(|r| r.feature == sk)
        .unwrap();
    assert!(row.isolatable);
    let steps = s.journal().steps.len();
    assert!(s.diagnosis_isolate());
    assert!(sketch(&s, sk).links.is_empty());
    assert_eq!(sketch(&s, sk).elements.len(), 1);
    assert_eq!(s.cx.build.error(sk), None);
    // Journaled (review R11): one Isolate step naming the sketch.
    let isolate = crate::journal::Step::Isolate { feature: sk };
    assert_eq!(s.journal().steps[steps..], [isolate.clone()]);
    // One undo step: linked (and lost) again.
    assert!(s.run("undo"));
    assert_eq!(sketch(&s, sk).links.len(), 1);
    assert_eq!(s.cx.build.error(sk), Some("err_p3d_lost"));
    // The step replays: the sketch is isolated again, without the window.
    s.diagnosis_close();
    let replay = s.replay(&crate::journal::Journal {
        start: None,
        steps: vec![isolate],
    });
    assert!(replay.is_ok(), "{:?}", replay.failure);
    assert!(sketch(&s, sk).links.is_empty());
    assert_eq!(s.cx.build.error(sk), None);
}

#[test]
fn isolate_breaks_the_link_and_leaves_ordinary_geometry() {
    let (mut s, pad, sk) = projected_edge();
    let id = sketch(&s, sk).elements[0].id;
    assert!(!s.enabled("sketch_isolate"), "nothing selected");
    s.click_element(id, false);
    assert!(s.enabled("sketch_isolate"));
    assert!(s.run("sketch_isolate"));
    assert!(sketch(&s, sk).links.is_empty());
    assert_eq!(sketch(&s, sk).elements.len(), 1);
    // Free now, and the pad no longer moves it.
    assert_ne!(
        s.sketch_solved.as_ref().unwrap().element(id),
        Some(crate::constrain::ElementStatus::Iso)
    );
    let curve = sketch(&s, sk).elements[0].curve.clone();
    assert!(s.run("exit_sketch"));
    set_length(&mut s, pad, 30.0);
    assert_eq!(sketch(&s, sk).elements[0].curve, curve);
    assert!(!s.cx.doc.parents(sk).contains(&pad));
    // Undo of the pad and of Isolate: linked again.
    assert!(s.run("undo"));
    assert!(s.run("undo"));
    assert_eq!(sketch(&s, sk).links.len(), 1);
}

#[test]
fn deleting_the_source_feature_names_the_sketch_as_a_child() {
    let (mut s, pad, sk) = projected_edge();
    assert!(s.run("exit_sketch"));
    assert!(s.cx.doc.descendants(pad).contains(&sk));
    s.click(pad, false);
    assert!(s.run("delete"));
    // Others depend on it: the Delete dialog opens instead of deleting.
    assert_eq!(s.active_id(), Some("delete"));
}

// ---- Intersect 3D Elements ---------------------------------------------------

#[test]
fn a_planar_face_intersects_to_a_line_across_it() {
    let (mut s, pad) = block();
    let sk = sketch_on(&mut s, "zx plane");
    assert!(s.run("intersect_3d"));
    assert_eq!(note(&s), FieldValue::Info("x3d_select"));
    let top = face_where(&s, pad, DVec3::Z, p3(0.0, 0.0, 10.0));
    s.click_sub(pad, top, false);
    s.ok();
    let plane = plane_of(&s, sk);
    let sketch_now = sketch(&s, sk);
    let SketchEntity::Line { a, b } = sketch_now.elements[0].curve else {
        panic!("a line")
    };
    let (p, q) = (
        plane.project(p3(-20.0, 0.0, 10.0)),
        plane.project(p3(20.0, 0.0, 10.0)),
    );
    assert!(
        (near(a, p) && near(b, q)) || (near(a, q) && near(b, p)),
        "{a} {b}"
    );
    assert_eq!(sketch_now.links[0].kind, LinkKind::Intersection);
    // Associative like a projection.
    assert!(s.run("exit_sketch"));
    set_length(&mut s, pad, 12.0);
    let SketchEntity::Line { a, .. } = sketch(&s, sk).elements[0].curve else {
        panic!("a line")
    };
    assert!(
        near(a, plane.project(p3(-20.0, 0.0, 12.0))) || near(a, plane.project(p3(20.0, 0.0, 12.0)))
    );
}

#[test]
fn an_edge_and_a_plane_intersect_to_a_point_and_a_line() {
    let (mut s, pad) = block();
    let sk = sketch_on(&mut s, "xy plane");
    assert!(s.run("intersect_3d"));
    let e = edge_between(&s, pad, p3(-20.0, -10.0, 0.0), p3(-20.0, -10.0, 10.0));
    s.click_sub(pad, e, false);
    s.click(id_of(&s, "yz plane"), true);
    s.ok();
    let elements = &sketch(&s, sk).elements;
    match elements[0].curve.clone() {
        SketchEntity::Point { p } => assert!(near(p, v(-20.0, -10.0))),
        other => panic!("a point: {other:?}"),
    }
    match elements[1].curve.clone() {
        SketchEntity::Line { a, b } => {
            // Along the y axis, centred on the origin.
            assert!(a.x.abs() < EPS && b.x.abs() < EPS);
            assert!((a.distance(b) - 2.0 * crate::projection::PLANE_LINE_HALF).abs() < EPS);
            assert!((a + b).length() < EPS);
        }
        other => panic!("a line: {other:?}"),
    }
    // A plane meets the sketch plane in an infinite line: no end points, never
    // part of a profile.
    assert!(elements[1].infinite);
    assert!(elements[1].points().is_empty());
}

#[test]
fn a_cylinder_normal_to_the_sketch_intersects_to_its_circle() {
    let (mut s, pad) = cylinder();
    let sk = sketch_on(&mut s, "xy plane");
    assert!(s.run("intersect_3d"));
    let side = face_where(&s, pad, DVec3::ZERO, DVec3::ZERO);
    s.click_sub(pad, side, false);
    s.ok();
    match sketch(&s, sk).elements[0].curve.clone() {
        SketchEntity::Circle { center, radius } => {
            assert!(near(center, v(0.0, 0.0)) && (radius - 5.0).abs() < EPS);
        }
        other => panic!("a circle: {other:?}"),
    }
}

#[test]
fn intersections_that_make_no_sketch_element_are_refused() {
    let (mut s, pad) = cylinder();
    sketch_on(&mut s, "xy plane");
    assert!(s.run("intersect_3d"));
    // The top cap is parallel to the sketch plane.
    s.click_sub(
        pad,
        face_where(&s, pad, DVec3::Z, p3(0.0, 0.0, 10.0)),
        false,
    );
    assert_eq!(note(&s), FieldValue::Info("err_x3d_parallel"));
    // Nor does its edge reach it.
    s.click_sub(pad, circle_at(&s, pad, 10.0), false);
    assert_eq!(note(&s), FieldValue::Info("err_x3d_none"));
    // A vertex is not taken at all.
    let solid = &s.cx.build.shape(pad).unwrap().solid;
    if !solid.vertices.is_empty() {
        assert!(!s.pickable(&s.sub_item(pad, SubRef::Vertex(0)).unwrap()));
    }
    s.ok();
    let sk = s.cx.active_sketch.unwrap();
    assert!(sketch(&s, sk).elements.is_empty());
}

// ---- Snapping to the solid ---------------------------------------------------

/// The block and a sketch on its top face, and a corner of the face away from
/// the sketch origin. Snap to 3D is off by default (SmartPick finds the
/// sketch's own elements only); the tests of the 3D snap turn it on.
fn snap_3d_on(s: &mut Session) {
    if s.checked("snap_3d") == Some(false) {
        assert!(s.run("snap_3d"));
    }
    assert_eq!(s.checked("snap_3d"), Some(true));
}

#[test]
fn snap_to_3d_is_off_by_default() {
    let s = Session::new();
    assert_eq!(s.checked("snap_3d"), Some(false));
    assert!(!s.options().snap_3d);
}

fn on_top_face() -> (Session, FeatureId, DVec2) {
    let (s, pad) = block();
    on_top_of(s, pad, p3(0.0, 0.0, 10.0))
}

/// The same on the top of `pad`, which has the point `at`.
fn on_top_of(mut s: Session, pad: FeatureId, at: DVec3) -> (Session, FeatureId, DVec2) {
    s.click_empty();
    assert!(s.run("sketch"));
    let top = face_where(&s, pad, DVec3::Z, at);
    s.click_sub(pad, top, false);
    let sk = s.cx.active_sketch.expect("in the Sketcher");
    snap_3d_on(&mut s);
    let c = s.snap_candidates();
    assert_eq!(c.sketch, Some(sk));
    assert_eq!(c.corners.len(), 4, "the corners of the support face");
    assert_eq!(c.edges.len(), 4, "its edges");
    let corner = c
        .corners
        .iter()
        .map(|x| x.0)
        .find(|p| p.length() > 5.0)
        .expect("a corner away from the origin");
    (s, sk, corner)
}

/// Drawing updates the model at every point; the edges to snap to are
/// gathered once while the solids stay (free-form edges took up to a second
/// per point). A new solid gives them anew.
#[test]
fn drawing_keeps_the_gathered_edges_until_the_solid_changes() {
    let (mut s, _, corner) = on_top_face();
    let held = s.snap_candidates().edges.as_ptr();
    assert!(s.run("line"));
    s.point(corner * 0.5, 0.0);
    s.point(corner * 0.5 + v(0.37, 0.41), 0.0);
    assert_eq!(s.snap_candidates().edges.as_ptr(), held);
    s.cancel();
    assert!(s.run("exit_sketch"));
    assert!(s.snap_candidates().edges.is_empty());
}

#[test]
fn a_click_near_a_corner_of_the_face_only_places_the_point() {
    let (mut s, sk, corner) = on_top_face();
    assert!(s.run("line"));
    let (at, target) = s.snap_hit(corner + v(0.3, 0.2), 1.0);
    assert!(near(at, corner));
    assert!(matches!(
        target,
        crate::session_projection::SnapTarget::Corner(_)
    ));
    let undo_before = s.cx.doc.undo_depth();
    s.point(corner + v(0.3, 0.2), 1.0);
    s.point(corner * 0.5 + v(0.37, 0.41), 0.0);
    assert_eq!(s.cx.doc.undo_depth(), undo_before + 1, "one undo step");
    // The point is placed on the corner; nothing is projected and
    // nothing ties the line to the solid.
    let sketch_now = sketch(&s, sk);
    assert!(sketch_now.links.is_empty());
    assert_eq!(sketch_now.elements.len(), 1, "only the line");
    let line = sketch_now.elements[0].id;
    assert!(
        matches!(sketch_now.elements[0].curve, SketchEntity::Line { a, .. } if near(a, corner))
    );
    assert!(sketch_now
        .constraints
        .iter()
        .all(|c| !c.kind.refs().contains(&Ref::start(line))));
    // A second line from the same corner snaps to the first line's start.
    assert!(s.run("line"));
    s.point(corner + v(-0.2, 0.1), 1.0);
    s.point(corner * 0.5 + v(-3.3, 1.7), 0.0);
    let second = sketch(&s, sk).elements[1].id;
    assert!(sketch(&s, sk).constraints.iter().any(|c| c.kind
        == ConstraintKind::Coincident {
            a: Ref::start(second),
            b: Ref::start(line)
        }));
    assert!(sketch(&s, sk).links.is_empty());
    assert!(s.run("undo"));
    assert!(s.run("undo"));
    assert!(sketch(&s, sk).elements.is_empty());
    assert!(s.run("redo"));
    assert_eq!(sketch(&s, sk).elements.len(), 1);
}

/// The middle of an edge wins over the edge, a corner over the middle.
#[test]
fn a_click_near_the_middle_of_an_edge_takes_the_middle() {
    use crate::session_projection::SnapTarget;
    // Beside the axes: a middle that lies on one is taken on the axis.
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    let pad = block_on(&mut s, xy, v(5.0, 5.0), v(45.0, 25.0), 10.0);
    let (mut s, sk, _) = on_top_of(s, pad, p3(25.0, 15.0, 10.0));
    let SketchEntity::Line { a, b } = s.snap_candidates().edges[0].0 else {
        panic!("a line edge")
    };
    assert_eq!(s.snap_candidates().middles.len(), 4);
    let middle = 0.5 * (a + b);
    let near_it = middle + (b - a).normalize() * 0.4;
    let (at, target) = s.snap_hit(near_it, 0.5);
    assert!(near(at, middle), "{at}");
    assert!(matches!(target, SnapTarget::Middle(_)));
    assert!(s.run("point"));
    s.point(near_it, 0.5);
    let now = sketch(&s, sk);
    assert!(now.links.is_empty() && now.constraints.is_empty());
    assert!(matches!(now.elements[0].curve, SketchEntity::Point { p } if near(p, middle)));
}

#[test]
fn a_click_on_an_edge_only_places_the_point_on_it() {
    let (mut s, sk, _) = on_top_face();
    let (edge, _) = s.snap_candidates().edges[0].clone();
    let SketchEntity::Line { a, b } = edge else {
        panic!("a line edge")
    };
    let at = |t: f64| a + (b - a) * t;
    let off = (b - a).perp().normalize() * 0.2;
    assert!(s.run("point"));
    s.point(at(0.37) + off, 0.5);
    assert!(s.run("point"));
    s.point(at(0.71) - off, 0.5);
    let sketch_now = sketch(&s, sk);
    assert!(sketch_now.links.is_empty(), "no projection");
    assert!(sketch_now.constraints.is_empty(), "no constraint");
    let on_edge: Vec<DVec2> = sketch_now
        .elements
        .iter()
        .map(|e| match e.curve {
            SketchEntity::Point { p } => p,
            ref other => panic!("a point: {other:?}"),
        })
        .collect();
    assert!(near(on_edge[0], at(0.37)) && near(on_edge[1], at(0.71)));
    // Esc after a snapped first click leaves nothing behind.
    assert!(s.run("line"));
    let (edge, _) = s.snap_candidates().edges[2].clone();
    let undo_before = s.cx.doc.undo_depth();
    s.point(edge_mid(&edge), 0.5);
    s.cancel();
    assert!(sketch(&s, sk).links.is_empty());
    assert_eq!(sketch(&s, sk).elements.len(), 2);
    assert_eq!(s.cx.doc.undo_depth(), undo_before);
}

/// A housing's side wall: the front face of the block, sketched with a bolt
/// circle whose rim is clicked near the face's edge and bolt holes on it. The
/// edge only places the rim; the holes lie on the bolt circle; nothing is
/// projected and the sketch stays consistent.
#[test]
fn a_bolt_circle_near_an_edge_of_a_side_face_stays_consistent() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("sketch"));
    let front = face_where(&s, pad, -DVec3::Y, p3(0.0, -10.0, 5.0));
    s.click_sub(pad, front, false);
    let sk = s.cx.active_sketch.expect("in the Sketcher");
    snap_3d_on(&mut s);
    let corners: Vec<DVec2> = s.snap_candidates().corners.iter().map(|c| c.0).collect();
    assert_eq!(corners.len(), 4);
    let centre = corners.iter().copied().sum::<DVec2>() / 4.0;
    // The nearest edge of the face is 5 from its centre (the wall is 10 high).
    let (edge, _) = s
        .snap_candidates()
        .edges
        .iter()
        .min_by(|a, b| {
            let d = |e: &SketchEntity| crate::geom2::distance(e, centre);
            d(&a.0).total_cmp(&d(&b.0))
        })
        .unwrap()
        .clone();
    let foot = crate::geom2::nearest_point(&edge, centre);
    let out = (foot - centre).normalize();
    assert!((foot.distance(centre) - 5.0).abs() < 1e-9);
    // Off the middle, where the sketch origin lies on the edge.
    let side = out.perp();
    let centre = centre + side * 8.0;
    // The bolt circle: centre clicked at the middle, rim 0.3 short of the
    // edge with a pick distance of 0.5, so the rim snaps to the edge.
    assert!(s.run("circle"));
    s.point(centre, 0.0);
    s.point(centre + out * 4.7, 0.5);
    let bolt = sketch(&s, sk).elements.last().unwrap().id;
    let SketchEntity::Circle { radius, .. } = sketch(&s, sk).element(bolt).unwrap().curve else {
        panic!("a circle")
    };
    assert!(
        (radius - 5.0).abs() < 1e-9,
        "the rim is on the edge: {radius}"
    );
    assert!(sketch(&s, sk).links.is_empty(), "no projection");
    // Three bolt holes of radius 1, their centres clicked on the bolt circle.
    for k in 0..3 {
        let a = std::f64::consts::TAU * f64::from(k) / 3.0 + 0.4;
        let on = centre + (out * a.cos() + side * a.sin()) * 5.0;
        assert!(s.run("circle"));
        s.point(on + out * 0.1, 0.5);
        s.point(on + out * 0.1 + side * 1.0, 0.0);
        let hole = sketch(&s, sk).elements.last().unwrap().id;
        assert!(
            sketch(&s, sk).constraints.iter().any(|c| c.kind
                == ConstraintKind::Coincident {
                    a: Ref::center(hole),
                    b: Ref::curve(bolt)
                }),
            "hole {k} sits on the bolt circle"
        );
    }
    let sketch_now = sketch(&s, sk);
    assert!(sketch_now.links.is_empty());
    let on_bolt = sketch_now
        .constraints
        .iter()
        .filter(|c| c.kind.refs().contains(&Ref::curve(bolt)))
        .count();
    assert_eq!(on_bolt, 3, "only the holes refer to the bolt circle");
    let solved = s.sketch_solved.as_ref().unwrap();
    assert!(solved.redundant.is_empty() && solved.conflicting.is_empty());
    assert_ne!(solved.status, kangal_solve::Status::Inconsistent);
    assert!(s.run("exit_sketch"));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
}

fn edge_mid(e: &SketchEntity) -> DVec2 {
    match *e {
        SketchEntity::Line { a, b } => (a + b) * 0.5,
        _ => panic!("a line"),
    }
}

#[test]
fn snap_to_3d_off_makes_no_projection() {
    let (mut s, sk, corner) = on_top_face();
    assert_eq!(s.checked("snap_3d"), Some(true));
    assert!(s.run("snap_3d"));
    assert_eq!(s.checked("snap_3d"), Some(false));
    assert!(s.run("point"));
    s.point(corner + v(0.3, 0.2), 1.0);
    assert!(sketch(&s, sk).links.is_empty());
    // The option is the default of a new session.
    let mut o = s.options().clone();
    o.snap_3d = false;
    let mut t = Session::new();
    t.set_options(o);
    assert_eq!(t.checked("snap_3d"), Some(false));
}

// ---- The journal and the file ------------------------------------------------

#[test]
fn the_journal_replays_projections_and_snaps() {
    let (mut s, sk, corner) = on_top_face();
    assert!(s.run("line"));
    s.point(corner + v(0.3, 0.2), 1.0);
    s.point(corner * 0.5 + v(0.37, 0.41), 0.0);
    assert!(s.run("exit_sketch"));
    let pad = id_of(&s, "Pad.1");
    let side = sketch_on(&mut s, "zx plane");
    assert!(s.run("project_3d"));
    let e = edge_between(&s, pad, p3(-20.0, -10.0, 10.0), p3(20.0, -10.0, 10.0));
    s.click_sub(pad, e, false);
    s.ok();
    let id = sketch(&s, side).elements[0].id;
    s.click_element(id, false);
    assert!(s.run("sketch_isolate"));
    assert!(s.run("exit_sketch"));
    let journal = crate::journal::Journal::parse(&s.journal().text()).expect("it reads back");
    let mut t = Session::new();
    let result = t.replay(&journal);
    assert_eq!(result.failure, None);
    assert_eq!(
        serde_json::to_string(&s.cx.doc.state).unwrap(),
        serde_json::to_string(&t.cx.doc.state).unwrap()
    );
    assert!(sketch(&t, sk).links.is_empty(), "snaps project nothing");
}

#[test]
fn links_survive_save_and_open() {
    let (s, _, sk) = projected_edge();
    let text = s.cx.doc.to_json_at(None);
    assert!(text.contains(&format!("\"version\": {FORMAT_VERSION}")));
    assert!(text.contains("\"links\""));
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(sketch(&t, sk), sketch(&s, sk));
    assert!(t.cx.build.errors.is_empty());
    assert!(!t.cx.doc.is_modified(), "opening moves nothing");
}

#[test]
fn a_link_to_an_element_the_sketch_does_not_have_is_a_file_error() {
    let (s, _, sk) = projected_edge();
    let mut file: serde_json::Value = serde_json::from_str(&s.cx.doc.to_json_at(None)).unwrap();
    let features = file["document"]["features"].as_array_mut().unwrap();
    let f = features
        .iter_mut()
        .find(|f| f["id"] == sk.0)
        .expect("the sketch");
    f["kind"]["Sketch"]["links"][0]["element"] = 99.into();
    let err = Document::read(&file.to_string()).unwrap_err();
    assert_eq!(err.problem.map(|p| p.key()), Some("chk_bad_link"));
}

// ---- A saved part --------------------------------------------------------------

#[test]
fn the_sample_keeps_its_links() {
    let text = include_str!("../../../kangal-core/tests/samples/projections.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    // Pad.2, on the projected outline of Pad.1 and 4 high in its 10, adds nothing.
    let idle = [(id_of(&s, "Pad.2"), "warn_adds_nothing")];
    assert_eq!(s.cx.build.errors, idle);
    let links = |name: &str| sketch(&s, id_of(&s, name)).links.clone();
    assert_eq!(links("Sketch.2").len(), 2);
    let side = links("Sketch.3");
    assert_eq!(side.len(), 3, "a projection, two intersections");
    assert_eq!(
        side.iter()
            .filter(|l| l.kind == LinkKind::Intersection)
            .count(),
        2
    );
    assert_eq!(links("Sketch.4").len(), 4);
    assert!(s.cx.build.shape(id_of(&s, "Pad.2")).is_some());
    // Opening is no modification.
    assert!(!s.cx.doc.is_modified());
    assert!(s
        .cx
        .doc
        .state
        .features
        .iter()
        .any(|f| matches!(&f.kind, FeatureKind::Sketch(k) if k.links.is_empty())));
}

/// A projected circle may become an arc and back (the faces round its edge cut
/// it open or close it again) while nothing holds the arc's ends; a line never
/// turns into a circle.
#[test]
fn a_projected_circle_turns_into_an_arc_only_while_its_ends_are_free() {
    let circle = SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 5.0,
    };
    let arc = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(5.0, 0.0),
        end: v(0.0, 5.0),
    };
    let line = SketchEntity::Line {
        a: v(0.0, 0.0),
        b: v(1.0, 0.0),
    };
    let mut sk = Sketch::new(crate::sketch::Support::Plane(FeatureId(1)));
    let point = sk.add(SketchEntity::Point { p: v(0.0, 0.0) });
    let e = sk.add(arc.clone());
    sk.constrain(ConstraintKind::Coincident {
        a: Ref::start(point),
        b: Ref::center(e),
    });
    assert!(crate::projection::may_turn(&sk, e, &arc, &circle));
    assert!(crate::projection::may_turn(&sk, e, &circle, &arc));
    assert!(!crate::projection::may_turn(&sk, e, &line, &circle));
    let mut held = sk.clone();
    held.constrain(ConstraintKind::Coincident {
        a: Ref::start(point),
        b: Ref::end(e),
    });
    assert!(!crate::projection::may_turn(&held, e, &arc, &circle));
}
