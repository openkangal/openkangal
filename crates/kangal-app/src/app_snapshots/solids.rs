// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screenshots of shafts, measures, dress-up features and holes.

use super::*;

/// A stepped half profile beside the sketch's Axis (world y), for Shaft.
fn stepped_profile(s: &mut Session) {
    use kangal_core::sketch::{ElementRole, SketchEntity};
    use kangal_core::DVec2;
    s.click_empty();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sk = s.cx.active_sketch.unwrap();
    let p = |x: f64, y: f64| DVec2::new(x, y);
    let pts = [
        p(0.0, 0.0),
        p(25.0, 0.0),
        p(25.0, 20.0),
        p(15.0, 30.0),
        p(15.0, 60.0),
        p(0.0, 60.0),
    ];
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    for i in 0..pts.len() {
        sketch.add(SketchEntity::Line {
            a: pts[i],
            b: pts[(i + 1) % pts.len()],
        });
    }
    let axis = sketch.add(SketchEntity::Line {
        a: p(0.0, -10.0),
        b: p(0.0, 70.0),
    });
    sketch.set_role(axis, ElementRole::Axis);
    s.run("exit_sketch");
}

#[test]
fn shaft_dialog_with_preview() {
    let _gpu = gpu();
    let mut h = harness();
    stepped_profile(&mut h.state_mut().session);
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
    press(&mut h, "Shaft");
    h.state_mut().session.set_field(
        "f_first_angle",
        kangal_core::command::FieldValue::Angle(270f64.to_radians()),
    );
    snap(&mut h, "shaft_dialog_with_preview");
}

#[test]
fn shaft_with_groove() {
    use kangal_core::sketch::{ElementRole, SketchEntity};
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    stepped_profile(s);
    s.run("shaft");
    s.ok();
    // A ring cut into the large step: a groove with a round bottom.
    s.click_empty();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sk = s.cx.active_sketch.unwrap();
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    let p = |x: f64, y: f64| DVec2::new(x, y);
    sketch.add(SketchEntity::Line {
        a: p(30.0, 6.0),
        b: p(30.0, 14.0),
    });
    sketch.add(SketchEntity::Line {
        a: p(30.0, 14.0),
        b: p(22.0, 14.0),
    });
    sketch.add(SketchEntity::Arc {
        center: p(22.0, 10.0),
        start: p(22.0, 14.0),
        end: p(22.0, 6.0),
    });
    sketch.add(SketchEntity::Line {
        a: p(22.0, 6.0),
        b: p(30.0, 6.0),
    });
    let axis = sketch.add(SketchEntity::Line {
        a: p(0.0, -10.0),
        b: p(0.0, 70.0),
    });
    sketch.set_role(axis, ElementRole::Axis);
    s.run("exit_sketch");
    s.run("groove");
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.click_empty();
    s.run("fit_all");
    h.run_steps(60);
    snap(&mut h, "shaft_with_groove");
}

/// The face of the reference plate's solid whose surface passes `test`.
pub(super) fn plate_face(
    s: &Session,
    test: impl Fn(&kangal_core::kernel::surface::Surface) -> bool,
) -> usize {
    let shape = &s.cx.build.shapes[0];
    (0..shape.solid.faces.len())
        .find(|&f| test(&shape.solid.faces[f].surface))
        .expect("a face")
}

/// Measure Item on the hole of the reference plate (80 x 50 x 20, diameter
/// 20): the readings of a cylindrical face in the dialog, the radius beside
/// the hole in the view.
#[test]
fn measure_item_on_a_cylinder_face() {
    use kangal_core::kernel::surface::Surface;
    use kangal_core::naming::SubRef;
    let _gpu = gpu();
    let mut h = harness();
    super::measure_tests::plate_with_hole(&mut h.state_mut().session);
    h.run_steps(60);
    let s = &mut h.state_mut().session;
    assert!(s.run("measure_item"));
    let body = s.cx.build.shapes[0].feature;
    let hole = plate_face(s, |f| matches!(f, Surface::Cylinder(_)));
    s.click_sub(body, SubRef::Face(hole), false);
    snap(&mut h, "measure_item_on_a_cylinder_face");
}

/// Measure Between the side of the reference plate that faces the camera and
/// its hole: the dialog with the distance and its components, and in the
/// view the two closest points joined by a line with the value.
#[test]
fn measure_between_two_faces() {
    use kangal_core::kernel::surface::Surface;
    use kangal_core::naming::SubRef;
    let _gpu = gpu();
    let mut h = harness();
    super::measure_tests::plate_with_hole(&mut h.state_mut().session);
    h.run_steps(60);
    let side = super::measure_tests::visible_side(&h);
    let s = &mut h.state_mut().session;
    assert!(s.run("measure_between"));
    let body = s.cx.build.shapes[0].feature;
    let side = plate_face(
        s,
        |f| matches!(f, Surface::Plane(p) if (p.origin.x - side.x).abs() < 1e-9 && p.normal().x.abs() > 0.99),
    );
    let hole = plate_face(s, |f| matches!(f, Surface::Cylinder(_)));
    s.click_sub(body, SubRef::Face(side), false);
    s.click_sub(body, SubRef::Face(hole), false);
    assert_eq!(s.overlay().lines.len(), 1);
    snap(&mut h, "measure_between_two_faces");
}

/// The Tools menu open in the Sketcher: Reset ribbon and the commands with a
/// window of their own (the toolbar rows are in View > Toolbars).
#[test]
fn tools_menu() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    // Let the camera finish turning onto the sketch plane.
    h.run_steps(90);
    press(&mut h, "Tools");
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "tools_menu") {
        panic!("{message}");
    }
}

/// Tools > Options: one window with the General, Display, Sketcher and
/// Navigation sections, the Reset button and OK / Cancel.
#[test]
fn options_window() {
    let _gpu = gpu();
    let mut h = harness();
    menu(&mut h, "Tools", "Options...");
    snap(&mut h, "options_window");
}

/// The SKETCH PALETTE menu: toggles only (Profile's segment types are rows of
/// its settings window).
#[test]
fn sketch_palette_menu() {
    let _gpu = gpu();
    let mut h = harness_sized(egui::vec2(1800.0, 800.0));
    rectangle_sketch_by_session(&mut h);
    h.state_mut().session.cancel();
    // Let the camera finish turning onto the sketch plane.
    h.run_steps(90);
    press(&mut h, "SKETCH PALETTE");
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "sketch_palette_menu") {
        panic!("{message}");
    }
}

/// Measure after a switch of mode: the dialog shows the mode row at its top,
/// Between's first box holds the element Item had.
#[test]
fn measure_mode_row_after_a_switch() {
    use kangal_core::kernel::surface::Surface;
    use kangal_core::naming::SubRef;
    let _gpu = gpu();
    let mut h = harness();
    super::measure_tests::plate_with_hole(&mut h.state_mut().session);
    h.run_steps(60);
    let s = &mut h.state_mut().session;
    assert!(s.run("measure_item"));
    let body = s.cx.build.shapes[0].feature;
    let hole = plate_face(s, |f| matches!(f, Surface::Cylinder(_)));
    s.click_sub(body, SubRef::Face(hole), false);
    assert!(s.switch_mode("measure_between"));
    snap(&mut h, "measure_mode_row_after_a_switch");
}

/// The Sketcher ribbon with the FILTER group hidden in the Tools menu.
#[test]
fn sketcher_ribbon_with_filter_hidden() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    assert!(h
        .state_mut()
        .session
        .set_ribbon_group("tb_selection_filter", false));
    h.run_steps(5);
    snap(&mut h, "sketcher_ribbon_with_filter_hidden");
}

#[test]
fn chamfer_dialog_on_a_chamfered_block() {
    use kangal_core::command::FieldValue;
    use kangal_core::naming::{FaceName, Role, SubName};
    use kangal_core::sketch::ElementId;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::chamfer_tests::block(s);
    let pad = s.cx.doc.state.features.last().unwrap().id;
    let name = |role: Role, element: u32| FaceName {
        feature: pad,
        role,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    };
    let click = |s: &mut Session, sub: SubName| {
        let shape = &s.cx.build.shapes[0];
        let (feature, sub) = (shape.feature, shape.resolve(&sub).unwrap());
        s.click_sub(feature, sub, true);
    };
    // Chamfer.1: every edge of the top face, 3 mm.
    click(s, SubName::Face(name(Role::EndCap, 1)));
    s.run("edge_chamfer");
    s.set_field("f_chamfer_length1", FieldValue::Length(3.0));
    s.ok();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    // Chamfer.2 open: two bottom edges, Length1/Length2, with its preview.
    s.click_empty();
    s.run("fit_all");
    s.run("edge_chamfer");
    let bottom = |side: u32| {
        let mut faces = vec![name(Role::StartCap, 1), name(Role::Side, side)];
        faces.sort();
        SubName::Edge(faces.into())
    };
    let (a, b) = (bottom(2), bottom(3));
    click(s, a);
    click(s, b);
    s.set_field(
        "f_chamfer_mode",
        FieldValue::Choice {
            options: kangal_commands::commands::CHAMFER_MODES,
            selected: 1,
        },
    );
    s.set_field("f_chamfer_length1", FieldValue::Length(2.0));
    s.set_field("f_chamfer_length2", FieldValue::Length(4.0));
    assert!(s.preview.is_some());
    h.run_steps(60);
    snap(&mut h, "chamfer_dialog_on_a_chamfered_block");
}

/// The Edge Fillet dialog on a block whose top edges and one vertical edge
/// are rounded (a sphere patch at the corner where three fillets meet): two
/// bottom edges held in the box, with the preview.
#[test]
fn fillet_dialog_on_a_filleted_block() {
    use kangal_core::command::FieldValue;
    use kangal_core::naming::{FaceName, Role, SubName};
    use kangal_core::sketch::ElementId;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::chamfer_tests::block(s);
    let pad = s.cx.doc.state.features.last().unwrap().id;
    let name = |role: Role, element: u32| FaceName {
        feature: pad,
        role,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    };
    let edge = |a: FaceName, b: FaceName| {
        let mut faces = vec![a, b];
        faces.sort();
        SubName::Edge(faces.into())
    };
    let click = |s: &mut Session, sub: SubName| {
        let shape = &s.cx.build.shapes[0];
        let (feature, sub) = (shape.feature, shape.resolve(&sub).unwrap());
        s.click_sub(feature, sub, true);
    };
    // EdgeFillet.1: every edge of the top face and the vertical edge at
    // x = 40, y = 20, 3 mm.
    click(s, SubName::Face(name(Role::EndCap, 1)));
    click(s, edge(name(Role::Side, 2), name(Role::Side, 3)));
    s.run("edge_fillet");
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    s.ok();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    // EdgeFillet.2 open: two bottom edges, 2 mm, with its preview.
    s.click_empty();
    s.run("fit_all");
    s.run("edge_fillet");
    click(s, edge(name(Role::StartCap, 1), name(Role::Side, 1)));
    click(s, edge(name(Role::StartCap, 1), name(Role::Side, 4)));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    assert!(s.preview.is_some());
    h.run_steps(60);
    snap(&mut h, "fillet_dialog_on_a_filleted_block");
}

/// Places a hole on the top of the 60 x 40 x 20 block at (x, y) through the
/// session, with `fields` set, and leaves the dialog open.
fn hole_on_block(
    s: &mut Session,
    x: f64,
    y: f64,
    fields: &[(&str, kangal_core::command::FieldValue)],
) {
    use kangal_core::naming::{FaceName, Role, SubName};
    s.click_empty();
    assert!(s.run("hole"));
    let pad =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "Pad.1")
            .unwrap()
            .id;
    let top = FaceName {
        feature: pad,
        role: Role::EndCap,
        element: kangal_core::sketch::ElementId(1),
        piece: 0,
        instance: None,
        seen: None,
    };
    let shape = &s.cx.build.shapes[0];
    let face = shape.resolve(&SubName::Face(top)).unwrap();
    let body = shape.feature;
    s.click_sub_at(body, face, kangal_core::DVec3::new(x, y, 20.0), false);
    for (key, value) in fields {
        s.set_field(key, *value);
    }
}

fn hole_type(i: usize) -> (&'static str, kangal_core::command::FieldValue) {
    (
        "f_hole_type",
        kangal_core::command::FieldValue::Choice {
            options: kangal_commands::commands::HOLE_TYPES,
            selected: i,
        },
    )
}

/// A block with a hole of every type: counterbored, countersunk,
/// counterdrilled, tapered, and a simple one through it.
#[test]
fn block_with_holes() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::hole_tests::block(s);
    let through = (
        "f_hole_extension",
        FieldValue::Choice {
            options: kangal_commands::commands::HOLE_EXTENSIONS,
            selected: 2,
        },
    );
    for (x, y, fields) in [
        (12.0, 12.0, vec![hole_type(2)]),
        (30.0, 12.0, vec![hole_type(3)]),
        (
            48.0,
            12.0,
            vec![hole_type(4), ("f_hole_head_depth", FieldValue::Length(2.0))],
        ),
        (
            20.0,
            29.0,
            vec![
                hole_type(1),
                ("f_hole_taper", FieldValue::Angle(10f64.to_radians())),
            ],
        ),
        (40.0, 29.0, vec![through]),
    ] {
        // Each hole starts from the defaults, not from the values the
        // previous hole left in the session's memory.
        s.cx.memory.hole = None;
        hole_on_block(s, x, y, &fields);
        s.ok();
        assert_eq!(s.error, None);
    }
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.click_empty();
    s.run("fit_all");
    h.run_steps(60);
    snap(&mut h, "block_with_holes");
}

/// The Hole Definition dialog of a counterbored hole with its preview.
#[test]
fn hole_dialog_with_preview() {
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::hole_tests::block(s);
    s.run("fit_all");
    h.run_steps(60);
    hole_on_block(&mut h.state_mut().session, 30.0, 20.0, &[hole_type(2)]);
    snap(&mut h, "hole_dialog_with_preview");
}
