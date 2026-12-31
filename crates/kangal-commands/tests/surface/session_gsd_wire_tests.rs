// SPDX-License-Identifier: AGPL-3.0-or-later
//! The second wireframe set of Surface Design and Part Design's
//! Sew Surface, driven through the session like a user: a duct's centre
//! line offset in 3D and combined with its side view, a bottle's
//! silhouette and an isoparametric ring, a spine through its neck
//! sections, a cam track spiral and its polar extremes, the extremum of a
//! housing, a dome sewn on a housing lid, Intersection lists.

use crate::command::{FieldValue, Pick, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{BodyKind, Solid};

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

fn activate_box(s: &mut Session, key: &str) {
    s.set_field(
        key,
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
}

fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

/// The result of `feature`, of kind `kind`, without an error.
fn result(s: &Session, feature: FeatureId, kind: BodyKind) -> &Solid {
    assert_eq!(s.cx.build.error(feature), None);
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(kind));
    &shape.solid
}

/// Points along every edge of the wire `feature` made.
fn wire_points(s: &Session, feature: FeatureId) -> Vec<DVec3> {
    let solid = result(s, feature, BodyKind::Wire);
    solid
        .edges
        .iter()
        .flat_map(|e| (0..=40).map(move |k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 40.0)))
        .collect()
}

/// The ends of the wire `feature` made: the vertices on one edge only.
fn wire_ends(s: &Session, feature: FeatureId) -> Vec<DVec3> {
    let solid = result(s, feature, BodyKind::Wire);
    let mut ends: Vec<DVec3> = Vec::new();
    for e in &solid.edges {
        for p in [e.eval(e.t0), e.eval(e.t1)] {
            if let Some(k) = ends.iter().position(|q| q.distance(p) < 1e-6) {
                ends.remove(k);
            } else {
                ends.push(p);
            }
        }
    }
    ends
}

/// The point feature `feature` made.
fn point_of(s: &Session, feature: FeatureId) -> DVec3 {
    result(s, feature, BodyKind::Point).vertices[0]
}

fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-4, "{a} is not {b}");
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

/// A plane `offset` from the xy plane.
fn plane_at(s: &mut Session, offset: f64) -> FeatureId {
    let xy = id_of(s, "xy plane");
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(offset));
    ok(s)
}

/// A duct's centre line in the xy plane: 40 along X, a quarter bend of
/// radius 15, 30 along Y.
fn duct(s: &mut Session) -> FeatureId {
    let curves = [
        line(v(0.0, 0.0), v(40.0, 0.0)),
        SketchEntity::Arc {
            center: v(40.0, 15.0),
            start: v(40.0, 0.0),
            end: v(55.0, 15.0),
        },
        line(v(55.0, 15.0), v(55.0, 45.0)),
    ];
    sketch_of(s, "xy plane", &curves)
}

/// How far `p` (projected on xy) is from the duct's centre line.
fn from_duct(p: DVec3) -> f64 {
    let q = DVec2::new(p.x, p.y);
    let seg = |a: DVec2, b: DVec2| {
        let t = ((q - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        q.distance(a + (b - a) * t)
    };
    let c = DVec2::new(40.0, 15.0);
    let arc = if q.x >= 40.0 && q.y <= 15.0 {
        (q.distance(c) - 15.0).abs()
    } else {
        f64::MAX
    };
    seg(v(0.0, 0.0), v(40.0, 0.0))
        .min(seg(v(55.0, 15.0), v(55.0, 45.0)))
        .min(arc)
}

#[test]
fn a_duct_centre_line_offset_in_3d_and_combined() {
    let mut s = Session::new();
    let centre = duct(&mut s);
    // The dialog opens at once with empty boxes: no error; OK says what
    // is missing and keeps the dialog.
    assert!(s.run("gsd_curve_offset_3d"));
    assert_eq!(s.error, None);
    assert_eq!(filled(&s, "f_gsd_curve"), None);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_missing"));
    assert_eq!(s.active_id(), Some("gsd_curve_offset_3d"));
    s.error = None;
    // The curve, then the pulling direction (the xy plane: along Z).
    s.click(centre, false);
    assert_eq!(filled(&s, "f_gsd_curve"), Some(Pick::Feature(centre)));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    s.set_field("f_curve_offset_distance", FieldValue::Length(5.0));
    let offset = ok(&mut s);
    assert_eq!(s.cx.doc.feature(offset).unwrap().name, "3D Curve Offset.1");
    for p in wire_points(&s, offset) {
        assert!(p.z.abs() < 1e-6, "{p}");
        assert!((from_duct(p) - 5.0).abs() < 1e-3, "{p}: {}", from_duct(p));
    }
    let side = wire_ends(&s, offset)
        .into_iter()
        .find(|p| p.x.abs() < 1e-6)
        .expect("an end at x = 0")
        .y;
    // Redefine: the other side, then a fold refused with its reason.
    s.activate(offset);
    s.set_field("f_curve_offset_reverse", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let other = wire_ends(&s, offset)
        .into_iter()
        .find(|p| p.x.abs() < 1e-6)
        .unwrap()
        .y;
    assert!((other + side).abs() < 1e-6, "{side} {other}");
    s.activate(offset);
    s.set_field("f_curve_offset_reverse", FieldValue::Bool(side < 0.0));
    s.set_field("f_curve_offset_distance", FieldValue::Length(16.0));
    s.ok();
    assert_eq!(s.error, Some("err_curve_offset_fold"));
    s.cancel();
    // Combine: the duct seen from above with a side view rising along it
    // (a V in the zx plane: |z| = |x|; a straight line would span no plane), each along its plane's normal.
    let side_view = sketch_of(
        &mut s,
        "zx plane",
        &[
            line(v(-100.0, 100.0), v(0.0, 0.0)),
            line(v(0.0, 0.0), v(100.0, 100.0)),
        ],
    );
    assert!(s.run("gsd_combine"));
    assert_eq!(
        field(&s, "f_combine_mode"),
        FieldValue::Choice {
            options: &["opt_combine_normal", "opt_combine_along"],
            selected: 0
        }
    );
    s.click(centre, false);
    s.click(side_view, false);
    let combined = ok(&mut s);
    assert_eq!(s.cx.doc.feature(combined).unwrap().name, "Combine.1");
    let pts = wire_points(&s, combined);
    for p in &pts {
        assert!(from_duct(*p) < 1e-3, "{p}");
        assert!((p.z.abs() - p.x.abs()).abs() < 1e-3, "{p}");
    }
    assert!(pts.iter().any(|p| p.z.abs() > 50.0));
    // Along directions: the same curves along Z and Y give the same curve.
    s.activate(combined);
    s.set_field("f_combine_mode", choice(1));
    activate_box(&mut s, "f_combine_direction1");
    s.click(xy, false);
    let zx = id_of(&s, "zx plane");
    s.click(zx, false);
    s.ok();
    assert_eq!(s.error, None);
    for p in wire_points(&s, combined) {
        assert!((p.z.abs() - p.x.abs()).abs() < 1e-3, "{p}");
    }
    // Undo goes back to Normal; save and open.
    assert!(s.run("undo"));
    match &s.cx.doc.feature(combined).unwrap().kind {
        FeatureKind::Combine(x) => assert!(x.first_direction.is_none()),
        other => panic!("{other:?}"),
    }
    assert!(s.run("redo"));
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    result(&t, combined, BodyKind::Wire);
    result(&t, offset, BodyKind::Wire);
}

/// A bottle body: a cylinder of radius 30 about Y from y = 0 to 60, a
/// revolved surface of a sketched line.
fn bottle(s: &mut Session) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let p = id_of(s, "xy plane");
    s.click(p, false);
    let id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    sk.add(line(v(30.0, 0.0), v(30.0, 60.0)));
    let axis = sk.add(line(v(0.0, -10.0), v(0.0, 120.0)));
    sk.set_role(axis, crate::sketch::ElementRole::Axis);
    assert!(s.run("exit_sketch"));
    s.click_empty();
    assert!(s.run("gsd_revolve"));
    s.click(id, false);
    ok(s)
}

#[test]
fn reflect_lines_and_an_isoparametric_curve_on_a_bottle() {
    let mut s = Session::new();
    let body = bottle(&mut s);
    // Reflect Line: the silhouette seen along X (90 degrees from the
    // normal) is the two generators at z = +-30.
    assert!(s.run("gsd_reflect_line"));
    assert_eq!(s.error, None);
    s.click_sub(body, SubRef::Face(0), false);
    assert_eq!(filled(&s, "f_reflect_support"), Some(Pick::Feature(body)));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    let reflect = ok(&mut s);
    assert_eq!(s.cx.doc.feature(reflect).unwrap().name, "Reflect Line.1");
    let pts = wire_points(&s, reflect);
    assert!(pts.iter().any(|p| p.z > 29.0) && pts.iter().any(|p| p.z < -29.0));
    for p in &pts {
        assert!(p.x.abs() < 1e-3 && (p.z.abs() - 30.0).abs() < 1e-3, "{p}");
    }
    // At 45 degrees from the normal: the two generators on the +X side
    // where x = |z| (the normal leans towards the direction).
    s.activate(reflect);
    s.set_field("f_reflect_angle", FieldValue::Angle(45f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(result(&s, reflect, BodyKind::Wire).edges.len(), 2);
    for p in wire_points(&s, reflect) {
        assert!((p.x - p.z.abs()).abs() < 1e-3, "{p}");
    }
    // The Tangent reference measures from the tangent plane: 45 there is
    // 45 from the normal too, the same lines.
    s.activate(reflect);
    s.set_field("f_reflect_reference", choice(1));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(result(&s, reflect, BodyKind::Wire).edges.len(), 2);
    // Isoparametric Curve through a point on the body at y = 40: one way a
    // ring, swapped a generator.
    let at = point_at(&mut s, DVec3::new(30.0, 40.0, 0.0));
    assert!(s.run("gsd_isoparametric"));
    s.click_sub(body, SubRef::Face(0), false);
    s.click(at, false);
    let iso = ok(&mut s);
    let ring = |pts: &[DVec3]| {
        pts.iter().all(|p| {
            (p.y - 40.0).abs() < 1e-4 && (DVec2::new(p.x, p.z).length() - 30.0).abs() < 1e-4
        })
    };
    let generator = |pts: &[DVec3]| {
        pts.iter()
            .all(|p| (p.x - 30.0).abs() < 1e-4 && p.z.abs() < 1e-4)
    };
    let first = wire_points(&s, iso);
    assert!(ring(&first) || generator(&first));
    s.activate(iso);
    s.set_field("f_iso_swap", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let second = wire_points(&s, iso);
    assert!(if ring(&first) {
        generator(&second)
    } else {
        ring(&second)
    });
    // Another point gives another curve in the same wire.
    let beside = point_at(&mut s, DVec3::new(0.0, 44.0, 30.0));
    let edges = result(&s, iso, BodyKind::Wire).edges.len();
    s.activate(iso);
    let held = filled(&s, "f_gsd_point");
    s.set_field(
        "f_gsd_point",
        FieldValue::Slot {
            filled: held,
            active: true,
        },
    );
    s.click(beside, false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(result(&s, iso, BodyKind::Wire).edges.len(), 2 * edges);
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
}

#[test]
fn a_spine_through_bottle_neck_sections() {
    let mut s = Session::new();
    // The shoulder ring at z = 60, the neck ring at z = 80 set off by 5,
    // and the plane of the mouth at z = 100.
    let shoulder = plane_at(&mut s, 60.0);
    let neck = plane_at(&mut s, 80.0);
    let mouth = plane_at(&mut s, 100.0);
    let ring1 = sketch_on(
        &mut s,
        shoulder,
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 30.0,
        }],
    );
    let ring2 = sketch_on(
        &mut s,
        neck,
        &[SketchEntity::Circle {
            center: v(5.0, 0.0),
            radius: 10.0,
        }],
    );
    assert!(s.run("gsd_spine"));
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_missing"));
    s.error = None;
    s.click(ring1, false);
    s.click(ring2, false);
    s.click(mouth, false);
    assert_eq!(filled(&s, "f_spine_sections"), Some(Pick::Several(3)));
    let spine = ok(&mut s);
    assert_eq!(s.cx.doc.feature(spine).unwrap().name, "Spine.1");
    let ends = wire_ends(&s, spine);
    assert_eq!(ends.len(), 2);
    let (a, b) = if ends[0].z < ends[1].z {
        (ends[0], ends[1])
    } else {
        (ends[1], ends[0])
    };
    near(a, DVec3::new(0.0, 0.0, 60.0));
    near(b, DVec3::new(5.0, 0.0, 100.0));
    let pts = wire_points(&s, spine);
    // Through the neck ring's centre (samples about 1 mm apart).
    let gap = pts
        .iter()
        .map(|p| p.distance(DVec3::new(5.0, 0.0, 80.0)))
        .fold(f64::MAX, f64::min);
    assert!(gap < 0.6, "{gap}");
    // One section only: refused.
    s.activate(spine);
    activate_box(&mut s, "f_spine_sections");
    s.click(ring1, false);
    s.ok();
    assert!(s.error.is_some());
    s.cancel();
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    result(&t, spine, BodyKind::Wire);
}

#[test]
fn a_cam_track_spiral_and_its_polar_extremes() {
    let mut s = Session::new();
    let centre = point_at(&mut s, DVec3::ZERO);
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_spiral"));
    assert_eq!(s.error, None);
    s.click(xy, false);
    s.click(centre, false);
    s.set_field("f_spiral_start_radius", FieldValue::Length(20.0));
    s.set_field("f_spiral_end_radius", FieldValue::Length(35.0));
    s.set_field("f_spiral_revolutions", FieldValue::Number(1.0));
    s.set_field(
        "f_spiral_end_angle",
        FieldValue::Angle(std::f64::consts::PI),
    );
    let spiral = ok(&mut s);
    assert_eq!(s.cx.doc.feature(spiral).unwrap().name, "Spiral.1");
    let mut radii: Vec<f64> = wire_ends(&s, spiral)
        .iter()
        .map(|p| {
            assert!(p.z.abs() < 1e-9);
            p.length()
        })
        .collect();
    radii.sort_by(f64::total_cmp);
    assert!(
        (radii[0] - 20.0).abs() < 1e-6 && (radii[1] - 35.0).abs() < 1e-6,
        "{radii:?}"
    );
    // The radius grows evenly: 1.5 turns over 15 mm, 10 per turn.
    for p in wire_points(&s, spiral) {
        assert!(p.length() > 20.0 - 1e-6 && p.length() < 35.0 + 1e-6);
    }
    // Radius & Pitch: the end radius and 5 per turn make 3 turns.
    s.activate(spiral);
    s.set_field("f_spiral_mode", choice(2));
    s.set_field("f_spiral_pitch", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
    // A pitch of zero cannot reach the end radius.
    s.activate(spiral);
    s.set_field("f_spiral_pitch", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_spiral_value"));
    s.cancel();
    // Extremum Polar: the furthest point of the track is at 35, the
    // nearest at 20.
    assert!(s.run("gsd_extremum_polar"));
    s.click(spiral, false);
    s.click(xy, false);
    let far = ok(&mut s);
    assert_eq!(s.cx.doc.feature(far).unwrap().name, "Extremum Polar.1");
    assert!((point_of(&s, far).length() - 35.0).abs() < 1e-4);
    assert!(s.run("gsd_extremum_polar"));
    s.set_field("f_polar_kind", choice(1));
    s.click(spiral, false);
    s.click(xy, false);
    let close = ok(&mut s);
    assert!((point_of(&s, close).length() - 20.0).abs() < 1e-4);
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
}

/// A block padded from a rectangle `a`-`b` sketched on the xy plane,
/// `height` up (or both ways when `mirrored`).
fn housing(s: &mut Session, a: DVec2, b: DVec2, height: f64, mirrored: bool) -> FeatureId {
    let p = [a, v(b.x, a.y), b, v(a.x, b.y)];
    let curves: Vec<SketchEntity> = (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect();
    let sketch = sketch_of(s, "xy plane", &curves);
    assert!(s.run("pad"));
    s.click(sketch, false);
    s.set_field("f_length", FieldValue::Length(height));
    s.set_field("f_mirrored", FieldValue::Bool(mirrored));
    ok(s)
}

/// The top face of `pad` (its end cap).
fn top_of(s: &Session, pad: FeatureId) -> usize {
    s.cx.build
        .shape(pad)
        .expect("a body")
        .faces
        .iter()
        .position(|n| n.feature == pad && n.role == crate::naming::Role::EndCap)
        .expect("the pad's top")
}

#[test]
fn the_extremum_of_a_housing() {
    let mut s = Session::new();
    let pad = housing(&mut s, v(0.0, 0.0), v(60.0, 40.0), 25.0, false);
    let (xy, yz, zx) = (
        id_of(&s, "xy plane"),
        id_of(&s, "yz plane"),
        id_of(&s, "zx plane"),
    );
    assert!(s.run("gsd_extremum"));
    assert_eq!(s.error, None);
    let top = top_of(&s, pad);
    s.click_sub(pad, SubRef::Face(top), false);
    assert!(filled(&s, "f_extremum_element").is_some());
    s.click(xy, false);
    // The whole top is highest: the note asks for another direction.
    s.ok();
    assert_eq!(s.error, Some("err_extremum_not_unique"));
    s.error = None;
    activate_box(&mut s, "f_extremum_direction2");
    s.click(yz, false);
    activate_box(&mut s, "f_extremum_direction3");
    s.click(zx, false);
    s.set_field("f_extremum_max3", choice(1));
    let corner = ok(&mut s);
    assert_eq!(s.cx.doc.feature(corner).unwrap().name, "Extremum.1");
    let p = point_of(&s, corner);
    assert!(
        (p.z - 25.0).abs() < 1e-6 && (p.x - 60.0).abs() < 1e-6,
        "{p}"
    );
    assert!(p.y.abs() < 1e-6 || (p.y - 40.0).abs() < 1e-6, "{p}");
    // Min along the second direction: the corner at x = 0.
    s.activate(corner);
    s.set_field("f_extremum_max2", choice(1));
    s.ok();
    assert_eq!(s.error, None);
    let q = point_of(&s, corner);
    assert!(q.x.abs() < 1e-6 && (q.z - 25.0).abs() < 1e-6, "{q}");
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
}

/// The solid of the part.
fn solid(s: &Session) -> &Solid {
    &s.cx
        .build
        .shapes
        .iter()
        .find(|sh| sh.solid.kind() == Some(BodyKind::Solid))
        .expect("a solid")
        .solid
}

fn volume(s: &Session) -> f64 {
    kangal_kernel::measure::solid_properties(solid(s))
        .expect("a closed solid")
        .volume
}

/// A spherical cap on the housing's wall at y = `wall`: base circle of
/// radius 10 on the wall, height 5 (sphere radius 12.5), bulging away
/// from the housing (`out`) or into it; revolved about Y.
fn cap(s: &mut Session, wall: f64, out: bool) -> FeatureId {
    let dir = wall.signum() * if out { 1.0 } else { -1.0 };
    let centre = v(0.0, wall - dir * 7.5);
    let (rim, top) = (v(10.0, wall), v(0.0, wall + dir * 5.0));
    // Counter-clockwise from start to end about the centre.
    let (start, end) = if dir > 0.0 { (rim, top) } else { (top, rim) };
    s.click_empty();
    assert!(s.run("sketch"));
    let p = id_of(s, "xy plane");
    s.click(p, false);
    let id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    sk.add(SketchEntity::Arc {
        center: centre,
        start,
        end,
    });
    let axis = sk.add(line(v(0.0, -60.0), v(0.0, 60.0)));
    sk.set_role(axis, crate::sketch::ElementRole::Axis);
    assert!(s.run("exit_sketch"));
    s.click_empty();
    assert!(s.run("gsd_revolve"));
    s.click(id, false);
    ok(s)
}

/// A housing: a block 40 x 40 x 40 about the origin (padded 20 both
/// ways), so the centres of its walls at y = +-20 lie on the Y axis, the
/// caps' revolve axis. The pad and the wall's y.
fn lid(s: &mut Session) -> (FeatureId, f64) {
    let pad = housing(s, v(-20.0, -20.0), v(20.0, 20.0), 20.0, true);
    (pad, 20.0)
}

#[test]
fn a_dome_sewn_on_a_housing_lid() {
    let mut s = Session::new();
    let (_, wall) = lid(&mut s);
    let block = volume(&s);
    assert!((block - 64000.0).abs() < 1e-6, "{block}");
    let cap_volume = std::f64::consts::PI * 25.0 * (3.0 * 12.5 - 5.0) / 3.0;
    let dome = cap(&mut s, wall, true);
    // The dialog opens at once; OK without a surface says so.
    s.click_empty();
    assert!(s.run("pd_sew_surface"));
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.error, Some("err_sew_no_surface"));
    s.error = None;
    s.click_sub(dome, SubRef::Face(0), false);
    assert_eq!(filled(&s, "f_pd_sew_surface"), Some(Pick::Feature(dome)));
    let sew = ok(&mut s);
    assert_eq!(s.cx.doc.feature(sew).unwrap().name, "SewSurface.1");
    let added = volume(&s) - block;
    assert!(
        (added - cap_volume).abs() < 5e-3 * cap_volume,
        "{added} {cap_volume}"
    );
    // A dent on the opposite wall removes the same.
    let dent = cap(&mut s, -wall, false);
    s.click_empty();
    assert!(s.run("pd_sew_surface"));
    s.click(dent, false);
    ok(&mut s);
    assert!(
        (volume(&s) - block).abs() < 1e-2 * cap_volume,
        "{}",
        volume(&s)
    );
    // Undo takes the dent back out.
    assert!(s.run("undo"));
    assert!((volume(&s) - block - cap_volume).abs() < 5e-3 * cap_volume);
    assert!(s.run("redo"));
    // Save and open.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert!((volume(&t) - block).abs() < 1e-2 * cap_volume);
    // A cap sunk inside the block (its rim off the wall) is refused.
    let sunk = cap(&mut s, wall - 3.0, true);
    s.click_empty();
    assert!(s.run("pd_sew_surface"));
    s.click(sunk, false);
    s.ok();
    assert_eq!(s.error, Some("err_sew_inside"));
    assert!(s.dialog().is_some(), "the dialog stays open");
    s.cancel();
}

#[test]
fn intersection_lists_make_one_result_per_pair() {
    let mut s = Session::new();
    let centre = duct(&mut s);
    let a = sketch_of(&mut s, "xy plane", &[line(v(10.0, -5.0), v(10.0, 5.0))]);
    let b = sketch_of(&mut s, "xy plane", &[line(v(20.0, -5.0), v(20.0, 5.0))]);
    let before = s.cx.doc.state.features.len();
    assert!(s.run("gsd_intersection"));
    s.click(centre, false);
    s.click(a, false);
    s.click(b, false);
    assert_eq!(filled(&s, "f_gsd_second"), Some(Pick::Several(2)));
    s.ok();
    assert_eq!(s.error, None);
    let made: Vec<FeatureId> = s.cx.doc.state.features[before..]
        .iter()
        .filter(|f| matches!(f.kind, FeatureKind::Intersection(_)))
        .map(|f| f.id)
        .collect();
    assert_eq!(made.len(), 2);
    let mut xs: Vec<f64> = made.iter().map(|f| point_of(&s, *f).x).collect();
    xs.sort_by(f64::total_cmp);
    assert!(
        (xs[0] - 10.0).abs() < 1e-6 && (xs[1] - 20.0).abs() < 1e-6,
        "{xs:?}"
    );
    // One undo step takes both back.
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state.features.len(), before);
}

/// The sample opens with its new features built.
#[test]
fn the_sample_keeps_its_wireframe_and_sew() {
    let text = include_str!("../../../kangal-core/tests/samples/wireframe_sew.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert_eq!(s.cx.build.errors, vec![]);
    result(&s, id_of(&s, "3D Curve Offset.1"), BodyKind::Wire);
    result(&s, id_of(&s, "Spiral.1"), BodyKind::Wire);
    point_of(&s, id_of(&s, "Extremum Polar.1"));
    point_of(&s, id_of(&s, "Extremum.1"));
    assert!(s.cx.build.error(id_of(&s, "SewSurface.1")).is_none());
}

/// The edge of what is seen of a bottle of radius 30 from 60 off its axis:
/// two generators at x = 15. No direction is asked for.
#[test]
fn a_reflect_line_from_a_point() {
    let mut s = Session::new();
    let body = bottle(&mut s);
    let eye = point_at(&mut s, DVec3::new(60.0, 30.0, 0.0));
    s.click_empty();
    assert!(s.run("gsd_reflect_line"));
    s.click_sub(body, SubRef::Face(0), false);
    let active = true;
    s.set_field(
        "f_reflect_source",
        FieldValue::Slot {
            filled: filled(&s, "f_reflect_source"),
            active,
        },
    );
    s.click(eye, false);
    let seen = ok(&mut s);
    for p in wire_points(&s, seen) {
        assert!((p.x - 15.0).abs() < 1e-3, "{p}");
    }
    assert_eq!(result(&s, seen, BodyKind::Wire).edges.len(), 2);
}
