// SPDX-License-Identifier: AGPL-3.0-or-later
//! Realistic parts built the way a user builds them, with nothing
//! but ribbon buttons pressed by their labels, clicks in the 3D view
//! (`viewport.screen_of`) and on tree rows, values typed into dialog rows,
//! and the keyboard (Enter, Esc, Ctrl+Z).

use super::tests::{click_at, harness, on_xy, press};
use super::App;
use eframe::egui;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, Pick};
use kangal_core::doc::FeatureId;
use kangal_core::DVec3;

type H = Harness<'static, App>;

/// The document as it is saved, without the time of writing.
fn document(h: &H) -> String {
    h.state().session.cx.doc.to_json_at(None)
}

fn settle(h: &mut H) {
    h.run_steps(60);
}

/// The volume of the main body's exact solid.
fn volume(h: &H) -> f64 {
    let s = &h.state().session;
    let body = s.cx.doc.main_body().unwrap();
    let shape =
        s.cx.build
            .shapes
            .iter()
            .find(|sh| sh.feature == body)
            .unwrap();
    kangal_core::measure::solid_properties(&shape.solid)
        .unwrap()
        .volume
}

fn feature_named(h: &H, name: &str) -> FeatureId {
    h.state()
        .session
        .cx
        .doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

fn errors(h: &H) -> Vec<(FeatureId, &'static str)> {
    h.state().session.cx.build.errors.clone()
}

/// Types `text` into the value field on the row labelled `label` of the open
/// dialog: a click on the field puts it into keyboard editing with its text
/// selected, the text replaces it, Tab commits it and moves on (Enter would
/// also confirm the dialog: Enter = OK). Two rows with the same label (a
/// pattern's two directions): the upper one.
fn type_row(h: &mut H, label: &str, text: &str) {
    let spins: Vec<egui::Rect> = h
        .get_all_by_role(Role::SpinButton)
        .map(|n| n.rect())
        .collect();
    let field = h
        .get_all_by_label(label)
        .map(|n| n.rect())
        .filter_map(|row| {
            spins
                .iter()
                .filter(|r| (r.center().y - row.center().y).abs() < 8.0 && r.left() > row.left())
                .min_by(|a, b| a.left().total_cmp(&b.left()))
                .copied()
        })
        .min_by(|a, b| a.top().total_cmp(&b.top()))
        .unwrap_or_else(|| panic!("no value field on a row {label}"))
        .center();
    click_at(h, field);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text(text.into()));
    h.run_steps(2);
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
}

fn click_model(h: &mut H, p: DVec3) {
    let pos = h.state().viewport.screen_of(p);
    assert!(
        h.state().viewport.rect().contains(pos),
        "{p} is off the view at {pos:?}"
    );
    click_at(h, pos);
}

fn iso(h: &mut H) {
    press(h, "Isometric View");
    settle(h);
    press(h, "Fit All In");
    settle(h);
}

fn slot(h: &H, key: &str) -> Option<Pick> {
    let rows = h.state().session.dialog().expect("a dialog is open");
    match rows.iter().find(|f| f.key == key).map(|f| f.value) {
        Some(FieldValue::Slot { filled, .. }) => filled,
        other => panic!("{key}: {other:?}"),
    }
}

/// An L-bracket in the window: the L profile clicked with Profile on the
/// xy plane (legs 5 thick, 40 and 30 long), padded 20 by typing the length,
/// a hole d 3 clicked on the top face of the horizontal leg (Up to last via
/// the Type list is not needed: depth 10 typed goes through 5), the inner
/// corner filleted r 2 by clicking its edge.
const L: [(f64, f64); 6] = [
    (0.0, 0.0),
    (40.0, 0.0),
    (40.0, 5.0),
    (5.0, 5.0),
    (5.0, 30.0),
    (0.0, 30.0),
];
const L_AREA: f64 = 40.0 * 5.0 + 5.0 * 25.0;

fn l_profile(h: &mut H) {
    press(h, "Sketch");
    press(h, "xy plane");
    settle(h);
    press(h, "Profile");
    for (x, y) in L.iter().chain([&L[0]]) {
        let p = on_xy(h, *x, *y);
        assert!(h.state().viewport.rect().contains(p), "({x}, {y}) off view");
        click_at(h, p);
    }
    assert_eq!(h.state().session.active_id(), None, "the profile closed");
    press(h, "Finish Sketch");
    settle(h);
}

#[test]
fn a_bracket_built_by_clicks_and_typed_values() {
    let mut h = harness();
    l_profile(&mut h);
    // Selection -> command: Finish Sketch leaves the sketch selected, so Pad
    // takes it at once.
    press(&mut h, "Pad");
    h.get_by_label("Pad Definition");
    assert!(
        matches!(slot(&h, "f_profile"), Some(Pick::Feature(_))),
        "the sketch just finished is the profile"
    );
    type_row(&mut h, "Length", "20");
    assert_eq!(
        h.state().session.active_id(),
        Some("pad"),
        "Tab in a field commits the value and keeps the dialog"
    );
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None, "Enter is OK");
    assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    assert!(
        (volume(&h) - L_AREA * 20.0).abs() < 1e-4 * 14400.0,
        "{}",
        volume(&h)
    );
    iso(&mut h);

    // Hole on the top face of the horizontal leg, where clicked.
    press(&mut h, "Hole");
    h.get_by_label("Hole Definition");
    let at = DVec3::new(25.0, 2.5, 20.0);
    click_model(&mut h, at);
    match slot(&h, "f_hole_position") {
        Some(Pick::Point(p)) => {
            assert!((p - at).length() < 0.6, "the hole goes where clicked: {p}")
        }
        other => panic!("position {other:?}"),
    }
    type_row(&mut h, "Diameter", "3");
    press(&mut h, "OK");
    assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    let hole = std::f64::consts::PI * 1.5 * 1.5 * 10.0;
    let with_hole = L_AREA * 20.0 - hole.min(std::f64::consts::PI * 2.25 * 20.0);
    let _ = with_hole;
    let v_hole = volume(&h);
    assert!(
        v_hole < L_AREA * 20.0 - 1.0,
        "the hole removed material: {v_hole}"
    );

    // Edge Fillet on the inner corner edge (5, 5, z), clicked in the view.
    press(&mut h, "Edge Fillet");
    h.get_by_label("Edge Fillet Definition");
    click_model(&mut h, DVec3::new(5.0, 5.0, 12.0));
    match slot(&h, "f_fillet_objects") {
        Some(Pick::Sub(_, kangal_core::naming::SubRef::Edge(_))) => {}
        other => panic!("the click picked {other:?}, not the corner edge"),
    }
    type_row(&mut h, "Radius", "2");
    press(&mut h, "OK");
    assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    let spandrel = 4.0 * (1.0 - std::f64::consts::PI / 4.0) * 20.0;
    assert!(
        (volume(&h) - (v_hole + spandrel)).abs() < 1e-4 * 14400.0,
        "fillet adds the spandrel: {} vs {}",
        volume(&h),
        v_hole + spandrel
    );

    // Ctrl+Z undoes the fillet in one step, Ctrl+Y redoes it.
    let depth = h.state().session.cx.doc.undo_depth();
    click_at(&mut h, egui::pos2(300.0, 700.0));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
    assert_eq!(h.state().session.cx.doc.undo_depth(), depth - 1);
    assert!(
        (volume(&h) - v_hole).abs() < 1e-4 * 14400.0,
        "undo removed the fillet"
    );
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Y);
    h.run_steps(3);
    assert!(
        (volume(&h) - (v_hole + spandrel)).abs() < 1e-4 * 14400.0,
        "redo"
    );

    // Double-click on Pad.1 in the tree redefines it; Esc leaves it as it was.
    let before = document(&h);
    let row = h.get_by_label("Pad.1").rect().center();
    h.event(egui::Event::PointerMoved(row));
    h.run_steps(2);
    for pressed in [true, false, true, false] {
        h.event(egui::Event::PointerButton {
            pos: row,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    h.run_steps(3);
    h.get_by_label("Pad Definition");
    type_row(&mut h, "Length", "26");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None);
    assert_eq!(document(&h), before, "Esc changes nothing");
}

/// A plate with a hole pattern: Rectangle and Pad, a sketch on the top face
/// picked in the view, a circle, Pocket through, a Rectangular Pattern of
/// the pocket along an edge clicked in the view, a chamfer on a top edge.
#[test]
fn a_plate_with_a_hole_pattern_built_by_clicks() {
    let mut h = harness();
    press(&mut h, "Sketch");
    press(&mut h, "xy plane");
    settle(&mut h);
    press(&mut h, "Rectangle");
    let (a, b) = (on_xy(&h, 0.0, 0.0), on_xy(&h, 60.0, 30.0));
    click_at(&mut h, a);
    click_at(&mut h, b);
    press(&mut h, "Finish Sketch");
    settle(&mut h);
    press(&mut h, "Pad");
    type_row(&mut h, "Length", "8");
    press(&mut h, "OK");
    assert!(
        (volume(&h) - 60.0 * 30.0 * 8.0).abs() < 1e-4 * 14400.0,
        "{}",
        volume(&h)
    );
    iso(&mut h);

    // Sketch on the top face, picked in the view.
    click_at(&mut h, egui::pos2(300.0, 700.0));
    press(&mut h, "Sketch");
    click_model(&mut h, DVec3::new(30.0, 15.0, 8.0));
    let s = &h.state().session;
    let sk = s.cx.active_sketch.expect("the top face was taken");
    assert_eq!(s.cx.sketch_plane(sk).unwrap().origin.z, 8.0);
    settle(&mut h);
    press(&mut h, "Circle");
    let plane = h.state().session.cx.sketch_plane(sk).unwrap();
    let c = h.state().viewport.screen_of(DVec3::new(10.0, 10.0, 8.0));
    let r = h.state().viewport.screen_of(DVec3::new(13.0, 10.0, 8.0));
    let _ = plane;
    click_at(&mut h, c);
    click_at(&mut h, r);
    press(&mut h, "Finish Sketch");
    settle(&mut h);
    press(&mut h, "Pocket");
    type_row(&mut h, "Length", "10");
    press(&mut h, "OK");
    assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    let hole = std::f64::consts::PI * 9.0 * 8.0;
    assert!(
        (volume(&h) - (14400.0 - hole)).abs() < 1e-4 * 14400.0,
        "{}",
        volume(&h)
    );

    // The pocket is selected after OK: Rectangular Pattern takes it.
    iso(&mut h);
    press(&mut h, "Rectangular Pattern");
    h.get_by_label("Rectangular Pattern Definition");
    let pocket = feature_named(&h, "Pocket.1");
    assert_eq!(
        slot(&h, "f_pat_objects"),
        Some(Pick::Feature(pocket)),
        "the new pocket is the object"
    );
    click_model(&mut h, DVec3::new(30.0, 0.0, 8.0));
    assert!(
        matches!(
            slot(&h, "f_pat_reference1"),
            Some(Pick::Sub(_, kangal_core::naming::SubRef::Edge(_)))
        ),
        "{:?}",
        slot(&h, "f_pat_reference1")
    );
    type_row(&mut h, "Instance(s)", "3");
    type_row(&mut h, "Spacing", "20");
    press(&mut h, "OK");
    assert_eq!(
        h.state().session.active_id(),
        None,
        "{:?}",
        h.state().session.error
    );
    assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    assert!(
        (volume(&h) - (14400.0 - 3.0 * hole)).abs() < 1e-4 * 14400.0,
        "{}",
        volume(&h)
    );

    // Chamfer the long top edge at the back (y = 30).
    press(&mut h, "Chamfer");
    click_model(&mut h, DVec3::new(30.0, 30.0, 8.0));
    type_row(&mut h, "Length 1", "1");
    press(&mut h, "OK");
    assert!(errors(&h).is_empty(), "{:?}", errors(&h));
    assert!(
        (volume(&h) - (14400.0 - 3.0 * hole - 0.5 * 60.0)).abs() < 1e-4 * 14400.0,
        "{}",
        volume(&h)
    );
}

/// On a padded plate: a dress-up started with nothing selected opens its
/// dialog at once; Enter (OK) without an edge keeps it open and shows what
/// is missing; a click on an edge fills the box; Esc closes it and nothing
/// changed. Delete on a selected tree row removes the feature, one Ctrl+Z
/// brings it back.
#[test]
fn empty_ok_enter_esc_and_delete_through_the_keyboard() {
    let mut h = harness();
    press(&mut h, "Sketch");
    press(&mut h, "xy plane");
    settle(&mut h);
    press(&mut h, "Rectangle");
    let (a, b) = (on_xy(&h, 0.0, 0.0), on_xy(&h, 60.0, 30.0));
    click_at(&mut h, a);
    click_at(&mut h, b);
    press(&mut h, "Finish Sketch");
    settle(&mut h);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    iso(&mut h);
    click_at(&mut h, egui::pos2(300.0, 700.0));
    let before = document(&h);

    press(&mut h, "Edge Fillet");
    h.get_by_label("Edge Fillet Definition");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("edge_fillet"));
    assert_eq!(h.state().session.error, Some("err_fillet_no_objects"));
    assert!(
        h.query_all_by_label("Select the edges or faces to fillet")
            .count()
            >= 2,
        "the prompt and the refusal both say it"
    );
    click_model(&mut h, DVec3::new(30.0, 0.0, 20.0));
    assert!(matches!(
        slot(&h, "f_fillet_objects"),
        Some(Pick::Sub(_, kangal_core::naming::SubRef::Edge(_)))
    ));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None);
    assert_eq!(document(&h), before);

    press(&mut h, "Pad.1");
    h.key_press(egui::Key::Delete);
    h.run_steps(3);
    assert_eq!(
        h.state().session.active_id(),
        Some("delete"),
        "the Delete dialog"
    );
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(
        h.state().session.cx.build.shapes.is_empty(),
        "the pad is deleted"
    );
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
    assert_eq!(
        h.state().session.cx.build.shapes.len(),
        1,
        "Ctrl+Z brings it back"
    );
}
