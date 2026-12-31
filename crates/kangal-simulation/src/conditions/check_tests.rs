// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the checks of one condition.

use super::test_model::{body, edge, face, Model};
use super::*;
use crate::selection::{EntityKind, EntityRef, OnLoss, SelectionId, SelectionSet};

fn on(kind: &str, supports: &[EntityRef]) -> Condition {
    let mut c = Condition::new(ConditionId(7), "Test.1", kind);
    c.supports = supports.iter().cloned().map(Support::Entity).collect();
    c
}

fn with(mut c: Condition, key: &str, value: f64, unit: &str) -> Condition {
    c.values.insert(key.into(), Value::constant(value, unit));
    c
}

fn along(mut c: Condition, v: [f64; 3]) -> Condition {
    c.direction = Some(Direction::Components(v));
    c
}

fn codes_in(c: &Condition, selections: &SelectionSet, model: &Model) -> Vec<&'static str> {
    check_condition(c, selections, model)
        .iter()
        .map(|f| f.reason.code())
        .collect()
}

fn codes(c: &Condition) -> Vec<&'static str> {
    codes_in(c, &SelectionSet::default(), &Model::bracket())
}

const X: [f64; 3] = [1.0, 0.0, 0.0];

#[test]
fn a_complete_condition_has_no_findings() {
    assert!(codes(&on("clamp", &[face("hole1"), edge("rim1")])).is_empty());
    assert!(codes(&with(
        on("pressure", &[face("top")]),
        "pressure",
        5.0,
        "MPa"
    ))
    .is_empty());
    assert!(codes(&along(on("gravity", &[]), [0.0, 0.0, -1.0])).is_empty());
    assert!(codes(&along(
        with(on("force", &[face("top")]), "force", -2.0, "kN"),
        X
    ))
    .is_empty());
    let air = with(
        on("convection", &[face("top")]),
        "coefficient",
        25.0,
        "W/(m²·K)",
    );
    assert!(codes(&with(air, "ambient", -20.0, "°C")).is_empty());
}

#[test]
fn an_empty_condition_says_what_is_missing() {
    assert_eq!(
        codes(&on("force", &[])),
        ["missing_support", "missing_value", "missing_direction"]
    );
    assert_eq!(codes(&on("wind", &[])), ["unknown_kind"]);
}

#[test]
fn values_are_checked() {
    let pressure =
        |v, unit: &str| codes(&with(on("pressure", &[face("top")]), "pressure", v, unit));
    assert_eq!(pressure(0.0, "MPa"), ["zero_value"]);
    assert_eq!(pressure(1.0, "N"), ["unit"]);
    assert_eq!(pressure(1.0, ""), ["unit"]);
    assert_eq!(pressure(f64::INFINITY, "MPa"), ["not_a_number"]);
    assert!(pressure(-1.0, "MPa").is_empty(), "suction is a pressure");
    let mass = with(on("distributed_mass", &[face("top")]), "mass", -1.0, "kg");
    assert_eq!(codes(&mass), ["negative_value"]);
    let cold = with(
        on("fixed_temperature", &[face("top")]),
        "temperature",
        -300.0,
        "°C",
    );
    assert_eq!(codes(&cold), ["below_absolute_zero"]);
    let fluid = with(
        with(
            on("hydrostatic_pressure", &[face("wall")]),
            "density",
            0.0,
            "kg/m³",
        ),
        "level",
        0.0,
        "mm",
    );
    assert_eq!(codes(&along(fluid, [0.0, 0.0, -1.0])), ["zero_refused"]);
    let unknown = with(
        with(on("pressure", &[face("top")]), "pressure", 1.0, "MPa"),
        "speed",
        1.0,
        "rpm",
    );
    assert_eq!(codes(&unknown), ["unknown_value"]);
}

#[test]
fn a_rotation_is_useless_only_when_all_its_values_are_zero() {
    let still = along(with(on("rotation", &[]), "speed", 0.0, "rpm"), X);
    assert_eq!(codes(&still), ["zero_value"]);
    assert!(codes(&with(still, "angular_acceleration", 3.0, "rad/s²")).is_empty());
}

#[test]
fn only_the_chosen_value_of_a_bolt_counts() {
    let mut bolt = on("bolt_pretension", &[face("pin_side")]);
    assert_eq!(codes(&bolt), ["missing_value"]);
    bolt.choices.insert("given".into(), "shortening".into());
    bolt = with(bolt, "shortening", 0.05, "mm");
    assert!(codes(&bolt).is_empty());
    bolt.choices.insert("given".into(), "torque".into());
    assert_eq!(codes(&bolt), ["unknown_choice"]);
}

#[test]
fn tables_and_formulas_are_checked() {
    let of = |over, over_unit: &str, rows: &[[f64; 2]]| {
        let mut c = on("force", &[face("top")]);
        let (over_unit, unit, rows) = (over_unit.to_string(), "N".to_string(), rows.to_vec());
        let table = Table {
            over,
            over_unit,
            unit,
            rows,
            interpolation: Default::default(),
            outside: Default::default(),
        };
        c.values.insert("force".into(), Value::Table(table));
        codes(&along(c, X))
    };
    assert!(of(Variable::Time, "s", &[[0.0, 0.0], [1.0, 5.0]]).is_empty());
    assert_eq!(
        of(Variable::Time, "s", &[[0.0, 0.0], [1.0, 0.0]]),
        ["zero_value"]
    );
    assert_eq!(of(Variable::Time, "mm", &[[0.0, 1.0]]), ["unit"]);
    assert_eq!(of(Variable::Time, "s", &[]), ["table"]);
    assert_eq!(of(Variable::X, "mm", &[[0.0, 1.0]]), ["wrong_variable"]);
    let mut c = on("pressure", &[face("top")]);
    c.values.insert("pressure".into(), Value::formula("p_max"));
    assert_eq!(codes(&c), ["formula"]);
}

#[test]
fn supports_are_checked() {
    assert_eq!(
        codes(&with(
            on("pressure", &[edge("rim1")]),
            "pressure",
            1.0,
            "MPa"
        )),
        ["wrong_support"]
    );
    assert_eq!(
        codes(&on("cylinder_pivot", &[face("bore"), face("top")])),
        ["wrong_shape"]
    );
    assert_eq!(
        codes(&along(on("gravity", &[body("bracket"), face("top")]), X)),
        ["wrong_support"]
    );
    let mut model = Model::bracket();
    model.delete("hole1");
    let found = check_condition(
        &on("clamp", &[face("hole1"), face("hole2")]),
        &SelectionSet::default(),
        &model,
    );
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].reason.to_string(),
        "No longer in the model: Face hole1."
    );
    assert_eq!(found[0].condition, ConditionId(7));
}

#[test]
fn directions_are_checked() {
    let force = |d| {
        let mut c = with(on("force", &[face("top")]), "force", 1.0, "N");
        c.direction = Some(d);
        codes(&c)
    };
    assert_eq!(force(Direction::Normal { inward: true }), ["no_normal"]);
    assert_eq!(
        force(Direction::Components([0.0; 3])),
        ["direction_without_length"]
    );
    let gone = Direction::Reference {
        reference: Reference::new("gone", "Line.1"),
        reversed: false,
    };
    assert_eq!(force(gone), ["direction_lost"]);
    let mut traction = with(on("surface_force", &[face("top")]), "density", 1.0, "MPa");
    traction.direction = Some(Direction::Normal { inward: false });
    assert!(codes(&traction).is_empty());
    traction.axis_system = Some(Reference::new("gone", ""));
    assert_eq!(codes(&traction), ["axis_system_lost"]);
}

#[test]
fn a_restraint_must_hold_something() {
    let mut held = on("held_directions", &[face("top")]);
    assert_eq!(codes(&held), ["restrains_nothing"]);
    held.choices.insert("y".into(), HELD.into());
    assert!(codes(&held).is_empty());
    let moved = on("enforced_displacement", &[face("top")]);
    assert_eq!(codes(&moved), ["restrains_nothing"]);
    assert!(
        codes(&with(moved, "z", 0.0, "mm")).is_empty(),
        "held at zero is held"
    );
    let spring = with(
        on("elastic_support", &[face("top")]),
        "normal",
        0.0,
        "N/mm³",
    );
    assert_eq!(codes(&spring), ["restrains_nothing"]);
    assert!(codes(&with(spring, "tangential", 2.0, "MPa/mm")).is_empty());
}

#[test]
fn a_named_selection_serves_a_condition() {
    let mut selections = SelectionSet::default();
    let id = selections.add(EntityKind::Face);
    selections
        .update(id, |s| s.picked = vec![face("hole1"), face("hole2")])
        .unwrap();
    let mut c = on("clamp", &[face("hole2")]);
    c.supports.push(Support::Selection(id));
    let mut model = Model::bracket();
    let now = resolve_supports(&c, c.spec().unwrap(), &selections, &model);
    assert_eq!(
        now.members,
        [face("hole2"), face("hole1")],
        "each face once"
    );
    assert!(now.reasons.is_empty());

    model.delete("hole1");
    let found = check_condition(&c, &selections, &model);
    assert_eq!(found[0].reason.severity(), Severity::Error);
    assert_eq!(
        found[0].reason.to_string(),
        "Selection Selection.1: no longer in the model: Face hole1."
    );
    selections
        .update(id, |s| s.on_loss = OnLoss::KeepRest)
        .unwrap();
    let found = check_condition(&c, &selections, &model);
    assert_eq!(found[0].reason.severity(), Severity::Warning);

    c.supports = vec![Support::Selection(SelectionId(99))];
    assert_eq!(codes_in(&c, &selections, &model), ["selection_missing"]);
}
