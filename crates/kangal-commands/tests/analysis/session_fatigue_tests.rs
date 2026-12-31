// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fatigue study in the window (docs/design/study-kinds.md, "Fatigue"): a
//! pulled bar of S355 against its S-N curve worked out by hand, and a steel
//! without one.

use crate::analysis::{FatigueValues, Finish, Repeats};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, press, Made};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::{accepted, solve};
use crate::studies_tests::choose;
use crate::workspace::Workspace;

const STEEL: &str = "Steel S355";

/// The study gets a material of its own.
pub(super) fn material(ws: &mut Workspace, name: &str) {
    assert!(ws.run("materials"));
    ws.set_field_text("f_matw_search", name);
    let rows = ws.list_rows("f_matw_tree");
    let at = rows.iter().position(|r| r.text.as_deref() == Some(name));
    let (rows, selected) = (rows.len(), Some(at.expect("it is found")));
    ws.set_field("f_matw_tree", FieldValue::List { rows, selected });
    ws.press("f_matw_apply_study");
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(ws);
}

pub(super) fn compute(ws: &mut Workspace) {
    assert!(ws.run("ana_compute"));
    ws.ok();
    if ws.active_id().is_some() {
        ws.cancel();
    }
}

pub(super) fn values(ws: &Workspace) -> FatigueValues {
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    solution.as_fatigue().unwrap().clone()
}

/// The slope of the curve is 3 with a range of 160 MPa at two million: a
/// range `s` is stood `2e6 (160 / s)^3` times. Loads that also go to the
/// opposite have twice the range.
#[test]
fn a_pulled_bar_lives_as_its_curve_says() {
    let mut ws = analysis_of(Made::OneBody);
    material(&mut ws, STEEL);
    clamp(&mut ws);
    // 200 MPa away from the clamp.
    press(&mut ws, -40_000.0);
    let largest = solve(&mut ws).max_von_mises;
    assert!((200.0..355.0).contains(&largest), "{largest}");
    assert!(ws.run("ana_study_from"));
    choose(&mut ws, "f_ana_study_from", "Fatigue");
    ws.ok();
    assert_eq!(ws.active_id(), Some("ana_case_fatigue"));
    ws.set_field("f_ana_wanted_life", FieldValue::Number(1e5));
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let by_hand = |range: f64| 2e6 * (160.0 / range).powi(3);
    let v = values(&ws);
    let life = v.life.unwrap();
    assert!((life / by_hand(largest) - 1.0).abs() < 1e-3, "{life}");
    // The range stood for the wanted repeats.
    let safety = 160.0 * 20f64.cbrt() / largest;
    assert!(
        (v.safety / safety - 1.0).abs() < 1e-3,
        "{} for {safety}",
        v.safety
    );
    assert!((v.damage - 1e5 / life).abs() < 1e-6);
    // The error of the mesh makes a range of lives.
    let [shortest, longest] = [v.shortest, v.longest].map(Option::unwrap);
    assert!(shortest < life && life < longest);
    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Fatigue.1");
    }
    assert!(!ws.field_text("ana_fatigue_safety").is_empty());
    assert!(ws.preview.is_some());
    ws.cancel();
    // Reversed.
    let case = ws.current_study().unwrap();
    ws.click_empty();
    ws.click(crate::analysis::item(case), false);
    assert!(ws.run("ana_edit"));
    let options = Repeats::KEYS;
    ws.set_field(
        "f_ana_load_comes",
        FieldValue::Choice {
            options,
            selected: 1,
        },
    );
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let reversed = values(&ws).life.unwrap();
    assert!(
        (reversed / by_hand(2.0 * largest) - 1.0).abs() < 1e-3,
        "{reversed}"
    );
}

pub(super) fn choice(
    ws: &mut Workspace,
    key: &'static str,
    options: &'static [&'static str],
    selected: usize,
) {
    ws.set_field(key, FieldValue::Choice { options, selected });
}

/// Shows the points of the S-N curve in the open material window, which
/// begins with those of Young's modulus over temperature.
pub(super) fn open_sn_curve(ws: &mut Workspace) {
    for (key, wanted) in [
        ("f_matw_page", "matw_page_curves"),
        ("f_matw_subject", "matw_sn"),
    ] {
        let options = match ws.dialog_row(key).map(|f| f.value) {
            Some(FieldValue::Choice { options, .. }) => options,
            _ => panic!("{key} is no choice"),
        };
        let at = options.iter().position(|o| *o == wanted);
        choice(ws, key, options, at.expect(wanted));
        assert_eq!(ws.error, None, "{key}");
    }
}

/// Opens the current case.
pub(super) fn edit(ws: &mut Workspace) {
    let case = ws.current_study().unwrap();
    ws.click_empty();
    ws.click(crate::analysis::item(case), false);
    assert!(ws.run("ana_edit"));
}

/// Cycles of two sizes, a history that says the same, a rough surface, and a
/// second case that is the first one turned round.
#[test]
fn a_bar_under_a_load_spectrum_sums_its_damage() {
    let mut ws = analysis_of(Made::OneBody);
    material(&mut ws, STEEL);
    clamp(&mut ws);
    press(&mut ws, -40_000.0);
    let largest = solve(&mut ws).max_von_mises;
    assert!(begin_study(&mut ws, "ana_case_fatigue"));
    choice(&mut ws, "f_ana_load_comes", Repeats::KEYS, 3);
    ws.set_field("f_ana_load_ratio", FieldValue::Number(0.0));
    // The sizes in any order.
    ws.set_field_text("f_ana_table_levels", "0.9 4; 1 1");
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let by_hand = |range: f64| 2e6 * (160.0 / range).powi(3);
    let damage = 1.0 / by_hand(largest) + 4.0 / by_hand(0.9 * largest);
    let spectrum = values(&ws).life.unwrap();
    assert!((spectrum * damage - 1.0).abs() < 1e-3, "{spectrum}");
    // The same as a history.
    edit(&mut ws);
    choice(&mut ws, "f_ana_load_comes", Repeats::KEYS, 4);
    ws.set_field_text(
        "f_ana_table_history",
        "0 0; 1 0.9; 2 0; 3 0.9; 4 0; 5 1; 6 0; 7 0.9; 8 0; 9 0.9; 10 0",
    );
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let history = values(&ws).life.unwrap();
    assert!((history / spectrum - 1.0).abs() < 1e-3, "{history}");
    // A surface as rolled lowers it.
    edit(&mut ws);
    choice(&mut ws, "f_ana_finish", Finish::KEYS, 3);
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let rolled = values(&ws).life.unwrap();
    assert!(rolled < 0.9 * history, "{rolled} for {history}");
    // To a second case, without one: the reason is said.
    edit(&mut ws);
    choice(&mut ws, "f_ana_load_comes", Repeats::KEYS, 5);
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let Some(Status::Failed(why)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(why.contains("second case"), "{why}");
}

/// Plain steel has no curve: the case fails and names what is missing.
#[test]
fn a_material_without_a_curve_is_named() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, -10_000.0);
    assert!(begin_study(&mut ws, "ana_case_fatigue"));
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let Some(Status::Failed(why)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(why.contains("Steel") && why.contains("S-N"), "{why}");
}

/// A material with S-N curves at two stress ratios: a load from nothing and
/// back is read on the one tested that way, and the result says so.
#[test]
fn curves_at_two_stress_ratios_take_the_place_of_goodman() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.run("materials"));
    ws.press("f_matw_new");
    let mut typed = |key: &str, text: &str| {
        ws.set_field_text(key, text);
        assert_eq!(ws.error, None, "{key} = {text}");
    };
    for (name, value) in [
        ("Density", "7850"),
        ("Young's modulus", "210000"),
        ("Yield strength", "355"),
        ("Tensile strength", "510"),
    ] {
        typed(&format!("f_matw_sheet[{name}, Value]"), value);
    }
    open_sn_curve(&mut ws);
    ws.set_field_text("f_matw_points", "1e3,500\n1e8,100");
    ws.press("f_matw_ratio_add");
    ws.set_field_text("f_matw_points", "1e3,400\n1e8,50");
    assert_eq!(ws.error, None);
    ws.press("f_matw_apply_study");
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    press(&mut ws, -40_000.0);
    let amplitude = solve(&mut ws).max_von_mises / 2.0;
    assert!(begin_study(&mut ws, "ana_case_fatigue"));
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let life = values(&ws).life.unwrap();
    // The line through (1e3, 400) and (1e8, 50) on logarithmic scales.
    let by_hand = 1e3 * (400.0 / amplitude).powf(5.0 / 8f64.log10());
    assert!((life / by_hand - 1.0).abs() < 1e-3, "{life} for {by_hand}");
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    let notes = &study.solution.as_ref().unwrap().notes;
    let says = |n: &String| n.contains("S-N curves at 2 stress ratios");
    assert!(notes.iter().any(says), "{notes:?}");
}
