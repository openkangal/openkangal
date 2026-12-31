// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sphere and Cylinder of Surface Design, driven through the session
//! like a user: the dialog with its selection boxes, the values, OK, a
//! redefinition, the refusals.

use crate::command::{FieldValue, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::check::check_sheet;
use kangal_kernel::measure::face_properties;
use std::f64::consts::{FRAC_PI_2, PI};

fn last(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-4 * (1.0 + b.abs()), "{a} vs {b}");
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

/// The sheet `feature` made, checked.
fn sheet(s: &Session, feature: FeatureId) -> &Solid {
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Sheet));
    assert_eq!(check_sheet(&shape.solid), Ok(()));
    &shape.solid
}

fn area(s: &Session, feature: FeatureId) -> f64 {
    let solid = sheet(s, feature);
    (0..solid.faces.len())
        .map(|f| face_properties(solid, f).expect("an area").area)
        .sum()
}

fn xy_plane(s: &Session) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == "xy plane")
        .expect("the xy plane")
        .id
}

#[test]
fn a_sphere_whole_and_as_a_patch() {
    let mut s = Session::new();
    let centre = point_at(&mut s, DVec3::new(10.0, -5.0, 3.0));
    // The dialog opens with its Center box.
    assert!(s.run("gsd_sphere"));
    s.click(centre, false);
    s.set_field("f_gsd_radius", FieldValue::Length(15.0));
    s.set_field("f_gsd_whole_sphere", FieldValue::Bool(true));
    let whole = ok(&mut s);
    near(area(&s, whole), 4.0 * PI * 15.0 * 15.0);
    // A patch: parallels -30°..60°, meridians 0°..90°.
    assert!(s.run("gsd_sphere"));
    s.click(centre, false);
    s.set_field("f_gsd_radius", FieldValue::Length(10.0));
    let (p0, p1, m0, m1) = (-PI / 6.0, PI / 3.0, 0.0, FRAC_PI_2);
    s.set_field("f_gsd_parallel_start", FieldValue::Angle(p0));
    s.set_field("f_gsd_parallel_end", FieldValue::Angle(p1));
    s.set_field("f_gsd_meridian_start", FieldValue::Angle(m0));
    s.set_field("f_gsd_meridian_end", FieldValue::Angle(m1));
    let patch = ok(&mut s);
    near(area(&s, patch), 100.0 * (m1 - m0) * (p1.sin() - p0.sin()));
    // Redefined: a larger radius scales the area.
    s.activate(patch);
    s.set_field("f_gsd_radius", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, None);
    near(area(&s, patch), 400.0 * (m1 - m0) * (p1.sin() - p0.sin()));
    // Parallels out of order are refused with the reason.
    s.activate(patch);
    s.set_field("f_gsd_parallel_start", FieldValue::Angle(1.2));
    s.set_field("f_gsd_parallel_end", FieldValue::Angle(0.2));
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
}

#[test]
fn a_cylinder_with_two_lengths_and_mirrored() {
    let mut s = Session::new();
    let point = point_at(&mut s, DVec3::new(0.0, 0.0, 5.0));
    let xy = xy_plane(&s);
    assert!(s.run("gsd_cylinder"));
    s.click(point, false);
    s.click(xy, false);
    s.set_field("f_gsd_radius", FieldValue::Length(8.0));
    s.set_field("f_gsd_length1", FieldValue::Length(30.0));
    s.set_field("f_gsd_length2", FieldValue::Length(10.0));
    let tube = ok(&mut s);
    near(area(&s, tube), 2.0 * PI * 8.0 * 40.0);
    // Mirrored extent: Length 2 follows Length 1.
    s.activate(tube);
    s.set_field("f_gsd_mirrored", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    near(area(&s, tube), 2.0 * PI * 8.0 * 60.0);
    match &s.cx.doc.feature(tube).unwrap().kind {
        FeatureKind::Cylinder(c) => near(c.second_length(), 30.0),
        other => panic!("{other:?}"),
    }
    // Two lengths adding up to zero are refused.
    s.activate(tube);
    s.set_field("f_gsd_mirrored", FieldValue::Bool(false));
    s.set_field("f_gsd_length1", FieldValue::Length(0.0));
    s.set_field("f_gsd_length2", FieldValue::Length(0.0));
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
}

/// A part with a whole sphere, a sphere patch, a cylinder with two
/// lengths and a mirrored one.
#[test]
fn a_sphere_follows_its_axis_system() {
    let mut s = Session::new();
    let centre = point_at(&mut s, DVec3::new(4.0, 2.0, -3.0));
    // An axis system whose x axis is the part's z: its own z lies in the
    // part's xy plane.
    let a = point_at(&mut s, DVec3::ZERO);
    let b = point_at(&mut s, DVec3::Z * 10.0);
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_line"));
    let up = ok(&mut s);
    assert!(s.run("axis_system"));
    s.set_field(
        "f_as_x",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(up, false);
    let system = ok(&mut s);
    let z = match s.cx.build.resolved(system) {
        Some(crate::reference::Resolved::Frame { z, .. }) => z,
        other => panic!("not a frame: {other:?}"),
    };
    assert!(z.z.abs() < 1e-9, "{z:?}");
    // The upper half about the system's z (parallels 0°..90°, a quarter
    // of meridians).
    assert!(s.run("gsd_sphere"));
    s.click(centre, false);
    s.set_field(
        "f_gsd_axis_system",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(system, false);
    s.set_field("f_gsd_radius", FieldValue::Length(10.0));
    s.set_field("f_gsd_parallel_start", FieldValue::Angle(0.0));
    s.set_field("f_gsd_parallel_end", FieldValue::Angle(FRAC_PI_2));
    s.set_field("f_gsd_meridian_start", FieldValue::Angle(0.0));
    s.set_field("f_gsd_meridian_end", FieldValue::Angle(FRAC_PI_2));
    let cap = ok(&mut s);
    near(area(&s, cap), 100.0 * FRAC_PI_2);
    let c = DVec3::new(4.0, 2.0, -3.0);
    let mesh = kangal_kernel::tess::tessellate(sheet(&s, cap));
    let heights: Vec<f64> = mesh
        .edges
        .iter()
        .flatten()
        .map(|p| (*p - c).dot(z))
        .collect();
    let lowest = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert!(lowest > -1e-6, "{lowest}");
    near(highest, 10.0);
    match &s.cx.doc.feature(cap).unwrap().kind {
        FeatureKind::Sphere(x) => assert!(x.axis_system.is_some()),
        other => panic!("{other:?}"),
    }
    // Emptied, the sphere is about the part's z again.
    s.activate(cap);
    s.set_field(
        "f_gsd_axis_system",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    let mesh = kangal_kernel::tess::tessellate(sheet(&s, cap));
    let lowest = mesh
        .edges
        .iter()
        .flatten()
        .map(|p| p.z - c.z)
        .fold(f64::INFINITY, f64::min);
    assert!(lowest > -1e-6, "{lowest}");
}

fn primitives_part() -> Session {
    let mut s = Session::new();
    let centre = point_at(&mut s, DVec3::new(0.0, 0.0, 20.0));
    let xy = xy_plane(&s);
    assert!(s.run("gsd_sphere"));
    s.click(centre, false);
    s.set_field("f_gsd_whole_sphere", FieldValue::Bool(true));
    ok(&mut s);
    assert!(s.run("gsd_sphere"));
    s.click(centre, false);
    s.set_field("f_gsd_radius", FieldValue::Length(30.0));
    ok(&mut s);
    for mirrored in [false, true] {
        assert!(s.run("gsd_cylinder"));
        s.click(centre, false);
        s.click(xy, false);
        s.set_field("f_gsd_radius", FieldValue::Length(12.0));
        s.set_field("f_gsd_length1", FieldValue::Length(25.0));
        s.set_field("f_gsd_length2", FieldValue::Length(5.0));
        s.set_field("f_gsd_mirrored", FieldValue::Bool(mirrored));
        ok(&mut s);
    }
    s.refresh();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.cx.doc.state.name = "spheres and cylinders".into();
    s
}

#[test]
fn a_saved_part_keeps_its_spheres_and_cylinders() {
    let t = primitives_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let kinds = |s: &Session, f: fn(&FeatureKind) -> bool| {
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|x| f(&x.kind))
            .count()
    };
    assert_eq!(kinds(&s, |k| matches!(k, FeatureKind::Sphere(_))), 2);
    assert_eq!(kinds(&s, |k| matches!(k, FeatureKind::Cylinder(_))), 2);
}
