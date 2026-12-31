// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface Design options (docs/design/gsd-options-3.md), driven
//! through the session like a user: Planes Between over a base plate, the plane
//! type Between, Translate Point to point, Rotate's Axis and two elements and
//! Three points modes, Repeat object after OK (the fins of an impeller), a
//! Polyline with a radius per corner.

use crate::command::{FieldValue, Pick, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::SubRef;
use crate::operations::{Motion, Moved};
use crate::reference::{PlaneDef, Resolved};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::geom::Plane;

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
}

/// A sketch on the plane `plane` holding `curves`. Leaves the Sketcher.
fn sketch_on(s: &mut Session, plane: FeatureId, curves: &[SketchEntity]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(plane, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    id
}

fn sketch_of(s: &mut Session, plane: &str, curves: &[SketchEntity]) -> FeatureId {
    let p = id_of(s, plane);
    sketch_on(s, p, curves)
}

/// OK, accepted; the new feature.
#[track_caller]
fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    let id = match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    };
    s.click_empty();
    id
}

fn field(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("a dialog")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no field {key}"))
        .value
}

fn filled(s: &Session, key: &str) -> Option<Pick> {
    match field(s, key) {
        FieldValue::Slot { filled, .. } => filled,
        other => panic!("{key} is {other:?}"),
    }
}

fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

#[track_caller]
fn near3(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} is not {b}");
}

/// The plane feature `id` is now.
fn plane_of(s: &Session, id: FeatureId) -> Plane {
    let kind = s.cx.doc.feature(id).unwrap().kind.clone();
    match crate::reference::resolve_now(&s.cx.doc, &s.cx.build, &kind) {
        Ok(Resolved::Plane(p)) => p,
        other => panic!("{other:?}"),
    }
}

/// The height of the horizontal plane `id`.
fn height(s: &Session, id: FeatureId) -> f64 {
    let p = plane_of(s, id);
    assert!(p.normal().cross(DVec3::Z).length() < 1e-9, "horizontal");
    p.origin.z
}

/// The Between planes of the document, in tree order.
fn between_planes(s: &Session) -> Vec<FeatureId> {
    s.cx.doc
        .state
        .features
        .iter()
        .filter(|f| matches!(f.kind, FeatureKind::RefPlane(PlaneDef::Between { .. })))
        .map(|f| f.id)
        .collect()
}

/// A plate padded from a rectangle `a`-`b` on the xy plane, `h` up.
fn plate(s: &mut Session, a: DVec2, b: DVec2, h: f64) -> FeatureId {
    let p = [a, v(b.x, a.y), b, v(a.x, b.y)];
    let curves: Vec<SketchEntity> = (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect();
    let sketch = sketch_of(s, "xy plane", &curves);
    assert!(s.run("pad"));
    s.click(sketch, false);
    s.set_field("f_length", FieldValue::Length(h));
    ok(s)
}

/// The top face of `pad`.
fn top_of(s: &Session, pad: FeatureId) -> usize {
    s.cx.build
        .shape(pad)
        .expect("a body")
        .faces
        .iter()
        .position(|n| n.feature == pad && n.role == crate::naming::Role::EndCap)
        .expect("the pad's top")
}

/// A plane `offset` from the xy plane.
fn plane_at(s: &mut Session, offset: f64) -> FeatureId {
    let xy = id_of(s, "xy plane");
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(offset));
    ok(s)
}

/// A reference point by coordinates.
fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    ok(s)
}

#[test]
fn planes_between_spreads_planes_between_two_faces_of_a_duct_and_they_follow_the_faces() {
    let mut s = Session::new();
    // A base plate 10 thick and a flange plane 100 up: the stations of a
    // duct between them.
    let pad = plate(&mut s, v(-30.0, -20.0), v(30.0, 20.0), 10.0);
    let flange = plate_plane(&mut s);
    assert!(s.run("gsd_planes_between"));
    assert_eq!(s.error, None, "the dialog opens with empty boxes");
    assert_eq!(filled(&s, "f_pb_plane1"), None);
    // OK with empty boxes says what is missing; the dialog stays.
    s.ok();
    assert_eq!(s.error, Some("err_pb_missing"));
    assert!(s.active_id().is_some());
    let top = top_of(&s, pad);
    s.click_sub(pad, SubRef::Face(top), false);
    assert!(filled(&s, "f_pb_plane1").is_some());
    s.click(flange, false);
    assert_eq!(filled(&s, "f_pb_plane2"), Some(Pick::Feature(flange)));
    s.set_field(
        "f_pb_instances",
        FieldValue::Integer {
            value: 2,
            min: 1,
            max: 1000,
        },
    );
    assert!(s.preview.is_some(), "the planes are previewed");
    let first = ok(&mut s);
    let planes = between_planes(&s);
    assert_eq!(planes.len(), 2);
    assert_eq!(planes[0], first);
    assert_eq!(s.cx.doc.feature(first).unwrap().name, "Plane.2");
    near(height(&s, planes[0]), 40.0);
    near(height(&s, planes[1]), 70.0);
    // One undo step takes both planes away; redo brings them back.
    assert!(s.run("undo"));
    assert_eq!(between_planes(&s), vec![]);
    assert!(s.run("redo"));
    assert_eq!(between_planes(&s), planes);
    // A boss sketched on the lower station.
    let boss = sketch_on(
        &mut s,
        planes[0],
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 8.0,
        }],
    );
    // The flange moves up: the stations and the sketch follow.
    s.activate(flange);
    s.set_field("f_pl_offset", FieldValue::Length(130.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    near(height(&s, planes[0]), 50.0);
    near(height(&s, planes[1]), 90.0);
    let sk_plane = crate::build::sketch_plane(&s.cx.doc, &s.cx.build, boss).unwrap();
    near(sk_plane.origin.z, 50.0);
    // Redefine a station: type Between, its ratio.
    s.activate(planes[1]);
    assert_eq!(field(&s, "f_pl_type"), choice_of(&s, "f_pl_type", 11));
    s.set_field("f_pl_ratio", FieldValue::Number(0.75));
    s.ok();
    assert_eq!(s.error, None);
    near(height(&s, planes[1]), 10.0 + 0.75 * 120.0);
    // Undo the new ratio, redo it.
    assert!(s.run("undo"));
    near(height(&s, planes[1]), 90.0);
    assert!(s.run("redo"));
    // Save and open.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    near(height(&t, planes[0]), 50.0);
    near(height(&t, planes[1]), 100.0);
}

/// Plane.1, 100 above the xy plane.
fn plate_plane(s: &mut Session) -> FeatureId {
    plane_at(s, 100.0)
}

/// A Choice row's value with `selected`, as the dialog shows it.
fn choice_of(s: &Session, key: &str, selected: usize) -> FieldValue {
    match field(s, key) {
        FieldValue::Choice { options, .. } => FieldValue::Choice { options, selected },
        other => panic!("{key} is {other:?}"),
    }
}

#[test]
fn a_between_plane_of_planes_at_an_angle_halves_the_angle() {
    let mut s = Session::new();
    let (xy, yz) = (id_of(&s, "xy plane"), id_of(&s, "yz plane"));
    assert!(s.run("ref_plane"));
    s.set_field("f_pl_type", choice(11));
    s.click(xy, false);
    s.click(yz, false);
    s.set_field("f_pl_ratio", FieldValue::Number(0.5));
    let p = ok(&mut s);
    let plane = plane_of(&s, p);
    // Through the y axis, the normal halfway between z and x.
    near3(plane.normal(), DVec3::new(1.0, 0.0, 1.0).normalize());
    near(plane.normal().dot(plane.origin), 0.0);
    near3(plane.x.cross(DVec3::Y), DVec3::ZERO);
    // A third of the way: 30 degrees from the xy plane.
    let third = crate::reference::plane_between(&Plane::XY, &Plane::YZ, 1.0 / 3.0);
    near(third.normal().angle_between(DVec3::Z), 30f64.to_radians());
    // Parallel planes facing each other: the normals are turned to agree,
    // the plane lies at the share of the distance.
    let a = Plane::XY;
    let b = Plane {
        origin: DVec3::new(3.0, 4.0, 12.0),
        x: DVec3::X,
        y: -DVec3::Y,
    };
    let mid = crate::reference::plane_between(&a, &b, 0.25);
    near(mid.origin.z, 3.0);
    near3(mid.normal(), DVec3::Z);
    // The same plane twice is refused in Planes Between.
    assert!(s.run("gsd_planes_between"));
    s.click(xy, false);
    s.click(xy, false);
    s.ok();
    assert_eq!(s.error, Some("err_pb_same_plane"));
    s.cancel();
}

/// A wall: an L of lines on the xy plane extruded 20 up.
fn wall(s: &mut Session) -> FeatureId {
    let sk = sketch_of(
        s,
        "xy plane",
        &[
            line(v(0.0, 0.0), v(0.0, 30.0)),
            line(v(0.0, 30.0), v(40.0, 30.0)),
        ],
    );
    s.click(sk, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
    ok(s)
}

fn sheet(s: &Session, f: FeatureId) -> &Solid {
    assert_eq!(s.cx.build.error(f), None);
    let shape = s.cx.build.shape(f).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Sheet));
    &shape.solid
}

fn bounds(s: &Session, f: FeatureId) -> (DVec3, DVec3) {
    crate::body::bounds(sheet(s, f)).unwrap()
}

#[test]
fn translate_point_to_point_and_rotate_by_elements_and_three_points_place_walls() {
    let mut s = Session::new();
    let w = wall(&mut s);
    let a = point_at(&mut s, DVec3::new(0.0, 0.0, 0.0));
    let b = point_at(&mut s, DVec3::new(30.0, 20.0, 5.0));
    // Translate, Point to point: the element, then the two points.
    assert!(s.run("gsd_translate"));
    s.set_field("f_tr_mode", choice(1));
    assert!(s
        .dialog()
        .unwrap()
        .iter()
        .all(|f| f.key != "f_tr_distance" && f.key != "f_tr_x"));
    s.click(w, false);
    s.click(a, false);
    s.click(b, false);
    assert!(filled(&s, "f_tr_start").is_some() && filled(&s, "f_tr_end").is_some());
    let moved = ok(&mut s);
    assert_eq!(s.cx.doc.feature(moved).unwrap().name, "Translat.1");
    near3(bounds(&s, moved).0, DVec3::new(30.0, 20.0, 5.0));
    near3(bounds(&s, moved).1, DVec3::new(70.0, 50.0, 25.0));
    // Redefinition shows the mode and the points; the end point moves.
    s.activate(moved);
    assert_eq!(field(&s, "f_tr_mode"), choice_of(&s, "f_tr_mode", 1));
    assert_eq!(filled(&s, "f_tr_end"), Some(Pick::Feature(b)));
    s.cancel();
    s.activate(b);
    s.set_field("f_pt_x", FieldValue::Length(-50.0));
    s.ok();
    assert_eq!(s.error, None);
    near(bounds(&s, moved).0.x, -50.0);

    // Rotate, Three points: a quarter turn about the z axis through the
    // origin, from +x to +y.
    let px = point_at(&mut s, DVec3::new(10.0, 0.0, 0.0));
    let py = point_at(&mut s, DVec3::new(0.0, 10.0, 0.0));
    assert!(s.run("gsd_rotate"));
    s.set_field("f_rot_mode", choice(2));
    assert!(s.dialog().unwrap().iter().all(|f| f.key != "f_rot_angle"));
    s.click(w, false);
    s.click(px, false);
    s.click(a, false);
    s.click(py, false);
    let turned = ok(&mut s);
    let (lo, hi) = bounds(&s, turned);
    near3(lo, DVec3::new(-30.0, 0.0, 0.0));
    near3(hi, DVec3::new(0.0, 40.0, 20.0));
    match &s.cx.doc.feature(turned).unwrap().kind {
        FeatureKind::Moved(Moved {
            motion: Motion::Rotation(r),
            ..
        }) => {
            assert_eq!(r.mode, crate::doc::RotationMode::ThreePoints);
            assert_eq!(r.elements.len(), 3);
        }
        other => panic!("{other:?}"),
    }

    // Rotate, Axis and two elements: about the wall's vertical edge at the
    // origin, from the zx plane to the yz plane.
    let solid = sheet(&s, w).clone();
    let edge = solid
        .edges
        .iter()
        .position(|e| {
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            p.truncate().length() < 1e-9 && q.truncate().length() < 1e-9
        })
        .expect("the vertical edge at the origin");
    let (zx, yz) = (id_of(&s, "zx plane"), id_of(&s, "yz plane"));
    assert!(s.run("gsd_rotate"));
    s.set_field("f_rot_mode", choice(1));
    s.click(w, false);
    s.click_sub(w, SubRef::Edge(edge), false);
    assert!(filled(&s, "f_rot_axis").is_some());
    s.click(zx, false);
    s.click(yz, false);
    assert!(filled(&s, "f_rot_second").is_some());
    let by_planes = ok(&mut s);
    let (lo, hi) = bounds(&s, by_planes);
    // A quarter turn one way or the other.
    let size = hi - lo;
    near3(size, DVec3::new(30.0, 40.0, 20.0));
    assert_eq!(s.cx.build.errors, vec![]);
    // Save and open keep the modes.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    near3(bounds(&t, turned).0, DVec3::new(-30.0, 0.0, 0.0));
}

/// A z axis: a reference line through the origin along the xy plane's
/// normal.
fn z_axis(s: &mut Session) -> FeatureId {
    let o = point_at(s, DVec3::ZERO);
    let xy = id_of(s, "xy plane");
    assert!(s.run("ref_line"));
    s.set_field("f_ln_type", choice(1));
    s.click(o, false);
    s.click(xy, false);
    ok(s)
}

#[test]
fn repeat_object_after_ok_turns_an_impeller_fin_round_its_hub() {
    let mut s = Session::new();
    // A fin: a radial line on the xy plane from r = 10 to 40, extruded
    // 15 up (a blade surface), turned round the z axis.
    let sk = sketch_of(&mut s, "xy plane", &[line(v(10.0, 0.0), v(40.0, 0.0))]);
    s.click(sk, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(15.0));
    let fin = ok(&mut s);
    let axis = z_axis(&mut s);
    assert!(s.run("gsd_rotate"));
    s.click(fin, false);
    s.click(axis, false);
    s.set_field("f_rot_angle", FieldValue::Angle(45f64.to_radians()));
    // Repeat object after OK: the instance count shows once it is checked.
    assert!(s
        .dialog()
        .unwrap()
        .iter()
        .all(|f| f.key != "f_gsd_instances"));
    s.set_field("f_gsd_repeat", FieldValue::Bool(true));
    s.set_field(
        "f_gsd_instances",
        FieldValue::Integer {
            value: 6,
            min: 1,
            max: 1000,
        },
    );
    let first = ok(&mut s);
    let rotates: Vec<FeatureId> =
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Moved(_)))
            .map(|f| f.id)
            .collect();
    assert_eq!(rotates.len(), 7);
    assert_eq!(rotates[0], first);
    assert_eq!(s.cx.build.errors, vec![]);
    // Each instance turns the one before it.
    for w in rotates.windows(2) {
        match &s.cx.doc.feature(w[1]).unwrap().kind {
            FeatureKind::Moved(m) => {
                assert_eq!(m.element, crate::doc::Reference::Plane(w[0]))
            }
            other => panic!("{other:?}"),
        }
    }
    // The seventh is 7 x 45 = 315 degrees round: its far end at angle -45.
    let far = |s: &Session, f: FeatureId| {
        sheet(s, f)
            .vertices
            .iter()
            .copied()
            .max_by(|a, b| a.truncate().length().total_cmp(&b.truncate().length()))
            .unwrap()
    };
    let end = far(&s, rotates[6]);
    near(end.truncate().length(), 40.0);
    near(end.y.atan2(end.x), -45f64.to_radians());
    // Redefine the first: the others keep their own 45 degrees and move
    // with it (30 + 6 x 45 = 300 degrees).
    s.activate(first);
    s.set_field("f_rot_angle", FieldValue::Angle(30f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    let end = far(&s, rotates[6]);
    near(end.y.atan2(end.x), -60f64.to_radians());
    // The first OK was one undo step: two undos leave no rotate.
    assert!(s.run("undo"));
    assert!(s.run("undo"));
    assert!(s
        .cx
        .doc
        .state
        .features
        .iter()
        .all(|f| !matches!(f.kind, FeatureKind::Moved(_))));
}

fn wire(s: &Session, f: FeatureId) -> &Solid {
    assert_eq!(s.cx.build.error(f), None);
    let shape = s.cx.build.shape(f).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Wire));
    &shape.solid
}

fn wire_length(s: &Session, f: FeatureId) -> f64 {
    wire(s, f)
        .edges
        .iter()
        .map(|e| kangal_kernel::wireframe::length(&e.curve, e.t0, e.t1))
        .sum()
}

/// A Polyline round a bracket's outline: four points, Corner 2 with a
/// radius of 5 and Corner 3 of 8, the others sharp.
fn bracket_outline(s: &mut Session) -> (FeatureId, [FeatureId; 4]) {
    let p = [
        point_at(s, DVec3::new(0.0, 0.0, 0.0)),
        point_at(s, DVec3::new(40.0, 0.0, 0.0)),
        point_at(s, DVec3::new(40.0, 30.0, 0.0)),
        point_at(s, DVec3::new(0.0, 30.0, 0.0)),
    ];
    assert!(s.run("gsd_polyline"));
    for q in p {
        s.click(q, false);
    }
    // Corners of an open polyline: points 2 and 3.
    match field(s, "f_gsd_corner") {
        FieldValue::Integer { min, max, .. } => assert_eq!((min, max), (2, 3)),
        other => panic!("{other:?}"),
    }
    let int = |value| FieldValue::Integer {
        value,
        min: 2,
        max: 3,
    };
    s.set_field("f_gsd_corner", int(2));
    s.set_field("f_gsd_corner_radius", FieldValue::Length(5.0));
    s.set_field("f_gsd_corner", int(3));
    assert_eq!(field(s, "f_gsd_corner_radius"), FieldValue::Length(0.0));
    s.set_field("f_gsd_corner_radius", FieldValue::Length(8.0));
    (ok(s), p)
}

#[test]
fn a_polyline_takes_a_radius_per_corner() {
    let mut s = Session::new();
    let (poly, _) = bracket_outline(&mut s);
    let quarter = std::f64::consts::FRAC_PI_2;
    let expected = 40.0 + 30.0 + 40.0 - 2.0 * 5.0 - 2.0 * 8.0 + quarter * (5.0 + 8.0);
    near(wire_length(&s, poly), expected);
    assert_eq!(wire(&s, poly).edges.len(), 5);
    // Redefine: the corners are kept; the polyline's own radius rounds the
    // others (none on an open one's ends).
    s.activate(poly);
    s.set_field(
        "f_gsd_corner",
        FieldValue::Integer {
            value: 2,
            min: 2,
            max: 3,
        },
    );
    assert_eq!(field(&s, "f_gsd_corner_radius"), FieldValue::Length(5.0));
    // Closed: four corners, the first and last get the polyline's radius.
    s.set_field("f_gsd_closed", FieldValue::Bool(true));
    s.set_field("f_gsd_radius", FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    let closed = 2.0 * (40.0 + 30.0) - 2.0 * (5.0 + 8.0 + 2.0 + 2.0) + quarter * (5.0 + 8.0 + 4.0);
    near(wire_length(&s, poly), closed);
    // Save and open keep the corners.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    near(wire_length(&t, poly), closed);
    match &t.cx.doc.feature(poly).unwrap().kind {
        FeatureKind::Polyline(x) => assert_eq!(x.radii(), vec![2.0, 5.0, 8.0, 2.0]),
        other => panic!("{other:?}"),
    }
    // A radius too large for a run is refused with the reason, no wire.
    s.activate(poly);
    s.set_field(
        "f_gsd_corner",
        FieldValue::Integer {
            value: 2,
            min: 1,
            max: 4,
        },
    );
    s.set_field("f_gsd_corner_radius", FieldValue::Length(60.0));
    s.ok();
    assert!(s.error.is_some(), "refused");
    s.cancel();
}

/// The sample opens with its planes, polyline and moves.
#[test]
fn the_sample_keeps_its_planes_polyline_and_moves() {
    let text = include_str!("../../../kangal-core/tests/samples/planes_and_moves.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert_eq!(s.cx.build.errors, vec![]);
    let planes = between_planes(&s);
    assert_eq!(planes.len(), 3);
    near(height(&s, planes[1]), 55.0);
    let poly = id_of(&s, "Polyline.1");
    assert_eq!(wire(&s, poly).edges.len(), 5);
    let second = id_of(&s, "Translat.2");
    near(bounds(&s, second).0.z, 50.0);
}
