// SPDX-License-Identifier: AGPL-3.0-or-later
//! Command dialogs driven by mouse and keyboard (DLG): single clicks on the
//! dialog's widgets delivered the ways a real window delivers them, the OK /
//! Cancel / Preview footer, Tab and Enter.

use super::tests::{harness, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::FieldValue;

type H = Harness<'static, App>;

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    }
}

/// How the press and release of one click reach the window.
#[derive(Clone, Copy, Debug)]
enum Delivery {
    /// The pointer rests on the widget for a few frames, then press and
    /// release come in one frame (a quick click during a slow frame).
    OneFrame,
    /// Move, press and release each in a frame of their own.
    Frames,
    /// The pointer arrives with the press: move and press in one frame (no
    /// hover frame before it), the release in the next.
    MoveWithPress,
    /// Move, press and release all in the same frame.
    AllInOne,
    /// Press and release in frames of their own, the frames slow (a loaded
    /// machine, a debug build): the frame with the press takes 1.5 s,
    /// longer than egui's default longest click (0.8 s).
    SlowFrames,
}

const DELIVERIES: [Delivery; 5] = [
    Delivery::OneFrame,
    Delivery::Frames,
    Delivery::MoveWithPress,
    Delivery::AllInOne,
    Delivery::SlowFrames,
];

/// One frame with all of `events`, `dt` seconds after the last one (the
/// harness alone would give each event a frame of its own).
fn frame(h: &mut H, events: &[egui::Event], dt: f64) {
    let time = h.ctx.input(|i| i.time) + dt;
    let input = h.input_mut();
    input.time = Some(time);
    input.events.extend(events.iter().cloned());
    h.step();
}

/// One left click at `pos`, delivered as `how` says.
fn click(h: &mut H, pos: egui::Pos2, how: Delivery) {
    let moved = egui::Event::PointerMoved(pos);
    let (down, up) = (button(pos, true), button(pos, false));
    let dt = 1.0 / 60.0;
    match how {
        Delivery::OneFrame => {
            frame(h, &[moved], dt);
            frame(h, &[], dt);
            frame(h, &[down, up], dt);
        }
        Delivery::Frames => {
            frame(h, &[moved], dt);
            frame(h, &[down], dt);
            frame(h, &[up], dt);
        }
        Delivery::MoveWithPress => {
            frame(h, &[moved, down], dt);
            frame(h, &[up], dt);
        }
        Delivery::AllInOne => frame(h, &[moved, down, up], dt),
        Delivery::SlowFrames => {
            frame(h, &[moved], 1.5);
            frame(h, &[down], 1.5);
            frame(h, &[up], 1.5);
        }
    }
    for _ in 0..3 {
        frame(h, &[], dt);
    }
}

/// Where the widget named `label` is (the lowest one of that name).
fn at(h: &H, label: &str) -> egui::Pos2 {
    h.get_all_by_label(label)
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap_or_else(|| panic!("no {label}"))
        .rect()
        .center()
}

/// Where the topmost widget named `label` is (the first row's f(x)).
fn top(h: &H, label: &str) -> egui::Pos2 {
    h.get_all_by_label(label)
        .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap_or_else(|| panic!("no {label}"))
        .rect()
        .center()
}

/// One click on the widget named `label`, a frame for each event.
fn click_on(h: &mut H, label: &str) {
    let pos = at(h, label);
    click(h, pos, Delivery::Frames);
}

/// Where the first widget of `role` is (the topmost one).
fn first(h: &H, role: egui::accesskit::Role) -> egui::Pos2 {
    h.get_all_by_role(role)
        .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap_or_else(|| panic!("no {role:?}"))
        .rect()
        .center()
}

/// The value of row `key` of the open dialog.
fn row(h: &H, key: &str) -> Option<FieldValue> {
    let rows = h.state().session.dialog()?;
    rows.iter().find(|f| f.key == key).map(|f| f.value)
}

/// A plate 120 x 80 drawn and padded through the GUI, the pointer resting
/// over the 3D view; the Pad dialog of a second sketch (a boss circle) open.
fn plate_and_boss_dialog(h: &mut H) {
    super::tests::rectangle_sketch(h);
    press(h, "Finish Sketch");
    h.run_steps(30);
    press(h, "Pad");
    press(h, "OK");
    assert_eq!(h.state().session.cx.build.shapes.len(), 1);
    press(h, "Sketch");
    press(h, "xy plane");
    h.run_steps(30);
    press(h, "Circle");
    let (c, r) = (
        super::tests::on_xy(h, 20.0, 10.0),
        super::tests::on_xy(h, 26.0, 10.0),
    );
    super::tests::click_at(h, c);
    super::tests::click_at(h, r);
    press(h, "Finish Sketch");
    h.run_steps(30);
    press(h, "Pad");
    h.get_by_label("Pad Definition");
    assert!(h.state().session.preview.is_some(), "the boss is previewed");
    // The pointer comes from the middle of the view.
    let view = h.state().viewport.rect().center();
    h.event(egui::Event::PointerMoved(view));
    h.run_steps(3);
}

#[test]
fn a_single_click_on_ok_is_taken_however_press_and_release_arrive() {
    for how in DELIVERIES {
        let mut h = harness();
        plate_and_boss_dialog(&mut h);
        let ok = at(&h, "OK");
        click(&mut h, ok, how);
        let s = &h.state().session;
        assert_eq!(s.active_id(), None, "{how:?}: OK was taken");
        assert_eq!(s.cx.build.shapes.len(), 1);
        h.get_by_label("Pad.2");
    }
}

#[test]
fn a_single_click_opens_a_combo_box_and_chooses_an_option() {
    for how in DELIVERIES {
        let mut h = harness();
        plate_and_boss_dialog(&mut h);
        let combo = first(&h, egui::accesskit::Role::ComboBox);
        click(&mut h, combo, how);
        assert!(
            h.query_by_label("Up to last").is_some(),
            "{how:?}: the list is open"
        );
        let option = at(&h, "Up to last");
        click(&mut h, option, how);
        let chosen = match row(&h, "f_type") {
            Some(FieldValue::Choice { selected, .. }) => selected,
            other => panic!("{other:?}"),
        };
        assert_eq!(chosen, 2, "{how:?}: Up to last chosen");
        press(&mut h, "Cancel");
    }
}

#[test]
fn a_single_click_into_a_value_field_takes_typed_text() {
    for how in DELIVERIES {
        let mut h = harness();
        plate_and_boss_dialog(&mut h);
        let field = first(&h, egui::accesskit::Role::SpinButton);
        click(&mut h, field, how);
        assert!(
            h.state().session.active_id() == Some("pad"),
            "{how:?}: still in the dialog"
        );
        h.event(egui::Event::Text("35".into()));
        h.run_steps(2);
        // Tab leaves the field (Enter would confirm the whole dialog).
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        assert_eq!(
            row(&h, "f_length"),
            Some(FieldValue::Length(35.0)),
            "{how:?}"
        );
        press(&mut h, "Cancel");
    }
}

#[test]
fn a_single_click_on_finish_sketch_leaves_the_sketcher() {
    for how in DELIVERIES {
        let mut h = harness();
        super::tests::rectangle_sketch(&mut h);
        let view = h.state().viewport.rect().center();
        h.event(egui::Event::PointerMoved(view));
        h.run_steps(3);
        let finish = at(&h, "Finish Sketch");
        click(&mut h, finish, how);
        assert_eq!(
            h.state().session.cx.workbench,
            kangal_core::workbench::WorkbenchId::PartDesign,
            "{how:?}"
        );
    }
}

#[test]
fn a_single_click_ticks_a_check_box() {
    for how in DELIVERIES {
        let mut h = harness();
        plate_and_boss_dialog(&mut h);
        assert_eq!(row(&h, "f_mirrored"), Some(FieldValue::Bool(false)));
        let tick = first(&h, egui::accesskit::Role::CheckBox);
        click(&mut h, tick, how);
        assert_eq!(
            row(&h, "f_mirrored"),
            Some(FieldValue::Bool(true)),
            "{how:?}"
        );
        press(&mut h, "Cancel");
    }
}

/// The volume of the plate (40 x 20 x 20) with the boss (r 6) padded
/// `length` from the xy plane.
fn plate_and_boss(length: f64) -> f64 {
    16000.0 + std::f64::consts::PI * 36.0 * (length - 20.0)
}

fn assert_volume(h: &H, want: f64) {
    let s = &h.state().session;
    assert_eq!(s.active_id(), None, "the dialog is closed");
    // A boss that does not reach out of the plate is told, and is no error.
    let told = |e: &str| e == "warn_adds_nothing";
    let errors = &s.cx.build.errors;
    assert!(errors.iter().all(|e| told(e.1)), "{errors:?}");
    let volume = s.cx.build.shapes[0].mesh.volume();
    // The boss's circle is drawn as a polygon: a little less than a circle.
    assert!((volume - want).abs() < 10.0, "{volume} != {want}");
}

#[test]
fn enter_confirms_the_dialog_with_the_value_being_typed() {
    // G-02, G-04: the typed length is taken, then the dialog is confirmed.
    let mut h = harness();
    plate_and_boss_dialog(&mut h);
    let field = first(&h, egui::accesskit::Role::SpinButton);
    click(&mut h, field, Delivery::Frames);
    h.event(egui::Event::Text("35".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_volume(&h, plate_and_boss(35.0));
    h.get_by_label("Pad.2");
}

#[test]
fn a_click_on_ok_takes_the_value_being_typed() {
    // G-02: no Enter, no Tab; the click on OK still takes the text.
    let mut h = harness();
    plate_and_boss_dialog(&mut h);
    let field = first(&h, egui::accesskit::Role::SpinButton);
    click(&mut h, field, Delivery::Frames);
    h.event(egui::Event::Text("30".into()));
    h.run_steps(2);
    let ok = at(&h, "OK");
    click(&mut h, ok, Delivery::Frames);
    assert_volume(&h, plate_and_boss(30.0));
}

#[test]
fn enter_is_ok_while_a_check_box_or_a_button_has_the_keyboard() {
    // G-04: Enter on a focused check box does not tick it back; on a
    // focused f(x) button it does not open the formula line.
    for tick in [true, false] {
        let mut h = harness();
        plate_and_boss_dialog(&mut h);
        let target = if tick {
            let pos = first(&h, egui::accesskit::Role::CheckBox);
            // Ticked with the mouse first: Enter must not tick it back.
            click(&mut h, pos, Delivery::Frames);
            pos
        } else {
            top(&h, "f(x)")
        };
        let field = first(&h, egui::accesskit::Role::SpinButton);
        click(&mut h, field, Delivery::Frames);
        tab_to(&mut h, target);
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        // Mirrored: 20 mm each way from the xy plane, the lower half under
        // the plate.
        let below = if tick {
            std::f64::consts::PI * 36.0 * 20.0
        } else {
            0.0
        };
        assert_volume(&h, plate_and_boss(20.0) + below);
    }
}

/// Presses Tab until the widget at `target` has the keyboard.
/// (The widget whose keyboard rect is nearest to `target`: a check box's
/// keyboard rect is its box and text, its node may be wider.)
fn tab_to(h: &mut H, target: egui::Pos2) {
    let press_tab = |h: &mut H| {
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        let focused = h.ctx.memory(|m| m.focused())?;
        Some((focused, h.ctx.read_response(focused)?.rect))
    };
    // Once round the dialog, then on to the nearest widget.
    let mut round = Vec::new();
    for _ in 0..20 {
        round.extend(press_tab(h));
    }
    let (want, _) = round
        .iter()
        .filter(|(_, r)| r.is_positive())
        .min_by(|a, b| {
            let (da, db) = (a.1.distance_to_pos(target), b.1.distance_to_pos(target));
            da.total_cmp(&db)
        })
        .copied()
        .expect("Tab reaches widgets");
    for _ in 0..20 {
        if press_tab(h).is_some_and(|(id, _)| id == want) {
            return;
        }
    }
    panic!("Tab never reached {target:?}: {round:?}");
}

#[test]
fn tab_goes_round_the_dialog_and_never_leaves_it() {
    // G-03: Tab and Shift+Tab stay on the dialog's own widgets.
    let mut h = harness();
    plate_and_boss_dialog(&mut h);
    let field = first(&h, egui::accesskit::Role::SpinButton);
    click(&mut h, field, Delivery::Frames);
    let dialog = h.state().dialog_rect.expand(1.0);
    for modifiers in [egui::Modifiers::NONE, egui::Modifiers::SHIFT] {
        // Each widget is met again after going round: never stuck on the
        // ends.
        let mut visits = std::collections::HashMap::new();
        for _ in 0..30 {
            h.key_press_modifiers(modifiers, egui::Key::Tab);
            h.run_steps(2);
            let focused = h
                .ctx
                .memory(|m| m.focused())
                .expect("something has the keyboard");
            let rect = h
                .ctx
                .read_response(focused)
                .map(|r| r.rect)
                .expect("a widget drawn this frame");
            assert!(dialog.contains_rect(rect), "{rect:?} outside {dialog:?}");
            *visits.entry(focused).or_insert(0) += 1;
        }
        // The rows (length, f(x), the check box, ...) and OK, Cancel,
        // Preview: each at least twice in 30 presses.
        assert!(visits.len() >= 6, "{modifiers:?}: {visits:?}");
        assert!(
            visits.values().all(|n| *n >= 2),
            "{modifiers:?}: {visits:?}"
        );
    }
    assert_eq!(h.state().session.active_id(), Some("pad"));
}

#[test]
fn the_formula_line_closes_with_its_dialog_and_a_click_into_it_takes_text() {
    // G-05: the formula line of a row belongs to that run of the command.
    let mut h = harness();
    plate_and_boss_dialog(&mut h);
    let fx = top(&h, "f(x)");
    click(&mut h, fx, Delivery::Frames);
    assert!(h.state().formula_edit.at.is_some());
    press(&mut h, "Cancel");
    press(&mut h, "Pad");
    h.get_by_label("Pad Definition");
    assert!(
        h.state().formula_edit.at.is_none(),
        "the next Pad opens without the formula line"
    );
    // Opened again: a click into it and typing fill it.
    let fx = top(&h, "f(x)");
    click(&mut h, fx, Delivery::Frames);
    let line = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .filter(|n| h.state().dialog_rect.contains_rect(n.rect()))
        .map(|n| n.rect().center())
        .next()
        .expect("the formula line");
    click(&mut h, line, Delivery::Frames);
    h.event(egui::Event::Text("20 + 15".into()));
    h.run_steps(2);
    assert_eq!(h.state().formula_edit.text, "20 + 15");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_volume(&h, plate_and_boss(35.0));
}

#[test]
fn a_long_note_wraps_and_the_dialog_keeps_its_width() {
    // The note under the rows wraps; the dialog does not widen to the length of
    // the sentence and is as wide as before once it is gone.
    let mut h = harness();
    plate_and_boss_dialog(&mut h);
    let plain = h.state().dialog_rect.width();
    press(&mut h, "Cancel");
    // A body in the Deactivate box: "Only an active sketch or solid feature
    // can be deactivated".
    let body = h
        .state()
        .session
        .cx
        .doc
        .state
        .features
        .iter()
        .find(|f| f.name == "PartBody")
        .unwrap()
        .id;
    h.state_mut().session.click(body, false);
    assert!(h.state_mut().session.run("deactivate"));
    h.run_steps(3);
    assert!(!h.state().session.field_text("f_deact_state").is_empty());
    let with_note = h.state().dialog_rect.width();
    assert!(
        with_note < plain.max(380.0) + 40.0,
        "{with_note} wide with the note, {plain} before"
    );
    // The note goes away (the box emptied): the width is back.
    h.state_mut().session.set_field(
        "f_deact_objects",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    h.run_steps(5);
    assert!(h.state().session.field_text("f_deact_state").is_empty());
    assert!(h.state().dialog_rect.width() < with_note + 1.0);
}

#[test]
fn without_live_preview_the_preview_button_shows_the_result() {
    let mut h = harness();
    plate_and_boss_dialog(&mut h);
    press(&mut h, "Cancel");
    h.state_mut().session.cx.options.live_preview = false;
    press(&mut h, "Pad");
    let s = &h.state().session;
    assert!(
        s.preview.is_none() && s.preview_waiting(),
        "nothing shown yet"
    );
    click_on(&mut h, "Preview");
    let s = &h.state().session;
    assert!(s.preview.is_some() && !s.preview_waiting());
    // A new value: the shown result is stale and goes until Preview.
    h.state_mut()
        .session
        .set_field("f_length", FieldValue::Length(30.0));
    h.run_steps(2);
    assert!(h.state().session.preview.is_none());
    assert!(h.state().session.preview_waiting());
    // OK computes in any case.
    click_on(&mut h, "OK");
    assert_volume(&h, plate_and_boss(30.0));
}

#[test]
fn live_preview_is_an_option_in_general() {
    let mut h = harness();
    super::tests::menu(&mut h, "Tools", "Options...");
    h.get_by_label("Live preview").click();
    h.run_steps(3);
    press(&mut h, "OK");
    assert!(!h.state().session.live_preview());
}

#[test]
fn a_dialog_taller_than_the_window_keeps_its_footer_on_screen() {
    // Options has more rows than an 800 pixel window shows: they scroll,
    // OK stays where it can be clicked.
    let mut h = harness();
    super::tests::menu(&mut h, "Tools", "Options...");
    let screen = h.ctx.content_rect();
    for label in ["OK", "Cancel", "Preview"] {
        let button = h.get_by_label(label).rect();
        assert!(screen.contains_rect(button), "{label} at {button:?}");
    }
    press(&mut h, "Cancel");
}
