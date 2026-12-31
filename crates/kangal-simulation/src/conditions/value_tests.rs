// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of values, tables, directions and points against hand calculations.

use super::test_model::{face, Model, TURNED};
use super::*;

fn table(rows: &[[f64; 2]], interpolation: Interpolation, outside: Outside) -> Table {
    let (over_unit, unit) = ("s".to_string(), "MPa".to_string());
    Table {
        over: Variable::Time,
        over_unit,
        unit,
        rows: rows.to_vec(),
        interpolation,
        outside,
    }
}

fn near(a: Option<f64>, b: f64) {
    assert!(a.is_some_and(|a| (a - b).abs() < 1e-12), "{a:?} is not {b}");
}

#[test]
fn tables_interpolate() {
    let rows = [[0.0, 0.0], [1.0, 1.0], [2.0, 4.0]];
    let of = |i| table(&rows, i, Outside::Hold);
    near(of(Interpolation::Linear).at(1.25), 1.75);
    near(of(Interpolation::Step).at(1.99), 1.0);
    near(of(Interpolation::Step).at(2.0), 4.0);
    // Chords 1 and 3: slope 2/(1/1 + 1/3) = 1.5 at the middle row, and
    // (3·1 - 3)/2 = 0 at the first. Half way: 0.5 - 1.5/8.
    near(of(Interpolation::Smooth).at(0.5), 0.3125);
    for x in [0.0, 1.0, 2.0] {
        near(of(Interpolation::Smooth).at(x), x * x);
    }
}

#[test]
fn a_smooth_table_stays_between_its_rows_and_keeps_a_line() {
    let rows = [[0.0, 0.0], [1.0, 0.0], [1.5, 10.0], [4.0, 10.0], [5.0, 3.0]];
    let t = table(&rows, Interpolation::Smooth, Outside::Hold);
    for i in 0..=500 {
        let x = i as f64 * 0.01;
        let y = t.at(x).unwrap();
        let k = rows.partition_point(|r| r[0] <= x).clamp(1, rows.len() - 1);
        let (a, b) = (rows[k - 1][1], rows[k][1]);
        assert!(y >= a.min(b) - 1e-12 && y <= a.max(b) + 1e-12, "{y} at {x}");
    }
    let line = table(
        &[[0.0, 1.0], [1.0, 3.0], [4.0, 9.0]],
        Interpolation::Smooth,
        Outside::Hold,
    );
    near(line.at(0.3), 1.6);
    near(line.at(3.1), 7.2);
    near(
        table(
            &[[0.0, 1.0], [2.0, 2.0]],
            Interpolation::Smooth,
            Outside::Hold,
        )
        .at(0.5),
        1.25,
    );
}

#[test]
fn outside_a_table() {
    let rows = [[1.0, 2.0], [3.0, 6.0]];
    let at = |outside, x| table(&rows, Interpolation::Linear, outside).at(x);
    near(at(Outside::Hold, 0.0), 2.0);
    near(at(Outside::Hold, 9.0), 6.0);
    near(at(Outside::Zero, 9.0), 0.0);
    near(at(Outside::Repeat, 4.0), 4.0);
    near(at(Outside::Repeat, -0.5), 3.0);
    assert_eq!(at(Outside::Refuse, 3.1), None);
    near(at(Outside::Refuse, 3.0), 6.0);
}

#[test]
fn a_broken_table_says_where() {
    let problem =
        |rows: &[[f64; 2]], outside| table(rows, Interpolation::Linear, outside).problem();
    assert_eq!(problem(&[], Outside::Hold), Some(TableProblem::NoRows));
    assert_eq!(
        problem(&[[0.0, 1.0], [0.0, 2.0]], Outside::Hold),
        Some(TableProblem::NotRising { row: 2 })
    );
    assert_eq!(
        problem(&[[0.0, 1.0], [1.0, f64::NAN]], Outside::Hold),
        Some(TableProblem::NotFinite { row: 2 })
    );
    assert_eq!(
        problem(&[[0.0, 1.0]], Outside::Repeat),
        Some(TableProblem::NoCycle)
    );
    near(
        table(&[[5.0, 1.5]], Interpolation::Smooth, Outside::Hold).at(0.0),
        1.5,
    );
}

#[test]
fn a_value_comes_in_base_units() {
    let mut model = Model::bracket();
    model.parameters.insert("load / 2".into(), 750.0);
    let here = Point {
        time: Some(30.0),
        ..Point::default()
    };
    let at = |v: &Value, q| v.at(q, &here, &model);
    assert_eq!(at(&Value::constant(2.0, "kN"), Quantity::Force), Ok(2000.0));
    assert_eq!(at(&Value::formula("load / 2"), Quantity::Force), Ok(750.0));
    let unit = at(&Value::constant(2.0, "mm"), Quantity::Force);
    assert_eq!(
        unit,
        Err(ValueError::Unit {
            unit: "mm".into(),
            expected: "N"
        })
    );
    let unknown = at(&Value::formula("bolt"), Quantity::Force).unwrap_err();
    assert_eq!(
        unknown.to_string(),
        "has the formula \"bolt\" without a result: bolt is unknown"
    );

    // From 20 °C to 80 °C in one minute, asked after half of it.
    let heating = Table {
        over_unit: "min".into(),
        unit: "°C".into(),
        ..table(
            &[[0.0, 20.0], [1.0, 80.0]],
            Interpolation::Linear,
            Outside::Refuse,
        )
    };
    near(
        at(&Value::Table(heating.clone()), Quantity::Temperature).ok(),
        323.15,
    );
    let steady = Value::Table(heating.clone()).at(Quantity::Temperature, &Point::default(), &model);
    assert_eq!(steady, Err(ValueError::NotGiven(Variable::Time)));
    let late = Point {
        time: Some(61.0),
        ..Point::default()
    };
    let outside = Value::Table(heating).at(Quantity::Temperature, &late, &model);
    assert_eq!(
        outside,
        Err(ValueError::Outside {
            over: Variable::Time,
            at: 61.0
        })
    );
}

#[test]
fn directions_follow_axes_and_references() {
    let model = Model::bracket();
    let mut c = Condition::new(ConditionId(1), "Force.1", "force");
    let (along, size) = Direction::of_vector([3.0, 0.0, 4.0]);
    assert_eq!(size, 5.0);
    c.direction = Some(along);
    let v = c.unit_direction(&model).unwrap().unwrap();
    assert!((v[0] - 0.6).abs() < 1e-15 && (v[2] - 0.8).abs() < 1e-15);

    // X of the turned system is Y of the model.
    c.axis_system = Some(Reference::new("turned", "Axis System.1"));
    c.direction = Some(Direction::Components([2.0, 0.0, 0.0]));
    assert_eq!(c.unit_direction(&model), Ok(Some([0.0, 1.0, 0.0])));
    c.axis_system = Some(Reference::new("gone", "Axis System.2"));
    assert_eq!(
        c.unit_direction(&model),
        Err(Reason::AxisSystemLost("Axis System.2".into()))
    );

    c.axis_system = None;
    c.direction = Some(Direction::Reference {
        reference: Reference::new("shaft_axis", "Axis"),
        reversed: true,
    });
    assert_eq!(c.unit_direction(&model), Ok(Some([0.0, 0.0, -1.0])));
    c.direction = Some(Direction::Normal { inward: true });
    assert_eq!(c.unit_direction(&model), Ok(None));
    c.direction = Some(Direction::Components([0.0; 3]));
    assert_eq!(
        c.unit_direction(&model),
        Err(Reason::Direction(DirectionError::NoLength))
    );
}

#[test]
fn an_axis_system_carries_places_both_ways() {
    let p = TURNED.place([1.0, 2.0, 3.0]);
    assert_eq!(p, [98.0, 1.0, 3.0]);
    assert_eq!(TURNED.local(p), [1.0, 2.0, 3.0]);
}

#[test]
fn an_axis_runs_through_its_line_or_the_given_point() {
    let model = Model::bracket();
    let mut c = Condition::new(ConditionId(1), "Rotation.1", "rotation");
    c.direction = Some(Direction::Reference {
        reference: Reference::new("shaft_axis", "Axis"),
        reversed: false,
    });
    assert_eq!(c.point(&model), Ok(Some([30.0, 40.0, 0.0])));
    c.values.insert("x".into(), Value::constant(1.0, "cm"));
    assert_eq!(c.point(&model), Ok(Some([10.0, 0.0, 0.0])));
    c.values.clear();
    c.direction = Some(Direction::Components([0.0, 0.0, 1.0]));
    assert_eq!(c.point(&model), Ok(Some([0.0; 3])));

    // A far point stands in the axis system and has no silent default.
    let mut c = Condition::new(ConditionId(2), "Remote Force.1", "remote_force");
    c.axis_system = Some(Reference::new("turned", "Axis System.1"));
    c.supports = vec![Support::Entity(face("bore"))];
    c.values.insert("x".into(), Value::constant(5.0, "mm"));
    assert_eq!(c.point(&model), Err(Reason::MissingValue("Y")));
    c.values.insert("y".into(), Value::constant(0.0, "mm"));
    c.values.insert("z".into(), Value::constant(0.0, "mm"));
    assert_eq!(c.point(&model), Ok(Some([100.0, 5.0, 0.0])));
}

#[test]
fn a_cycle_without_end_is_none() {
    let table = Table {
        over: Variable::Time,
        over_unit: "s".into(),
        unit: "N".into(),
        rows: vec![[-1e308, 1.0], [1e308, 2.0]],
        interpolation: Interpolation::Linear,
        outside: Outside::Repeat,
    };
    assert_eq!(table.problem(), Some(TableProblem::NoCycle));
    assert_eq!(table.at(1.5e308), None);
}
