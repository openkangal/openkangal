// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameters and formulas driven through the session (docs/design/
//! parameters.md): formulas typed into dialog rows, the update re-running
//! only the readers of a changed parameter, undo / redo, journal replay,
//! sketch dimensions, display units, broken formulas and manual update.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::params::expr::FormulaError;
use crate::params::{ParamError, ParamKind, ParamRef};
use crate::session::Session;
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn field(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("a dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no field {key}"))
        .value
}

/// A 40 x 20 rectangle sketched on xy, then the Pad dialog open on it.
fn pad_dialog(s: &mut Session) {
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(40.0, 20.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
}

fn volume(s: &Session) -> f64 {
    s.cx.build.shapes.iter().map(|b| b.mesh.volume()).sum()
}

fn length_of(pad: FeatureId) -> ParamRef {
    ParamRef::feature(pad, "FirstLimit\\Length")
}

fn value(s: &Session, r: &ParamRef) -> f64 {
    s.cx.doc.param_value(r).unwrap().0
}

/// A part with a user parameter H = 10 mm and Pad.1 whose length is
/// `H * 2`, typed into the Pad dialog.
fn driven_pad() -> (Session, FeatureId) {
    let mut s = Session::new();
    s.add_parameter(ParamKind::Length, Some("H"), Some("10"))
        .unwrap();
    pad_dialog(&mut s);
    s.set_field_formula("f_length", "=H * 2").unwrap();
    assert_eq!(field(&s, "f_length"), FieldValue::Length(20.0));
    assert_eq!(s.field_formula("f_length").as_deref(), Some("H * 2"));
    s.ok();
    assert_eq!(s.error, None);
    let pad = id_of(&s, "Pad.1");
    (s, pad)
}

#[test]
fn a_formula_typed_into_a_dialog_row_drives_the_feature() {
    let (mut s, pad) = driven_pad();
    assert_eq!(
        s.cx.doc.formula_of(&length_of(pad)).as_deref(),
        Some("H * 2")
    );
    assert!((volume(&s) - 40.0 * 20.0 * 20.0).abs() < 1e-6);
    let h = s.resolve_param("H").unwrap();
    s.set_parameter(&h, "15").unwrap();
    assert_eq!(value(&s, &length_of(pad)), 30.0);
    assert!((volume(&s) - 40.0 * 20.0 * 30.0).abs() < 1e-6);
    // The dialog opened again shows the formula on its row, and the row
    // does not take a dragged value.
    s.activate(pad);
    assert_eq!(s.field_formula("f_length").as_deref(), Some("H * 2"));
    assert!(s.field_is_driven("f_length"));
    s.set_field("f_length", FieldValue::Length(5.0));
    assert_eq!(s.error, Some("err_field_driven"));
    assert_eq!(field(&s, "f_length"), FieldValue::Length(30.0));
    // Removing it in the dialog and OK leaves the number plain.
    s.clear_field_formula("f_length");
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    assert!(s.cx.doc.formula_of(&length_of(pad)).is_none());
    assert_eq!(value(&s, &length_of(pad)), 5.0);
}

#[test]
fn cancel_keeps_the_formulas_as_they_were() {
    let (mut s, pad) = driven_pad();
    s.activate(pad);
    s.clear_field_formula("f_length");
    s.cancel();
    assert_eq!(
        s.cx.doc.formula_of(&length_of(pad)).as_deref(),
        Some("H * 2")
    );
}

#[test]
fn a_bad_formula_in_a_row_is_refused_with_the_reason_and_changes_nothing() {
    let mut s = Session::new();
    s.add_parameter(ParamKind::Angle, Some("A"), Some("30"))
        .unwrap();
    pad_dialog(&mut s);
    let e = s.set_field_formula("f_length", "A * 2").unwrap_err();
    assert!(matches!(
        e,
        ParamError::Formula(FormulaError::Result { .. })
    ));
    let e = s.set_field_formula("f_length", "W").unwrap_err();
    assert_eq!(
        e,
        ParamError::Formula(FormulaError::UnknownName("W".into()))
    );
    assert_eq!(field(&s, "f_length"), FieldValue::Length(20.0));
    assert!(!s.field_is_driven("f_length"));
    // A number without a name is a plain value in display units.
    s.set_field_formula("f_length", "1in").unwrap();
    assert_eq!(field(&s, "f_length"), FieldValue::Length(25.4));
    assert!(!s.field_is_driven("f_length"));
}

#[test]
fn changing_a_parameter_reruns_only_the_features_that_read_it() {
    let mut s = Session::new();
    s.add_parameter(ParamKind::Length, Some("D"), Some("5"))
        .unwrap();
    s.add_parameter(ParamKind::Length, Some("Unused"), Some("1"))
        .unwrap();
    pad_dialog(&mut s);
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    // A pocket at the end of the body whose depth is D.
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(5.0, 5.0), 0.0);
    s.point(v(10.0, 10.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.set_field_formula("f_length", "D").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let before = s.update_runs();
    let d = s.resolve_param("D").unwrap();
    s.set_parameter(&d, "8").unwrap();
    assert_eq!(s.update_runs() - before, 1, "the pocket alone");
    let before = s.update_runs();
    let unused = s.resolve_param("Unused").unwrap();
    s.set_parameter(&unused, "2").unwrap();
    assert_eq!(s.update_runs() - before, 0, "nothing reads it");
}

#[test]
fn parameter_edits_undo_and_redo_one_step_each() {
    let (mut s, pad) = driven_pad();
    let h = s.resolve_param("H").unwrap();
    s.set_parameter(&h, "12").unwrap();
    assert_eq!(value(&s, &length_of(pad)), 24.0);
    assert!(s.run("undo"));
    assert_eq!(value(&s, &length_of(pad)), 20.0);
    assert_eq!(value(&s, &h), 10.0);
    assert!(s.run("redo"));
    assert_eq!(value(&s, &length_of(pad)), 24.0);
    let ParamRef::User(id) = h else { panic!() };
    s.rename_parameter(id, "Height").unwrap();
    assert_eq!(
        s.cx.doc.formula_of(&length_of(pad)).as_deref(),
        Some("Height * 2")
    );
    assert!(s.run("undo"));
    assert_eq!(
        s.cx.doc.formula_of(&length_of(pad)).as_deref(),
        Some("H * 2")
    );
    // What reads it is asked about first.
    assert!(matches!(
        s.delete_parameter(id),
        Err(kangal_core::params::ParamError::Used(..))
    ));
    s.delete_parameter_with(id, kangal_core::params::readers::Readers::Delete)
        .unwrap();
    assert!(s.cx.doc.formula_of(&length_of(pad)).is_none());
    // What lost its formula is told by name.
    let said = s.status_text.clone().unwrap_or_default();
    assert!(said.contains("Pad.1") && said.contains("Undo"), "{said}");
    assert!(s.run("undo"));
    assert_eq!(
        s.cx.doc.formula_of(&length_of(pad)).as_deref(),
        Some("H * 2")
    );
    // A refused change makes no undo step.
    let depth = s.cx.doc.undo_depth();
    assert!(s.set_formula(&h, "H + 1").is_err());
    assert_eq!(s.cx.doc.undo_depth(), depth);
}

#[test]
fn a_recorded_session_with_formulas_replays_to_the_same_part() {
    let (mut s, pad) = driven_pad();
    let h = s.resolve_param("H").unwrap();
    s.set_parameter(&h, "7").unwrap();
    let n = s
        .add_parameter(ParamKind::Integer, None, Some("H / 1mm"))
        .unwrap();
    s.rename_parameter(n, "Count").unwrap();
    s.set_formula(&length_of(pad), "H * 3").unwrap();
    let journal = s.journal();
    let text = journal.text();
    assert!(text.contains("\"formula\""), "{text}");
    let mut t = Session::new();
    let result = t.replay(&journal);
    assert!(result.is_ok(), "{:?}", result.failure);
    assert_eq!(t.cx.doc.state.parameters, s.cx.doc.state.parameters);
    assert_eq!(t.cx.doc.state.features, s.cx.doc.state.features);
    assert_eq!(value(&t, &length_of(pad)), 21.0);
}

#[test]
fn a_sketch_dimension_follows_its_formula() {
    use crate::sketch::{ConstraintKind, Ref};
    let mut s = Session::new();
    pad_dialog(&mut s);
    s.ok();
    let sketch = id_of(&s, "Sketch.1");
    s.add_parameter(ParamKind::Length, Some("W"), Some("50"))
        .unwrap();
    s.activate(sketch);
    let elements: Vec<_> =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .elements
            .iter()
            .map(|e| e.id)
            .collect();
    s.click_point(Ref::start(elements[0]), false);
    assert!(s.run("constraint_dialog"));
    s.set_field("c_fix", FieldValue::Bool(true));
    s.ok();
    s.click_element(elements[0], false);
    assert!(s.run("constraint_dialog"));
    s.set_field("c_length", FieldValue::Bool(true));
    s.ok();
    let dim =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .last()
            .unwrap()
            .clone();
    assert!(matches!(dim.kind, ConstraintKind::Length { .. }));
    s.edit_constraint(dim.id);
    s.set_field_formula("f_value", "W + 10").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    let target = ParamRef::feature(sketch, crate::params::fields::dimension_path(dim.id));
    assert_eq!(value(&s, &target), 60.0);
    assert_eq!(
        s.cx.doc.param_label(&target),
        format!("Sketch.1\\Length.{}", dim.id.0)
    );
    assert!(s.run("exit_sketch"));
    let before = volume(&s);
    assert!((before - 60.0 * 20.0 * 20.0).abs() < 1e-6, "{before}");
    let w = s.resolve_param("W").unwrap();
    s.set_parameter(&w, "20").unwrap();
    assert_eq!(value(&s, &target), 30.0);
    assert!((volume(&s) - 30.0 * 20.0 * 20.0).abs() < 1e-6);
    // The dimension's path reads back by its shown name.
    assert_eq!(
        s.resolve_param(&format!("Sketch.1\\Length.{}", dim.id.0)),
        Some(target.clone())
    );
    // Deleting the dimension takes its formula.
    s.activate(sketch);
    s.click_constraint(dim.id, false);
    assert!(s.run("delete"));
    assert!(s.cx.doc.formula_of(&target).is_none());
    assert!(s.cx.doc.state.parameters.relations.is_empty());
}

#[test]
fn values_are_shown_and_typed_in_inches_and_radians() {
    use crate::units::{AngleUnit, LengthUnit};
    let mut s = Session::new();
    let mut o = s.options().clone();
    o.length_unit = LengthUnit::Inch;
    o.angle_unit = AngleUnit::Rad;
    s.set_options(o);
    s.add_parameter(ParamKind::Length, Some("L"), Some("2"))
        .unwrap();
    let l = s.resolve_param("L").unwrap();
    assert!((value(&s, &l) - 50.8).abs() < 1e-12, "typed in inches");
    assert_eq!(s.param_value_text(ParamKind::Length, 50.8), "2 in");
    s.add_parameter(ParamKind::Angle, Some("T"), Some("1"))
        .unwrap();
    let t = s.resolve_param("T").unwrap();
    assert_eq!(value(&s, &t), 1.0, "typed in radians");
    pad_dialog(&mut s);
    assert_eq!(
        s.value_text(&FieldValue::Length(25.4)).as_deref(),
        Some("1")
    );
    s.set_field_formula("f_length", "1.5").unwrap();
    assert_eq!(field(&s, "f_length"), FieldValue::Length(1.5 * 25.4));
    // In a formula a number without unit stays mm, whatever is displayed.
    s.set_field_formula("f_length", "L + 10").unwrap();
    assert_eq!(field(&s, "f_length"), FieldValue::Length(60.8));
}

#[test]
fn a_formula_broken_by_a_later_change_fails_its_feature_and_nothing_panics() {
    let (mut s, pad) = driven_pad();
    let h = s.resolve_param("H").unwrap();
    s.set_formula(&length_of(pad), "sqrt(H * 1mm) * 4").unwrap();
    s.set_parameter(&h, "-1").unwrap();
    assert_eq!(s.cx.build.error(pad), Some("err_formula"));
    assert!(s.failed_features().contains(&pad));
    let text = s.cx.build.error_text(crate::i18n::Lang::En, pad).unwrap();
    assert!(text.contains("sqrt"), "{text}");
    s.set_parameter(&h, "4").unwrap();
    assert_eq!(s.cx.build.error(pad), None);
    assert_eq!(value(&s, &length_of(pad)), 8.0);
}

#[test]
fn with_manual_update_a_parameter_change_waits_for_update() {
    let (mut s, pad) = driven_pad();
    let mut o = s.options().clone();
    o.manual_update = true;
    s.set_options(o);
    let before = volume(&s);
    let h = s.resolve_param("H").unwrap();
    s.set_parameter(&h, "20").unwrap();
    assert_eq!(
        value(&s, &length_of(pad)),
        40.0,
        "the value follows at once"
    );
    assert!(s.needs_update());
    assert!(s.to_update().contains(&pad));
    assert!((volume(&s) - before).abs() < 1e-9, "the solid waits");
    assert!(s.run("update"));
    assert!((volume(&s) - 40.0 * 20.0 * 40.0).abs() < 1e-6);
}

/// Review R12: a parameter change that leaves every feature as it was but
/// breaks the formula of one (its value is not written) is a change like
/// any other in manual mode: the feature is marked and the solid waits for
/// Update, instead of the update running at once.
#[test]
fn with_manual_update_a_formula_broken_by_a_parameter_waits_for_update() {
    let (mut s, pad) = driven_pad();
    let h = s.resolve_param("H").unwrap();
    s.set_formula(&length_of(pad), "sqrt(H * 1mm) * 4").unwrap();
    s.set_parameter(&h, "4").unwrap();
    assert_eq!(s.cx.build.error(pad), None);
    let mut o = s.options().clone();
    o.manual_update = true;
    s.set_options(o);
    let before = volume(&s);
    let features = s.cx.doc.state.features.clone();
    s.set_parameter(&h, "-1").unwrap();
    assert_eq!(s.cx.doc.state.features, features, "no feature changed");
    assert_eq!(s.cx.build.error(pad), None, "the update waits");
    assert!(s.needs_update());
    assert!(s.to_update().contains(&pad));
    assert!((volume(&s) - before).abs() < 1e-9, "the solid waits");
    assert!(s.run("update"));
    assert_eq!(s.cx.build.error(pad), Some("err_formula"));
    assert!(!s.needs_update());
}

#[test]
fn a_saved_part_with_formulas_opens_with_them() {
    let (s, pad) = driven_pad();
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(
        t.cx.doc.formula_of(&length_of(pad)).as_deref(),
        Some("H * 2")
    );
    assert!(!t.cx.doc.is_modified());
    let h = t.resolve_param("H").unwrap();
    t.set_parameter(&h, "1").unwrap();
    assert_eq!(value(&t, &length_of(pad)), 2.0);
}

fn list_texts(s: &Session) -> Vec<String> {
    s.list_rows("f_fx_list")
        .iter()
        .map(|r| s.list_row_text(r))
        .collect()
}

#[test]
fn the_formula_dialog_adds_edits_and_deletes_parameters() {
    let (mut s, pad) = driven_pad();
    let depth = s.cx.doc.undo_depth();
    assert!(s.run("formula"));
    assert_eq!(s.active_id(), Some("formula"));
    let texts = list_texts(&s);
    assert!(texts[0].starts_with("H"), "{texts:?}");
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("Pad.1\\FirstLimit\\Length") && t.contains("= H * 2")),
        "{texts:?}"
    );
    // Filters: by name, by kind.
    s.set_field_text("f_fx_filter", "firstlimit");
    assert_eq!(list_texts(&s).len(), 2, "{:?}", list_texts(&s));
    s.set_field_text("f_fx_filter", "");
    s.set_field(
        "f_fx_show",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    assert_eq!(list_texts(&s).len(), 1, "user parameters only");
    // A new Angle parameter, renamed, given a value and then a formula.
    s.set_field(
        "f_fx_new_kind",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    s.press("f_fx_new");
    assert_eq!(s.field_text("f_fx_name"), "Angle.1");
    s.set_field_text("f_fx_name", "Tilt");
    assert_eq!(s.field_text("f_fx_name"), "Tilt");
    s.set_field("f_fx_value", FieldValue::Angle(0.25));
    let tilt = s.resolve_param("Tilt").unwrap();
    assert_eq!(value(&s, &tilt), 0.25);
    s.set_field_text("f_fx_formula", "H * 3");
    assert!(
        s.field_text("f_fx_message").contains("length"),
        "refused: wrong kind"
    );
    s.set_field_text("f_fx_formula", "H / 1mm * 1deg");
    assert_eq!(s.field_text("f_fx_formula"), "H / 1mm * 1deg");
    assert!((value(&s, &tilt) - 10f64.to_radians()).abs() < 1e-12);
    assert!(matches!(field(&s, "f_fx_value"), FieldValue::Text));
    assert!(s.field_text("f_fx_value").contains("f(x)"));
    // Selecting the pad's length shows its formula; Remove formula.
    s.set_field_text("f_fx_filter", "FirstLimit\\Length");
    s.set_field(
        "f_fx_show",
        FieldValue::Choice {
            options: &[],
            selected: 0,
        },
    );
    s.set_field(
        "f_fx_list",
        FieldValue::List {
            rows: 1,
            selected: Some(0),
        },
    );
    assert_eq!(s.field_text("f_fx_formula"), "H * 2");
    assert!(matches!(field(&s, "f_fx_name"), FieldValue::Text));
    s.press("f_fx_remove");
    assert!(s.cx.doc.formula_of(&length_of(pad)).is_none());
    // Delete the new parameter.
    s.set_field_text("f_fx_filter", "Tilt");
    s.set_field(
        "f_fx_list",
        FieldValue::List {
            rows: 1,
            selected: Some(0),
        },
    );
    s.press("f_fx_delete");
    assert!(s.resolve_param("Tilt").is_none());
    s.ok();
    assert_eq!(s.active_id(), None);
    // Each change was one undo step: new, rename, value, formula, remove,
    // delete.
    assert_eq!(s.cx.doc.undo_depth() - depth, 6);
    // Double-click in the tree: the dialog opens on the parameter.
    let h = s.resolve_param("H").unwrap();
    assert!(s.edit_parameter(&h));
    assert_eq!(s.field_text("f_fx_name"), "H");
    // A formula typed into the Value row drives it at once; a number with
    // a unit is a value.
    assert!(s.field_takes_formula("f_fx_value"));
    s.add_parameter(ParamKind::Length, Some("W"), Some("3"))
        .unwrap();
    s.set_field_formula("f_fx_value", "W * 4").unwrap();
    assert_eq!(s.cx.doc.formula_of(&h).as_deref(), Some("W * 4"));
    assert_eq!(value(&s, &h), 12.0);
    assert!(
        s.set_field_formula("f_fx_value", "H + 1").is_err(),
        "a cycle"
    );
    s.set_field_formula("f_fx_value", "").unwrap();
    assert!(s.cx.doc.formula_of(&h).is_none());
    s.set_field_formula("f_fx_value", "1in").unwrap();
    assert_eq!(value(&s, &h), 25.4);
    s.cancel();
    // Rows of other dialogs: the f(x) button only where a number of a
    // feature can be driven.
    s.activate(pad);
    assert!(s.field_takes_formula("f_length"));
    s.cancel();
    assert!(s.run("options"));
    assert!(!s.field_takes_formula("o_field_decimals"));
}

/// A whole part: a pad driven by a
/// user parameter, a dimension of its sketch driven by another, an integer
/// given by a formula over a real.
fn whole_part() -> Session {
    use crate::sketch::Ref;
    let (mut s, pad) = driven_pad();
    let sketch = id_of(&s, "Sketch.1");
    s.add_parameter(ParamKind::Length, Some("Width"), Some("45"))
        .unwrap();
    s.add_parameter(ParamKind::Real, Some("k"), Some("1.5"))
        .unwrap();
    s.add_parameter(ParamKind::Integer, Some("N"), Some("k * 2"))
        .unwrap();
    s.activate(sketch);
    let first = s.cx.doc.sketch(sketch).unwrap().elements[0].id;
    s.click_point(Ref::start(first), false);
    assert!(s.run("constraint_dialog"));
    s.set_field("c_fix", FieldValue::Bool(true));
    s.ok();
    s.click_element(first, false);
    assert!(s.run("constraint_dialog"));
    s.set_field("c_length", FieldValue::Bool(true));
    s.ok();
    let dim =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .last()
            .unwrap()
            .id;
    s.edit_constraint(dim);
    s.set_field_formula("f_value", "Width").unwrap();
    s.ok();
    assert!(s.run("exit_sketch"));
    assert_eq!(value(&s, &length_of(pad)), 20.0);
    s
}

#[test]
fn a_saved_part_keeps_its_parameters_and_formulas() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let pad = id_of(&s, "Pad.1");
    assert_eq!(
        s.cx.doc.formula_of(&length_of(pad)).as_deref(),
        Some("H * 2")
    );
    assert!(
        (volume(&s) - 45.0 * 20.0 * 20.0).abs() < 1e-6,
        "{}",
        volume(&s)
    );
    let n = s.resolve_param("N").unwrap();
    assert_eq!(value(&s, &n), 3.0);
}

/// The z of the highlighted faces of the part's body, as the view draws them.
fn highlighted_heights(s: &Session) -> Vec<f64> {
    let shape = &s.cx.build.shapes[0];
    s.cx.highlighted_faces(shape)
        .into_iter()
        .map(|f| crate::body::face_center(&shape.solid, f).z)
        .collect()
}

/// Selects the end cap of the pad in the view.
fn select_cap(s: &mut Session, pad: FeatureId) {
    let shape = &s.cx.build.shapes[0];
    let cap = shape
        .faces
        .iter()
        .position(|f| f.feature == pad && f.role == crate::naming::Role::EndCap)
        .expect("an end cap");
    let feature = shape.feature;
    s.click_sub(feature, crate::naming::SubRef::Face(cap), false);
}

fn user_parameter(s: &Session, name: &str) -> ParamRef {
    s.param_rows()
        .iter()
        .find(|r| r.name == name)
        .unwrap()
        .target
        .clone()
}

#[test]
fn the_selected_face_follows_a_parameter_change_and_its_undo() {
    // The highlight must be on the face where it is now, not where it was.
    let (mut s, pad) = driven_pad();
    select_cap(&mut s, pad);
    let heights = highlighted_heights(&s);
    assert_eq!(heights.len(), 1, "one face highlighted");
    let before = heights[0];
    let generation = s.generation;
    let h = user_parameter(&s, "H");
    s.set_parameter_value(&h, 15.0).unwrap();
    assert!(s.generation > generation, "the view draws again");
    let after = highlighted_heights(&s);
    assert_eq!(after.len(), 1, "the selection is kept");
    assert!(
        (after[0] - before - 10.0).abs() < 1e-6,
        "{before} {after:?}"
    );
    assert!(s.run("undo"));
    let back = highlighted_heights(&s);
    assert!((back[0] - before).abs() < 1e-6, "{before} {back:?}");
}

#[test]
fn the_selected_face_follows_a_value_changed_in_the_formulas_dialog() {
    let (mut s, pad) = driven_pad();
    select_cap(&mut s, pad);
    let before = highlighted_heights(&s)[0];
    let h = user_parameter(&s, "H");
    assert!(s.edit_parameter(&h));
    let generation = s.generation;
    s.set_field("f_fx_value", FieldValue::Length(15.0));
    assert!(s.generation > generation, "the view draws again");
    let after = highlighted_heights(&s);
    assert_eq!(after.len(), 1, "the selection is kept");
    assert!(
        (after[0] - before - 10.0).abs() < 1e-6,
        "{before} {after:?}"
    );
}
