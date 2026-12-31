// SPDX-License-Identifier: AGPL-3.0-or-later
//! The selection box context menu: a box that wants an axis takes the absolute
//! X / Y / Z axis without an axis system, a box that wants a plane an origin
//! plane; stored as the part origin's arrow, so it is saved and reopened like
//! a picked one.

use crate::command::{FieldValue, Pick};
use crate::doc::FeatureId;
use crate::reference::{AbsoluteRef, FramePart, FrameRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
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
    s.cx.doc.state.features.last().unwrap().id
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<SketchEntity> {
    let p = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
    (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

fn sketch_on(s: &mut Session, plane: &str, curves: &[SketchEntity]) -> FeatureId {
    let p = id_of(s, plane);
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(p, false);
    let id = s.cx.active_sketch.expect("the support was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add((c).clone());
    }
    assert!(s.run("exit_sketch"));
    id
}

/// A bracket plate [0, 40] x [0, 20] x [0, 10] with no axis system.
fn plate() -> (Session, FeatureId) {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane", &rect(0.0, 0.0, 40.0, 20.0));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let pad = last(&s);
    (s, pad)
}

fn slot(s: &Session, key: &str) -> Option<Pick> {
    s.dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == key)
        .and_then(|f| match f.value {
            FieldValue::Slot { filled, .. } => filled,
            _ => None,
        })
}

fn same(a: DVec3, b: DVec3) -> bool {
    a.abs_diff_eq(b, 1e-9)
}

#[test]
fn absolute_entries_are_named_the_way_users_and_agents_write_them() {
    for (text, want) in [
        ("X Axis", AbsoluteRef::XAxis),
        ("y axis", AbsoluteRef::YAxis),
        ("Z", AbsoluteRef::ZAxis),
        ("XY Plane", AbsoluteRef::XyPlane),
        ("yz plane", AbsoluteRef::YzPlane),
        ("zx", AbsoluteRef::ZxPlane),
    ] {
        assert_eq!(AbsoluteRef::from_name(text), Some(want), "{text}");
    }
    assert_eq!(AbsoluteRef::from_name("W Axis"), None);
    assert_eq!(AbsoluteRef::from_name("xz plane"), None);
}

#[test]
fn rotation_about_the_absolute_z_axis_without_an_axis_system() {
    let (mut s, pad) = plate();
    assert!(!s
        .cx
        .doc
        .state
        .features
        .iter()
        .any(|f| matches!(f.kind, crate::doc::FeatureKind::AxisSystem(_))));
    assert!(s.run("part_rotation"));
    // Right-click on the axis box: it becomes the active box and offers the
    // three axes.
    assert!(s.activate_slot("f_rot_axis"));
    let menu = s.slot_menu("f_rot_axis");
    for a in [AbsoluteRef::XAxis, AbsoluteRef::YAxis, AbsoluteRef::ZAxis] {
        assert!(menu.contains(&a), "{a:?} in {menu:?}");
    }
    s.fill_slot("f_rot_axis", AbsoluteRef::ZAxis);
    assert_eq!(s.error, None);
    assert_eq!(
        slot(&s, "f_rot_axis"),
        Some(Pick::Frame(FrameRef::origin(FramePart::Z)))
    );
    assert_eq!(
        s.pick_name(&Pick::Frame(FrameRef::origin(FramePart::Z))),
        "Z Axis"
    );
    s.set_field("f_rot_angle", FieldValue::Angle(90f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    let (lo, hi) = crate::body::bounds(&s.cx.build.shape(pad).unwrap().solid).unwrap();
    assert!(
        same(lo, DVec3::new(-20.0, 0.0, 0.0)) && same(hi, DVec3::new(0.0, 40.0, 10.0)),
        "{lo} {hi}"
    );
    // Stored as the part origin's Z arrow: saved and reopened, the same.
    let text = s.document_text();
    assert!(text.contains("\"Frame\""), "a Frame reference in the file");
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(t.cx.build.errors.is_empty(), "{:?}", t.cx.build.errors);
    let (lo2, hi2) = crate::body::bounds(&t.cx.build.shape(pad).unwrap().solid).unwrap();
    assert!(same(lo, lo2) && same(hi, hi2));
    // One undo step for the whole rotation.
    assert!(s.run("undo"));
    let (lo, _) = crate::body::bounds(&s.cx.build.shape(pad).unwrap().solid).unwrap();
    assert!(same(lo, DVec3::ZERO));
}

#[test]
fn shaft_about_the_absolute_z_axis() {
    // A ring profile on the zx plane (H = z, V = x): z in [0, 10], x in
    // [5, 10], turned about the absolute Z axis.
    let mut s = Session::new();
    sketch_on(&mut s, "zx plane", &rect(0.0, 5.0, 10.0, 10.0));
    assert!(s.run("shaft"));
    assert!(s.activate_slot("f_revolve_axis"));
    let menu = s.slot_menu("f_revolve_axis");
    assert_eq!(
        menu,
        vec![AbsoluteRef::XAxis, AbsoluteRef::YAxis, AbsoluteRef::ZAxis],
        "an axis box offers the axes, not the planes"
    );
    s.fill_slot("f_revolve_axis", AbsoluteRef::ZAxis);
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.error, None, "the shaft was made");
    let shaft = last(&s);
    let vol = s.cx.build.shape(shaft).unwrap().mesh.volume();
    let want = PI * (100.0 - 25.0) * 10.0;
    assert!((vol - want).abs() < 1e-2 * want, "{vol} vs {want}");
    let (lo, hi) = crate::body::bounds(&s.cx.build.shape(shaft).unwrap().solid).unwrap();
    assert!(
        (lo.z).abs() < 1e-6 && (hi.z - 10.0).abs() < 1e-6,
        "about Z: {lo} {hi}"
    );
    assert!((hi.x - 10.0).abs() < 1e-6 && (hi.y - 10.0).abs() < 1e-6);
}

#[test]
fn a_plane_box_offers_the_origin_planes_and_a_box_refuses_what_it_does_not_take() {
    let (mut s, _) = plate();
    // A plane offset from a plane: its reference box takes planes.
    s.click_empty();
    assert!(s.run("ref_plane"));
    let key = s
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| matches!(f.value, FieldValue::Slot { .. }))
        .map(|f| f.key)
        .expect("a selection box");
    assert!(s.activate_slot(key));
    let menu = s.slot_menu(key);
    assert!(menu.contains(&AbsoluteRef::YzPlane), "{menu:?}");
    s.fill_slot(key, AbsoluteRef::YzPlane);
    assert_eq!(s.error, None);
    assert_eq!(slot(&s, key), Some(Pick::Feature(id_of(&s, "yz plane"))));
    s.cancel();

    // The Shaft's axis box does not take a plane; an unknown box is said.
    sketch_on(&mut s, "zx plane", &rect(0.0, 5.0, 10.0, 10.0));
    assert!(s.run("shaft"));
    s.fill_slot("f_revolve_axis", AbsoluteRef::XyPlane);
    assert_eq!(s.error, Some("err_slot_refuses"));
    assert_eq!(slot(&s, "f_revolve_axis"), None);
    s.fill_slot("f_nothing", AbsoluteRef::ZAxis);
    assert_eq!(s.error, Some("err_slot_unknown"));
    assert!(s.slot_menu("f_nothing").is_empty());
}
