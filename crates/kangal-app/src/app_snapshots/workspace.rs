// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screenshots of toolbars, patterns, windows, recovery and view
//! options.

use super::*;

/// The default layout: the workbench's groups in the ribbon, SELECT and FILTER
/// at the left end of the bottom bar before the view tools.
#[test]
fn default_layout_select_filter_in_bottom_bar() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    snap(&mut h, "default_layout_select_filter_in_bottom_bar");
}

/// MODIFY and CONSTRAINTS docked at the right edge of the view: a column of
/// icons; the view, the compass and the tree keep clear of it.
#[test]
fn toolbar_docked_right() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    let s = &mut h.state_mut().session;
    assert!(s.move_toolbar("tb_modify", Dock::Right, 0, [0, 0]));
    assert!(s.move_toolbar("tb_constraint", Dock::Right, 1, [0, 0]));
    snap(&mut h, "toolbar_docked_right");
}

/// CONSTRAINTS floating over the view.
#[test]
fn toolbar_floating() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    let s = &mut h.state_mut().session;
    assert!(s.move_toolbar("tb_constraint", Dock::Floating, 0, [380, 60]));
    snap(&mut h, "toolbar_floating");
}

/// MODIFY's name dragged over the bottom bar: the dock is highlighted with an
/// insertion mark between SELECT and FILTER.
#[test]
fn toolbar_drag_drop_highlight() {
    use egui_kittest::kittest::Queryable as _;
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    h.run_steps(90);
    let lang = kangal_core::i18n::Lang::En;
    let from = h.get_by_label("MODIFY").rect().center();
    let select = h
        .get_by_label(&toolbar_dock::grip_label(lang, "tb_select"))
        .rect();
    let filter = h
        .get_by_label(&toolbar_dock::grip_label(lang, "tb_selection_filter"))
        .rect();
    let to = egui::pos2(filter.left() - 3.0, select.center().y);
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(2);
    h.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    h.run_steps(1);
    for k in 1..=10 {
        h.event(egui::Event::PointerMoved(from.lerp(to, k as f32 / 10.0)));
        h.run_steps(1);
    }
    assert!(h.state().docking.drag.is_some(), "dragging");
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "toolbar_drag_drop_highlight") {
        panic!("{message}");
    }
}

/// View > Toolbars: a row per toolbar, a row per dock, Reset layout.
#[test]
fn view_toolbars_menu() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    h.run_steps(90);
    press(&mut h, "View");
    press(&mut h, "Toolbars");
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "view_toolbars_menu") {
        panic!("{message}");
    }
}

// ---- Axis System, Scaling, User Pattern, crowns ---------------------------

/// The block 60 x 40 x 10 with an axis system at its top corner (40, 0, 10)
/// turned a quarter about z, its xy plane row selected in the tree (drawn
/// highlighted in the view) and its rows below it.
#[test]
fn axis_system_in_tree_and_view() {
    use kangal_core::command::FieldValue;
    use kangal_core::reference::{FramePart, FrameRef};
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    pattern_sketch(
        s,
        &[(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)],
        &[],
    );
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    let p = ref_point_at(s, [60.0, 0.0, 10.0]);
    s.click_empty();
    assert!(s.run("axis_system"));
    s.click(p, false);
    s.click_frame(FrameRef::origin(FramePart::Y), false);
    s.click_frame(FrameRef::origin(FramePart::X), false);
    s.set_field("f_as_y_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let sys = tree_feature(s, "Axis System.1");
    s.click_frame(FrameRef::of(sys, FramePart::Xy), false);
    s.run("fit_all");
    h.run_steps(60);
    snap(&mut h, "axis_system_in_tree_and_view");
}

/// The Scaling dialog on the block, ratio 1.5 about the xy plane: the
/// preview is the body stretched along z.
#[test]
fn scaling_dialog_with_preview() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    block_with_one_hole(s);
    s.run("fit_all");
    h.run_steps(60);
    let s = &mut h.state_mut().session;
    s.click_empty();
    assert!(s.run("part_scaling"));
    let f = tree_feature(s, "xy plane");
    s.click(f, false);
    s.set_field("f_scale_ratio", FieldValue::Number(2.5));
    assert!(s.preview.is_some(), "the scaled body is previewed");
    snap(&mut h, "scaling_dialog_with_preview");
}

/// A user pattern of the pocket at four points of a sketch, one removed,
/// after OK.
#[test]
fn user_pattern_result() {
    use kangal_core::command::FieldValue;
    use kangal_core::sketch::SketchEntity;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    block_with_one_hole(s);
    let pocket = s.cx.doc.state.features.last().unwrap().id;
    s.click_empty();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sk = s.cx.active_sketch.unwrap();
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    for (x, y) in [(25.0, 12.0), (45.0, 8.0), (20.0, 30.0), (50.0, 30.0)] {
        sketch.add(SketchEntity::Point {
            p: DVec2::new(x, y),
        });
    }
    s.run("exit_sketch");
    s.click(pocket, false);
    s.click(sk, true);
    assert!(s.run("user_pattern"));
    s.set_field(
        "f_pat_instance",
        FieldValue::Integer {
            value: 3,
            min: 2,
            max: 5,
        },
    );
    s.press("f_pat_skip");
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty());
    s.click_empty();
    // The holes go up from the bottom face: seen from below.
    s.run("view_bottom");
    s.run("fit_all");
    snap(&mut h, "user_pattern_result");
}

/// A disc with a hole patterned 6 times about the part's Z arrow on three
/// circles 8 mm apart, after OK.
#[test]
fn circular_pattern_with_crowns() {
    use kangal_core::command::FieldValue;
    use kangal_core::reference::{FramePart, FrameRef};
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    pattern_sketch(s, &[], &[((0.0, 0.0), 40.0)]);
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    pattern_sketch(s, &[], &[((15.0, 0.0), 2.5)]);
    s.run("pocket");
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
    let pocket = s.cx.doc.state.features.last().unwrap().id;
    s.click_empty();
    s.click(pocket, false);
    s.run("circ_pattern");
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    let int = |value| FieldValue::Integer {
        value,
        min: 1,
        max: 1000,
    };
    s.set_field(
        "f_cp_mode",
        FieldValue::Choice {
            options: kangal_commands::commands::ANGULAR_MODES,
            selected: 3,
        },
    );
    s.set_field("f_cp_instances", int(6));
    s.set_field("f_cp_circles", int(3));
    s.set_field("f_cp_circle_spacing", FieldValue::Length(8.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty());
    s.click_empty();
    s.run("fit_all");
    snap(&mut h, "circular_pattern_with_crowns");
}

/// Two documents: the Window menu lists them, the active one checked, Part1
/// marked as modified; then Next / Previous Document.
#[test]
fn window_menu_with_two_documents() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    {
        let s = &mut h.state_mut().session;
        s.run("exit_sketch");
        s.run("pad");
        s.ok();
        s.run("new");
    }
    h.remove_cursor();
    h.run_steps(90);
    press(&mut h, "Window");
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "window_menu_with_two_documents") {
        panic!("{message}");
    }
}

/// Recovery after a crash: the dialog at start lists the documents of the last
/// session with a check box each.
#[test]
fn recovery_dialog_on_start() {
    let _gpu = gpu();
    let store = super::recovery_tests::crashed_store();
    let mut h = super::recovery_tests::restarted(&store);
    snap(&mut h, "recovery_dialog_on_start");
}

/// A drawing, a part with a long name and two records that cannot be opened,
/// closed and open, dark and light.
#[test]
fn recovery_dialog_with_records_that_cannot_be_opened() {
    use super::backgrounds::on_background;
    use egui_kittest::kittest::Queryable as _;
    use kangal_core::options::Background;
    let _gpu = gpu();
    let store = super::recovery_tests::mixed_store();
    let mut h = super::recovery_tests::restarted(&store);
    snap(&mut h, "recovery_dialog_closed_section");
    h.get_by_label("2 records cannot be opened").click();
    snap(&mut h, "recovery_dialog_open_section");
    on_background(&mut h, Background::Light);
    snap(&mut h, "recovery_dialog_open_section_light");
}

/// No document open: an empty view, the START toolbar, the prompt.
#[test]
fn empty_workspace() {
    let _gpu = gpu();
    let mut h = harness();
    h.state_mut().session.run("close");
    snap(&mut h, "empty_workspace");
}

/// Help > About OpenKangal: the lockup, the version, the licence and the font
/// notice, opened from the `?` menu.
#[test]
fn about_window() {
    let _gpu = gpu();
    let mut h = harness();
    menu(&mut h, "?", "About OpenKangal...");
    snap(&mut h, "about_window");
}

// ---- Menus and settings
// ---------------------------------------------------------------------

/// A cube of 60 mm centred on the origin: the origin's arrows, letters and
/// plane patches are inside it and nothing of them shows on its faces.
#[test]
fn origin_hidden_behind_solid() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::shaft_tests::profile_sketch(s, [-30.0, -30.0, 30.0, 30.0], false);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(30.0));
    s.set_field("f_length2", FieldValue::Length(30.0));
    s.ok();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.click_empty();
    s.run("fit_all");
    h.run_steps(60);
    snap(&mut h, "origin_hidden_behind_solid");
}

/// A reference plane through the block (offset 20 mm from the yz plane) and
/// a reference point inside it: the plane's outline is cut where the block
/// hides it, the point is not drawn.
#[test]
fn reference_plane_behind_solid() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::tree_ops_tests::block_with_two_pockets(s);
    let yz = tree_feature(s, "yz plane");
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(yz, false);
    s.set_field("f_pl_offset", FieldValue::Length(20.0));
    s.ok();
    ref_point_at(s, [20.0, 10.0, -5.0]);
    assert_eq!(s.error, None);
    assert_eq!(s.visible().elements.len(), 2);
    s.click_empty();
    s.run("fit_all");
    h.run_steps(60);
    snap(&mut h, "reference_plane_behind_solid");
}

/// Manual update: the block redefined 20 thick while Update is Manual. The
/// pad's tree icon has the to-update mark, the Update button in the quick
/// access bar is enabled, the view shows the last built block (10 thick).
#[test]
fn manual_update_pending() {
    let _gpu = gpu();
    let mut h = harness();
    super::update_tests::pending_manual_update(&mut h);
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
    snap(&mut h, "manual_update_pending");
}

/// Keep measure: a kept Measure Between (side face to the hole) and a kept
/// Measure Item (the hole) in PartBody, their labels drawn in the view.
#[test]
fn kept_measure_in_tree_and_view() {
    use kangal_core::command::FieldValue;
    use kangal_core::kernel::surface::Surface;
    use kangal_core::naming::SubRef;
    let _gpu = gpu();
    let mut h = harness();
    super::measure_tests::plate_with_hole(&mut h.state_mut().session);
    h.run_steps(60);
    let side = super::measure_tests::visible_side(&h);
    let s = &mut h.state_mut().session;
    let body = s.cx.build.shapes[0].feature;
    let side = plate_face(
        s,
        |f| matches!(f, Surface::Plane(p) if (p.origin.x - side.x).abs() < 1e-9 && p.normal().x.abs() > 0.99),
    );
    let hole = plate_face(s, |f| matches!(f, Surface::Cylinder(_)));
    assert!(s.run("measure_between"));
    s.click_sub(body, SubRef::Face(side), false);
    s.click_sub(body, SubRef::Face(hole), false);
    s.set_field("f_m_keep", FieldValue::Bool(true));
    s.ok();
    assert!(s.run("measure_item"));
    s.click_sub(body, SubRef::Face(hole), false);
    s.set_field("f_m_keep", FieldValue::Bool(true));
    s.ok();
    s.click_empty();
    assert_eq!(s.kept_measures().len(), 2);
    snap(&mut h, "kept_measure_in_tree_and_view");
}

/// Dragging the CONSTRAINTS toolbar of the Sketcher by its name over the
/// view: a translucent ghost of it follows the pointer, the drop place is
/// highlighted.
#[test]
fn toolbar_drag_ghost() {
    use egui_kittest::kittest::Queryable as _;
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    h.run_steps(90);
    let from = h.get_by_label("CONSTRAINTS").rect().center();
    let to = h.state().viewport.rect().center() + egui::vec2(-150.0, -60.0);
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    h.run_steps(1);
    for k in 1..=10 {
        h.event(egui::Event::PointerMoved(
            from + (to - from) * (k as f32 / 10.0),
        ));
        h.run_steps(1);
    }
    assert!(h.state().docking.drag.is_some());
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "toolbar_drag_ghost") {
        panic!("{message}");
    }
}

/// Tools > Options > Background: Light gradient. The block with a reference
/// plane and point, an unused sketch and the origin: edges, sketch, planes,
/// tree text and compass in their light variants.
#[test]
fn light_background() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    super::tree_ops_tests::block_with_two_pockets(s);
    let yz = tree_feature(s, "yz plane");
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(yz, false);
    s.set_field("f_pl_offset", FieldValue::Length(60.0));
    s.ok();
    ref_point_at(s, [50.0, 10.0, 0.0]);
    super::shaft_tests::profile_sketch(s, [50.0, 0.0, 70.0, 20.0], false);
    s.run("exit_sketch");
    let mut o = s.options().clone();
    o.background = kangal_core::options::Background::Light;
    s.set_options(o);
    s.click_empty();
    s.run("fit_all");
    h.run_steps(60);
    snap(&mut h, "light_background");
}

/// The colour picker open on the fill colour of Pad.1 in Properties: the
/// saturation-value square, the hue bar, R, G, B and hex, the standard
/// colours, Default.
#[test]
fn colour_picker() {
    use egui_kittest::kittest::Queryable as _;
    let _gpu = gpu();
    let mut h = harness();
    super::measure_tests::plate_with_hole(&mut h.state_mut().session);
    h.run_steps(30);
    let s = &mut h.state_mut().session;
    let pad = tree_feature(s, "Pad.1");
    s.click(pad, false);
    assert!(s.run("object_properties"));
    h.run_steps(5);
    h.get_by_label("Fill colour: Pick a colour").click();
    h.run_steps(5);
    snap(&mut h, "colour_picker");
}

/// The tool search list in Part Design: each row of a ribbon tool ends with
/// its pin (filled: a large button of its group; outline: only in the
/// group's menu).
#[test]
fn tool_search_with_pin() {
    let _gpu = gpu();
    let mut h = harness();
    h.run_steps(30);
    // Every CREATE command is a button by default: Groove is moved to its
    // group's menu.
    let s = &mut h.state_mut().session;
    let place = kangal_core::tool_search::place_of(s, "groove").unwrap();
    assert!(s.set_ribbon_pin(&place.group, place.key, false));
    h.run_steps(3);
    // A tool only in its group's menu: the query is the start of its name.
    let s = &h.state().session;
    let groove = kangal_core::tool_search::place_of(s, "groove").unwrap();
    assert!(
        groove.group.palette.is_empty() && !groove.pinned,
        "in a menu only"
    );
    // "g" finds Groove (menu only) and Geometrical Set (a large button).
    let query = "g".to_owned();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text(query.clone()));
    h.run_steps(5);
    let hits = h.state().session.search_tools(&query);
    assert!(hits.iter().any(|t| t.pin == Some(false)), "{query}");
    assert!(hits.iter().any(|t| t.pin == Some(true)), "{query}");
    h.run_steps(30);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "tool_search_with_pin") {
        panic!("{message}");
    }
}
