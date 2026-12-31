// SPDX-License-Identifier: AGPL-3.0-or-later
//! Scatter, robust designs and values found back in Parameter Study (docs/
//! design/parameter-study.md): a steel bar pushed at its top, whose deflection
//! goes evenly with the force, so that every answer has a formula.

use super::any_number_tests::standing;
use super::bars::choose_row;
use super::parameter_study_tests::{choose_named, judged_at_most, set_values, study};
use crate::analysis::{DesignResult, ScatterKind};
use crate::command::FieldValue;
use crate::workspace::Workspace;

fn choose(ws: &mut Workspace, key: &'static str, selected: usize) {
    let options = &[];
    ws.set_field(key, FieldValue::Choice { options, selected });
    assert_eq!(ws.error, None);
}

/// Forces from 60 to 140 N, computed; and the deflection for 1 N.
fn computed() -> (Workspace, f64) {
    let mut ws = standing();
    assert!(ws.run("ana_vary"));
    ws.set_field_text("f_ana_vary_find", "Force Y");
    choose_row(&mut ws, "f_ana_vary_offered", 0);
    set_values(&mut ws, "60; 80; 100; 120; 140");
    ws.press("f_ana_vary_compute");
    assert_eq!(ws.error, None);
    let rows = study(&ws).outcome.expect("a table").rows;
    let at = rows[2].worst(&DesignResult::Displacement).expect("solved");
    assert_eq!(rows[2].values, [100.0]);
    (ws, at / 100.0)
}

/// The first number of a text.
fn first_number(text: &str) -> f64 {
    let is_part = |c: char| c.is_ascii_digit() || c == '.';
    let from = text.find(|c: char| c.is_ascii_digit()).expect("a number");
    let own = &text[from..];
    let to = own.find(|c| !is_part(c)).unwrap_or(own.len());
    own[..to].trim_end_matches('.').parse().expect("a number")
}

/// A force of 100 N with a spread of 10 N is above 120 N in 2.275 % of all
/// parts; the largest force with so many failures is 100 N.
#[test]
fn parts_that_scatter_fail_as_the_formula_says() {
    let (mut ws, by) = computed();
    judged_at_most(&mut ws, "Displacement");
    ws.set_field("f_ana_vary_limit", FieldValue::Number(120.0 * by));
    choose(&mut ws, "f_ana_vary_better", 2);
    choose(&mut ws, "f_ana_scatter_kind", 2);
    ws.set_field("f_ana_scatter_wide", FieldValue::Number(10.0));
    assert_eq!(ws.error, None);
    let made = study(&ws);
    assert!(
        made.scatter.is_empty(),
        "nothing is kept before OK or Compute"
    );
    choose_row(&mut ws, "f_ana_vary_table", 2);
    ws.press("f_ana_scatter_read");
    assert_eq!(ws.error, None);
    let text = ws.field_text("f_ana_scatter_told");
    let share = first_number(text.split(": ").nth(1).expect("the share"));
    assert!((share - 2.275).abs() < 0.4, "{text}");
    assert!(text.contains("likeliest"), "{text}");
    assert_eq!(ws.chart("f_ana_scatter_chart").series.len(), 2);

    ws.set_field("f_ana_robust_spreads", FieldValue::Number(0.0));
    ws.set_field("f_ana_robust_failing", FieldValue::Number(2.275));
    ws.press("f_ana_robust_find");
    assert_eq!(ws.error, None);
    let text = ws.field_text("f_ana_robust_told");
    assert!(text.contains("stays good"), "{text}");
    ws.press("f_ana_robust_compute");
    assert_eq!(ws.error, None);
    let made = study(&ws);
    assert_eq!(made.scatter[0].kind, ScatterKind::Normal);
    let rows = &made.outcome.as_ref().unwrap().rows;
    assert_eq!(rows.len(), 6);
    let old = [60.0, 80.0, 100.0, 120.0, 140.0];
    let new = rows.iter().find(|r| !old.contains(&r.values[0])).unwrap();
    // Of 400 parts the share is known within a quarter of a spread.
    assert!((new.values[0] - 100.0).abs() < 5.0, "{:?}", new.values);
}

/// The deflection a force of 110 N makes gives that force back.
#[test]
fn a_measured_deflection_gives_its_force_back() {
    let (mut ws, by) = computed();
    let text = format!("Displacement (mm),weight\n{},1\n", 110.0 * by);
    ws.set_field_text("f_ana_measured_file", &text);
    assert_eq!(ws.error, None, "{}", ws.field_text("f_ana_measured_told"));
    ws.press("f_ana_measured_find");
    assert_eq!(ws.error, None);
    let text = ws.field_text("f_ana_measured_found");
    let found = first_number(text.split("= ").nth(1).expect("a value"));
    assert!((found - 110.0).abs() < 0.2, "{text}");
    ws.press("f_ana_measured_compute");
    assert_eq!(ws.error, None);
    let rows = study(&ws).outcome.unwrap().rows;
    let at = |v: f64| rows.iter().any(|r| (r.values[0] - v).abs() < 0.2);
    assert!(rows.len() == 6 && at(110.0));
    // A table without a result says so.
    ws.set_field_text("f_ana_measured_file", "Colour\nred\n");
    assert_eq!(ws.error, Some("err_ana_vary_sheet"));
    assert!(!ws.field_text("f_ana_measured_told").is_empty());
}

/// The inputs are put anywhere, and a point of the cloud is its design.
#[test]
fn the_answer_is_read_between_the_designs() {
    let (mut ws, by) = computed();
    choose_named(&mut ws, "f_ana_vary_results", "Displacement");
    ws.press("f_ana_matters_read");
    choose(&mut ws, "f_ana_matters_show", 3);
    ws.set_field("f_ana_answer_at", FieldValue::Number(90.0));
    assert_eq!(ws.error, None);
    let text = ws.field_text("f_ana_answer_told");
    let told = first_number(&text);
    assert!((told / (90.0 * by) - 1.0).abs() < 0.01, "{text}");
    // The curve, and the band about it.
    assert_eq!(ws.chart("f_ana_matters_chart").series.len(), 3);
    choose(&mut ws, "f_ana_matters_show", 4);
    let dots = ws.chart_dots("f_ana_matters_chart");
    assert_eq!(dots.len(), 5);
    ws.set_field_text("f_ana_matters_chart[#3]", "");
    assert_eq!(ws.error, None);
    choose(&mut ws, "f_ana_matters_show", 5);
    let rows = ws.list_rows("f_ana_matters_table");
    let first = rows[0].text.clone().unwrap();
    assert!(first.ends_with("1.00\t1.00"), "{first}");
}
