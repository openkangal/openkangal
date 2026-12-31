// SPDX-License-Identifier: AGPL-3.0-or-later
//! Geometrical sets and reference elements (docs/design/features.md §16):
//! every Point, Line and Plane type with its exact geometry and its
//! refusals, the In Work Object, solid features refused in a set, the use
//! of the elements by other features, the update, the tree operations,
//! hiding, files and the journal.

use crate::command::{FieldValue, Pick, SelItem};
use crate::commands::{REF_LINE_TYPES, REF_PLANE_TYPES, REF_POINT_TYPES};
use crate::doc::{Document, FeatureId, FeatureKind, Reference, FORMAT_VERSION};
use crate::naming::SubRef;
use crate::reference::Resolved;
use crate::session::Session;
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;

const EPS: f64 = 1e-9;

pub(crate) fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

pub(crate) fn p3(x: f64, y: f64, z: f64) -> DVec3 {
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

fn names(s: &Session) -> Vec<String> {
    s.cx.doc
        .state
        .features
        .iter()
        .map(|f| f.name.clone())
        .collect()
}

fn same(a: DVec3, b: DVec3) -> bool {
    a.abs_diff_eq(b, EPS)
}

pub(crate) fn point(s: &Session, id: FeatureId) -> DVec3 {
    match s.cx.build.resolved(id) {
        Some(Resolved::Point(p)) => p,
        other => panic!("not a point: {other:?} ({:?})", s.cx.build.error(id)),
    }
}

pub(crate) fn line(s: &Session, id: FeatureId) -> (DVec3, DVec3) {
    match s.cx.build.resolved(id) {
        Some(Resolved::Line { start, end }) => (start, end),
        other => panic!("not a line: {other:?} ({:?})", s.cx.build.error(id)),
    }
}

fn plane(s: &Session, id: FeatureId) -> Plane {
    match s.cx.build.resolved(id) {
        Some(Resolved::Plane(p)) => p,
        other => panic!("not a plane: {other:?} ({:?})", s.cx.build.error(id)),
    }
}

fn same_plane(p: Plane, origin: DVec3, x: DVec3, y: DVec3) -> bool {
    same(p.origin, origin) && same(p.x, x) && same(p.y, y)
}

/// Starts `tool` with the type `ty` chosen.
pub(crate) fn start(s: &mut Session, tool: &str, ty: usize) {
    s.click_empty();
    assert!(s.run(tool), "{tool} starts");
    let (key, options) = match tool {
        "ref_point" => ("f_pt_type", REF_POINT_TYPES),
        "ref_line" => ("f_ln_type", REF_LINE_TYPES),
        _ => ("f_pl_type", REF_PLANE_TYPES),
    };
    s.set_field(
        key,
        FieldValue::Choice {
            options,
            selected: ty,
        },
    );
}

/// OK, which must be accepted; the new element.
pub(crate) fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    last(s)
}

/// A point by coordinates from the origin.
pub(crate) fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    start(s, "ref_point", 0);
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    ok(s)
}

/// A rectangle sketch on the plane feature `on`, padded `length`.
fn block_on(s: &mut Session, on: FeatureId, a: DVec2, b: DVec2, length: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(on, false);
    assert!(s.cx.active_sketch.is_some(), "the support was accepted");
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

/// The block [0, 40] x [0, 20] x [0, 10] in PartBody.
fn block() -> (Session, FeatureId) {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    let pad = block_on(&mut s, xy, v(0.0, 0.0), v(40.0, 20.0), 10.0);
    (s, pad)
}

/// The vertex of the solid showing `feature` at `p`.
fn vertex_at(s: &Session, feature: FeatureId, p: DVec3) -> SubRef {
    let shape = s.cx.build.shape(feature).unwrap();
    let v = shape
        .solid
        .vertices
        .iter()
        .position(|q| same(*q, p))
        .unwrap_or_else(|| panic!("no vertex at {p}"));
    SubRef::Vertex(v)
}

/// The edge of the solid showing `feature` between `a` and `b`, and its
/// start (the end at its first parameter).
fn edge_between(s: &Session, feature: FeatureId, a: DVec3, b: DVec3) -> (SubRef, DVec3) {
    let shape = s.cx.build.shape(feature).unwrap();
    let e = shape
        .solid
        .edges
        .iter()
        .position(|e| {
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            (same(p, a) && same(q, b)) || (same(p, b) && same(q, a))
        })
        .expect("an edge");
    let edge = &shape.solid.edges[e];
    (SubRef::Edge(e), edge.eval(edge.t0))
}

/// The face of `feature`'s solid whose plane has normal `n` and contains `p`.
fn face_at(s: &Session, feature: FeatureId, n: DVec3, p: DVec3) -> SubRef {
    let shape = s.cx.build.shape(feature).unwrap();
    let f = shape
        .solid
        .faces
        .iter()
        .position(|f| {
            f.plane()
                .is_some_and(|q| same(q.normal(), n) && q.normal().dot(p - q.origin).abs() < EPS)
        })
        .expect("a face");
    SubRef::Face(f)
}

// ---- Points ------------------------------------------------------------------

#[test]
fn point_by_coordinates_from_the_origin_and_from_a_reference_point() {
    let mut s = Session::new();
    let a = point_at(&mut s, p3(10.0, -5.0, 2.5));
    assert!(same(point(&s, a), p3(10.0, -5.0, 2.5)));
    assert_eq!(s.cx.doc.feature(a).unwrap().name, "Point.1");
    // From the reference point: the selected point fills the box.
    s.click(a, false);
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(1.0));
    s.set_field("f_pt_z", FieldValue::Length(-2.5));
    let b = ok(&mut s);
    assert!(same(point(&s, b), p3(11.0, -5.0, 0.0)));
    // It follows its reference.
    s.activate(a);
    s.set_field("f_pt_y", FieldValue::Length(5.0));
    s.ok();
    assert!(same(point(&s, b), p3(11.0, 5.0, 0.0)));
}

#[test]
fn point_on_a_straight_edge_by_distance_ratio_and_reversed() {
    let (mut s, pad) = block();
    let (edge, from) = edge_between(&s, pad, p3(0.0, 0.0, 10.0), p3(40.0, 0.0, 10.0));
    let to = if same(from, p3(0.0, 0.0, 10.0)) {
        p3(40.0, 0.0, 10.0)
    } else {
        p3(0.0, 0.0, 10.0)
    };
    start(&mut s, "ref_point", 1);
    s.click_sub(pad, edge, false);
    s.set_field("f_pt_distance", FieldValue::Length(10.0));
    let a = ok(&mut s);
    assert!(same(point(&s, a), from + (to - from).normalize() * 10.0));
    start(&mut s, "ref_point", 1);
    s.click_sub(pad, edge, false);
    s.set_field("f_pt_distance", FieldValue::Length(10.0));
    s.set_field("f_pt_reversed", FieldValue::Bool(true));
    let b = ok(&mut s);
    assert!(same(point(&s, b), to + (from - to).normalize() * 10.0));
    start(&mut s, "ref_point", 1);
    s.click_sub(pad, edge, false);
    s.set_field(
        "f_pt_measure",
        FieldValue::Choice {
            options: crate::commands::CURVE_MEASURES,
            selected: 1,
        },
    );
    s.set_field("f_pt_ratio", FieldValue::Number(0.25));
    let c = ok(&mut s);
    assert!(same(point(&s, c), from.lerp(to, 0.25)));
}

#[test]
fn point_on_a_curve_beyond_its_end_is_refused_with_a_reason() {
    let (mut s, pad) = block();
    let (edge, _) = edge_between(&s, pad, p3(0.0, 0.0, 10.0), p3(40.0, 0.0, 10.0));
    start(&mut s, "ref_point", 1);
    s.click_sub(pad, edge, false);
    s.set_field("f_pt_distance", FieldValue::Length(41.0));
    assert!(s
        .field_text("f_ref_state")
        .contains("beyond the ends of the curve"));
    s.ok();
    assert_eq!(s.error, Some("err_point_off_curve"));
    assert_eq!(s.active_id(), Some("ref_point"), "the dialog stays");
}

#[test]
fn point_on_a_reference_line_and_on_a_circular_edge() {
    let mut s = Session::new();
    let a = point_at(&mut s, p3(0.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(0.0, 30.0, 40.0));
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(b, false);
    let l = ok(&mut s);
    start(&mut s, "ref_point", 1);
    s.click(l, false);
    s.set_field("f_pt_distance", FieldValue::Length(25.0));
    let p = ok(&mut s);
    assert!(same(point(&s, p), p3(0.0, 15.0, 20.0)));
    // A cylinder: a circle of radius 5 at (60, 0) padded 10.
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(id_of(&s, "xy plane"), false);
    assert!(s.run("circle"));
    s.point(v(60.0, 0.0), 0.0);
    s.point(v(65.0, 0.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    let cyl = last(&s);
    let shape = s.cx.build.shape(cyl).unwrap();
    let e = shape
        .solid
        .edges
        .iter()
        .position(|e| {
            matches!(e.curve, kangal_kernel::curve::Curve::Circle(c) if (c.center.z - 10.0).abs() < EPS)
        })
        .expect("the top circle");
    let edge = &shape.solid.edges[e];
    let half = edge.eval((edge.t0 + edge.t1) / 2.0);
    start(&mut s, "ref_point", 1);
    s.click_sub(cyl, SubRef::Edge(e), false);
    s.set_field(
        "f_pt_measure",
        FieldValue::Choice {
            options: crate::commands::CURVE_MEASURES,
            selected: 1,
        },
    );
    s.set_field("f_pt_ratio", FieldValue::Number(0.5));
    let q = ok(&mut s);
    assert!(same(point(&s, q), half), "half way round the circle");
    // The centre of the same edge.
    start(&mut s, "ref_point", 3);
    s.click_sub(cyl, SubRef::Edge(e), false);
    let c = ok(&mut s);
    assert!(same(point(&s, c), p3(60.0, 0.0, 10.0)));
    // The cylindrical face: a point on its axis.
    let shape = s.cx.build.shape(cyl).unwrap();
    let f = shape
        .solid
        .faces
        .iter()
        .position(|f| matches!(f.surface, kangal_kernel::brep::Surface::Cylinder(_)))
        .unwrap();
    start(&mut s, "ref_point", 3);
    s.click_sub(cyl, SubRef::Face(f), false);
    let axis = ok(&mut s);
    let q = point(&s, axis);
    assert!((q.x - 60.0).abs() < EPS && q.y.abs() < EPS);
}

#[test]
fn point_on_a_plane_from_the_origin_and_from_a_reference_point() {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    start(&mut s, "ref_point", 2);
    s.click(xy, false);
    s.set_field("f_pt_h", FieldValue::Length(3.0));
    s.set_field("f_pt_v", FieldValue::Length(4.0));
    let a = ok(&mut s);
    assert!(same(point(&s, a), p3(3.0, 4.0, 0.0)));
    let r = point_at(&mut s, p3(10.0, 10.0, 50.0));
    let yz = id_of(&s, "yz plane");
    start(&mut s, "ref_point", 2);
    s.click(yz, false);
    s.click(r, false);
    s.set_field("f_pt_h", FieldValue::Length(1.0));
    s.set_field("f_pt_v", FieldValue::Length(2.0));
    let b = ok(&mut s);
    // The yz plane's axes are y and z; the projection of (10, 10, 50) is
    // (0, 10, 50).
    assert!(same(point(&s, b), p3(0.0, 11.0, 52.0)));
}

#[test]
fn point_between_two_points_with_ratio_middle_and_reverse() {
    let mut s = Session::new();
    let a = point_at(&mut s, p3(0.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(40.0, 20.0, 0.0));
    // Two points selected before the tool: Between, both boxes filled.
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_point"));
    let rows = s.dialog().unwrap();
    assert!(matches!(
        rows[0].value,
        FieldValue::Choice { selected: 4, .. }
    ));
    s.set_field("f_pt_ratio", FieldValue::Number(0.25));
    let c = ok(&mut s);
    assert!(same(point(&s, c), p3(10.0, 5.0, 0.0)));
    s.activate(c);
    s.set_field("f_pt_reversed", FieldValue::Bool(true));
    s.ok();
    assert!(same(point(&s, c), p3(30.0, 15.0, 0.0)));
    s.activate(c);
    s.press("f_pt_middle");
    s.ok();
    assert!(same(point(&s, c), p3(20.0, 10.0, 0.0)));
}

// ---- Lines -------------------------------------------------------------------

#[test]
fn line_point_point_with_extensions_and_coincident_points_refused() {
    let mut s = Session::new();
    let a = point_at(&mut s, p3(0.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(10.0, 0.0, 0.0));
    // Two points selected: Point-Point.
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_line"));
    s.set_field("f_ln_start", FieldValue::Length(5.0));
    s.set_field("f_ln_end", FieldValue::Length(2.0));
    let l = ok(&mut s);
    let (p, q) = line(&s, l);
    assert!(same(p, p3(-5.0, 0.0, 0.0)) && same(q, p3(12.0, 0.0, 0.0)));
    assert_eq!(s.cx.doc.feature(l).unwrap().name, "Line.1");
    let c = point_at(&mut s, p3(0.0, 0.0, 0.0));
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(c, false);
    assert!(s.field_text("f_ref_state").contains("coincide"));
    s.ok();
    assert_eq!(s.error, Some("err_line_points_coincide"));
}

#[test]
fn line_point_direction_from_a_plane_an_edge_and_reversed() {
    let (mut s, pad) = block();
    let a = point_at(&mut s, p3(5.0, 5.0, 10.0));
    let xy = id_of(&s, "xy plane");
    start(&mut s, "ref_line", 1);
    s.click(a, false);
    s.click(xy, false);
    s.set_field("f_ln_start", FieldValue::Length(-2.0));
    s.set_field("f_ln_end", FieldValue::Length(30.0));
    let l = ok(&mut s);
    let (p, q) = line(&s, l);
    assert!(same(p, p3(5.0, 5.0, 8.0)) && same(q, p3(5.0, 5.0, 40.0)));
    // Along an edge, reversed.
    let (edge, from) = edge_between(&s, pad, p3(0.0, 0.0, 10.0), p3(40.0, 0.0, 10.0));
    let dir = if same(from, p3(0.0, 0.0, 10.0)) {
        DVec3::X
    } else {
        -DVec3::X
    };
    start(&mut s, "ref_line", 1);
    s.click(a, false);
    s.click_sub(pad, edge, false);
    s.set_field("f_ln_end", FieldValue::Length(10.0));
    s.set_field("f_ln_reversed", FieldValue::Bool(true));
    let m = ok(&mut s);
    let (p, q) = line(&s, m);
    assert!(same(p, p3(5.0, 5.0, 10.0)) && same(q, p3(5.0, 5.0, 10.0) - dir * 10.0));
    // Start equal to End makes no line.
    start(&mut s, "ref_line", 1);
    s.click(a, false);
    s.click(xy, false);
    s.set_field("f_ln_end", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_line_zero_length"));
}

#[test]
fn line_normal_to_a_face_through_a_point() {
    let (mut s, pad) = block();
    let a = point_at(&mut s, p3(40.0, 10.0, 5.0));
    let side = face_at(&s, pad, DVec3::X, p3(40.0, 10.0, 5.0));
    start(&mut s, "ref_line", 2);
    s.click(a, false);
    s.click_sub(pad, side, false);
    s.set_field("f_ln_end", FieldValue::Length(15.0));
    let l = ok(&mut s);
    let (p, q) = line(&s, l);
    assert!(same(p, p3(40.0, 10.0, 5.0)) && same(q, p3(55.0, 10.0, 5.0)));
}

// ---- Planes ------------------------------------------------------------------

#[test]
fn plane_offset_and_parallel_through_a_point() {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    start(&mut s, "ref_plane", 0);
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(30.0));
    let a = ok(&mut s);
    assert!(same_plane(
        plane(&s, a),
        p3(0.0, 0.0, 30.0),
        DVec3::X,
        DVec3::Y
    ));
    assert_eq!(s.cx.doc.feature(a).unwrap().name, "Plane.1");
    start(&mut s, "ref_plane", 0);
    s.click(a, false);
    s.set_field("f_pl_offset", FieldValue::Length(5.0));
    s.set_field("f_pl_reversed", FieldValue::Bool(true));
    let b = ok(&mut s);
    assert!(same_plane(
        plane(&s, b),
        p3(0.0, 0.0, 25.0),
        DVec3::X,
        DVec3::Y
    ));
    let p = point_at(&mut s, p3(7.0, 8.0, -12.0));
    // A plane and a point selected: Parallel through point.
    s.click(xy, false);
    s.click(p, true);
    assert!(s.run("ref_plane"));
    let c = ok(&mut s);
    assert!(same_plane(
        plane(&s, c),
        p3(0.0, 0.0, -12.0),
        DVec3::X,
        DVec3::Y
    ));
}

#[test]
fn plane_at_an_angle_about_a_line_and_normal_to_the_plane() {
    let mut s = Session::new();
    let a = point_at(&mut s, p3(0.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(10.0, 0.0, 0.0));
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(b, false);
    let axis = ok(&mut s);
    let xy = id_of(&s, "xy plane");
    start(&mut s, "ref_plane", 2);
    s.click(axis, false);
    s.click(xy, false);
    s.set_field("f_pl_angle", FieldValue::Angle(0.0));
    let p = ok(&mut s);
    assert!(same_plane(plane(&s, p), DVec3::ZERO, DVec3::X, DVec3::Y));
    s.activate(p);
    s.press("f_pl_normal");
    s.ok();
    // Turned a quarter about +x: the normal z goes to -y.
    let q = plane(&s, p);
    assert!(same(q.normal(), -DVec3::Y), "{q:?}");
    assert!(same(q.x, DVec3::X));
    // An axis normal to the reference plane gives no plane.
    let c = point_at(&mut s, p3(0.0, 0.0, 10.0));
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(c, false);
    let up = ok(&mut s);
    start(&mut s, "ref_plane", 2);
    s.click(up, false);
    s.click(xy, false);
    s.ok();
    assert_eq!(s.error, Some("err_plane_axis_normal"));
}

#[test]
fn plane_through_three_points_two_lines_and_a_point_and_a_line() {
    let mut s = Session::new();
    let a = point_at(&mut s, p3(0.0, 0.0, 5.0));
    let b = point_at(&mut s, p3(10.0, 0.0, 5.0));
    let c = point_at(&mut s, p3(0.0, 10.0, 5.0));
    let d = point_at(&mut s, p3(0.0, 20.0, 5.0));
    // Three points selected: Through three points.
    s.click(a, false);
    s.click(b, true);
    s.click(c, true);
    assert!(s.run("ref_plane"));
    let p = ok(&mut s);
    assert!(same_plane(
        plane(&s, p),
        p3(0.0, 0.0, 5.0),
        DVec3::X,
        DVec3::Y
    ));
    // Collinear points are refused.
    start(&mut s, "ref_plane", 3);
    for q in [a, c, d] {
        s.click(q, false);
    }
    s.ok();
    assert_eq!(s.error, Some("err_plane_points_collinear"));
    s.cancel();
    let line = |s: &mut Session, from: FeatureId, to: FeatureId| {
        start(s, "ref_line", 0);
        s.click(from, false);
        s.click(to, false);
        ok(s)
    };
    let ab = line(&mut s, a, b);
    let ac = line(&mut s, a, c);
    // Two lines selected: Through two lines.
    s.click(ab, false);
    s.click(ac, true);
    assert!(s.run("ref_plane"));
    let q = ok(&mut s);
    assert!(same_plane(
        plane(&s, q),
        p3(0.0, 0.0, 5.0),
        DVec3::X,
        DVec3::Y
    ));
    // A point and a line selected: Through point and line.
    s.click(c, false);
    s.click(ab, true);
    assert!(s.run("ref_plane"));
    let r = ok(&mut s);
    assert!(same_plane(
        plane(&s, r),
        p3(0.0, 0.0, 5.0),
        DVec3::X,
        DVec3::Y
    ));
    // A point on the line is refused.
    start(&mut s, "ref_plane", 5);
    s.click(b, false);
    s.click(ab, false);
    s.ok();
    assert_eq!(s.error, Some("err_plane_point_on_line"));
}

#[test]
fn an_element_refers_neither_to_itself_nor_through_a_cycle() {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    start(&mut s, "ref_plane", 0);
    s.click(xy, false);
    let a = ok(&mut s);
    // Redefined on itself.
    s.activate(a);
    s.set_field(
        "f_pl_reference",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(a, false);
    s.ok();
    assert_eq!(s.error, Some("err_ref_self"));
    s.cancel();
    // A pad sketched on the plane, then the plane redefined on the pad's
    // top face: a cycle, refused.
    let pad = block_on(&mut s, a, v(0.0, 0.0), v(10.0, 10.0), 5.0);
    let top = face_at(&s, pad, DVec3::Z, p3(5.0, 5.0, 25.0));
    s.activate(a);
    s.set_field(
        "f_pl_reference",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_sub(pad, top, false);
    s.ok();
    assert_eq!(s.error, Some("err_ref_cycle"));
}

#[test]
fn an_empty_box_is_never_an_error_and_ok_says_what_is_missing() {
    let mut s = Session::new();
    assert!(s.run("ref_plane"));
    assert_eq!(s.error, None);
    assert_eq!(s.notice, None);
    assert!(s.field_text("f_ref_state").contains("Reference"));
    s.ok();
    assert_eq!(s.error, Some("err_ref_box_empty"));
    assert_eq!(s.active_id(), Some("ref_plane"));
    // Only the rows of the chosen type: Offset has no point box.
    let keys: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert_eq!(
        keys,
        [
            "f_pl_type",
            "f_pl_reference",
            "f_pl_offset",
            "f_pl_reversed",
            "f_ref_state"
        ]
    );
}

// ---- Geometrical sets, In Work Object ------------------------------------------

#[test]
fn a_set_in_work_takes_new_elements_and_sketches_a_body_takes_them_after_its_in_work_feature() {
    let (mut s, pad) = block();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    let set = last(&s);
    assert_eq!(s.cx.doc.feature(set).unwrap().name, "Geometrical Set.1");
    assert_eq!(s.cx.doc.in_work_container(), Some(set));
    assert!(s.cx.underlined(set));
    let a = point_at(&mut s, p3(1.0, 2.0, 3.0));
    assert_eq!(s.cx.doc.container_of(a), Some(set));
    assert_eq!(s.cx.doc.body_of(a), None);
    // A sketch goes into the set too.
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(id_of(&s, "xy plane"), false);
    let sketch = s.cx.active_sketch.unwrap();
    assert!(s.run("exit_sketch"));
    assert_eq!(s.cx.doc.members(set), vec![a, sketch]);
    // The tree: the set at depth 1, its members below it.
    let tree = s.cx.doc.tree();
    let at = tree.iter().position(|r| r.0 == set).unwrap();
    assert_eq!(&tree[at..], &[(set, 1), (a, 2), (sketch, 2)]);
    // PartBody in work on its sketch (mid-body): a new plane goes right
    // after the in-work feature, in the body.
    let body = s.cx.doc.main_body().unwrap();
    let sketch1 = id_of(&s, "Sketch.1");
    s.click(sketch1, false);
    assert!(s.run("define_in_work_object"));
    start(&mut s, "ref_plane", 0);
    s.click(id_of(&s, "xy plane"), false);
    let p = ok(&mut s);
    assert_eq!(s.cx.doc.body_of(p), Some(body));
    assert_eq!(s.cx.doc.members(body), vec![sketch1, p, pad]);
    assert_eq!(s.cx.doc.in_work_object(), Some(p));
    // Define In Work Object on a member of the set stands for the set.
    s.click(a, false);
    assert!(s.run("define_in_work_object"));
    assert_eq!(s.cx.doc.state.in_work, Some(set));
}

#[test]
fn solid_features_are_refused_while_a_set_is_in_work() {
    let (mut s, _pad) = block();
    let xy = id_of(&s, "xy plane");
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(50.0, 0.0), 0.0);
    s.point(v(60.0, 10.0), 0.0);
    assert!(s.run("exit_sketch"));
    let sketch = last(&s);
    let before = s.cx.doc.state.features.len();
    for tool in [
        "pad",
        "pocket",
        "hole",
        "edge_fillet",
        "part_translation",
        "rect_pattern",
    ] {
        s.notice = None;
        s.run(tool);
        assert_eq!(s.notice, Some("err_in_work_set"), "{tool}");
        assert!(s.active_id().is_none(), "{tool} did not start");
    }
    assert_eq!(s.cx.doc.state.features.len(), before);
    // With PartBody in work again the sketch of the set is padded into it.
    s.click(id_of(&s, "PartBody"), false);
    assert!(s.run("define_in_work_object"));
    s.click(sketch, false);
    assert!(s.run("pad"));
    s.ok();
    assert_eq!(s.error, None);
    let pad2 = last(&s);
    assert_eq!(s.cx.doc.body_of(pad2), s.cx.doc.main_body());
    // The sketch stays in its set in the tree, not under the pad.
    let tree = s.cx.doc.tree();
    let rows: Vec<usize> = tree.iter().filter(|r| r.0 == sketch).map(|r| r.1).collect();
    assert_eq!(rows, [2]);
    // A file with a solid feature inside a set is refused.
    let mut doc = s.cx.doc.without_history();
    let set = doc.sets()[0];
    let i = doc.index(set).unwrap();
    let f = doc.state.features.remove(doc.index(pad2).unwrap());
    doc.state.features.insert(i + 1, f);
    let text = doc.to_json_at(None);
    let err = Document::read(&text).unwrap_err();
    assert_eq!(err.problem.unwrap().key(), "chk_solid_in_set");
}

// ---- Using the elements ------------------------------------------------------

#[test]
fn a_sketch_on_an_offset_plane_follows_the_offset_and_only_its_dependents_rerun() {
    let (mut s, _pad) = block();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    start(&mut s, "ref_plane", 0);
    s.click(id_of(&s, "xy plane"), false);
    s.set_field("f_pl_offset", FieldValue::Length(30.0));
    let plane_id = ok(&mut s);
    s.click(id_of(&s, "PartBody"), false);
    assert!(s.run("define_in_work_object"));
    let top = block_on(&mut s, plane_id, v(0.0, 0.0), v(10.0, 10.0), 5.0);
    let z_max = |s: &Session| {
        s.cx.build
            .shape(top)
            .unwrap()
            .mesh
            .bounds()
            .map(|(_, hi)| hi.z)
            .unwrap()
    };
    assert!((z_max(&s) - 35.0).abs() < EPS);
    let before = s.update_runs();
    s.activate(plane_id);
    s.set_field("f_pl_offset", FieldValue::Length(40.0));
    s.ok();
    assert!(
        (z_max(&s) - 45.0).abs() < EPS,
        "the pad moved with the plane"
    );
    // The plane, the sketch on it and its pad: not the first block.
    assert_eq!(s.update_runs() - before, 3);
}

#[test]
fn a_rotation_about_a_reference_line_and_a_mirror_on_a_reference_plane() {
    let (mut s, pad) = block();
    let a = point_at(&mut s, p3(0.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(0.0, 0.0, 10.0));
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(b, false);
    let axis = ok(&mut s);
    assert!(s.run("part_rotation"));
    s.click(axis, false);
    s.set_field("f_rot_angle", FieldValue::Angle(90f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    let (lo, hi) = s.cx.build.shape(pad).unwrap().mesh.bounds().unwrap();
    // [0,40]x[0,20] turned a quarter about +z: [-20,0]x[0,40].
    assert!(same(lo, p3(-20.0, 0.0, 0.0)) && same(hi, p3(0.0, 40.0, 10.0)));
    // Mirror on a plane offset from yz by 5: the image lies in [10, 30].
    start(&mut s, "ref_plane", 0);
    s.click(id_of(&s, "yz plane"), false);
    s.set_field("f_pl_offset", FieldValue::Length(5.0));
    let mirror_plane = ok(&mut s);
    assert!(s.run("part_mirror"));
    s.click(mirror_plane, false);
    s.ok();
    assert_eq!(s.error, None);
    let (lo, hi) = s.cx.build.shape(pad).unwrap().mesh.bounds().unwrap();
    assert!(same(lo, p3(-20.0, 0.0, 0.0)) && same(hi, p3(30.0, 40.0, 10.0)));
}

#[test]
fn a_shaft_about_a_reference_line_in_its_sketch_plane() {
    let mut s = Session::new();
    let a = point_at(&mut s, p3(0.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(0.0, 10.0, 0.0));
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(b, false);
    let axis = ok(&mut s);
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(id_of(&s, "xy plane"), false);
    assert!(s.run("rectangle"));
    s.point(v(5.0, 0.0), 0.0);
    s.point(v(10.0, 10.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("shaft"));
    s.set_field(
        "f_revolve_axis",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(axis, false);
    s.ok();
    assert_eq!(s.error, None);
    let shaft = last(&s);
    let FeatureKind::Shaft(rev) = &s.cx.doc.feature(shaft).unwrap().kind else {
        panic!()
    };
    assert_eq!(rev.axis_line, Some(axis));
    // A tube of radii 5 and 10 about the line (the y axis): its two
    // cylinders, exactly.
    let shape = s.cx.build.shape(shaft).unwrap();
    let mut radii: Vec<f64> = shape
        .solid
        .faces
        .iter()
        .filter_map(|f| match f.surface {
            kangal_kernel::brep::Surface::Cylinder(c) => {
                assert!(c.frame.z.cross(DVec3::Y).length() < EPS, "{c:?}");
                assert!(c.frame.origin.x.abs() < EPS && c.frame.origin.z.abs() < EPS);
                Some(c.radius)
            }
            _ => None,
        })
        .collect();
    radii.sort_by(f64::total_cmp);
    assert_eq!(radii.len(), 2, "{radii:?}");
    assert!((radii[0] - 5.0).abs() < EPS && (radii[1] - 10.0).abs() < EPS);
}

#[test]
fn a_groove_about_a_reference_line_on_the_face_of_a_block() {
    let (mut s, _pad) = block();
    let a = point_at(&mut s, p3(0.0, 10.0, 0.0));
    let b = point_at(&mut s, p3(40.0, 10.0, 0.0));
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(b, false);
    let axis = ok(&mut s);
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(id_of(&s, "xy plane"), false);
    assert!(s.run("rectangle"));
    s.point(v(10.0, 12.0), 0.0);
    s.point(v(20.0, 16.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("groove"));
    s.click(axis, false);
    s.ok();
    assert_eq!(s.error, None);
    let groove = last(&s);
    let FeatureKind::Groove(rev) = &s.cx.doc.feature(groove).unwrap().kind else {
        panic!()
    };
    assert_eq!(rev.axis_line, Some(axis));
    // A ring r 2..6 about y = 10 over x 10..20: its upper half lies in the
    // block.
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    let vol = kangal_kernel::measure::solid_properties(solid)
        .unwrap()
        .volume;
    let removed = std::f64::consts::PI * (36.0 - 4.0) * 10.0 / 2.0;
    assert!((vol - (8000.0 - removed)).abs() < 1e-6, "{vol}");
    // Moving the line's end point off the sketch plane refuses the groove.
    let FeatureKind::RefPoint(mut def) = s.cx.doc.feature(b).unwrap().kind.clone() else {
        panic!()
    };
    if let crate::reference::PointDef::Coordinates { z, .. } = &mut def {
        *z = 3.0;
    }
    s.cx.doc.feature_mut(b).unwrap().kind = FeatureKind::RefPoint(def);
    s.cx.build = crate::build::build(&s.cx.doc);
    assert_eq!(s.cx.build.error(groove), Some("err_axis_not_in_plane"));
}

#[test]
fn a_plane_through_three_vertices_follows_the_pad_length() {
    let (mut s, pad) = block();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    start(&mut s, "ref_plane", 3);
    for p in [p3(0.0, 0.0, 10.0), p3(40.0, 0.0, 10.0), p3(0.0, 20.0, 10.0)] {
        let vx = vertex_at(&s, pad, p);
        s.click_sub(pad, vx, false);
    }
    let p = ok(&mut s);
    assert!(same(plane(&s, p).origin, p3(0.0, 0.0, 10.0)));
    assert!(same(plane(&s, p).normal(), DVec3::Z));
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(25.0));
    s.ok();
    assert!(same(plane(&s, p).origin, p3(0.0, 0.0, 25.0)), "it follows");
    assert!(same(plane(&s, p).normal(), DVec3::Z));
}

#[test]
fn a_lost_reference_fails_and_update_diagnosis_shows_it() {
    let (mut s, pad) = block();
    let (edge, _) = edge_between(&s, pad, p3(0.0, 0.0, 10.0), p3(40.0, 0.0, 10.0));
    start(&mut s, "ref_point", 1);
    s.click_sub(pad, edge, false);
    let p = ok(&mut s);
    start(&mut s, "ref_plane", 0);
    s.click(id_of(&s, "zx plane"), false);
    let q = ok(&mut s);
    // Delete the pad and keep its children: the point loses its edge.
    s.click(pad, false);
    assert!(s.run("delete"));
    s.set_field("f_delete_all", FieldValue::Bool(false));
    s.ok();
    assert!(s.cx.build.error(p).is_some(), "the point failed");
    assert!(s.cx.build.error(q).is_none());
    let rows = s.diagnosis_rows();
    assert!(rows.iter().any(|r| r.feature == p), "{rows:?}");
}

// ---- Tree operations ---------------------------------------------------------

#[test]
fn reorder_an_element_between_a_set_and_a_body_and_a_solid_feature_not_into_a_set() {
    let (mut s, pad) = block();
    let body = s.cx.doc.main_body().unwrap();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    let set = last(&s);
    let a = point_at(&mut s, p3(1.0, 1.0, 1.0));
    // The point into PartBody, after the pad.
    s.click(a, false);
    assert!(s.run("reorder"));
    s.set_field(
        "f_reorder_after",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(pad, false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.doc.container_of(a), Some(body));
    // And back into the set (the set itself as After: first in it).
    s.click(a, false);
    assert!(s.run("reorder"));
    s.set_field(
        "f_reorder_after",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(set, false);
    s.ok();
    assert_eq!(s.cx.doc.container_of(a), Some(set));
    // A pad into the set is refused.
    s.click(pad, false);
    assert!(s.run("reorder"));
    s.set_field(
        "f_reorder_after",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(set, false);
    s.ok();
    assert_eq!(s.error, Some("err_reorder_into_set"));
}

#[test]
fn deactivate_copy_paste_and_delete_with_children_on_elements_and_sets() {
    let mut s = Session::new();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    let set = last(&s);
    let xy = id_of(&s, "xy plane");
    start(&mut s, "ref_plane", 0);
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(10.0));
    let a = ok(&mut s);
    start(&mut s, "ref_plane", 0);
    s.click(a, false);
    s.set_field("f_pl_offset", FieldValue::Length(10.0));
    let b = ok(&mut s);
    assert!(same(plane(&s, b).origin, p3(0.0, 0.0, 20.0)));
    // Deactivate the first: the dialog offers the second as its child.
    s.click(a, false);
    assert!(s.run("deactivate"));
    s.ok();
    assert!(s.cx.doc.feature(a).unwrap().deactivated);
    assert!(s.cx.doc.feature(b).unwrap().deactivated);
    s.click(b, false);
    assert!(s.run("activate"));
    s.ok();
    assert!(!s.cx.doc.feature(a).unwrap().deactivated);
    assert!(same(plane(&s, b).origin, p3(0.0, 0.0, 20.0)));
    // Copy both, paste into the set: the copy of b refers to the copy of a.
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("copy"));
    s.click(set, false);
    assert!(s.run("paste"));
    let pasted: Vec<FeatureId> = s.cx.selected_features().collect();
    assert_eq!(pasted.len(), 2);
    assert_eq!(s.cx.doc.feature(pasted[0]).unwrap().name, "Plane.3");
    assert!(same(plane(&s, pasted[1]).origin, p3(0.0, 0.0, 20.0)));
    let FeatureKind::RefPlane(crate::reference::PlaneDef::Offset { plane: r, .. }) =
        &s.cx.doc.feature(pasted[1]).unwrap().kind
    else {
        panic!()
    };
    assert_eq!(*r, Reference::Plane(pasted[0]));
    // A pad copied cannot be pasted into the set.
    s.click(id_of(&s, "PartBody"), false);
    assert!(s.run("define_in_work_object"));
    let pad = block_on(&mut s, xy, v(0.0, 0.0), v(5.0, 5.0), 5.0);
    s.click(pad, false);
    assert!(s.run("copy"));
    s.click(set, false);
    s.run("paste");
    assert_eq!(s.notice, Some("err_paste_into_set"));
    s.dismiss_notice();
    // Delete the first plane with its children: the second goes too.
    let n = s.cx.doc.state.features.len();
    s.click(a, false);
    assert!(s.run("delete"));
    s.ok();
    assert!(s.cx.doc.feature(a).is_none() && s.cx.doc.feature(b).is_none());
    assert_eq!(s.cx.doc.state.features.len(), n - 2);
    // Deleting the set deletes its members, one undo step.
    let members = s.cx.doc.members(set);
    assert!(!members.is_empty());
    s.click(set, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(s.cx.doc.feature(set).is_none());
    assert!(members.iter().all(|&m| s.cx.doc.feature(m).is_none()));
    assert!(s.run("undo"));
    assert!(members.iter().all(|&m| s.cx.doc.feature(m).is_some()));
}

#[test]
fn hiding_a_set_hides_its_members_and_rename_and_colour_work() {
    let mut s = Session::new();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    let set = last(&s);
    let a = point_at(&mut s, p3(1.0, 2.0, 3.0));
    start(&mut s, "ref_plane", 0);
    s.click(id_of(&s, "xy plane"), false);
    let p = ok(&mut s);
    assert_eq!(s.visible().elements.len(), 2);
    assert!(s.visible().elements[1].corners.is_some());
    s.click(set, false);
    assert!(s.run("hide_show"));
    assert!(s.visible().elements.is_empty(), "the members are hidden");
    assert!(!s.cx.doc.feature(a).unwrap().hidden, "their own flags stay");
    assert!(s.run("hide_show"));
    assert_eq!(s.visible().elements.len(), 2);
    // Rename and colour through Properties.
    s.click(p, false);
    assert!(s.run("object_properties"));
    s.set_field_text("p_name", "Datum");
    s.set_field(
        "p_line_color",
        FieldValue::Colour {
            rgb: [220, 40, 40],
            default: false,
            mixed: false,
            can_default: true,
        },
    );
    s.ok();
    assert_eq!(s.cx.doc.feature(p).unwrap().name, "Datum");
    let shown = s
        .visible()
        .elements
        .iter()
        .find(|e| e.id == p)
        .copied()
        .unwrap();
    assert_eq!(shown.look.color, Some([220, 40, 40]));
    // A set gets a name, no colour rows.
    s.click(set, false);
    assert!(s.run("object_properties"));
    let keys: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(keys.contains(&"p_name") && !keys.contains(&"p_fill"));
    s.cancel();
}

// ---- Files and the journal ---------------------------------------------------

#[test]
fn sets_and_elements_survive_save_and_open() {
    let (mut s, _) = block();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    let a = point_at(&mut s, p3(1.0, 2.0, 3.0));
    start(&mut s, "ref_plane", 0);
    s.click(id_of(&s, "xy plane"), false);
    s.set_field("f_pl_offset", FieldValue::Length(12.0));
    let p = ok(&mut s);
    let text = s.cx.doc.to_json_at(None);
    assert!(text.contains(&format!("\"version\": {FORMAT_VERSION}")));
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(names(&t), names(&s));
    assert_eq!(t.cx.doc.state.in_work, s.cx.doc.state.in_work);
    assert!(same(point(&t, a), p3(1.0, 2.0, 3.0)));
    assert!(same(plane(&t, p).origin, p3(0.0, 0.0, 12.0)));
}

#[test]
fn the_journal_replays_sets_and_elements() {
    let (mut s, _) = block();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    let a = point_at(&mut s, p3(1.0, 2.0, 3.0));
    let b = point_at(&mut s, p3(11.0, 2.0, 3.0));
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_line"));
    s.set_field("f_ln_end", FieldValue::Length(4.0));
    s.ok();
    s.activate(a);
    s.set_field("f_pt_z", FieldValue::Length(-3.0));
    s.ok();
    let journal = crate::journal::Journal::parse(&s.journal().text()).expect("it reads back");
    let mut t = Session::new();
    let result = t.replay(&journal);
    assert_eq!(result.failure, None);
    assert_eq!(
        serde_json::to_string(&s.cx.doc.state).unwrap(),
        serde_json::to_string(&t.cx.doc.state).unwrap()
    );
    let l = id_of(&t, "Line.1");
    let (p, q) = line(&t, l);
    let (a, b) = (p3(1.0, 2.0, -3.0), p3(11.0, 2.0, 3.0));
    assert!(same(p, a));
    assert!(same(q, b + (b - a).normalize() * 4.0));
}

// ---- A saved part --------------------------------------------------------------

#[test]
fn the_sample_keeps_its_set_and_elements() {
    let text = include_str!("../../../kangal-core/tests/samples/reference_elements.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let set = s.cx.doc.sets()[0];
    let kinds = |pick: fn(&FeatureKind) -> bool| {
        s.cx.doc
            .members(set)
            .into_iter()
            .filter(|&m| pick(&s.cx.doc.feature(m).unwrap().kind))
            .count()
    };
    assert_eq!(kinds(|k| matches!(k, FeatureKind::RefPoint(_))), 5);
    assert_eq!(kinds(|k| matches!(k, FeatureKind::RefLine(_))), 2);
    assert_eq!(kinds(|k| matches!(k, FeatureKind::RefPlane(_))), 3);
    assert_eq!(kinds(|k| matches!(k, FeatureKind::Sketch(_))), 1);
    assert!(same(point(&s, id_of(&s, "Point.2")), p3(20.0, 0.0, 10.0)));
    assert!(same(point(&s, id_of(&s, "Point.4")), p3(70.0, 0.0, 0.0)));
    assert!(same(point(&s, id_of(&s, "Point.5")), p3(10.0, 0.0, 20.0)));
    let in_body = id_of(&s, "Plane.1");
    assert_eq!(s.cx.doc.body_of(in_body), s.cx.doc.main_body());
    assert!(same(plane(&s, in_body).origin, p3(0.0, 0.0, 50.0)));
    // The pad on the offset plane of the set.
    let pad = id_of(&s, "Pad.2");
    let (_, hi) = s.cx.build.shape(pad).unwrap().mesh.bounds().unwrap();
    assert!((hi.z - 35.0).abs() < EPS);
}

// ---- Curve, surface, equation and mean modes ---------------------------------

/// A sketch circle on the xy plane centred at `c` with radius `r`: the
/// sketch and the element.
pub(crate) fn sketch_circle(
    s: &mut Session,
    c: DVec2,
    r: f64,
) -> (FeatureId, crate::sketch::ElementId) {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(id_of(s, "xy plane"), false);
    assert!(s.run("circle"));
    s.point(c, 0.0);
    s.point(c + v(r, 0.0), 0.0);
    let sketch = s.cx.active_sketch.unwrap();
    assert!(s.run("exit_sketch"));
    let element = s.cx.doc.sketch(sketch).unwrap().elements[0].id;
    (sketch, element)
}

/// A Point-Point reference line from `a` to `b`.
fn line_through(s: &mut Session, a: DVec3, b: DVec3) -> FeatureId {
    let (pa, pb) = (point_at(s, a), point_at(s, b));
    start(s, "ref_line", 0);
    s.click(pa, false);
    s.click(pb, false);
    ok(s)
}

/// The value of the dialog row `key`.
fn field_of(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog()?
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
}

fn same_line(got: (DVec3, DVec3), a: DVec3, b: DVec3) -> bool {
    same(got.0, a) && same(got.1, b)
}

#[test]
fn point_tangent_on_a_circle_and_on_a_plane() {
    let mut s = Session::new();
    let (sk, circle) = sketch_circle(&mut s, v(0.0, 0.0), 10.0);
    let along_x = line_through(&mut s, p3(0.0, 0.0, 0.0), p3(10.0, 0.0, 0.0));
    start(&mut s, "ref_point", 5);
    assert_eq!(
        s.prompt(),
        crate::i18n::tr(crate::i18n::Lang::En, "prompt_ref_curve")
    );
    s.click_sketch_element(sk, circle, false);
    s.click(along_x, false);
    let t = ok(&mut s);
    // The tangent is along x where the radius is along y.
    assert!(same(point(&s, t), p3(0.0, 10.0, 0.0)), "{}", point(&s, t));
    // The second solution, then undo and redo.
    s.activate(t);
    assert_eq!(field_of(&s, "f_pt_other"), Some(FieldValue::Bool(false)));
    s.set_field("f_pt_other", FieldValue::Bool(true));
    s.ok();
    assert!(same(point(&s, t), p3(0.0, -10.0, 0.0)));
    assert!(s.run("undo"));
    assert!(same(point(&s, t), p3(0.0, 10.0, 0.0)));
    assert!(s.run("redo"));
    assert!(same(point(&s, t), p3(0.0, -10.0, 0.0)));
    // A direction normal to the circle's plane, or a straight curve, has
    // no tangent point: OK is refused with the reason.
    start(&mut s, "ref_point", 5);
    s.click_sketch_element(sk, circle, false);
    s.click(id_of(&s, "xy plane"), false);
    s.ok();
    assert_eq!(s.error, Some("err_point_no_tangent"));
    s.cancel();
    // A straight curve is refused at the click.
    start(&mut s, "ref_point", 5);
    s.click(along_x, false);
    assert_eq!(slot(&s, "f_pt_curve"), None);
    assert!(s
        .field_text("f_ref_state")
        .contains("needs a circle or an arc"));
    s.cancel();

    // On surface: the plane xy, 12 mm along x from the projection of a
    // reference point.
    let r = point_at(&mut s, p3(5.0, 5.0, 7.0));
    start(&mut s, "ref_point", 6);
    s.click(id_of(&s, "xy plane"), false);
    s.click(along_x, false);
    s.click(r, false);
    s.set_field("f_pt_distance", FieldValue::Length(12.0));
    let on = ok(&mut s);
    assert!(same(point(&s, on), p3(17.0, 5.0, 0.0)), "{}", point(&s, on));
    // The distance is a parameter.
    assert_eq!(
        s.cx.doc
            .param_value(&crate::params::ParamRef::feature(on, "Length")),
        Some((12.0, crate::params::ParamKind::Length))
    );
    // Without a direction: the plane's x axis; without a point: from the
    // origin's projection.
    start(&mut s, "ref_point", 6);
    s.click(id_of(&s, "zx plane"), false);
    s.set_field("f_pt_distance", FieldValue::Length(4.0));
    let bare = ok(&mut s);
    // The zx plane's x axis is the world z axis.
    assert!(
        same(point(&s, bare), p3(0.0, 0.0, 4.0)),
        "{}",
        point(&s, bare)
    );
    // A direction normal to the plane is refused.
    start(&mut s, "ref_point", 6);
    s.click(id_of(&s, "xy plane"), false);
    s.click(id_of(&s, "xy plane"), false);
    s.ok();
    assert_eq!(s.error, Some("err_point_surface_direction"));
    s.cancel();
}

#[test]
fn point_on_a_cylindrical_face() {
    let mut s = Session::new();
    // A cylinder r 5 about (60, 0), z 0..10.
    sketch_circle(&mut s, v(60.0, 0.0), 5.0);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    let cyl = last(&s);
    let shape = s.cx.build.shape(cyl).unwrap();
    let f = shape
        .solid
        .faces
        .iter()
        .position(|f| matches!(f.surface, kangal_kernel::brep::Surface::Cylinder(_)))
        .unwrap();
    let r = point_at(&mut s, p3(70.0, 0.0, 5.0));
    let up = line_through(&mut s, p3(0.0, 0.0, 0.0), p3(0.0, 0.0, 30.0));
    let side = line_through(&mut s, p3(0.0, 0.0, 0.0), p3(0.0, 30.0, 0.0));
    let on = |s: &mut Session, dir: FeatureId| {
        start(s, "ref_point", 6);
        s.click_sub(cyl, SubRef::Face(f), false);
        s.click(dir, false);
        s.click(r, false);
        s.set_field("f_pt_distance", FieldValue::Length(3.0));
        ok(s)
    };
    // Along the axis: straight up the side from (65, 0, 5).
    let a = on(&mut s, up);
    assert!(same(point(&s, a), p3(65.0, 0.0, 8.0)), "{}", point(&s, a));
    // Round the side: moved along y, projected back onto the cylinder.
    let b = on(&mut s, side);
    let k = 5.0 / 34f64.sqrt();
    assert!(
        same(point(&s, b), p3(60.0 + 5.0 * k, 3.0 * k, 5.0)),
        "{}",
        point(&s, b)
    );
}

#[test]
fn line_at_an_angle_to_a_curve_and_normal_to_it() {
    let mut s = Session::new();
    let (sk, circle) = sketch_circle(&mut s, v(0.0, 0.0), 10.0);
    let p = point_at(&mut s, p3(20.0, 0.0, 0.0));
    start(&mut s, "ref_line", 3);
    s.click_sketch_element(sk, circle, false);
    // The support is optional for a circle: the next box is the point.
    s.click(p, false);
    assert_eq!(
        field_of(&s, "f_ln_angle"),
        Some(FieldValue::Angle(90f64.to_radians()))
    );
    let normal = ok(&mut s);
    // At (10, 0, 0) the tangent is +y; turned 90 degrees about +z: -x.
    assert!(
        same_line(line(&s, normal), p3(10.0, 0.0, 0.0), p3(-40.0, 0.0, 0.0)),
        "{:?}",
        line(&s, normal)
    );
    // Angle 0: the tangent itself; Normal to Curve puts 90 back.
    s.activate(normal);
    s.set_field("f_ln_angle", FieldValue::Angle(0.0));
    s.ok();
    assert!(same_line(
        line(&s, normal),
        p3(10.0, 0.0, 0.0),
        p3(10.0, 50.0, 0.0)
    ));
    s.activate(normal);
    s.press("f_ln_normal");
    s.set_field("f_ln_reversed", FieldValue::Bool(true));
    s.ok();
    assert!(same_line(
        line(&s, normal),
        p3(10.0, 0.0, 0.0),
        p3(60.0, 0.0, 0.0)
    ));
    // The angle is a parameter.
    assert_eq!(
        s.cx.doc
            .param_value(&crate::params::ParamRef::feature(normal, "Angle"))
            .map(|(v, _)| v),
        Some(90f64.to_radians())
    );

    // A straight curve needs a support plane.
    let along_x = line_through(&mut s, p3(0.0, 0.0, 0.0), p3(10.0, 0.0, 0.0));
    let q = point_at(&mut s, p3(5.0, 3.0, 0.0));
    start(&mut s, "ref_line", 3);
    s.click(along_x, false);
    s.set_field(
        "f_ln_point",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(q, false);
    s.ok();
    assert_eq!(s.error, Some("err_line_support"));
    s.set_field(
        "f_ln_support",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(id_of(&s, "xy plane"), false);
    s.set_field("f_ln_angle", FieldValue::Angle(30f64.to_radians()));
    s.set_field("f_ln_end", FieldValue::Length(20.0));
    let slanted = ok(&mut s);
    let d = p3(30f64.to_radians().cos(), 0.5, 0.0);
    assert!(same_line(
        line(&s, slanted),
        p3(5.0, 0.0, 0.0),
        p3(5.0, 0.0, 0.0) + d * 20.0
    ));
    // A point beyond the curve's ends.
    let far = point_at(&mut s, p3(15.0, 3.0, 0.0));
    start(&mut s, "ref_line", 3);
    s.click(along_x, false);
    s.click(id_of(&s, "xy plane"), false);
    s.click(far, false);
    s.ok();
    assert_eq!(s.error, Some("err_point_off_curve"));
    s.cancel();
}

#[test]
fn line_tangent_to_a_curve_and_bisecting_two_lines() {
    let mut s = Session::new();
    let (sk, circle) = sketch_circle(&mut s, v(0.0, 0.0), 10.0);
    let p = point_at(&mut s, p3(0.0, 20.0, 0.0));
    start(&mut s, "ref_line", 4);
    s.click_sketch_element(sk, circle, false);
    s.click(p, false);
    let tangent = ok(&mut s);
    // At (0, 10, 0) the circle runs towards -x.
    assert!(
        same_line(line(&s, tangent), p3(0.0, 10.0, 0.0), p3(-50.0, 10.0, 0.0)),
        "{:?}",
        line(&s, tangent)
    );
    s.activate(tangent);
    s.set_field("f_ln_reversed", FieldValue::Bool(true));
    s.ok();
    assert!(same_line(
        line(&s, tangent),
        p3(0.0, 10.0, 0.0),
        p3(50.0, 10.0, 0.0)
    ));

    // Bisecting: x from the origin and a line x = 5 along y: they meet at
    // (5, 0, 0).
    let along_x = line_through(&mut s, p3(0.0, 0.0, 0.0), p3(10.0, 0.0, 0.0));
    let along_y = line_through(&mut s, p3(5.0, -5.0, 0.0), p3(5.0, 5.0, 0.0));
    let through = point_at(&mut s, p3(3.0, 3.0, 3.0));
    start(&mut s, "ref_line", 5);
    s.click(along_x, false);
    s.click(along_y, false);
    s.set_field("f_ln_end", FieldValue::Length(10.0));
    let bisector = ok(&mut s);
    let h = 10.0 / 2f64.sqrt();
    assert!(
        same_line(line(&s, bisector), p3(5.0, 0.0, 0.0), p3(5.0 + h, h, 0.0)),
        "{:?}",
        line(&s, bisector)
    );
    // Solution 2: the other bisector.
    s.activate(bisector);
    s.set_field("f_ln_other", FieldValue::Bool(true));
    s.ok();
    assert!(same_line(
        line(&s, bisector),
        p3(5.0, 0.0, 0.0),
        p3(5.0 + h, -h, 0.0)
    ));
    // Through a point.
    s.click_empty();
    s.activate(bisector);
    s.set_field("f_ln_other", FieldValue::Bool(false));
    s.click(through, false);
    s.ok();
    assert!(same_line(
        line(&s, bisector),
        p3(3.0, 3.0, 3.0),
        p3(3.0 + h, 3.0 + h, 3.0)
    ));
    // Parallel lines: midway between them.
    let parallel = line_through(&mut s, p3(0.0, 8.0, 0.0), p3(10.0, 8.0, 0.0));
    start(&mut s, "ref_line", 5);
    s.click(along_x, false);
    s.click(parallel, false);
    let mid = ok(&mut s);
    assert!(same_line(
        line(&s, mid),
        p3(0.0, 4.0, 0.0),
        p3(50.0, 4.0, 0.0)
    ));
    // Skew lines without a point are refused.
    let skew = line_through(&mut s, p3(0.0, 0.0, 5.0), p3(0.0, 10.0, 5.0));
    start(&mut s, "ref_line", 5);
    s.click(along_x, false);
    s.click(skew, false);
    s.ok();
    assert_eq!(s.error, Some("err_line_bisect_skew"));
    s.cancel();
}

#[test]
fn plane_normal_to_a_curve_and_by_equation() {
    let mut s = Session::new();
    let (sk, circle) = sketch_circle(&mut s, v(0.0, 0.0), 10.0);
    let p = point_at(&mut s, p3(0.0, 20.0, 0.0));
    start(&mut s, "ref_plane", 7);
    s.click_sketch_element(sk, circle, false);
    s.click(p, false);
    let at_point = ok(&mut s);
    // At (0, 10, 0) the tangent is -x: the normal; x is the world z.
    assert!(
        same_plane(plane(&s, at_point), p3(0.0, 10.0, 0.0), DVec3::Z, DVec3::Y),
        "{:?}",
        plane(&s, at_point)
    );
    // Without a point: at the curve's middle (half way round from +x).
    start(&mut s, "ref_plane", 7);
    s.click_sketch_element(sk, circle, false);
    let middle = ok(&mut s);
    assert!(same_plane(
        plane(&s, middle),
        p3(-10.0, 0.0, 0.0),
        DVec3::Z,
        -DVec3::X
    ));

    // Equation: x + z = 10, from the origin's projection.
    let q = point_at(&mut s, p3(3.0, 4.0, 0.0));
    start(&mut s, "ref_plane", 8);
    s.set_field("f_pl_a", FieldValue::Number(1.0));
    s.set_field("f_pl_c", FieldValue::Number(1.0));
    s.set_field("f_pl_d", FieldValue::Length(10.0));
    let eq = ok(&mut s);
    let r = 0.5f64.sqrt();
    assert!(
        same_plane(
            plane(&s, eq),
            p3(5.0, 0.0, 5.0),
            p3(-r, 0.0, r),
            p3(0.0, -1.0, 0.0)
        ),
        "{:?}",
        plane(&s, eq)
    );
    // A, B, C, D are parameters.
    for (name, value) in [("A", 1.0), ("B", 0.0), ("C", 1.0), ("D", 10.0)] {
        assert_eq!(
            s.cx.doc
                .param_value(&crate::params::ParamRef::feature(eq, name))
                .map(|(v, _)| v),
            Some(value),
            "{name}"
        );
    }
    // From the projection of a point.
    s.click_empty();
    s.activate(eq);
    s.click(q, false);
    s.ok();
    assert!(
        same(plane(&s, eq).origin, p3(6.5, 4.0, 3.5)),
        "{:?}",
        plane(&s, eq)
    );
    // A, B and C all 0.
    start(&mut s, "ref_plane", 8);
    s.set_field("f_pl_c", FieldValue::Number(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_plane_equation"));
    s.cancel();
}

/// A plane by Equation parallel to a standard plane has that plane's axes
///, so a sketch on it is drawn as on the standard plane: H along X for
/// z = 28, along Y for x = 5, along Z for y = -3.
#[test]
fn an_equation_plane_parallel_to_a_standard_plane_has_its_axes() {
    let mut s = Session::new();
    let by_equation = |s: &mut Session, abcd: [f64; 4]| {
        start(s, "ref_plane", 8);
        for (key, value) in ["f_pl_a", "f_pl_b", "f_pl_c"].iter().zip(abcd) {
            s.set_field(key, FieldValue::Number(value));
        }
        s.set_field("f_pl_d", FieldValue::Length(abcd[3]));
        ok(s)
    };
    let top = by_equation(&mut s, [0.0, 0.0, 1.0, 28.0]);
    assert!(
        same_plane(plane(&s, top), p3(0.0, 0.0, 28.0), DVec3::X, DVec3::Y),
        "{:?}",
        plane(&s, top)
    );
    let side = by_equation(&mut s, [2.0, 0.0, 0.0, 10.0]);
    assert!(same_plane(
        plane(&s, side),
        p3(5.0, 0.0, 0.0),
        DVec3::Y,
        DVec3::Z
    ));
    let front = by_equation(&mut s, [0.0, 1.0, 0.0, -3.0]);
    assert!(same_plane(
        plane(&s, front),
        p3(0.0, -3.0, 0.0),
        DVec3::Z,
        DVec3::X
    ));
    // A sketch on the z = 28 plane: its H runs along the model's X.
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(top, false);
    let sketch = s.cx.active_sketch.expect("the plane is a support");
    assert!(s.run("exit_sketch"));
    let on = crate::build::sketch_plane(&s.cx.doc, &s.cx.build, sketch).unwrap();
    assert!(same(on.x, DVec3::X) && same(on.y, DVec3::Y), "{on:?}");
}

#[test]
fn plane_mean_through_points_takes_several_points() {
    let mut s = Session::new();
    let pts: Vec<FeatureId> = [
        p3(0.0, 0.0, 4.0),
        p3(10.0, 0.0, 6.0),
        p3(10.0, 10.0, 4.0),
        p3(0.0, 10.0, 6.0),
    ]
    .into_iter()
    .map(|p| point_at(&mut s, p))
    .collect();
    start(&mut s, "ref_plane", 9);
    for p in &pts {
        s.click(*p, false);
    }
    assert_eq!(
        field_of(&s, "f_pl_points"),
        Some(FieldValue::Slot {
            filled: Some(crate::command::Pick::Several(4)),
            active: true,
        })
    );
    let mean = ok(&mut s);
    // The best plane is z = 5, its normal +z (the points run counter-
    // clockwise), x towards the first point.
    let r = 0.5f64.sqrt();
    assert!(
        same_plane(
            plane(&s, mean),
            p3(5.0, 5.0, 5.0),
            p3(-r, -r, 0.0),
            p3(r, -r, 0.0)
        ),
        "{:?}",
        plane(&s, mean)
    );
    // Redefine: a click on a held point takes it out; two points are too
    // few.
    s.activate(mean);
    s.click(pts[3], false);
    s.click(pts[2], false);
    assert_eq!(
        field_of(&s, "f_pl_points"),
        Some(FieldValue::Slot {
            filled: Some(crate::command::Pick::Several(2)),
            active: true,
        })
    );
    s.ok();
    assert_eq!(s.error, Some("err_plane_mean_points"));
    s.click(pts[2], false);
    s.ok();
    assert_eq!(s.error, None);
    // Three points: the plane through them.
    let n = plane(&s, mean).normal();
    let want = (p3(10.0, 0.0, 2.0)).cross(p3(10.0, 10.0, 0.0)).normalize();
    assert!(same(n, want), "{n}");
    // Points on one line are refused.
    let on_line: Vec<FeatureId> = [p3(0.0, 0.0, 20.0), p3(1.0, 1.0, 20.0), p3(2.0, 2.0, 20.0)]
        .into_iter()
        .map(|p| point_at(&mut s, p))
        .collect();
    start(&mut s, "ref_plane", 9);
    for p in &on_line {
        s.click(*p, false);
    }
    s.ok();
    assert_eq!(s.error, Some("err_plane_mean_points"));
    s.cancel();
    // Four points selected first: Plane takes them all as Mean through
    // points.
    s.click_empty();
    for (i, p) in pts.iter().enumerate() {
        s.click(*p, i > 0);
    }
    assert!(s.run("ref_plane"));
    assert_eq!(
        field_of(&s, "f_pl_type"),
        Some(FieldValue::Choice {
            options: REF_PLANE_TYPES,
            selected: 9,
        })
    );
    let adopted = ok(&mut s);
    assert!(same_plane(
        plane(&s, adopted),
        p3(5.0, 5.0, 5.0),
        p3(-r, -r, 0.0),
        p3(r, -r, 0.0)
    ));
}

#[test]
fn the_new_modes_survive_save_open_edit_and_undo() {
    let mut s = Session::new();
    let (sk, circle) = sketch_circle(&mut s, v(0.0, 0.0), 10.0);
    let along_x = line_through(&mut s, p3(0.0, 0.0, 0.0), p3(10.0, 0.0, 0.0));
    let along_y = line_through(&mut s, p3(5.0, -5.0, 0.0), p3(5.0, 5.0, 0.0));
    let p = point_at(&mut s, p3(0.0, 20.0, 0.0));
    let extra = point_at(&mut s, p3(7.0, 3.0, 1.0));
    let mut made = Vec::new();
    let circle_and = |s: &mut Session, tool: &str, ty: usize, then: &[FeatureId]| {
        start(s, tool, ty);
        s.click_sketch_element(sk, circle, false);
        for f in then {
            s.click(*f, false);
        }
        ok(s)
    };
    made.push(circle_and(&mut s, "ref_point", 5, &[along_x]));
    start(&mut s, "ref_point", 6);
    s.click(id_of(&s, "xy plane"), false);
    s.click(along_x, false);
    s.click(p, false);
    made.push(ok(&mut s));
    made.push(circle_and(&mut s, "ref_line", 3, &[p]));
    made.push(circle_and(&mut s, "ref_line", 4, &[p]));
    start(&mut s, "ref_line", 5);
    s.click(along_x, false);
    s.click(along_y, false);
    made.push(ok(&mut s));
    made.push(circle_and(&mut s, "ref_plane", 7, &[p]));
    start(&mut s, "ref_plane", 8);
    s.set_field("f_pl_b", FieldValue::Number(2.0));
    s.set_field("f_pl_d", FieldValue::Length(4.0));
    made.push(ok(&mut s));
    let a = point_at(&mut s, p3(-4.0, 0.0, 0.0));
    start(&mut s, "ref_plane", 9);
    for f in [p, extra, a] {
        s.click(f, false);
    }
    made.push(ok(&mut s));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let resolved: Vec<_> = made.iter().map(|&f| s.cx.build.resolved(f)).collect();

    // Redefine each without a change: the same definition comes back.
    for &f in &made {
        let before = s.cx.doc.feature(f).unwrap().kind.clone();
        s.activate(f);
        assert_eq!(s.error, None);
        s.ok();
        assert_eq!(s.error, None);
        assert_eq!(s.cx.doc.feature(f).unwrap().kind, before);
    }
    // Save and open.
    let text = s.cx.doc.to_json();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(t.cx.build.errors.is_empty(), "{:?}", t.cx.build.errors);
    let again: Vec<_> = made.iter().map(|&f| t.cx.build.resolved(f)).collect();
    assert_eq!(again, resolved);
    // Undo the redefinitions and the last element: it goes; redo brings
    // it back.
    while s.cx.doc.feature(made[7]).is_some() {
        assert!(s.run("undo"));
    }
    while s.cx.doc.feature(made[7]).is_none() {
        assert!(s.run("redo"));
    }
    assert_eq!(s.cx.build.resolved(made[7]), resolved[7]);
}

/// The pick a dialog box shows, `None` when empty.
fn slot(s: &Session, key: &str) -> Option<Pick> {
    match field_of(s, key) {
        Some(FieldValue::Slot { filled, .. }) => filled,
        other => panic!("{key} is not a box: {other:?}"),
    }
}

/// Tangent on curve on a block with a groove-like circle sketched over it. A
/// straight edge of the block is refused at the click with the reason; the
/// sketch of one circle, clicked in the tree, stands for its circle and gives
/// the same point as the circle itself; the block's rectangle sketch (four
/// curves) is refused with the reason. A refusal never fills the box, and the
/// next change clears its note.
#[test]
fn tangent_on_curve_refuses_a_straight_edge_and_takes_a_sketch_of_one_curve() {
    let (mut s, pad) = block();
    let rectangle = id_of(&s, "Sketch.1");
    let (circle_sketch, circle) = sketch_circle(&mut s, v(20.0, 10.0), 6.0);
    let along_x = line_through(&mut s, p3(0.0, 0.0, 0.0), p3(10.0, 0.0, 0.0));

    start(&mut s, "ref_point", 5);
    let (edge, _) = edge_between(&s, pad, p3(0.0, 0.0, 10.0), p3(40.0, 0.0, 10.0));
    s.click_sub(pad, edge, false);
    assert_eq!(slot(&s, "f_pt_curve"), None, "a straight edge is not taken");
    assert_eq!(
        s.field_text("f_ref_state"),
        crate::i18n::tr(crate::i18n::Lang::En, "err_point_tangent_straight")
    );
    // Several curves: refused, the box stays empty.
    s.click(rectangle, false);
    assert_eq!(slot(&s, "f_pt_curve"), None);
    assert!(s.field_text("f_ref_state").contains("several curves"));
    // The next change clears the note back to what is missing.
    s.set_field("f_pt_other", FieldValue::Bool(false));
    assert!(s.field_text("f_ref_state").contains("Curve"));
    // The sketch of one circle: taken as that circle.
    s.click(circle_sketch, false);
    assert_eq!(
        slot(&s, "f_pt_curve"),
        Some(Pick::Element(circle_sketch, circle))
    );
    s.click(along_x, false);
    let by_sketch = ok(&mut s);
    assert!(
        same(point(&s, by_sketch), p3(20.0, 16.0, 0.0)),
        "{}",
        point(&s, by_sketch)
    );
    // Stored as the sketch element: the same point as clicking the circle.
    start(&mut s, "ref_point", 5);
    s.click_sketch_element(circle_sketch, circle, false);
    s.click(along_x, false);
    let by_element = ok(&mut s);
    assert!(same(point(&s, by_element), point(&s, by_sketch)));
    // Selection first: the sketch selected before the tool fills the box.
    s.click_empty();
    s.click(circle_sketch, false);
    assert!(s.run("ref_point"));
    s.set_field(
        "f_pt_type",
        FieldValue::Choice {
            options: REF_POINT_TYPES,
            selected: 5,
        },
    );
    assert_ne!(slot(&s, "f_pt_curve"), None);
    s.cancel();
}

// ---- Nested sets, the Axis Systems node, line lengths, planar curves -------

fn depth(s: &Session, id: FeatureId) -> usize {
    s.cx.doc
        .tree()
        .iter()
        .find(|r| r.0 == id)
        .unwrap_or_else(|| panic!("{id:?} is not in the tree"))
        .1
}

#[test]
fn insert_geometrical_set_nests_a_set_takes_the_selected_features_and_puts_it_in_work() {
    let mut s = Session::new();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    let outer = last(&s);
    let a = point_at(&mut s, p3(1.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(2.0, 0.0, 0.0));
    // Selected first, the points are the Features; the Father is the set in
    // work.
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("insert_geometrical_set"));
    assert_eq!(s.field_text("f_gs_name"), "Geometrical Set.2");
    assert_eq!(slot(&s, "f_gs_father"), Some(Pick::Feature(outer)));
    assert_eq!(slot(&s, "f_gs_features"), Some(Pick::Several(2)));
    s.set_field_text("f_gs_name", "Inner");
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.active_id().is_none());
    let inner = id_of(&s, "Inner");
    assert_eq!(s.cx.doc.father_of(inner), Some(outer));
    assert_eq!(s.cx.doc.in_work_container(), Some(inner));
    assert_eq!(s.cx.doc.container_of(a), Some(inner));
    assert_eq!(s.cx.doc.container_of(b), Some(inner));
    assert_eq!(depth(&s, inner), depth(&s, outer) + 1);
    assert_eq!(depth(&s, a), depth(&s, inner) + 1);
    // A point made now goes into the nested set.
    let c = point_at(&mut s, p3(3.0, 0.0, 0.0));
    assert_eq!(s.cx.doc.container_of(c), Some(inner));
    assert_eq!(s.cx.doc.check(), Ok(()));
    // Saved and opened, the nesting stays.
    let text = s.cx.doc.to_json_at(None);
    let opened = Document::from_json(&text).unwrap();
    assert_eq!(opened.father_of(inner), Some(outer));
    // One undo step for the dialog (after the point's).
    assert!(s.run("undo"));
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(inner).is_none());
    assert_eq!(s.cx.doc.container_of(a), Some(outer));
}

#[test]
fn the_set_dialog_refuses_a_body_father_and_a_solid_feature_and_never_fails_empty() {
    let (mut s, pad) = block();
    let body = s.cx.doc.main_body().unwrap();
    s.click_empty();
    assert!(s.run("insert_geometrical_set"));
    assert_eq!(s.error, None);
    assert_eq!(slot(&s, "f_gs_father"), None);
    assert_eq!(slot(&s, "f_gs_features"), None);
    s.set_field(
        "f_gs_father",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(body, false);
    assert_eq!(slot(&s, "f_gs_father"), None, "a body holds no set");
    assert!(!s.field_text("f_gs_state").is_empty());
    s.set_field(
        "f_gs_features",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(pad, false);
    assert_eq!(slot(&s, "f_gs_features"), None, "a set holds no pad");
    s.ok();
    assert_eq!(s.error, None);
    let set = id_of(&s, "Geometrical Set.1");
    assert_eq!(s.cx.doc.father_of(set), None);
    assert_eq!(s.cx.doc.in_work_container(), Some(set));
    assert_eq!(s.cx.doc.body_of(pad), Some(body));
}

#[test]
fn an_axis_system_goes_under_the_axis_systems_node_and_leaves_the_in_work_object() {
    let (mut s, _) = block();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    let set = last(&s);
    s.click_empty();
    assert!(s.run("axis_system"));
    s.ok();
    assert_eq!(s.error, None);
    let sys = id_of(&s, "Axis System.1");
    let node =
        s.cx.doc
            .axis_node()
            .expect("the node is made with the first");
    assert_eq!(s.cx.doc.feature(node).unwrap().name, "Axis Systems");
    assert_eq!(s.cx.doc.container_of(sys), None);
    assert_eq!(s.cx.doc.in_work_container(), Some(set));
    assert_eq!(depth(&s, node), 1);
    assert_eq!(depth(&s, sys), 2);
    let body = s.cx.doc.main_body().unwrap();
    let at = |id| s.cx.doc.state.features.iter().position(|f| f.id == id);
    assert!(at(node) < at(body), "the node stands before the bodies");
    assert_eq!(s.cx.doc.check(), Ok(()));
    // The second one joins the node; there is still one node.
    s.click_empty();
    assert!(s.run("axis_system"));
    s.ok();
    let second = id_of(&s, "Axis System.2");
    assert_eq!(depth(&s, second), 2);
    assert_eq!(names(&s).iter().filter(|n| *n == "Axis Systems").count(), 1);
}

#[test]
fn infinite_and_mirrored_lines() {
    let mut s = Session::new();
    let a = point_at(&mut s, p3(0.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(10.0, 0.0, 0.0));
    let lengths = |i| FieldValue::Choice {
        options: crate::commands::REF_LINE_LENGTHS,
        selected: i,
    };
    // Point-Point, mirrored: End on past both points; Start is hidden.
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_ln_mirrored", FieldValue::Bool(true));
    s.set_field("f_ln_end", FieldValue::Length(5.0));
    assert_eq!(field_of(&s, "f_ln_start"), None);
    let l = ok(&mut s);
    let (p, q) = line(&s, l);
    assert!(
        same(p, p3(-5.0, 0.0, 0.0)) && same(q, p3(15.0, 0.0, 0.0)),
        "{p} {q}"
    );
    // Infinite End Point: Start limits the line, the end reaches far.
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_ln_length_type", lengths(3));
    s.set_field("f_ln_start", FieldValue::Length(2.0));
    assert_eq!(field_of(&s, "f_ln_end"), None);
    let l = ok(&mut s);
    let (p, q) = line(&s, l);
    let reach = crate::reference::INFINITE_LINE_REACH;
    assert!(same(p, p3(-2.0, 0.0, 0.0)), "{p}");
    assert!(q.x >= reach - 1.0, "{q}");
    // Infinite both ways; redefined, the dialog shows it again.
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_ln_length_type", lengths(1));
    let l = ok(&mut s);
    let (p, q) = line(&s, l);
    assert!(p.x <= -reach + 1.0 && q.x >= reach - 1.0, "{p} {q}");
    s.activate(l);
    assert_eq!(field_of(&s, "f_ln_length_type"), Some(lengths(1)));
    s.cancel();
}

#[test]
fn a_plane_through_a_planar_curve_a_circular_edge_and_a_sketch() {
    let mut s = Session::new();
    // A cylinder: a circle of radius 5 at (60, 0) padded 10.
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(id_of(&s, "xy plane"), false);
    assert!(s.run("circle"));
    s.point(v(60.0, 0.0), 0.0);
    s.point(v(65.0, 0.0), 0.0);
    assert!(s.run("exit_sketch"));
    let sketch =
        s.cx.doc
            .state
            .features
            .iter()
            .rev()
            .find(|f| matches!(f.kind, FeatureKind::Sketch(_)))
            .unwrap()
            .id;
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    let cyl = s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap();
    let shape = s.cx.build.shape(cyl).unwrap();
    let e = shape
        .solid
        .edges
        .iter()
        .position(|e| {
            matches!(e.curve, kangal_kernel::curve::Curve::Circle(c) if (c.center.z - 10.0).abs() < EPS)
        })
        .expect("the top circle");
    start(&mut s, "ref_plane", 10);
    s.click_sub(cyl, SubRef::Edge(e), false);
    let p = ok(&mut s);
    let pl = plane(&s, p);
    assert!(same(pl.origin, p3(60.0, 0.0, 10.0)), "{}", pl.origin);
    assert!(same(pl.normal().abs(), DVec3::Z));
    // A whole sketch, clicked in the tree: its plane.
    start(&mut s, "ref_plane", 10);
    s.click(sketch, false);
    let p = ok(&mut s);
    assert!(same(plane(&s, p).normal().abs(), DVec3::Z));
    assert!(plane(&s, p).origin.z.abs() < EPS);
}

/// The part: the block, a set with a nested set holding a point, an axis system
/// under the Axis Systems node, an infinite and a mirrored line, a plane
/// through a sketch.
fn k4c_part() -> Session {
    let (mut s, _) = block();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    let a = point_at(&mut s, p3(0.0, 0.0, 20.0));
    let b = point_at(&mut s, p3(40.0, 0.0, 20.0));
    s.click(b, false);
    assert!(s.run("insert_geometrical_set"));
    s.set_field_text("f_gs_name", "Construction");
    s.ok();
    assert_eq!(s.error, None);
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(b, false);
    s.set_field(
        "f_ln_length_type",
        FieldValue::Choice {
            options: crate::commands::REF_LINE_LENGTHS,
            selected: 1,
        },
    );
    ok(&mut s);
    start(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_ln_mirrored", FieldValue::Bool(true));
    s.set_field("f_ln_end", FieldValue::Length(10.0));
    ok(&mut s);
    s.click_empty();
    assert!(s.run("axis_system"));
    s.ok();
    assert_eq!(s.error, None);
    let sketch = id_of(&s, "Sketch.1");
    start(&mut s, "ref_plane", 10);
    s.click(sketch, false);
    ok(&mut s);
    assert_eq!(s.cx.build.errors, vec![]);
    s
}

#[test]
fn a_saved_part_keeps_its_nested_set_axis_node_lines_and_plane() {
    let t = k4c_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let inner = id_of(&s, "Construction");
    assert_eq!(
        s.cx.doc.father_of(inner),
        Some(id_of(&s, "Geometrical Set.1"))
    );
    assert!(s.cx.doc.axis_node().is_some());
    let reach = crate::reference::INFINITE_LINE_REACH;
    let (p, q) = line(&s, id_of(&s, "Line.1"));
    assert!(p.x <= -reach + 1.0 && q.x >= reach - 1.0, "{p} {q}");
    let (p, q) = line(&s, id_of(&s, "Line.2"));
    assert!(
        same(p, p3(-10.0, 0.0, 20.0)) && same(q, p3(50.0, 0.0, 20.0)),
        "{p} {q}"
    );
    assert!(same(
        plane(&s, id_of(&s, "Plane.1")).normal().abs(),
        DVec3::Z
    ));
}
