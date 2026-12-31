// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of parameters and formulas: the f(x) line of a value row, a row
//! driven by a formula, the Parameters and Relations nodes of the tree, the
//! Formula dialog from the Tools menu, and inch display.

use super::tests::{harness, menu, press, rectangle_sketch};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::params::{ParamKind, ParamRef};

/// A rectangle sketch, a user parameter H = 10 mm, and the Pad dialog.
pub(super) fn pad_dialog_with_h(h: &mut Harness<'static, App>) {
    rectangle_sketch(h);
    press(h, "Finish Sketch");
    h.run_steps(30);
    h.state_mut()
        .session
        .add_parameter(ParamKind::Length, Some("H"), Some("10"))
        .unwrap();
    press(h, "Pad");
    h.run_steps(3);
}

/// [`pad_dialog_with_h`], then the pad's length given `H * 2` and OK.
pub(super) fn driven_pad(h: &mut Harness<'static, App>) {
    pad_dialog_with_h(h);
    h.state_mut()
        .session
        .set_field_formula("f_length", "H * 2")
        .unwrap();
    h.run_steps(3);
    press(h, "OK");
    h.state_mut().session.click_empty();
    h.run_steps(3);
}

fn has_label(h: &Harness<'static, App>, text: &str) -> bool {
    h.query_all_by_label(text).next().is_some()
}

fn double_click(h: &mut Harness<'static, App>, label: &str) {
    let pos = h.get_by_label(label).rect().center();
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false, true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    h.run_steps(3);
}

#[test]
fn the_fx_button_opens_a_formula_line_that_drives_the_row() {
    let mut h = harness();
    pad_dialog_with_h(&mut h);
    // The first value row of the Pad dialog is its Length.
    h.query_all_by_label("f(x)")
        .next()
        .expect("an f(x) button")
        .click();
    h.run_steps(3);
    h.event(egui::Event::Text("H * 3".into()));
    // Leaving the line applies the formula (Enter would also confirm the
    // dialog, app_dialog_tests.rs).
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    let s = &h.state().session;
    assert_eq!(s.field_formula("f_length").as_deref(), Some("H * 3"));
    assert!(s.field_is_driven("f_length"));
    // The driven row shows its value with the unit, not a drag field.
    assert!(has_label(&h, "30 mm"), "the formula's value is shown");
    press(&mut h, "OK");
    let s = &h.state().session;
    let pad = s.cx.doc.state.features.last().unwrap().id;
    assert_eq!(
        s.cx.doc
            .formula_of(&ParamRef::feature(pad, "FirstLimit\\Length"))
            .as_deref(),
        Some("H * 3")
    );
}

#[test]
fn a_refused_formula_is_said_under_the_row() {
    let mut h = harness();
    pad_dialog_with_h(&mut h);
    h.query_all_by_label("f(x)").next().unwrap().click();
    h.run_steps(3);
    h.event(egui::Event::Text("Nope * 2".into()));
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(has_label(&h, "No parameter is called 'Nope'"));
    assert!(!h.state().session.field_is_driven("f_length"));
}

#[test]
fn the_tree_shows_parameters_and_relations_and_a_double_click_edits() {
    let mut h = harness();
    driven_pad(&mut h);
    assert!(has_label(&h, "Parameters"));
    assert!(has_label(&h, "Relations"));
    assert!(has_label(&h, "H = 10 mm"));
    assert!(has_label(&h, "Pad.1\\FirstLimit\\Length = H * 2"));
    double_click(&mut h, "H = 10 mm");
    let s = &h.state().session;
    assert_eq!(s.active_id(), Some("formula"));
    assert_eq!(s.field_text("f_fx_name"), "H");
}

#[test]
fn the_formula_dialog_opens_from_the_tools_menu_and_adds_a_parameter() {
    let mut h = harness();
    menu(&mut h, "Tools", "Formula...");
    assert_eq!(h.state().session.active_id(), Some("formula"));
    press(&mut h, "New Parameter");
    h.run_steps(3);
    let s = &h.state().session;
    assert_eq!(s.cx.doc.state.parameters.user[0].name, "Length.1");
    assert!(has_label(&h, "Length.1    0 mm"));
    press(&mut h, "OK");
    assert!(has_label(&h, "Length.1 = 0 mm"));
}

/// The Formulas dialog with a user parameter H = 10 selected.
fn formulas_on_h(h: &mut Harness<'static, App>) {
    let session = &mut h.state_mut().session;
    session
        .add_parameter(ParamKind::Length, Some("H"), Some("10"))
        .unwrap();
    let target = session
        .param_rows()
        .iter()
        .find(|r| r.name == "H")
        .unwrap()
        .target
        .clone();
    menu(h, "Tools", "Formula...");
    assert!(h.state_mut().session.edit_parameter(&target));
    h.run_steps(3);
}

fn user_h(h: &Harness<'static, App>) -> f64 {
    h.state().session.cx.doc.state.parameters.user[0].value
}

#[test]
fn enter_in_the_formulas_value_field_applies_and_the_dialog_stays() {
    // Enter applies the value; only OK closes the dialog.
    let mut h = harness();
    formulas_on_h(&mut h);
    let field = h
        .get_all_by_role(egui::accesskit::Role::SpinButton)
        .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .expect("the value field")
        .rect()
        .center();
    super::tests::click_at(&mut h, field);
    h.event(egui::Event::Text("25".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("formula"), "stays open");
    assert_eq!(user_h(&h), 25.0);
    assert!(has_label(&h, "H    25 mm"));
    // The formula row the same: Enter applies, the dialog stays.
    press(&mut h, "OK");
    assert_eq!(h.state().session.active_id(), None);
}

#[test]
fn the_formulas_list_shows_eight_rows_without_scrolling() {
    // Nine parameters; the first eight rows are on screen, above the rows of
    // the selected parameter.
    let mut h = harness();
    for n in 1..=9 {
        h.state_mut()
            .session
            .add_parameter(ParamKind::Length, Some(&format!("P{n}")), Some("5"))
            .unwrap();
    }
    menu(&mut h, "Tools", "Formula...");
    h.run_steps(3);
    let last_visible = h.get_by_label("P8    5 mm").rect();
    let buttons = h.get_by_label("New Parameter").rect();
    let list = h.get_by_label("P1    5 mm").rect();
    assert!(
        last_visible.bottom() < buttons.top(),
        "row 8 {last_visible:?} is above the buttons {buttons:?}"
    );
    assert!(
        last_visible.top() - list.top() > 7.0 * 15.0,
        "rows are rows"
    );
}

/// Right-clicks `pos`.
fn right_click(h: &mut Harness<'static, App>, pos: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    h.event(button(true));
    h.run_steps(1);
    h.event(button(false));
    h.run_steps(3);
}

#[test]
fn a_dimensions_context_menu_offers_definition_and_edit_formula() {
    // Right-click on a dimension: Definition... and Edit formula... open its
    // dialog, the second with the formula line open.
    use super::tests::{click_at, on_xy};
    let mut h = harness();
    rectangle_sketch(&mut h);
    h.state_mut()
        .session
        .add_parameter(ParamKind::Length, Some("H"), Some("10"))
        .unwrap();
    press(&mut h, "Constraint");
    let bottom = on_xy(&h, 20.0, 0.0);
    click_at(&mut h, bottom);
    let place = on_xy(&h, 25.0, -10.0);
    click_at(&mut h, place);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    let dim = h
        .state()
        .session
        .cx
        .doc
        .sketch(sketch)
        .unwrap()
        .constraints
        .last()
        .unwrap()
        .id;
    let value = |h: &Harness<'static, App>| {
        h.state()
            .session
            .cx
            .doc
            .sketch(sketch)
            .unwrap()
            .constraint(dim)
            .unwrap()
            .kind
            .value()
            .unwrap()
    };
    assert!((value(&h) - 40.0).abs() < 0.5);
    let at = h
        .state()
        .viewport
        .symbol_position(&h.state().session, dim)
        .unwrap();
    // On empty sketch: only Isolate.
    let empty = on_xy(&h, 60.0, 40.0);
    right_click(&mut h, empty);
    assert!(!has_label(&h, "Edit formula..."));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    // On the dimension: Definition first.
    right_click(&mut h, at);
    assert!(has_label(&h, "Isolate"));
    press(&mut h, "Definition...");
    assert_eq!(h.state().session.active_id(), Some("dimension_edit"));
    assert!(h.state().formula_edit.at.is_none());
    press(&mut h, "Cancel");
    // Then Edit formula: the formula line is open on the value row.
    right_click(&mut h, at);
    press(&mut h, "Edit formula...");
    assert_eq!(h.state().session.active_id(), Some("dimension_edit"));
    assert!(
        h.state().formula_edit.at.is_some(),
        "the formula line is open"
    );
    h.event(egui::Event::Text("H * 2.5".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None, "Enter is OK");
    assert!((value(&h) - 25.0).abs() < 1e-6, "{}", value(&h));
    let target = ParamRef::feature(sketch, kangal_core::params::fields::dimension_path(dim));
    assert!(
        h.state()
            .session
            .cx
            .doc
            .state
            .parameters
            .relation_of(&target)
            .is_some(),
        "the dimension is driven by the formula"
    );
}

#[test]
fn lengths_show_in_inches_when_the_option_says_so() {
    let mut h = harness();
    let mut o = h.state().session.options().clone();
    o.length_unit = kangal_core::units::LengthUnit::Inch;
    h.state_mut().session.set_options(o);
    driven_pad(&mut h);
    // The value typed for H was in inches too.
    assert!(has_label(&h, "H = 10 in"));
    assert!(has_label(&h, "Pad.1\\FirstLimit\\Length = H * 2"));
}
