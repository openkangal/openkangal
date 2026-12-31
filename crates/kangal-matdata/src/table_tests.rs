// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of tables over temperature and of thermal strain.

use crate::*;

fn near(a: f64, b: f64) {
    assert!(
        (a - b).abs() <= 1e-12 * b.abs().max(1e-12),
        "{a} instead of {b}"
    );
}

fn kelvins(points: &[(f64, f64)]) -> Table {
    Table::new(TemperatureUnit::Kelvin, points)
}

#[test]
fn linear_and_step_between_the_points() {
    let t = kelvins(&[(300.0, 10.0), (400.0, 30.0), (600.0, 20.0)]);
    near(t.at(300.0).unwrap(), 10.0);
    near(t.at(325.0).unwrap(), 15.0);
    near(t.at(400.0).unwrap(), 30.0);
    near(t.at(500.0).unwrap(), 25.0);
    near(t.at(600.0).unwrap(), 20.0);
    let s = t.interpolation(Interpolation::Step);
    near(s.at(399.9).unwrap(), 10.0);
    near(s.at(400.0).unwrap(), 30.0);
    near(s.at(599.0).unwrap(), 30.0);
    near(s.at(600.0).unwrap(), 20.0);
}

#[test]
fn outside_the_points_the_stated_rule_holds() {
    let t = kelvins(&[(300.0, 10.0), (400.0, 30.0)]);
    assert_eq!(
        t.at(450.0),
        Err(DataError::OutsideTable {
            at: 450.0,
            min: 300.0,
            max: 400.0
        })
    );
    let held = t.clone().outside(Outside::Hold);
    near(held.at(200.0).unwrap(), 10.0);
    near(held.at(450.0).unwrap(), 30.0);
    let on = t.outside(Outside::Extrapolate);
    near(on.at(250.0).unwrap(), 0.0);
    near(on.at(450.0).unwrap(), 40.0);
    let single = kelvins(&[(300.0, 10.0)]).outside(Outside::Extrapolate);
    near(single.at(500.0).unwrap(), 10.0);
}

#[test]
fn a_conversion_of_scale_does_not_fall_off_the_end() {
    for unit in [TemperatureUnit::Celsius, TemperatureUnit::Fahrenheit] {
        let t = Table::new(unit, &[(68.0, 1.0), (752.0, 2.0)]);
        for end in [68.0, 752.0] {
            let k = unit.to_kelvin(end);
            assert!(t.at(k * (1.0 - 1e-15)).is_ok() && t.at(k * (1.0 + 1e-15)).is_ok());
        }
    }
}

#[test]
fn broken_tables_are_refused_by_name() {
    assert_eq!(kelvins(&[]).at(300.0), Err(DataError::EmptyTable));
    let t = kelvins(&[(300.0, 1.0), (300.0, 2.0)]);
    assert_eq!(t.at(300.0), Err(DataError::TemperaturesNotRising));
    let t = kelvins(&[(-5.0, 1.0), (300.0, 2.0)]);
    assert_eq!(t.at(300.0), Err(DataError::BadTemperature(-5.0)));
    let t = kelvins(&[(300.0, f64::NAN)]);
    assert_eq!(t.at(300.0), Err(DataError::NotANumber));
    let mut t = kelvins(&[(300.0, 1.0)]);
    t.temperatures.push(400.0);
    assert_eq!(
        t.at(300.0),
        Err(DataError::TableLengths {
            temperatures: 2,
            values: 1
        })
    );
    let good = kelvins(&[(300.0, 1.0)]);
    assert!(matches!(
        good.at(f64::NAN),
        Err(DataError::BadTemperature(_))
    ));
}

fn expansion(v: Value, kind: ExpansionKind) -> Expansion {
    Expansion {
        alpha: Directional::Same(v),
        kind,
    }
}

#[test]
fn a_constant_expansion_strains_by_alpha_delta_t() {
    let kinds = [ExpansionKind::Tangent, ExpansionKind::Mean { from: 273.15 }];
    for kind in kinds {
        let e = expansion(Value::constant(12.0, Unit::MicroPerK), kind);
        near(e.strain(400.0, 300.0).unwrap()[0], 1.2e-3);
        near(e.strain(300.0, 400.0).unwrap()[2], -1.2e-3);
        assert_eq!(e.strain(300.0, 300.0).unwrap(), [0.0; 3]);
    }
}

#[test]
fn mean_and_tangent_tables_of_one_strain_agree() {
    // Strain a(T-300) + b(T-300)²: mean a + b(T-300), slope a + 2b(T-300).
    let (a, b) = (1e-5, 2e-9);
    let table = |k: f64| {
        let points = [
            (300.0, a),
            (450.0, a + k * b * 150.0),
            (700.0, a + k * b * 400.0),
        ];
        Value::table(kelvins(&points), Unit::PerK)
    };
    let mean = expansion(table(1.0), ExpansionKind::Mean { from: 300.0 });
    let tangent = expansion(table(2.0), ExpansionKind::Tangent);
    let strain = |t: f64| a * (t - 300.0) + b * (t - 300.0) * (t - 300.0);
    for (t, free) in [(600.0, 300.0), (650.0, 400.0), (350.0, 690.0)] {
        let expected = strain(t) - strain(free);
        for e in [&mean, &tangent] {
            let got = e.strain(t, free).unwrap()[0];
            assert!(
                (got - expected).abs() < 1e-15,
                "{got} instead of {expected}"
            );
        }
    }
    assert!(tangent.strain(800.0, 300.0).is_err());
}

#[test]
fn a_line_that_leaves_the_numbers_is_refused() {
    let steep = Table::new(TemperatureUnit::Kelvin, &[(300.0, -1e308), (300.1, 0.0)]);
    let steep = steep.outside(Outside::Extrapolate);
    assert_eq!(steep.at(900.0), Err(DataError::NotANumber));
}
