// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rules of a Fatigue study in the window (docs/design/study-kinds.md,
//! "Fatigue"): a pulled bar of a material that is typed, each rule against
//! its formula, and what the result says of them.

use crate::analysis::{BelowCurve, CountedStress, FatigueValues, MeanRule, Repeats, Reserve};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::bars::{analysis_of, choose_row, clamp, press, Made};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::fatigue_tests::{choice, compute, edit, material, open_sn_curve, values};
use crate::heat_tests;
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;

const YIELDS: f64 = 355.0;
const TENSILE: f64 = 510.0;
/// The curve of the reversed bar: 500 MPa at 1e3 and 100 MPa at 1e8 cycles.
const CURVE: [[f64; 2]; 2] = [[1e3, 500.0], [1e8, 100.0]];

/// A bar of a typed material with that curve, pulled, with its static case
/// solved; brittle as a cast iron, or a steel. The largest von Mises stress.
fn bar(brittle: bool) -> (Workspace, f64) {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.run("materials"));
    ws.press("f_matw_new");
    let own = match brittle {
        true => ("Compressive strength", 1800.0),
        false => ("Yield strength", YIELDS),
    };
    for (name, value) in [
        ("Density", 7850.0),
        ("Young's modulus", 210_000.0),
        ("Tensile strength", TENSILE),
        own,
    ] {
        let key = format!("f_matw_sheet[{name}, Value]");
        ws.set_field_text(&key, &value.to_string());
        assert_eq!(ws.error, None, "{key}");
    }
    open_sn_curve(&mut ws);
    ws.set_field_text("f_matw_points", "1e3,500\n1e8,100");
    assert_eq!(ws.error, None);
    ws.press("f_matw_apply_study");
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    press(&mut ws, -40_000.0);
    let largest = solve(&mut ws).max_von_mises;
    assert!(begin_study(&mut ws, "ana_case_fatigue"));
    (ws, largest)
}

/// OK of the open dialog, and Compute.
fn done(ws: &mut Workspace) -> FatigueValues {
    ws.ok();
    accepted(ws);
    compute(ws);
    values(ws)
}

fn says(ws: &Workspace, part: &str) -> bool {
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    let notes = &study.solution.as_ref().unwrap().notes;
    notes.iter().any(|n| n.contains(part))
}

fn has(ws: &Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

fn near(got: f64, want: f64) {
    assert!((got / want - 1.0).abs() < 1e-3, "{got} for {want}");
}

/// The slope of the curve, `N = 1e3 (500 / S)^k`.
fn slope() -> f64 {
    let [[first, top], [last, low]] = CURVE;
    (last / first).ln() / (top / low).ln()
}

/// A load from nothing and back has the mean of its amplitude `a`. The
/// reversed amplitude that does the same is, one rule after the other,
/// `a`, `a / (1 - a / Rm)`, `a / (1 - a / Re)`, `a / (1 - (a / Rm)^2)`,
/// `sqrt(2) a`, and `(1 + M) a`.
#[test]
fn each_rule_of_the_mean_stress_lives_as_its_formula_says() {
    let (mut ws, largest) = bar(false);
    let a = largest / 2.0;
    let of = |reversed: f64| CURVE[0][0] * (CURVE[0][1] / reversed).powf(slope());
    let line = |used: f64| a / (1.0 - used);
    let rules = [
        (MeanRule::Ignored, a),
        (MeanRule::Goodman, line(a / TENSILE)),
        (MeanRule::Soderberg, line(a / YIELDS)),
        (MeanRule::Gerber, line((a / TENSILE).powi(2))),
        (MeanRule::LargestStress, 2f64.sqrt() * a),
        (MeanRule::Walker(0.5), 2f64.sqrt() * a),
        (MeanRule::Sensitivity(0.3), 1.3 * a),
    ];
    for (rule, reversed) in rules {
        choice(&mut ws, "f_ana_mean_rule", MeanRule::KEYS, rule.index());
        assert_eq!(has(&ws, "f_ana_mean_number"), rule.number().is_some());
        near(done(&mut ws).life.unwrap(), of(reversed));
        edit(&mut ws);
    }
    // One of its own, after the last one.
    ws.set_field("f_ana_mean_number", FieldValue::Number(0.1));
    near(done(&mut ws).life.unwrap(), of(1.1 * a));
}

/// With the wanted life the curve stands `S`: the loads as a whole can grow
/// to `1 / (a / S + a / Rm)`, the amplitude alone by `S (1 - a / Rm) / a`.
#[test]
fn the_safety_is_on_the_loads_or_on_the_amplitude() {
    let (mut ws, largest) = bar(false);
    let a = largest / 2.0;
    let stands = CURVE[0][1] * (CURVE[0][0] / 1e6).powf(1.0 / slope());
    near(done(&mut ws).safety, 1.0 / (a / stands + a / TENSILE));
    edit(&mut ws);
    choice(&mut ws, "f_ana_reserve", Reserve::KEYS, 1);
    let v = done(&mut ws);
    near(v.safety, stands * (1.0 - a / TENSILE) / a);
    // The life over the loads falls and passes that of the loads as they are.
    let over = &v.over_load;
    assert!(over.len() > 10 && over.windows(2).all(|w| w[0][1] > w[1][1]));
    let life = v.life.unwrap();
    // A point may lie on the loads as they are, but for the rounding of its
    // factor: its neighbours are compared.
    let less = over.iter().rfind(|p| p[0] < 1.0 - 1e-6).unwrap();
    let more = over.iter().find(|p| p[0] > 1.0 + 1e-6).unwrap();
    assert!(more[1] < life && life < less[1]);
}

/// The factor of one's own acts in full at the end of the curve: the slope
/// goes through 80 MPa there.
#[test]
fn a_factor_of_ones_own_lowers_the_end_of_the_curve() {
    let (mut ws, largest) = bar(false);
    choice(&mut ws, "f_ana_mean_rule", MeanRule::KEYS, 1);
    ws.set_field("f_ana_own_factor", FieldValue::Number(0.8));
    let steeper = 1e5f64.ln() / (500.0f64 / 80.0).ln();
    let by_hand = 1e3 * (500.0 / (largest / 2.0)).powf(steeper);
    near(done(&mut ws).life.unwrap(), by_hand);
}

/// Without a yield strength and far stronger when pressed: the pull counts,
/// and the result says why. Von Mises can still be asked for.
#[test]
fn a_brittle_bar_goes_by_the_largest_pull() {
    let (mut ws, largest) = bar(true);
    done(&mut ws);
    assert!(says(&ws, "largest principal stress, because it is brittle"));
    edit(&mut ws);
    choice(&mut ws, "f_ana_counts", CountedStress::KEYS, 1);
    choice(&mut ws, "f_ana_mean_rule", MeanRule::KEYS, 1);
    let by_hand = 1e3 * (500.0 / (largest / 2.0)).powf(slope());
    near(done(&mut ws).life.unwrap(), by_hand);
    assert!(says(&ws, "von Mises") && !says(&ws, "because it is brittle"));
    // A direction square to the pull bears next to nothing of it.
    edit(&mut ws);
    choice(&mut ws, "f_ana_counts", CountedStress::KEYS, 3);
    let along = done(&mut ws).safety;
    edit(&mut ws);
    ws.set_field("f_ana_counts_z", FieldValue::Number(1.0));
    ws.set_field("f_ana_counts_x", FieldValue::Number(0.0));
    assert!(done(&mut ws).safety > 1.5 * along);
}

/// Cycles far below the curve: on its slope, on the flatter one, or free.
#[test]
fn what_holds_below_the_curve_can_be_chosen() {
    let (mut ws, largest) = bar(false);
    choice(&mut ws, "f_ana_mean_rule", MeanRule::KEYS, 1);
    // Amplitudes of 0.3 times the half range, well below 100 MPa.
    choice(&mut ws, "f_ana_load_comes", Repeats::KEYS, 3);
    ws.set_field("f_ana_load_ratio", FieldValue::Number(0.0));
    ws.set_field_text("f_ana_table_levels", "0.3 1");
    let part = CURVE[1][1] / (0.3 * largest / 2.0);
    let last = CURVE[1][0];
    near(done(&mut ws).life.unwrap(), last * part.powf(slope()));
    assert!(says(&ws, "does not say what holds"));
    edit(&mut ws);
    choice(&mut ws, "f_ana_below_curve", BelowCurve::KEYS, 3);
    let flatter = done(&mut ws).life;
    // Longer than the file calls a life when the stress is very small.
    let by_hand = last * part.powf(2.0 * slope() - 1.0);
    match by_hand < 1e12 {
        true => near(flatter.unwrap(), by_hand),
        false => assert_eq!(flatter, None),
    }
    edit(&mut ws);
    choice(&mut ws, "f_ana_below_curve", BelowCurve::KEYS, 1);
    let v = done(&mut ws);
    assert_eq!(v.life, None);
    assert!(says(&ws, "which its curve does not say"));
}

/// Four small cycles and a large one: each with its share of the damage, in
/// Results as a table beside the life over the loads.
#[test]
fn the_cycles_of_a_spectrum_are_shown_with_what_they_do() {
    let (mut ws, largest) = bar(false);
    choice(&mut ws, "f_ana_mean_rule", MeanRule::KEYS, 1);
    choice(&mut ws, "f_ana_load_comes", Repeats::KEYS, 3);
    ws.set_field("f_ana_load_ratio", FieldValue::Number(0.0));
    ws.set_field_text("f_ana_table_levels", "0.9 4; 1 1");
    let v = done(&mut ws);
    assert_eq!(v.cycles.len(), 2);
    near(v.cycles[0].range, largest);
    near(v.cycles[1].mean, 0.45 * largest);
    assert_eq!((v.cycles[0].count, v.cycles[1].count), (1.0, 4.0));
    let small = 4.0 * 0.9f64.powf(slope());
    near(v.cycles[1].share.unwrap(), small / (small + 1.0));
    // Nothing turns a single case.
    assert_eq!(v.turns, None);
    assert!(ws.run("ana_results"));
    if has(&ws, "f_ana_cases") {
        crate::studies_tests::choose(&mut ws, "f_ana_cases", "Fatigue.1");
    }
    assert_eq!(ws.list_rows("f_ana_counted_cycles").len(), 2);
    assert!(has(&ws, "f_ana_life_over_load"));
    ws.cancel();
}

/// The bar is as warm as its ends; its curve has no temperature, which is
/// said, for the values may be less there.
#[test]
fn the_temperatures_of_a_study_of_heat_go_in() {
    let mut ws = analysis_of(Made::OneBody);
    material(&mut ws, "Steel S355");
    clamp(&mut ws);
    press(&mut ws, -40_000.0);
    solve(&mut ws);
    let strength = ws.current_study().unwrap();
    heat_tests::case(&mut ws, "ana_case_heat", &[]);
    for end in 0..2 {
        let hot = [("f_ana_degrees", 300.0 + ZERO_CELSIUS)];
        heat_tests::put(&mut ws, "ana_fixed_temperature", end, &hot);
    }
    heat_tests::compute(&mut ws);
    ws.click_empty();
    ws.click(crate::analysis::item(strength), false);
    assert!(begin_study(&mut ws, "ana_case_fatigue"));
    choose_row(&mut ws, "f_ana_feed_warmth", 1);
    let v = done(&mut ws);
    near(v.temperature.unwrap(), 300.0);
    assert!(says(&ws, "without a temperature and used at 300"));
}
