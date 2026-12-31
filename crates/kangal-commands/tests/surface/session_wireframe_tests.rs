// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wireframe of Surface Design: circles, polylines,
//! intersections, projections, boundaries and extracts driven through the
//! session like a user, on realistic parts (a duct path with bends, a revolved
//! bottle, a bracket wall), edited, undone, saved and opened.

use crate::command::{FieldValue, Pick, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::SubRef;
use crate::reference::Resolved;
use crate::session::Session;
use crate::sketch::{ElementRole, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::check::check_wire;
use kangal_kernel::surface::Surface;
use kangal_kernel::wireframe::length;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn p3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * (1.0 + b.abs()), "{a} vs {b}");
}

fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

/// Makes box `key` the one the next pick fills.
fn activate_box(s: &mut Session, key: &str) {
    s.set_field(
        key,
        FieldValue::Slot {
            filled: Some(Pick::Several(2)),
            active: true,
        },
    );
}

fn field(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("a dialog")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no field {key}"))
        .value
}

/// A reference point by coordinates.
fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(s);
    s.click_empty();
    id
}

/// OK, accepted; the new feature.
fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    let id = last(s);
    s.click_empty();
    id
}

/// The wire `feature` made, checked.
fn wire(s: &Session, feature: FeatureId) -> &Solid {
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Wire));
    assert_eq!(check_wire(&shape.solid), Ok(()));
    &shape.solid
}

fn wire_length(s: &Session, feature: FeatureId) -> f64 {
    wire(s, feature)
        .edges
        .iter()
        .map(|e| length(&e.curve, e.t0, e.t1))
        .sum()
}

/// A sketch on `plane` holding `curves` and, when given, an Axis line.
fn sketch_of(
    s: &mut Session,
    plane: &str,
    curves: &[SketchEntity],
    axis: Option<(DVec2, DVec2)>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let p = id_of(s, plane);
    s.click(p, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    if let Some((a, b)) = axis {
        let e = sk.add(SketchEntity::Line { a, b });
        sk.set_role(e, ElementRole::Axis);
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    id
}

/// A bottle surface turned about the model y axis: a bottom from the
/// axis, the wall (radius 30 up to 80), a tangent shoulder arc, a cone and
/// the neck (radius 10 from 100 to 120).
fn bottle(s: &mut Session) -> FeatureId {
    let line = |a, b| SketchEntity::Line { a, b };
    let curves = [
        line(v(0.0, 0.0), v(30.0, 0.0)),
        line(v(30.0, 0.0), v(30.0, 80.0)),
        SketchEntity::Arc {
            center: v(20.0, 80.0),
            start: v(30.0, 80.0),
            end: v(20.0, 90.0),
        },
        line(v(20.0, 90.0), v(10.0, 100.0)),
        line(v(10.0, 100.0), v(10.0, 120.0)),
    ];
    let sketch = sketch_of(s, "xy plane", &curves, Some((v(0.0, -10.0), v(0.0, 130.0))));
    s.click(sketch, false);
    assert!(s.run("gsd_revolve"));
    ok(s)
}

/// A bracket wall: the open profile up 30, across 40, down 20 drawn on the
/// xy plane, extruded 20.
fn bracket_wall(s: &mut Session) -> FeatureId {
    let line = |a, b| SketchEntity::Line { a, b };
    let curves = [
        line(v(0.0, 0.0), v(0.0, 30.0)),
        line(v(0.0, 30.0), v(40.0, 30.0)),
        line(v(40.0, 30.0), v(40.0, 10.0)),
    ];
    let sketch = sketch_of(s, "xy plane", &curves, None);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    ok(s)
}

/// The duct path: four points with bends, as reference points.
fn duct_points(s: &mut Session) -> Vec<FeatureId> {
    [
        p3(0.0, 0.0, 0.0),
        p3(40.0, 0.0, 0.0),
        p3(40.0, 40.0, 0.0),
        p3(40.0, 40.0, 30.0),
    ]
    .into_iter()
    .map(|p| point_at(s, p))
    .collect()
}

/// A polyline through `points` with corner `radius`.
fn polyline(s: &mut Session, points: &[FeatureId], radius: f64) -> FeatureId {
    assert!(s.run("gsd_polyline"));
    for &p in points {
        s.click(p, false);
    }
    s.set_field("f_gsd_radius", FieldValue::Length(radius));
    ok(s)
}

#[test]
fn a_duct_path_polyline_through_points_with_corner_radii_follows_its_points() {
    let mut s = Session::new();
    let pts = duct_points(&mut s);
    // The dialog opens at once with an empty box; OK says what is missing.
    assert!(s.run("gsd_polyline"));
    assert_eq!(s.error, None);
    assert_eq!(
        s.prompt(),
        "Select the points in order (a point again takes it out)"
    );
    s.ok();
    assert_eq!(s.error, Some("err_gsd_missing"));
    s.error = None;
    for &p in &pts {
        s.click(p, false);
    }
    assert!(matches!(
        field(&s, "f_gsd_points"),
        FieldValue::Slot {
            filled: Some(Pick::Several(4)),
            ..
        }
    ));
    // A point clicked again leaves the list; clicked once more, it is last.
    s.click(pts[3], false);
    s.click(pts[3], false);
    s.set_field("f_gsd_radius", FieldValue::Length(5.0));
    assert!(s.preview.is_some(), "the wire is previewed");
    let poly = ok(&mut s);
    assert_eq!(s.cx.doc.feature(poly).unwrap().name, "Polyline.1");
    // In a new geometrical set (a body was in work), a wire of 5 curves.
    let set = id_of(&s, "Geometrical Set.1");
    assert_eq!(s.cx.doc.container_of(poly), Some(set));
    assert_eq!(wire(&s, poly).edges.len(), 5);
    near(wire_length(&s, poly), 90.0 + 5.0 * PI);
    // A radius that does not fit refuses OK and says where.
    s.activate(poly);
    s.set_field("f_gsd_radius", FieldValue::Length(30.0));
    assert!(matches!(field(&s, "f_gsd_state"), FieldValue::Text));
    s.ok();
    assert_eq!(s.error, Some("err_gsd_polyline_radius"));
    s.error = None;
    s.cancel();
    near(wire_length(&s, poly), 90.0 + 5.0 * PI);
    // Moving a point moves the polyline: the last point 10 higher.
    s.activate(pts[3]);
    s.set_field("f_pt_z", FieldValue::Length(40.0));
    s.ok();
    assert_eq!(s.cx.build.error(poly), None);
    near(wire_length(&s, poly), 100.0 + 5.0 * PI);
    // A deleted point breaks it, with the usual diagnosis.
    s.cx.doc.delete_with(pts[1], false);
    s.rebuild();
    assert_eq!(s.cx.build.error(poly), Some("err_ref_missing"));
}

#[test]
fn circles_by_center_and_radius_center_and_point_and_three_points() {
    let mut s = Session::new();
    let c = point_at(&mut s, p3(0.0, 0.0, 50.0));
    let q = point_at(&mut s, p3(20.0, 0.0, 50.0));
    let xy = id_of(&s, "xy plane");
    // Center and radius: the centre, then the support.
    assert!(s.run("gsd_circle"));
    assert_eq!(
        s.prompt(),
        "Select a point: a vertex, a reference point or a sketch point"
    );
    // A plane in the Center box is not a point: the box stays empty.
    s.click(xy, false);
    assert!(matches!(
        field(&s, "f_gsd_center"),
        FieldValue::Slot { filled: None, .. }
    ));
    s.click(c, false);
    s.click(xy, false);
    s.set_field("f_gsd_radius", FieldValue::Length(12.0));
    let ring = ok(&mut s);
    assert_eq!(s.cx.doc.feature(ring).unwrap().name, "Circle.1");
    near(wire_length(&s, ring), TAU * 12.0);
    let e = &wire(&s, ring).edges[0];
    near(e.eval(e.t0).z, 50.0);
    // An arc of a quarter turn.
    s.activate(ring);
    s.set_field("f_gsd_whole", FieldValue::Bool(false));
    s.set_field("f_gsd_start", FieldValue::Angle(0.0));
    s.set_field("f_gsd_end", FieldValue::Angle(FRAC_PI_2));
    s.ok();
    near(wire_length(&s, ring), 6.0 * PI);
    // Center and point: the radius is the point's distance.
    assert!(s.run("gsd_circle"));
    s.set_field("f_gsd_circle_type", choice(1));
    s.click(c, false);
    s.click(xy, false);
    s.click(q, false);
    let through = ok(&mut s);
    near(wire_length(&s, through), TAU * 20.0);
    // Three points: a whole circle through them; on one line, refused.
    let a = point_at(&mut s, p3(10.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(0.0, 10.0, 0.0));
    let d = point_at(&mut s, p3(-10.0, 0.0, 0.0));
    let e = point_at(&mut s, p3(30.0, 0.0, 0.0));
    assert!(s.run("gsd_circle"));
    s.set_field("f_gsd_circle_type", choice(2));
    s.click(a, false);
    s.click(e, false);
    s.click(d, false);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_circle_line"));
    s.error = None;
    activate_box(&mut s, "f_gsd_point2");
    s.click(b, false);
    let three = ok(&mut s);
    near(wire_length(&s, three), TAU * 10.0);
    // As an arc: from the first through the second to the third.
    s.activate(three);
    s.set_field("f_gsd_whole", FieldValue::Bool(false));
    s.ok();
    near(wire_length(&s, three), PI * 10.0);
    let e = &wire(&s, three).edges[0];
    let mid = e.eval(0.5 * (e.t0 + e.t1));
    assert!(mid.distance(p3(0.0, 10.0, 0.0)) < 1e-9, "{mid}");
}

#[test]
fn planes_cut_the_revolved_bottle_into_circles_and_its_profile() {
    let mut s = Session::new();
    let rev = bottle(&mut s);
    // A plane 40 up the axis: the offset of the zx plane.
    let zx = id_of(&s, "zx plane");
    assert!(s.run("ref_plane"));
    s.click(zx, false);
    s.set_field("f_pl_offset", FieldValue::Length(40.0));
    let up = ok(&mut s);
    assert!(s.run("gsd_intersection"));
    s.click(rev, false);
    s.click(up, false);
    assert!(s.preview.is_some());
    let ring = ok(&mut s);
    assert_eq!(s.cx.doc.feature(ring).unwrap().name, "Intersect.1");
    near(wire_length(&s, ring), TAU * 30.0);
    // The plane through the axis: the profile on both sides.
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_intersection"));
    s.click(rev, false);
    s.click(xy, false);
    let profile = ok(&mut s);
    let side = 80.0 + 5.0 * PI + 200f64.sqrt() + 20.0;
    near(wire_length(&s, profile), 60.0 + 2.0 * side);
    // Moving the plane moves the circle: into the neck.
    s.activate(up);
    s.set_field("f_pl_offset", FieldValue::Length(110.0));
    s.ok();
    near(wire_length(&s, ring), TAU * 10.0);
    // Above the bottle nothing is left: the feature says so.
    s.activate(up);
    s.set_field("f_pl_offset", FieldValue::Length(140.0));
    s.ok();
    assert_eq!(s.cx.build.error(ring), Some("err_gsd_no_result"));
    // Two planes, or two curves, are refused in the dialog.
    assert!(s.run("gsd_intersection"));
    s.click(xy, false);
    s.click(zx, false);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_isect_unbounded"));
    s.error = None;
    s.cancel();
    s.click_empty();
    // A curve with itself: where they run together, the curve (curve-curve
    // intersections).
    assert!(s.run("gsd_intersection"));
    s.click(profile, false);
    s.click(profile, false);
    let same = ok(&mut s);
    near(wire_length(&s, same), 60.0 + 2.0 * side);
}

#[test]
fn a_duct_path_projects_onto_the_bottle_and_a_point_along_a_direction() {
    let mut s = Session::new();
    let rev = bottle(&mut s);
    let a = point_at(&mut s, p3(60.0, 20.0, -20.0));
    let b = point_at(&mut s, p3(60.0, 60.0, 20.0));
    let path = polyline(&mut s, &[a, b], 0.0);
    assert!(s.run("gsd_projection"));
    s.click(path, false);
    activate_box(&mut s, "f_gsd_support");
    s.click(rev, false);
    let on = ok(&mut s);
    assert_eq!(s.cx.doc.feature(on).unwrap().name, "Project.1");
    // On the bottle's wall all along.
    for e in &wire(&s, on).edges {
        for k in 0..=50 {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 50.0);
            assert!((p.x.hypot(p.z) - 30.0).abs() <= 2e-4, "{p}");
            assert!((20.0 - 1e-6..=60.0 + 1e-6).contains(&p.y), "{p}");
        }
    }
    // A point dropped onto the bottle along the z axis (the xy plane's
    // normal): the nearer side.
    let c = point_at(&mut s, p3(5.0, 40.0, 60.0));
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_projection"));
    s.set_field("f_gsd_project_type", choice(1));
    s.click(c, false);
    activate_box(&mut s, "f_gsd_support");
    s.click(rev, false);
    activate_box(&mut s, "f_gsd_direction");
    // It has to be given: nothing says that it may stay empty.
    assert!(!s.prompt().contains("empty"), "{}", s.prompt());
    s.click(xy, false);
    let dropped = ok(&mut s);
    let shape = s.cx.build.shape(dropped).unwrap();
    assert_eq!(shape.solid.kind(), Some(BodyKind::Point));
    let p = shape.solid.vertices[0];
    assert!(p.distance(p3(5.0, 40.0, 875f64.sqrt())) < 1e-9, "{p}");
    // A point and a curve together: one feature per
    // element, in one undo step.
    let count = |s: &Session| {
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Projection(_)))
            .count()
    };
    assert_eq!(count(&s), 2);
    assert!(s.run("gsd_projection"));
    s.click(c, false);
    s.click(path, false);
    activate_box(&mut s, "f_gsd_support");
    s.click(xy, false);
    let first = ok(&mut s);
    assert_eq!(count(&s), 4);
    assert_eq!(s.cx.doc.feature(first).unwrap().name, "Project.3");
    let second = id_of(&s, "Project.4");
    assert_eq!(
        s.cx.build.shape(first).unwrap().solid.kind(),
        Some(BodyKind::Point)
    );
    assert_eq!(
        s.cx.build.shape(second).unwrap().solid.kind(),
        Some(BodyKind::Wire)
    );
    assert!(s.cx.doc.undo());
    s.rebuild();
    assert_eq!(count(&s), 2);
}

#[test]
fn the_boundary_of_a_bracket_wall_whole_and_from_one_edge() {
    let mut s = Session::new();
    let wall = bracket_wall(&mut s);
    assert!(s.run("gsd_boundary"));
    s.click(wall, false);
    let rim = ok(&mut s);
    assert_eq!(wire(&s, rim).edges.len(), 8);
    near(wire_length(&s, rim), 2.0 * 90.0 + 2.0 * 20.0);
    // From the bottom edge of the first face: alone without propagation
    // or with tangent continuity (the corners are sharp), the whole rim
    // with point continuity.
    let solid = &s.cx.build.shape(wall).unwrap().solid;
    let bottom = solid
        .free_edges()
        .into_iter()
        .find(|&e| {
            let ed = &solid.edges[e];
            ed.eval(0.5 * (ed.t0 + ed.t1)).distance(p3(0.0, 15.0, 0.0)) < 1e-9
        })
        .unwrap();
    let inner = (0..solid.edges.len())
        .find(|e| !solid.free_edges().contains(e))
        .unwrap();
    // A whole surface: the propagation is greyed.
    assert!(s.run("gsd_boundary"));
    assert!(!s.field_enabled("f_gsd_propagation"), "empty box");
    s.click(wall, false);
    assert!(!s.field_enabled("f_gsd_propagation"), "a whole surface");
    s.cancel();
    for (propagation, edges) in [(1, 8), (2, 1), (3, 1)] {
        assert!(s.run("gsd_boundary"));
        s.click_sub(wall, SubRef::Edge(bottom), false);
        assert!(s.field_enabled("f_gsd_propagation"), "an edge");
        s.set_field("f_gsd_propagation", choice(propagation));
        let from = ok(&mut s);
        assert_eq!(wire(&s, from).edges.len(), edges, "{propagation}");
    }
    assert!(s.run("gsd_boundary"));
    s.click_sub(wall, SubRef::Edge(inner), false);
    s.set_field("f_gsd_propagation", choice(1));
    s.ok();
    assert_eq!(s.error, Some("err_gsd_boundary_not_free"));
}

#[test]
fn extract_with_tangent_propagation_follows_the_bottle_shoulder() {
    let mut s = Session::new();
    let rev = bottle(&mut s);
    let solid = &s.cx.build.shape(rev).unwrap().solid;
    let body_wall = solid
        .faces
        .iter()
        .position(|f| matches!(&f.surface, Surface::Cylinder(c) if (c.radius - 30.0).abs() < 1e-9))
        .unwrap();
    // The order: Point, Tangent, No propagation.
    for (propagation, faces) in [(2, 1), (1, 2), (0, 5)] {
        assert!(s.run("gsd_extract"));
        s.click_sub(rev, SubRef::Face(body_wall), false);
        s.set_field("f_gsd_propagation", choice(propagation));
        let copy = ok(&mut s);
        let shape = s.cx.build.shape(copy).unwrap();
        assert_eq!(shape.solid.kind(), Some(BodyKind::Sheet));
        assert_eq!(shape.solid.faces.len(), faces, "{propagation}");
        // The propagation is stored: redefinition shows it.
        match &s.cx.doc.feature(copy).unwrap().kind {
            FeatureKind::Extract(x) => assert_eq!(x.elements.len(), 1),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_point_on_a_polyline_and_a_plane_normal_to_it() {
    let mut s = Session::new();
    let pts = duct_points(&mut s);
    let poly = polyline(&mut s, &pts, 5.0);
    // Point on curve at half the polyline's length: 10 up its second run.
    assert!(s.run("ref_point"));
    s.set_field("f_pt_type", choice(1));
    s.click(poly, false);
    s.set_field("f_pt_measure", choice(1));
    s.set_field("f_pt_ratio", FieldValue::Number(0.5));
    let half = ok(&mut s);
    match s.cx.build.resolved(half) {
        Some(Resolved::Point(p)) => assert!(p.distance(p3(40.0, 15.0, 0.0)) < 1e-6, "{p}"),
        other => panic!("{other:?} {:?}", s.cx.build.error(half)),
    }
    // A plane normal to the polyline at its middle.
    assert!(s.run("ref_plane"));
    s.set_field("f_pl_type", choice(7));
    s.click(poly, false);
    let normal = ok(&mut s);
    match s.cx.build.resolved(normal) {
        Some(Resolved::Plane(p)) => {
            assert!(
                p.origin.distance(p3(40.0, 15.0, 0.0)) < 1e-6,
                "{}",
                p.origin
            );
            assert!(p.normal().cross(DVec3::Y).length() < 1e-9, "{}", p.normal());
        }
        other => panic!("{other:?} {:?}", s.cx.build.error(normal)),
    }
}

#[test]
fn wireframe_features_round_trip_through_undo_redo_save_open_and_redefinition() {
    let mut s = Session::new();
    let pts = duct_points(&mut s);
    let poly = polyline(&mut s, &pts, 5.0);
    let rev = bottle(&mut s);
    assert!(s.run("gsd_boundary"));
    s.click(rev, false);
    let rim = ok(&mut s);
    // The neck's rim: a circle of radius 10 (the bottom is closed by its
    // disc).
    near(wire_length(&s, rim), TAU * 10.0);
    // Undo removes the boundary, redo brings it back.
    assert!(s.cx.doc.undo());
    s.rebuild();
    assert!(s.cx.doc.feature(rim).is_none());
    assert!(s.cx.doc.redo());
    s.rebuild();
    near(wire_length(&s, rim), TAU * 10.0);
    // Saved and opened: the same features, the same wires.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(t.cx.doc.state, s.cx.doc.state);
    near(wire_length(&t, poly), 90.0 + 5.0 * PI);
    near(wire_length(&t, rim), TAU * 10.0);
    // Redefined: sharp corners.
    t.activate(poly);
    assert_eq!(t.active_id(), Some("gsd_polyline"));
    assert!(matches!(
        field(&t, "f_gsd_points"),
        FieldValue::Slot {
            filled: Some(Pick::Several(4)),
            ..
        }
    ));
    t.set_field("f_gsd_radius", FieldValue::Length(0.0));
    t.ok();
    assert_eq!(t.error, None);
    near(wire_length(&t, poly), 110.0);
}

#[test]
fn the_surface_tab_holds_the_wireframe_and_the_operations() {
    let s = Session::new();
    let wireframe = crate::ribbon::ribbon_group("tb_wireframe").unwrap();
    assert_eq!(
        wireframe.commands,
        [
            "insert_geometrical_set",
            "gsd_circle",
            "gsd_polyline",
            "gsd_spline",
            "gsd_table_curve",
            "gsd_helix",
            "gsd_spiral",
            "gsd_spine",
            "gsd_parallel",
            "gsd_curve_offset_3d",
            "gsd_corner",
            "gsd_connect",
            "gsd_intersection",
            "gsd_projection",
            "gsd_combine",
            "gsd_reflect_line",
            "gsd_isoparametric",
            "gsd_develop",
            "gsd_curve_smooth",
            "gsd_extremum",
            "gsd_extremum_polar",
            "gsd_repetition",
            "know_law"
        ]
    );
    let operations = crate::ribbon::ribbon_group("tb_gsd_operations").unwrap();
    assert_eq!(
        operations.commands,
        [
            "gsd_join",
            "gsd_healing",
            "gsd_disassemble",
            "gsd_split",
            "gsd_trim",
            "gsd_untrim",
            "gsd_boundary",
            "gsd_extract",
            "gsd_near",
            "gsd_translate",
            "gsd_rotate",
            "gsd_symmetry",
            "gsd_scaling",
            "gsd_pattern",
            "gsd_deform",
            "gsd_invert",
            "gsd_shape_fillet",
            "gsd_edge_fillet",
            "gsd_extrapolate"
        ]
    );
    // SKETCH and REFERENCE are the SOLID tab's own groups, shown in both.
    let pd = crate::workbench::workbench(crate::workbench::WorkbenchId::PartDesign);
    let in_tab = |tab: &str, group: &str| {
        pd.tabs
            .iter()
            .find(|t| t.name == tab)
            .is_some_and(|t| t.toolbars.iter().any(|g| g.name == group))
    };
    for group in ["tb_sketcher", "tb_reference"] {
        assert!(in_tab("tab_solid", group) && in_tab("tab_surface", group));
    }
    // Listed once among the workbench's groups.
    let names: Vec<_> = pd.groups().iter().map(|g| g.name).collect();
    assert_eq!(names.iter().filter(|n| **n == "tb_reference").count(), 1);
    drop(s);
}

/// A whole part: a duct polyline, a circle, a revolved
/// bottle cut by a plane, a path projected onto it, its boundary and an
/// extract with tangent propagation.
fn whole_part() -> Session {
    let mut s = Session::new();
    let pts = duct_points(&mut s);
    polyline(&mut s, &pts, 5.0);
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_circle"));
    s.click(pts[2], false);
    s.click(xy, false);
    s.set_field("f_gsd_whole", FieldValue::Bool(false));
    s.set_field("f_gsd_end", FieldValue::Angle(FRAC_PI_2));
    ok(&mut s);
    let rev = bottle(&mut s);
    let zx = id_of(&s, "zx plane");
    assert!(s.run("ref_plane"));
    s.click(zx, false);
    s.set_field("f_pl_offset", FieldValue::Length(40.0));
    let up = ok(&mut s);
    assert!(s.run("gsd_intersection"));
    s.click(rev, false);
    s.click(up, false);
    ok(&mut s);
    let a = point_at(&mut s, p3(60.0, 20.0, -20.0));
    let b = point_at(&mut s, p3(60.0, 60.0, 20.0));
    let path = polyline(&mut s, &[a, b], 0.0);
    assert!(s.run("gsd_projection"));
    s.click(path, false);
    activate_box(&mut s, "f_gsd_support");
    s.click(rev, false);
    ok(&mut s);
    assert!(s.run("gsd_boundary"));
    s.click(rev, false);
    ok(&mut s);
    let solid = &s.cx.build.shape(rev).unwrap().solid;
    let body_wall = solid
        .faces
        .iter()
        .position(|f| matches!(&f.surface, Surface::Cylinder(c) if (c.radius - 30.0).abs() < 1e-9))
        .unwrap();
    assert!(s.run("gsd_extract"));
    s.click_sub(rev, SubRef::Face(body_wall), false);
    s.set_field("f_gsd_propagation", choice(1));
    ok(&mut s);
    assert_eq!(s.cx.build.errors, vec![]);
    s
}

#[test]
fn a_saved_part_keeps_its_wireframe() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    near(wire_length(&s, id_of(&s, "Polyline.1")), 90.0 + 5.0 * PI);
    near(wire_length(&s, id_of(&s, "Intersect.1")), TAU * 30.0);
    // A quarter arc of the default radius 10.
    near(wire_length(&s, id_of(&s, "Circle.1")), 5.0 * PI);
}

/// A Rib takes a polyline of Surface Design as its center curve,
/// picked in the tree (the whole wire) or as one of its curves in the view (the
/// wire through it).
#[test]
fn a_rib_follows_a_polyline_as_its_center_curve() {
    let mut s = Session::new();
    let pts: Vec<FeatureId> = [p3(0.0, 0.0, 0.0), p3(50.0, 0.0, 0.0), p3(50.0, 0.0, 30.0)]
        .into_iter()
        .map(|p| point_at(&mut s, p))
        .collect();
    let poly = polyline(&mut s, &pts, 10.0);
    near(wire_length(&s, poly), 60.0 + 5.0 * PI);
    let body = s.cx.doc.main_body().unwrap();
    s.click(body, false);
    assert!(s.run("define_in_work_object"));
    let circle = SketchEntity::Circle {
        center: DVec2::ZERO,
        radius: 4.0,
    };
    let profile = sketch_of(&mut s, "yz plane", &[circle], None);
    let volume = |s: &Session| {
        let rib = id_of(s, "Rib.1");
        assert_eq!(
            s.cx.doc.body_of(rib),
            Some(body),
            "the rib goes into PartBody"
        );
        assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
        let shape = s.cx.build.shape(body).expect("PartBody has material");
        crate::measure::solid_properties(&shape.solid)
            .unwrap()
            .volume
    };
    for in_view in [false, true] {
        s.click(profile, false);
        assert!(s.run("rib"));
        if in_view {
            s.click_sub(poly, SubRef::Edge(1), false);
        } else {
            s.click(poly, false);
        }
        s.ok();
        assert_eq!(s.error, None, "the rib (picked in the view: {in_view})");
        s.click_empty();
        // Pappus: the disc R4 along the polyline.
        near(volume(&s), 16.0 * PI * (60.0 + 5.0 * PI));
        assert!(s.cx.doc.undo());
        s.rebuild();
    }
}

/// A Rib takes a reference Line as its center curve, picked in the tree,
/// as any wireframe line is taken (found building a bicycle frame:
/// "Select the center curve" stayed after the click on Line.1).
#[test]
fn a_rib_follows_a_reference_line_as_its_center_curve() {
    let mut s = Session::new();
    let a = point_at(&mut s, p3(0.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(60.0, 0.0, 0.0));
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_line"));
    let line = ok(&mut s);
    s.click_empty();
    let body = s.cx.doc.main_body().unwrap();
    s.click(body, false);
    assert!(s.run("define_in_work_object"));
    let circle = SketchEntity::Circle {
        center: DVec2::ZERO,
        radius: 4.0,
    };
    let profile = sketch_of(&mut s, "yz plane", &[circle], None);
    s.click(profile, false);
    assert!(s.run("rib"));
    s.click(line, false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let shape = s.cx.build.shape(body).expect("PartBody has material");
    let volume = crate::measure::solid_properties(&shape.solid)
        .unwrap()
        .volume;
    // The disc R4 along the 60 long line.
    near(volume, 16.0 * PI * 60.0);
}
