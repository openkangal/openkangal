// SPDX-License-Identifier: AGPL-3.0-or-later
//! The material window with the values of hot parts, fatigue, fluids and
//! friction (docs/design/materials.md, "The window").

use crate::command::{FieldValue, Sheet};
use crate::session::Session;

const SHEET: &str = "f_matw_sheet";

fn open_new(s: &mut Session) {
    assert!(s.run("materials"));
    s.press("f_matw_new");
    assert_eq!(s.error, None);
}

fn typed(s: &mut Session, key: &str, text: &str) {
    s.set_field_text(key, text);
    assert_eq!(s.error, None, "{key} = {text}");
}

fn choose(s: &mut Session, key: &str, option: &str) {
    let row = s.dialog_row(key).map(|f| f.value);
    let Some(FieldValue::Choice { options, .. }) = row else {
        panic!("no choice {key}");
    };
    let selected = options.iter().position(|o| *o == option);
    let selected = selected.unwrap_or_else(|| panic!("{option} is not offered"));
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn cell(sheet: &Sheet, place: &str) -> String {
    let (row, column) = sheet.place(place).unwrap_or_else(|| panic!("no {place}"));
    sheet.rows[row].cells[column].text.clone()
}

fn state(s: &Session, study: &str) -> String {
    cell(&s.sheet("f_matw_needs"), &format!("{study}, Material"))
}

/// Whether the row named `name` is folded away.
fn hidden(s: &Session, name: &str) -> bool {
    let sheet = s.sheet(SHEET);
    let (row, _) = sheet.place(&format!("{name}, Value")).expect("a row");
    sheet.rows[row].hidden
}

#[test]
fn the_further_groups_are_folded_until_they_are_wanted() {
    let mut s = Session::new();
    open_new(&mut s);
    assert!(hidden(&s, "Emissivity") && !hidden(&s, "Density"));
    let sheet = s.sheet(SHEET);
    let is = |r: &crate::command::SheetRow| r.cells[0].text == "Heat limits and radiation";
    let at = sheet.rows.iter().position(is).expect("a heading");
    assert_eq!(sheet.rows[at].open, Some(false));
    let rows = sheet.rows.len();
    let selected = Some(at);
    s.set_field(SHEET, FieldValue::Table { rows, selected });
    assert!(!hidden(&s, "Emissivity"));
    s.set_field(SHEET, FieldValue::Table { rows, selected });
    assert!(hidden(&s, "Emissivity"));
    // An agent types into a folded row by its name; one that holds a value
    // is open by itself.
    typed(
        &mut s,
        "f_matw_sheet[Fracture toughness, Value]",
        "50 MPa.m^0.5",
    );
    assert!(!hidden(&s, "Fracture toughness"));
    typed(&mut s, "f_matw_sheet[Melting temperature, Value]", "1400");
    typed(&mut s, "f_matw_sheet[Melting temperature, Unit]", "K");
    assert_eq!(
        cell(&s.sheet(SHEET), "Melting temperature, Value"),
        "1673.15"
    );
    typed(&mut s, "f_matw_sheet[Emissivity, Value]", "1.2");
    assert!(s.field_text("f_matw_remarks").contains("more than 1"));
}

#[test]
fn a_law_is_typed_part_by_part_and_makes_a_study_ready() {
    let mut s = Session::new();
    open_new(&mut s);
    typed(&mut s, "f_matw_sheet[Young's modulus, Value]", "206 GPa");
    assert_eq!(state(&s, "Fatigue by strain"), "Missing: Strain life");
    typed(
        &mut s,
        "f_matw_sheet[Fatigue strength coefficient, Value]",
        "900",
    );
    let remarks = s.field_text("f_matw_remarks");
    assert!(
        remarks.contains("Fatigue strength exponent is missing"),
        "{remarks}"
    );
    s.ok();
    assert_eq!(s.error, Some("err_matw_incomplete"));
    for (name, v) in [
        ("Fatigue strength exponent", "-0.087"),
        ("Fatigue ductility coefficient", "0.59"),
        ("Fatigue ductility exponent", "-0.58"),
    ] {
        typed(&mut s, &format!("f_matw_sheet[{name}, Value]"), v);
    }
    typed(
        &mut s,
        "f_matw_sheet[Fatigue ductility exponent, Quality]",
        "Estimated",
    );
    assert_eq!(state(&s, "Fatigue by strain"), "Ready");
    s.ok();
    assert_eq!((s.error, s.active_id()), (None, None));
}

#[test]
fn creep_tests_and_stress_ratios_get_curves_of_their_own() {
    let mut s = Session::new();
    open_new(&mut s);
    choose(&mut s, "f_matw_page", "matw_page_curves");
    choose(&mut s, "f_matw_subject", "matw_rupture");
    s.press("f_matw_point_add");
    typed(&mut s, "f_matw_curve_temperature", "800");
    // One test at a temperature is enough.
    s.press("f_matw_curve_add");
    typed(&mut s, "f_matw_points", "10\t200\n1000\t90");
    typed(&mut s, "f_matw_larson", "20");
    s.set_field("f_matw_temperature", FieldValue::Number(850.0));
    assert_eq!(state(&s, "Creep of hot parts"), "Ready");
    s.set_field("f_matw_temperature", FieldValue::Number(950.0));
    assert_eq!(state(&s, "Creep of hot parts"), "Missing: Creep rupture");
    assert!(s.chart("f_matw_chart").x.logarithmic);
    typed(
        &mut s,
        "f_matw_sheet[Creep rupture tests, Quality]",
        "Measured",
    );
    choose(&mut s, "f_matw_subject", "matw_sn");
    typed(&mut s, "f_matw_points", "1e4,420\n1e6,270");
    s.press("f_matw_ratio_add");
    assert_eq!(
        (s.error, s.field_text("f_matw_ratio").as_str()),
        (None, "0")
    );
    typed(&mut s, "f_matw_points", "1e4,300\n1e6,200");
    let names: Vec<String> = (s.chart("f_matw_chart").series.into_iter())
        .map(|l| l.name)
        .collect();
    assert_eq!(names, ["R = -1", "R = 0"]);
    s.ok();
    assert_eq!(s.error, None);
    let m = s.cx.library.find("New material").expect("kept").full_data();
    assert_eq!(m.sn_other_ratios.len(), 1);
    assert_eq!(m.creep_rupture.tests.expect("given").curves.len(), 2);
}

#[test]
fn a_fluid_is_ready_for_a_flow_and_partners_are_listed() {
    let mut s = Session::new();
    assert!(s.run("materials"));
    s.set_field_text("f_matw_search", "Kerosene, Jet A");
    let rows = s.list_rows("f_matw_tree");
    let is = |t: &Option<String>| t.as_deref() == Some("Kerosene, Jet A");
    let selected = rows.iter().position(|r| is(&r.text));
    let rows = rows.len();
    s.set_field("f_matw_tree", FieldValue::List { rows, selected });
    assert_eq!(state(&s, "Flow with heat"), "Ready");
    assert_eq!(state(&s, "Static"), "Missing: Elasticity");
    s.press("f_matw_duplicate");
    choose(&mut s, "f_matw_page", "matw_page_pairs");
    s.press("f_matw_pair_add");
    typed(&mut s, "f_matw_friction[#0, Against]", "Steel");
    typed(&mut s, "f_matw_friction[Steel, Sliding]", "0,12");
    typed(&mut s, "f_matw_friction[Steel, Source]", "Our tests");
    s.press("f_matw_process_add");
    typed(&mut s, "f_matw_processes[Milling, Suited]", "Not suited");
    typed(
        &mut s,
        "f_matw_processes[Milling, Smallest wall (mm)]",
        "0.5",
    );
    s.ok();
    assert_eq!(s.error, None);
    let m =
        s.cx.library
            .find("Kerosene, Jet A (2)")
            .expect("kept")
            .full_data();
    let pair = m.friction_against("steel").expect("a partner");
    let sliding = pair.sliding.as_ref().expect("given");
    assert_eq!(sliding.data, kangal_matdata::Data::Constant(0.12));
    assert_eq!(sliding.source, "Our tests");
    assert_eq!(m.processes.len(), 1);
}

#[test]
fn strengths_by_direction_are_typed_one_by_one() {
    let mut s = Session::new();
    open_new(&mut s);
    assert!(hidden(&s, "Tensile strength, y"));
    typed(&mut s, "f_matw_sheet[Tensile strength, y, Value]", "2,3");
    assert!(!hidden(&s, "Tensile strength, y"));
    typed(
        &mut s,
        "f_matw_sheet[Shear strength, xy, Value]",
        "0.0078 GPa",
    );
    assert_eq!(cell(&s.sheet(SHEET), "Shear strength, xy, Unit"), "GPa");
    s.ok();
    assert_eq!(s.error, None);
    let m = s.cx.library.find("New material").expect("kept").full_data();
    let own = m.strength_along_at(293.15).expect("given");
    assert_eq!((own.pull[1], own.pull[0]), (Some(2.3), None));
    assert!((own.shear[2].expect("typed") - 7.8).abs() < 1e-9);
}

/// Every number and curve of a special law is typed by its name.
#[test]
fn a_special_law_is_chosen_and_typed() {
    let mut s = Session::new();
    open_new(&mut s);
    choose(&mut s, "f_matw_page", "matw_page_law");
    assert!(s.dialog_row("f_matw_law_values").is_none());
    choose(&mut s, "f_matw_law", "matw_law_drifting");
    let missing = s.field_text("f_matw_remarks");
    assert!(missing.contains("First yield stress"), "{missing}");
    let place = |name: &str| format!("f_matw_law_values[{name}, Value]");
    typed(
        &mut s,
        &place("First yield stress"),
        "200 at 20; 150 at 300",
    );
    typed(&mut s, &place("Part 1, stiffness"), "60000");
    typed(&mut s, &place("Part 1, forgetting"), "600");
    typed(&mut s, &place("Quality"), "Measured");
    typed(&mut s, &place("Source"), "Our loops");
    s.set_field_text(&place("Width gained"), "much");
    assert_eq!(s.error, Some("err_matw_law_number"));
    s.set_field_text(&place("Width gained"), "");
    s.ok();
    assert_eq!(s.error, None);
    let m = s.cx.library.find("New material").expect("kept").full_data();
    let law = m.special_law_at(433.15).expect("a law");
    assert_eq!(law.law, kangal_matdata::LawKind::DriftingYield);
    assert!((law.number("first") - 175.0).abs() < 1e-9);
    assert_eq!(law.number("forgets1"), 600.0);
    assert_eq!(m.special_law.expect("kept").source, "Our loops");
}

/// How it breaks stands on the same page, with a table of its own.
#[test]
fn breaking_by_the_state_of_stress_is_typed_beside_the_law() {
    let mut s = Session::new();
    open_new(&mut s);
    choose(&mut s, "f_matw_page", "matw_page_law");
    assert!(s.dialog_row("f_matw_breaks_values").is_none());
    choose(&mut s, "f_matw_breaks", "matw_breaks_formula");
    let place = |name: &str| format!("f_matw_breaks_values[{name}, Value]");
    for (name, v) in [("D1", "0.015"), ("D2", "0.24"), ("D3", "-1.5")] {
        typed(&mut s, &place(name), v);
    }
    typed(&mut s, &place("Quality"), "Measured");
    typed(&mut s, &place("Source"), "Our notched bars");
    s.ok();
    assert_eq!(s.error, None);
    let m = s.cx.library.find("New material").expect("kept").full_data();
    assert!(m.special_law.is_none());
    let rule = m.breaking_by_state_at(293.15).expect("a rule");
    assert_eq!(rule.all(["d1", "d3", "energy"]), [0.015, -1.5, 0.0]);
}
