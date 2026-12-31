// SPDX-License-Identifier: AGPL-3.0-or-later
//! Axis System from the ribbon with its parts under it in the tree, an arrow of
//! the part origin clicked in the view as a rotation axis, Scaling and User
//! Pattern from the ribbon.

use super::shaft_tests::profile_sketch;
use super::tests::{click_at, harness, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, Pick, SelItem};
use kangal_core::doc::{FeatureId, FeatureKind};
use kangal_core::reference::{FramePart, FrameRef, Resolved};
use kangal_core::sketch::SketchEntity;
use kangal_core::{DVec2, DVec3};

fn id_of(h: &Harness<'static, App>, name: &str) -> FeatureId {
    let s = &h.state().session;
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

fn row(h: &Harness<'static, App>, key: &str) -> FieldValue {
    h.state()
        .session
        .dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.abs_diff_eq(b, 1e-6)
}

fn bounds(h: &Harness<'static, App>) -> (DVec3, DVec3) {
    let s = &h.state().session;
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    kangal_core::body::bounds(&s.cx.build.shapes[0].solid).unwrap()
}

/// The block [x0, x1] x [y0, y1] x [0, 10], padded through the session.
fn block(h: &mut Harness<'static, App>, r: [f64; 4]) {
    let s = &mut h.state_mut().session;
    profile_sketch(s, r, false);
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    s.click_empty();
}

/// A point by coordinates, through the session.
fn point(h: &mut Harness<'static, App>, p: DVec3) {
    let s = &mut h.state_mut().session;
    s.click_empty();
    s.run("ref_point");
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    s.ok();
    s.click_empty();
}

#[test]
fn an_axis_system_from_the_ribbon_on_a_point_clicked_in_the_tree() {
    let mut h = harness();
    point(&mut h, DVec3::new(10.0, 20.0, 30.0));
    h.run_steps(30);
    press(&mut h, "Axis System");
    h.get_by_label("Axis System Definition");
    h.get_by_label("Reverse X");
    // The tree row of the point fills the Origin box.
    h.get_by_label("Point.1").click();
    h.run_steps(3);
    let p = id_of(&h, "Point.1");
    assert!(matches!(
        row(&h, "f_as_origin"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(id)),
            ..
        } if id == p
    ));
    press(&mut h, "OK");
    h.run_steps(3);
    let sys = id_of(&h, "Axis System.1");
    match h.state().session.cx.build.resolved(sys) {
        Some(Resolved::Frame { origin, z, .. }) => {
            assert!(near(origin, DVec3::new(10.0, 20.0, 30.0)) && near(z, DVec3::Z))
        }
        other => panic!("{other:?}"),
    }
    // Its axes and planes are rows under it; a click selects one.
    for label in ["X Axis", "Y Axis", "Z Axis"] {
        h.get_by_label(label);
    }
    // The planes' rows come after the origin planes of the same names.
    assert_eq!(h.query_all_by_label("yz plane").count(), 2);
    h.get_by_label("Z Axis").click();
    h.run_steps(3);
    assert_eq!(
        h.state().session.cx.selection,
        vec![SelItem::Frame(FrameRef::of(sys, FramePart::Z))]
    );
    // A sketch on its xy plane, the second "xy plane" row of the tree.
    press(&mut h, "Sketch");
    h.query_all_by_label("xy plane")
        .last()
        .expect("the system's xy plane row")
        .click();
    h.run_steps(5);
    let s = &h.state().session;
    let sketch = s.cx.active_sketch.expect("a sketch on the system's plane");
    let plane = s.cx.sketch_plane(sketch).unwrap();
    assert!(near(plane.origin, DVec3::new(10.0, 20.0, 30.0)));
}

#[test]
fn an_origin_arrow_clicked_in_the_view_fills_the_rotation_axis() {
    let mut h = harness();
    // Beside the origin as seen, so that no edge lies on an arrow and the
    // arrow is in the view.
    block(&mut h, [-20.0, 20.0, 5.0, 40.0]);
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
    press(&mut h, "Rotation");
    h.get_by_label("Rotate Definition");
    // A third along the Z arrow, on screen.
    let (o, tip) = {
        let vp = &h.state().viewport;
        (vp.screen_of(DVec3::ZERO), vp.screen_of(DVec3::Z))
    };
    let at = o + (tip - o).normalized() * 30.0;
    assert!(h.state().viewport.rect().contains(at), "{at:?}");
    let picked = h.state().viewport.pick_text(&h.state().session, at);
    assert!(picked.contains("Frame"), "{picked} at {at:?}, origin {o:?}");
    click_at(&mut h, at);
    assert_eq!(
        row(&h, "f_rot_axis"),
        FieldValue::Slot {
            filled: Some(Pick::Frame(FrameRef::origin(FramePart::Z))),
            active: true
        }
    );
    h.get_by_label("Z Axis");
    press(&mut h, "OK");
    // A quarter turn about +z: [-20,5]x[20,40] -> [-40,-20]x[-20,5].
    let (lo, hi) = bounds(&h);
    assert!(near(lo, DVec3::new(-40.0, -20.0, 0.0)), "{lo}");
    assert!(near(hi, DVec3::new(-20.0, 5.0, 10.0)), "{hi}");
}

#[test]
fn scaling_from_the_ribbon_about_a_plane_clicked_in_the_tree() {
    let mut h = harness();
    block(&mut h, [0.0, 0.0, 40.0, 30.0]);
    h.run_steps(60);
    let family = kangal_core::workbench::family("fam_part_transform").unwrap();
    press(
        &mut h,
        &super::family_arrow_label(kangal_core::i18n::Lang::En, family),
    );
    press(&mut h, "Scaling");
    h.get_by_label("Scaling Definition");
    h.get_by_label("Ratio");
    h.query_all_by_label("xy plane")
        .next()
        .expect("the tree shows the xy plane")
        .click();
    h.run_steps(3);
    let xy = id_of(&h, "xy plane");
    assert_eq!(
        row(&h, "f_scale_reference"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(xy)),
            active: true
        }
    );
    h.state_mut()
        .session
        .set_field("f_scale_ratio", FieldValue::Number(2.0));
    h.run_steps(3);
    assert!(h.state().session.preview.is_some(), "a live preview");
    press(&mut h, "OK");
    let (lo, hi) = bounds(&h);
    assert!(
        near(lo, DVec3::ZERO) && near(hi, DVec3::new(40.0, 30.0, 20.0)),
        "{hi}"
    );
    h.get_by_label("Scaling.1");
}

#[test]
fn a_user_pattern_from_the_ribbon_on_a_sketch_of_points() {
    let mut h = harness();
    block(&mut h, [0.0, 0.0, 60.0, 40.0]);
    {
        let s = &mut h.state_mut().session;
        // A round pocket at (10, 10), 5 deep, and a sketch of two points.
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let sk = s.cx.active_sketch.unwrap();
        s.cx.doc.sketch_mut(sk).unwrap().add(SketchEntity::Circle {
            center: DVec2::new(10.0, 10.0),
            radius: 3.0,
        });
        s.run("exit_sketch");
        s.run("pocket");
        s.set_field("f_length", FieldValue::Length(5.0));
        s.set_field("f_reversed", FieldValue::Bool(true));
        s.ok();
        s.click_empty();
        s.run("sketch");
        s.click(xy, false);
        let sk = s.cx.active_sketch.unwrap();
        let sketch = s.cx.doc.sketch_mut(sk).unwrap();
        for p in [DVec2::new(30.0, 10.0), DVec2::new(50.0, 30.0)] {
            sketch.add(SketchEntity::Point { p });
        }
        s.run("exit_sketch");
        s.click_empty();
    }
    h.run_steps(60);
    let family = kangal_core::workbench::family("fam_pattern").unwrap();
    press(
        &mut h,
        &super::family_arrow_label(kangal_core::i18n::Lang::En, family),
    );
    press(&mut h, "User Pattern");
    h.get_by_label("User Pattern Definition");
    h.get_by_label("Positions");
    // The positions from the tree, then the pocket as the object.
    h.get_by_label("Sketch.3").click();
    h.run_steps(3);
    // The pocket, the last feature, is already in the object box (which
    // takes the focus once the positions are filled).
    let pocket = id_of(&h, "Pocket.1");
    assert!(
        matches!(
            row(&h, "f_pat_objects"),
            FieldValue::Slot { filled: Some(Pick::Feature(f)), .. } if f == pocket
        ),
        "{:?}",
        row(&h, "f_pat_objects")
    );
    let sketch = id_of(&h, "Sketch.3");
    assert_eq!(
        row(&h, "f_up_positions"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(sketch)),
            active: false
        }
    );
    press(&mut h, "OK");
    h.get_by_label("UserPattern.1");
    let s = &h.state().session;
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let pattern = id_of(&h, "UserPattern.1");
    let FeatureKind::UserPattern(p) = &s.cx.doc.feature(pattern).unwrap().kind else {
        panic!()
    };
    assert_eq!(p.objects, vec![id_of(&h, "Pocket.1")]);
    let volume = kangal_core::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .unwrap()
        .volume;
    let hole = std::f64::consts::PI * 9.0 * 5.0;
    assert!((volume - (24000.0 - 3.0 * hole)).abs() < 1e-6, "{volume}");
}

#[test]
fn the_rotation_axis_box_takes_z_axis_from_its_context_menu() {
    // No axis system, no click on an arrow; the box's own right-click menu
    // offers X Axis / Y Axis / Z Axis.
    let mut h = harness();
    block(&mut h, [20.0, 20.0, 60.0, 50.0]);
    h.run_steps(30);
    press(&mut h, "Rotation");
    h.get_by_label("Rotate Definition");
    h.get_by_label("No selection").click_secondary();
    h.run_steps(3);
    for entry in ["X Axis", "Y Axis"] {
        h.get_by_label(entry);
    }
    press(&mut h, "Z Axis");
    h.run_steps(3);
    assert_eq!(
        row(&h, "f_rot_axis"),
        FieldValue::Slot {
            filled: Some(Pick::Frame(FrameRef::origin(FramePart::Z))),
            active: true
        }
    );
    h.get_by_label("Z Axis");
    h.state_mut()
        .session
        .set_field("f_rot_angle", FieldValue::Angle(90f64.to_radians()));
    h.run_steps(3);
    press(&mut h, "OK");
    let (lo, hi) = bounds(&h);
    assert!(near(lo, DVec3::new(-50.0, 20.0, 0.0)), "{lo}");
    assert!(near(hi, DVec3::new(-20.0, 60.0, 10.0)), "{hi}");
    let s = &h.state().session;
    assert!(!s
        .cx
        .doc
        .state
        .features
        .iter()
        .any(|f| matches!(f.kind, FeatureKind::AxisSystem(_))));
}
