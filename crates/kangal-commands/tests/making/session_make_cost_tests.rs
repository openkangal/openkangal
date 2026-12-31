// SPDX-License-Identifier: AGPL-3.0-or-later
//! Part Cost and Cost over a Price or Count, driven like a user
//! (docs/design/cost.md).

use crate::command::FieldValue;
use crate::params::{ParamKind, ParamRef};
use crate::session::Session;
use crate::steps::*;

/// 96 x 46 x 6: its block is 100 x 50 x 10.
fn plate(s: &mut Session) {
    from_rectangle(s, [(0.0, 0.0), (96.0, 46.0)], "pad", 6.0, false);
}

fn typed(s: &mut Session, value: &str, column: &str, text: &str) {
    s.set_field_text(&format!("f_make_rests[{value}, {column}]"), text);
    assert_eq!(s.error, None, "{value}");
}

/// Runs Part Cost on a milled plate, with material at `price` a kilogram
/// (that of steel, for no material was applied) and an hour at 60.
fn costed(s: &mut Session, price: &str) {
    assert!(s.run("make_cost"));
    if !price.is_empty() {
        typed(s, "Price of steel", "Value", price);
    }
    typed(s, "Milling machine, an hour", "Value", "60");
    s.set_field("f_make_split", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
}

fn value(s: &Session, name: &str) -> f64 {
    let r = s.resolve_param(name).unwrap_or_else(|| panic!("{name}"));
    let known = s.cx.doc.known_value(&r);
    known.unwrap_or_else(|why| panic!("{}", why.text(s.lang))).0
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} for {b}");
}

/// The mass of a cubic millimetre of steel, kg: no material was applied.
fn density(s: &Session) -> f64 {
    let body = s.cx.doc.in_work_body().unwrap();
    assert!(!crate::material::density_of(&s.cx.doc, body).1);
    7850.0 * 1e-9
}

#[test]
fn the_cost_of_a_part_is_a_parameter_that_formulas_read() {
    let mut s = Session::new();
    plate(&mut s);
    costed(&mut s, "4");
    // 50 cm³ of the block, at 4 a kilogram.
    let material = 50_000.0 * density(&s) * 4.0;
    close(value(&s, "MaterialCost.1"), material);
    let parts = ["Material", "Work", "Setup", "Tool", "Finishing"];
    let sum = parts.map(|p| value(&s, &format!("{p}Cost.1"))).iter().sum();
    close(value(&s, "Cost.1"), sum);
    s.add_parameter(ParamKind::Real, Some("Twelve"), Some("`Cost.1` * 12"))
        .unwrap();
    close(value(&s, "Twelve"), 12.0 * sum);
    // The part gets higher: 14 for 10, and the formula follows.
    let height = s.resolve_param("Pad.1\\FirstLimit\\Length").unwrap();
    s.set_parameter(&height, "10").unwrap();
    close(value(&s, "MaterialCost.1"), material * 1.4);
    close(value(&s, "Twelve"), 12.0 * value(&s, "Cost.1"));
    // Nobody types a cost, and nothing of the shape follows from it.
    let cost = s.resolve_param("Cost.1").unwrap();
    assert!(s.set_parameter(&cost, "1").is_err());
    assert!(s.set_formula(&height, "`Cost.1` * 1mm").is_err());
    s.add_parameter(ParamKind::Length, Some("L"), Some("`Cost.1` * 1mm"))
        .unwrap();
    assert!(s.set_formula(&height, "L").is_err(), "nor by a way round");
    // One undo takes the height back, and the cost with it.
    s.remove_formula(&height);
    s.set_parameter(&height, "6").unwrap();
    close(value(&s, "MaterialCost.1"), material);
}

#[test]
fn a_price_nobody_gave_is_named_and_no_formula_takes_it_for_nothing() {
    let mut s = Session::new();
    plate(&mut s);
    costed(&mut s, "");
    let cost = s.resolve_param("Cost.1").unwrap();
    let why = s.cx.doc.known_value(&cost).unwrap_err().text(s.lang);
    assert!(why.contains("Price of steel"), "{why}");
    let made = s.add_parameter(ParamKind::Real, Some("Twice"), Some("`Cost.1` * 2"));
    assert!(made.is_err());
    // What rests on known prices alone is known.
    assert!(value(&s, "WorkCost.1") > 0.0);
    let row = s.param_rows().into_iter().find(|r| r.name == "Cost.1");
    assert!(!row.unwrap().known);
    // Opened again, it takes the price.
    assert!(s.run("make_cost"));
    assert!(s.field_text("f_make_price").contains("at least"));
    typed(&mut s, "Price of steel", "Value", "4");
    s.ok();
    assert!(value(&s, "Cost.1") > value(&s, "WorkCost.1"));
}

#[test]
fn a_parameter_gives_the_price_and_the_count() {
    let mut s = Session::new();
    plate(&mut s);
    let price = s
        .add_parameter(ParamKind::Real, Some("SteelPrice"), Some("4"))
        .unwrap();
    costed(&mut s, "4");
    let before = value(&s, "MaterialCost.1");
    assert!(s.run("make_cost"));
    let rows = s.sheet("f_make_rests").rows;
    let at = rows
        .iter()
        .position(|r| r.cells[0].text == "Price of steel");
    s.set_field(
        "f_make_rests",
        FieldValue::Table {
            rows: rows.len(),
            selected: at,
        },
    );
    s.set_field_text("f_make_link", "No such name");
    assert_eq!(s.error, Some("err_make_link"));
    s.set_field_text("f_make_link", "SteelPrice");
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.error, None);
    s.set_parameter(&ParamRef::User(price), "10").unwrap();
    close(value(&s, "MaterialCost.1"), 2.5 * before);
    // A price that follows from the cost itself is refused.
    assert!(s
        .set_formula(&ParamRef::User(price), "`Cost.1` / 2")
        .is_err());
}

#[test]
fn a_file_opens_with_the_cost_it_was_saved_with() {
    let mut s = Session::new();
    plate(&mut s);
    costed(&mut s, "4");
    let cost = value(&s, "Cost.1");
    let text = s.cx.doc.to_json();
    let doc = crate::doc::Document::from_json(&text).expect("a part");
    let kept = doc.state.parameters.clone();
    let mut other = Session::new();
    other.load_with_snapshot(doc, None);
    assert_eq!(value(&other, "Cost.1"), cost);
    assert_eq!(other.cx.doc.state.parameters, kept, "nothing is worked out");
    // Deleting it takes its parameters along.
    assert!(other.run("make_cost"));
    other.press("f_make_cost_delete");
    assert!(other.cx.doc.costs().is_empty());
    assert!(other.resolve_param("MaterialCost.1").is_none());
}

#[test]
fn a_bought_part_costs_its_price_and_one_cost_counts() {
    let mut s = Session::new();
    plate(&mut s);
    costed(&mut s, "4");
    assert!(s.run("make_cost"));
    s.press("f_make_cost_new");
    let (options, selected) = (&[][..], 9);
    s.set_field("f_make_cost_way", FieldValue::Choice { options, selected });
    typed(&mut s, "The part, bought", "Value", "12.5");
    s.ok();
    assert_eq!(s.error, None);
    close(value(&s, "Cost.2"), 12.5);
    let counted = s.cx.doc.part_cost().unwrap();
    assert_eq!(counted.sum.whole(), Some(12.5), "the last one counts");
}

#[test]
fn the_cheapest_way_changes_with_the_count() {
    let mut s = Session::new();
    plate(&mut s);
    assert!(s.run("make_shop"));
    let prices = [
        ("Price of steel", "4"),
        ("Milling machine, an hour", "60"),
        ("Milling machine that tilts, an hour", "61"),
    ];
    for (name, price) in prices {
        s.set_field_text(&format!("f_make_values[{name}, Value]"), price);
        assert_eq!(s.error, None, "{name}");
    }
    s.ok();
    assert!(s.run("make_cost_over"));
    let said = s.field_text("f_make_over_said");
    assert!(said.starts_with("At 1: "), "{said}");
    assert!(said.contains("Left out"), "moulds have no price: {said}");
    let first = |s: &Session| s.list_rows("f_make_over_table")[0].text.clone().unwrap();
    assert!(first(&s).starts_with("1\t"));
    assert!(s.chart("f_make_over_chart").series.len() >= 2);
    let row = row_of(&s, "f_make_along", "Price of steel").unwrap();
    choose(&mut s, "f_make_along", row);
    assert!(first(&s).starts_with("2\t"), "from half of 4");
    s.set_field("f_make_from", FieldValue::Number(3.0));
    assert!(first(&s).starts_with("3\t"));
}
