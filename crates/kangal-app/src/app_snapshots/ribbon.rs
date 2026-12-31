// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screenshots of ribbon menus, tool settings, tool search, shortcuts and
//! file windows.

use super::*;

/// A group menu with its pin boxes: Point pinned, Line not, so the ribbon
/// shows the change behind the open menu.
#[test]
fn ribbon_menu_with_pins() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    {
        let s = &mut h.state_mut().session;
        let create = kangal_core::ribbon::ribbon_group("tb_profile").unwrap();
        s.ribbon.set(create, "line", false);
        s.ribbon.set(create, "point", true);
    }
    // Let the camera finish turning onto the sketch plane.
    h.run_steps(90);
    press(&mut h, "CREATE");
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "ribbon_menu_with_pins") {
        panic!("{message}");
    }
}

/// The Sketcher's ribbon at 1280 x 800 with the defaults: families, the
/// compact palette, one button in INSPECT.
#[test]
fn sketcher_ribbon_at_1280() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    snap(&mut h, "sketcher_ribbon_at_1280");
}

/// The flyout of a family button: its commands with icon and name, the one
/// the button shows marked.
#[test]
fn ribbon_family_flyout() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    h.state_mut().session.run("quick_trim");
    h.state_mut().session.cancel();
    // Let the camera finish turning onto the sketch plane.
    h.run_steps(90);
    let arrow = family_arrow_label(
        kangal_core::i18n::Lang::En,
        kangal_core::workbench::family("fam_trim").unwrap(),
    );
    press(&mut h, &arrow);
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "ribbon_family_flyout") {
        panic!("{message}");
    }
}

/// A group menu with families: single commands, and one sub-menu per family
/// (Shapes open; Rectangles, Circles and Arcs are one row each), each row with its pin box.
#[test]
fn ribbon_group_menu_with_families() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    // Draw the Sketcher ribbon before clicking its group (the click is
    // found in the last frame drawn) and let the camera settle.
    h.run_steps(90);
    press(&mut h, "CREATE");
    press(&mut h, "Shapes");
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "ribbon_group_menu_with_families") {
        panic!("{message}");
    }
}

/// Profile running after a line: its settings window (Segment: Line on) at
/// the top right of the view, the values of the step below its rows.
#[test]
fn profile_settings_window() {
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("profile");
        s.point(DVec2::new(0.0, 0.0), 0.0);
        s.point(DVec2::new(30.0, 0.0), 0.0);
        s.hover(DVec2::new(30.0, 15.0), 0.0);
    }
    snap(&mut h, "profile_settings_window");
}

/// Circle running after its centre: its settings window with the mode row
/// (Circle on, Three Point Circle) and the radius.
#[test]
fn circle_settings_window() {
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("circle");
        s.point(DVec2::new(0.0, 0.0), 0.0);
        s.hover(DVec2::new(20.0, 10.0), 0.0);
    }
    snap(&mut h, "circle_settings_window");
}

/// Polygon running after its centre: its settings window with Sides (5) and
/// Type (Circumscribed), More closed, the pentagon following the cursor.
#[test]
fn polygon_settings_window() {
    use kangal_core::command::FieldValue;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("polygon");
        s.set_field(
            "polygon_sides",
            FieldValue::Integer {
                value: 5,
                min: 3,
                max: 64,
            },
        );
        let Some(FieldValue::Choice { options, .. }) = s
            .tool_settings()
            .and_then(|t| t.field("polygon_base").map(|f| f.value))
        else {
            panic!("no Type row");
        };
        s.set_field(
            "polygon_base",
            FieldValue::Choice {
                options,
                selected: 1,
            },
        );
        s.point(DVec2::new(0.0, 0.0), 0.0);
        s.hover(DVec2::new(18.0, 6.0), 0.0);
    }
    snap(&mut h, "polygon_settings_window");
}

/// The same with the More section opened: the rarely used row.
#[test]
fn polygon_settings_window_more() {
    use egui_kittest::kittest::Queryable;
    use kangal_core::command::FieldValue;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("polygon");
        s.set_field(
            "polygon_sides",
            FieldValue::Integer {
                value: 8,
                min: 3,
                max: 64,
            },
        );
        s.point(DVec2::new(0.0, 0.0), 0.0);
        s.hover(DVec2::new(18.0, 6.0), 0.0);
    }
    h.run_steps(5);
    h.get_by_label("More").click();
    h.run_steps(3);
    assert!(h.query_by_label("Add constraints").is_some());
    snap(&mut h, "polygon_settings_window_more");
}

/// Offset on a rectangle: its dialog with Propagation (Point propagation) and
/// Both sides, the offset chain in the preview.
#[test]
fn offset_dialog_with_propagation() {
    use kangal_core::command::FieldValue;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    {
        let s = &mut h.state_mut().session;
        let first =
            s.cx.doc
                .sketch(s.cx.active_sketch.unwrap())
                .unwrap()
                .elements[0]
                .id;
        s.click_element(first, false);
        s.run("offset");
        let Some(FieldValue::Choice { options, .. }) = s
            .dialog()
            .and_then(|d| d.iter().find(|f| f.key == "f_propagation").map(|f| f.value))
        else {
            panic!("no Propagation row");
        };
        s.set_field(
            "f_propagation",
            FieldValue::Choice {
                options,
                selected: 2,
            },
        );
        s.set_field("f_distance", FieldValue::Length(5.0));
        s.point(DVec2::new(30.0, -20.0), 0.0);
    }
    snap(&mut h, "offset_dialog_with_propagation");
}

/// The tool library on Point (a short entry, so its developers' part shows
/// opened), while Line runs.
#[test]
fn tool_library_window() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    h.state_mut().session.run("line");
    h.state_mut().library.show(Some("point"));
    h.run_steps(3);
    press(&mut h, "For developers");
    snap(&mut h, "tool_library_window");
}

/// The tool search box with its result list open in the Sketcher ("circ" finds
/// the Circle tools).
#[test]
fn tool_search_list() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text("circ".to_owned()));
    h.run_steps(3);
    snap(&mut h, "tool_search_list");
}

/// The same list in Part Design: tools that need the Sketcher are greyed with
/// the reason.
#[test]
fn tool_search_list_with_disabled_rows() {
    let _gpu = gpu();
    let mut h = harness();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text("circ".to_owned()));
    h.run_steps(3);
    snap(&mut h, "tool_search_list_disabled");
}

/// A command line in the search box: `c:ci` lists the commands whose id or
/// name starts with it, each with its id.
#[test]
fn tool_search_command_line() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch_by_session(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text("c:ci".to_owned()));
    h.run_steps(3);
    snap(&mut h, "tool_search_command_line");
}

/// Tools > Keyboard Shortcuts with a conflict line: Redo was given Ctrl+Z,
/// which Undo has.
#[test]
fn shortcut_editor_with_conflict() {
    let _gpu = gpu();
    let mut h = harness();
    h.state_mut().session.run("shortcuts");
    {
        let e = h.state_mut().session.shortcut_editor_mut().unwrap();
        e.select("redo");
        e.start_capture();
        e.press(kangal_core::shortcuts::Shortcut::parse("Ctrl+Z").unwrap());
    }
    h.run_steps(3);
    snap(&mut h, "shortcut_editor_conflict");
}

/// File > Export on a padded rectangle: format list, body box, tolerances and
/// the triangle count.
#[test]
fn export_dialog() {
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    super::tests::menu(&mut h, "File", "Export...");
    snap(&mut h, "export_dialog");
}

/// Sketch Analysis on a sketch with an open profile, a lone line and a
/// T-junction, with the open profile chosen: highlighted in the view, the
/// repair buttons enabled.
#[test]
fn sketch_analysis_window() {
    use kangal_core::command::FieldValue;
    use kangal_core::sketch::SketchEntity;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let id = s.cx.active_sketch.unwrap();
        let line = |a: (f64, f64), b: (f64, f64)| SketchEntity::Line {
            a: DVec2::new(a.0, a.1),
            b: DVec2::new(b.0, b.1),
        };
        let sk = s.cx.doc.sketch_mut(id).unwrap();
        // The open profile (three sides of a square), a lone line, and a
        // closed square with a stem standing on the middle of its bottom.
        for c in [
            line((0.0, 0.0), (20.0, 0.0)),
            line((20.0, 0.0), (20.0, 20.0)),
            line((20.0, 20.0), (0.0, 22.0)),
            line((30.0, 5.0), (45.0, 5.0)),
            line((55.0, 0.0), (75.0, 0.0)),
            line((75.0, 0.0), (75.0, 20.0)),
            line((75.0, 20.0), (55.0, 20.0)),
            line((55.0, 20.0), (55.0, 0.0)),
            line((65.0, 0.0), (65.0, -12.0)),
        ] {
            sk.add(c);
        }
        s.click_empty();
        s.run("sketch_analysis");
    }
    // The window is on screen before a problem is chosen, so the reframe
    // knows what it covers.
    h.run_steps(20);
    h.state_mut().session.set_field(
        "f_problems",
        FieldValue::List {
            rows: 0,
            selected: Some(0),
        },
    );
    h.run_steps(60);
    snap(&mut h, "sketch_analysis_window");
}

/// File > Properties on a part opened from a file that carries an id, times,
/// the writing program and standard properties (all fixed, so the image is).
#[test]
fn properties_dialog() {
    let _gpu = gpu();
    let mut h = harness();
    let file = r#"{
      "format": "kpart", "version": 1,
      "id": "6f1c2a3e-8d4b-4c7a-9e21-0a5b7c9d1e33",
      "written_by": {"application": "OpenKangal", "version": "0.1.0"},
      "created": "2026-11-17T08:00:00Z", "modified": "2026-11-17T09:30:00Z",
      "document": {
        "name": "bracket", "features": [], "next_id": 1, "counters": {},
        "properties": {"part_number": "BR-100", "description": "Mounting bracket", "material": "Aluminium 6061"}
      }
    }"#;
    assert!(h
        .state_mut()
        .session
        .opened(file, Some("bracket.kpart".into())));
    h.run_steps(3);
    super::tests::menu(&mut h, "File", "Properties...");
    snap(&mut h, "properties_dialog");
}
