// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screenshots of the first Part Design and Surface dialogs, menus and
//! narrow windows.

use super::*;

#[test]
fn empty_part_design() {
    let _gpu = gpu();
    let mut h = harness();
    snap(&mut h, "empty_part_design");
}

#[test]
fn sketcher_with_rectangle_and_circle() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Circle");
    let (c, r) = (on_xy(&h, 60.0, 10.0), on_xy(&h, 70.0, 10.0));
    click_at(&mut h, c);
    click_at(&mut h, r);
    snap(&mut h, "sketcher_with_rectangle_and_circle");
}

#[test]
fn pad_dialog_with_preview() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    snap(&mut h, "pad_dialog_with_preview");
}

/// The sketch on the xy plane holding `curves` (and the Axis line `axis`),
/// made through the session; Part Design again, nothing selected.
fn surface_profile(
    h: &mut Harness<'static, App>,
    curves: &[kangal_core::sketch::SketchEntity],
    axis: Option<kangal_core::sketch::SketchEntity>,
) {
    let s = &mut h.state_mut().session;
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    if let Some(a) = axis {
        let e = sk.add(a);
        sk.set_role(e, kangal_core::sketch::ElementRole::Axis);
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    h.run_steps(60);
}

fn sketch_line(a: (f64, f64), b: (f64, f64)) -> kangal_core::sketch::SketchEntity {
    kangal_core::sketch::SketchEntity::Line {
        a: kangal_core::DVec2::new(a.0, a.1),
        b: kangal_core::DVec2::new(b.0, b.1),
    }
}

/// Surfaces S1: the SURFACE tab of the ribbon with the Extrude dialog open
/// on an open bracket profile (a wall with a rounded bend), its sheet
/// previewed.
#[test]
fn surface_tab_extrude_dialog_with_preview() {
    let _gpu = gpu();
    let mut h = harness();
    let v = kangal_core::DVec2::new;
    surface_profile(
        &mut h,
        &[
            sketch_line((0.0, 0.0), (0.0, 30.0)),
            kangal_core::sketch::SketchEntity::Arc {
                center: v(10.0, 30.0),
                start: v(10.0, 40.0),
                end: v(0.0, 30.0),
            },
            sketch_line((10.0, 40.0), (50.0, 40.0)),
        ],
        None,
    );
    choose_workbench(&mut h, "wb_generative_shape_design");
    press(&mut h, "Extrude");
    press(&mut h, "Sketch.1");
    snap(&mut h, "surface_tab_extrude_dialog_with_preview");
}

/// Wireframe S1b: the SURFACE tab with the Wireframe group, the Polyline
/// dialog open on four duct path points, its rounded bends previewed.
#[test]
fn surface_tab_polyline_dialog() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    super::wireframe_tests::duct_points(&mut h);
    press(&mut h, "Polyline");
    for p in ["Point.1", "Point.2", "Point.3", "Point.4"] {
        press(&mut h, p);
    }
    h.state_mut()
        .session
        .set_field("f_gsd_radius", FieldValue::Length(5.0));
    snap(&mut h, "surface_tab_polyline_dialog");
}

/// Surfaces S1c: the SURFACE tab with the Join dialog open on two walls
/// meeting at a corner, the joined skin previewed.
#[test]
fn surface_tab_join_dialog() {
    let _gpu = gpu();
    let mut h = harness();
    super::join_tests::corner_walls(&mut h);
    choose_workbench(&mut h, "wb_generative_shape_design");
    press(&mut h, "Join");
    press(&mut h, "Extrude.1");
    press(&mut h, "Extrude.2");
    snap(&mut h, "surface_tab_join_dialog");
}

/// Surfaces S1: a bottle's half profile revolved three quarters round
/// about the sketch axis, so the inside of the surface shows.
#[test]
fn surface_revolve_of_a_bottle_profile() {
    let _gpu = gpu();
    let mut h = harness();
    let v = kangal_core::DVec2::new;
    surface_profile(
        &mut h,
        &[
            sketch_line((0.0, 0.0), (30.0, 0.0)),
            sketch_line((30.0, 0.0), (30.0, 80.0)),
            kangal_core::sketch::SketchEntity::Arc {
                center: v(20.0, 80.0),
                start: v(30.0, 80.0),
                end: v(20.0, 90.0),
            },
            sketch_line((20.0, 90.0), (10.0, 100.0)),
            sketch_line((10.0, 100.0), (10.0, 120.0)),
        ],
        Some(sketch_line((0.0, -10.0), (0.0, 130.0))),
    );
    choose_workbench(&mut h, "wb_generative_shape_design");
    press(&mut h, "Revolve");
    press(&mut h, "Sketch.1");
    h.state_mut().session.set_field(
        "f_first_angle",
        kangal_core::command::FieldValue::Angle(1.5 * std::f64::consts::PI),
    );
    press(&mut h, "OK");
    assert_eq!(h.state().session.error, None);
    h.state_mut().session.click_empty();
    press(&mut h, "Fit All In");
    snap(&mut h, "surface_revolve_of_a_bottle_profile");
}

/// Live preview off: the Pad dialog without its preview, the Preview button
/// in the footer marked until it is pressed.
#[test]
fn dialog_footer_preview_waiting() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    h.state_mut().session.cx.options.live_preview = false;
    press(&mut h, "Pad");
    assert!(h.state().session.preview_waiting());
    snap(&mut h, "dialog_footer_preview_waiting");
}

#[test]
fn pad_result() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    h.state_mut().session.click_empty();
    snap(&mut h, "pad_result");
}

#[test]
fn save_question() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    // New no longer asks (it adds a document): Exit does.
    menu(&mut h, "File", "Exit");
    snap(&mut h, "save_question");
}

/// The ribbon in a narrow window: the Sketcher's groups keep one icon each.
#[test]
fn narrow_window_in_the_sketcher() {
    let _gpu = gpu();
    let mut h = harness_sized(egui::vec2(800.0, 600.0));
    rectangle_sketch_by_session(&mut h);
    snap(&mut h, "narrow_window_in_the_sketcher");
}

/// A ribbon group's menu: all the commands of the group, by name.
#[test]
fn ribbon_group_menu() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "CONSTRAINTS");
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "ribbon_group_menu") {
        panic!("{message}");
    }
}

/// A 640 points wide window: the Sketcher's last groups are in the overflow menu.
#[test]
fn ribbon_overflow_menu() {
    let _gpu = gpu();
    let mut h = harness_sized(egui::vec2(640.0, 480.0));
    rectangle_sketch_by_session(&mut h);
    // Let the camera finish turning onto the sketch plane.
    h.run_steps(90);
    // The "more" button after the last group that fits.
    press(&mut h, tr(kangal_core::i18n::Lang::En, "ribbon_more"));
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "ribbon_overflow_menu") {
        panic!("{message}");
    }
}

/// A rectangle in a new sketch on the xy plane, made through the session.
pub(super) fn rectangle_sketch_by_session(h: &mut Harness<'static, App>) {
    use kangal_core::DVec2;
    let s = &mut h.state_mut().session;
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.run("rectangle");
    s.point(DVec2::new(0.0, 0.0), 0.0);
    s.point(DVec2::new(40.0, 20.0), 0.0);
}

#[test]
fn a_changed_pixel_is_reported() {
    let mut a = RgbaImage::from_pixel(4, 4, Rgba([10, 20, 30, 255]));
    let name = "_self_test";
    let dir = snapshot_dir();
    std::fs::create_dir_all(&dir).unwrap();
    a.save(dir.join(format!("{name}.png"))).unwrap();
    let result_same = compare(&a, name);
    a.put_pixel(1, 2, Rgba([10, 20, 30 + CHANNEL_TOLERANCE + 1, 255]));
    let result_changed = compare(&a, name);
    for suffix in ["png", "new.png", "diff.png"] {
        let _ = std::fs::remove_file(dir.join(format!("{name}.{suffix}")));
    }
    if std::env::var_os("UPDATE_SNAPSHOTS").is_none() {
        assert!(result_same.is_ok());
        assert!(result_changed.unwrap_err().contains("1 pixels differ"));
    }
}

/// Two pads that pass through each other. Painter sorting cannot draw this
/// correctly in general; the depth buffer must.
/// A plate in the xy plane and a fin in the zx plane that cuts through it.
pub(super) fn crossed_pads(s: &mut Session) {
    use kangal_core::command::FieldValue;
    use kangal_core::DVec2;

    let plane = |s: &Session, name: &str| {
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.id)
            .unwrap()
    };
    let pad = |s: &mut Session, plane_name: &str, a: DVec2, b: DVec2, length: f64| {
        s.run("sketch");
        let id = plane(s, plane_name);
        s.click(id, false);
        s.run("rectangle");
        s.point(a, 0.0);
        s.point(b, 0.0);
        s.run("exit_sketch");
        s.run("pad");
        s.set_field("f_length", FieldValue::Length(length));
        s.set_field("f_mirrored", FieldValue::Bool(true));
        s.ok();
    };
    // A plate in the xy plane, and a fin in the zx plane that cuts through it.
    pad(
        s,
        "xy plane",
        DVec2::new(-40.0, -25.0),
        DVec2::new(40.0, 25.0),
        4.0,
    );
    pad(
        s,
        "zx plane",
        DVec2::new(-20.0, -50.0),
        DVec2::new(20.0, 50.0),
        3.0,
    );
    s.click_empty();
    s.run("fit_all");
    // One body: the fin and the plate are united.
    assert_eq!(s.cx.build.shapes.len(), 1);
}

/// Pad.1 40 x 20 x 20, and a sketch on its top face: a rectangle, or a
/// circle when `circle`, left selected.
fn plate_and_top_sketch(s: &mut Session, circle: bool) {
    use kangal_core::DVec2;
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.run("rectangle");
    s.point(DVec2::new(0.0, 0.0), 0.0);
    s.point(DVec2::new(40.0, 20.0), 0.0);
    s.run("exit_sketch");
    s.run("pad");
    s.ok();
    s.click_empty();
    s.run("sketch");
    let shape = &s.cx.build.shapes[0];
    let top = (0..shape.faces.len())
        .find(|&f| shape.faces[f].role == kangal_core::naming::Role::EndCap)
        .unwrap();
    let body = shape.feature;
    s.click_sub(body, kangal_core::naming::SubRef::Face(top), false);
    let sk = s.cx.active_sketch.unwrap();
    let plane = s.cx.sketch_plane(sk).unwrap();
    let p = |x: f64, y: f64| plane.project(kangal_core::DVec3::new(x, y, 20.0));
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    if circle {
        sketch.add(kangal_core::sketch::SketchEntity::Circle {
            center: p(30.0, 10.0),
            radius: 4.0,
        });
    } else {
        let c = [p(5.0, 5.0), p(20.0, 5.0), p(20.0, 15.0), p(5.0, 15.0)];
        for i in 0..4 {
            sketch.add(kangal_core::sketch::SketchEntity::Line {
                a: c[i],
                b: c[(i + 1) % 4],
            });
        }
    }
    s.run("exit_sketch");
}

#[test]
fn pocket_dialog_with_preview() {
    let _gpu = gpu();
    let mut h = harness();
    plate_and_top_sketch(&mut h.state_mut().session, false);
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
    press(&mut h, "Pocket");
    snap(&mut h, "pocket_dialog_with_preview");
}

#[test]
fn plate_with_pocket_and_hole() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    plate_and_top_sketch(s, false);
    s.run("pocket");
    s.set_field("f_length", FieldValue::Length(8.0));
    s.ok();
    plate_and_top_sketch_hole(s);
    s.click_empty();
    s.run("fit_all");
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    h.run_steps(60);
    snap(&mut h, "plate_with_pocket_and_hole");
}

/// A circle on the top face of Pad.1 pocketed through all.
fn plate_and_top_sketch_hole(s: &mut Session) {
    use kangal_core::command::FieldValue;
    s.click_empty();
    s.run("sketch");
    let shape = &s.cx.build.shapes[0];
    let pad =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "Pad.1")
            .unwrap()
            .id;
    let top = (0..shape.faces.len())
        .find(|&f| {
            shape.faces[f].feature == pad
                && shape.faces[f].role == kangal_core::naming::Role::EndCap
        })
        .unwrap();
    s.click_sub(pad, kangal_core::naming::SubRef::Face(top), false);
    let sk = s.cx.active_sketch.unwrap();
    let plane = s.cx.sketch_plane(sk).unwrap();
    let center = plane.project(kangal_core::DVec3::new(30.0, 10.0, 20.0));
    s.cx.doc
        .sketch_mut(sk)
        .unwrap()
        .add(kangal_core::sketch::SketchEntity::Circle {
            center,
            radius: 4.0,
        });
    s.run("exit_sketch");
    s.run("pocket");
    let last = FieldValue::Choice {
        options: kangal_commands::commands::LIMIT_TYPES,
        selected: 2,
    };
    s.set_field("f_type", last);
    s.ok();
}

#[test]
fn interpenetrating_pads() {
    let _gpu = gpu();
    let mut h = harness();
    crossed_pads(&mut h.state_mut().session);
    snap(&mut h, "interpenetrating_pads");
}

/// A concave (L-shaped) solid: the inner corner must hide what lies behind it.
#[test]
fn concave_pad() {
    let _gpu = gpu();
    let mut h = harness();
    *h.state_mut().session = crate::viewport::tests::l_part();
    h.state_mut().session.run("fit_all");
    snap(&mut h, "concave_pad");
}
