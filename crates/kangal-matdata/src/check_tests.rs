// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the plausibility checks.

use crate::*;

fn steel() -> Material {
    builtin::find("Steel").unwrap()
}

fn wrong(m: &Material) -> Vec<(Option<Property>, DataError)> {
    m.check()
        .into_iter()
        .filter_map(|f| match f.problem {
            Problem::Wrong(e) => Some((f.property, e)),
            Problem::Doubtful(_) => None,
        })
        .collect()
}

fn doubts(m: &Material) -> Vec<Doubt> {
    m.check()
        .into_iter()
        .filter_map(|f| match f.problem {
            Problem::Doubtful(d) => Some(d),
            Problem::Wrong(_) => None,
        })
        .collect()
}

fn elastic(e: Value, nu: f64) -> Option<Elasticity> {
    Some(Elasticity::Isotropic {
        young: e,
        poisson: Value::constant(nu, Unit::One),
    })
}

#[test]
fn a_good_material_has_no_findings() {
    assert_eq!(steel().check(), []);
}

#[test]
fn errors_name_the_property() {
    let mut m = steel();
    m.name = "  ".into();
    m.density = Some(Value::constant(0.0, Unit::KgPerM3));
    m.elasticity = elastic(Value::constant(2e5, Unit::MPa), 0.6);
    m.yield_strength = Some(Value::constant(235.0, Unit::KgPerM3));
    m.heat_capacity = Some(Value::constant(f64::INFINITY, Unit::JPerKgK));
    assert_eq!(
        wrong(&m),
        [
            (None, DataError::NoName),
            (Some(Property::Density), DataError::NotPositive(0.0)),
            (Some(Property::Elasticity), DataError::PoissonRange(0.6)),
            (
                Some(Property::YieldStrength),
                DataError::WrongUnit {
                    unit: Unit::KgPerM3,
                    needed: Dimension::Stress
                }
            ),
            (Some(Property::HeatCapacity), DataError::NotANumber),
        ]
    );
}

#[test]
fn every_point_of_a_table_is_checked() {
    let mut m = steel();
    let table = |points: &[(f64, f64)]| Table::new(TemperatureUnit::Celsius, points);
    let falling = table(&[(20.0, 2e5), (500.0, 1e5), (900.0, -1.0)]);
    m.elasticity = elastic(Value::table(falling, Unit::MPa), 0.3);
    assert_eq!(
        wrong(&m),
        [(Some(Property::Elasticity), DataError::NotPositive(-1.0))]
    );
    let back = table(&[(20.0, 2e5), (10.0, 1e5)]);
    m.elasticity = elastic(Value::table(back, Unit::MPa), 0.3);
    assert_eq!(
        wrong(&m),
        [(Some(Property::Elasticity), DataError::TemperaturesNotRising)]
    );
}

#[test]
fn a_standard_must_be_named() {
    let mut m = steel();
    m.density = Some(Value::constant(7850.0, Unit::KgPerM3).sourced(Quality::Standard, " "));
    assert_eq!(wrong(&m), [(Some(Property::Density), DataError::NoSource)]);
}

#[test]
fn a_value_in_the_wrong_unit_is_doubted() {
    let mut m = steel();
    // 7.85 typed as kg/m³, 210 as MPa.
    m.density = Some(Value::constant(7.85e6, Unit::KgPerM3));
    m.elasticity = elastic(Value::constant(210_000.0, Unit::GPa), 0.3);
    let d = doubts(&m);
    assert_eq!(d.len(), 2);
    assert!(
        d.iter().all(|d| matches!(d, Doubt::Unusual { .. })),
        "{d:?}"
    );
    assert!(wrong(&m).is_empty());
}

#[test]
fn unusual_but_possible_values_are_doubted() {
    let mut m = steel();
    let table = Table::new(TemperatureUnit::Celsius, &[(20.0, 1e5), (100.0, 2e5)]);
    m.elasticity = elastic(Value::table(table, Unit::MPa), -0.2);
    m.yield_strength = Some(Value::constant(400.0, Unit::MPa));
    assert_eq!(
        doubts(&m),
        [
            Doubt::Auxetic(-0.2),
            Doubt::StiffensWithHeat(293.15),
            Doubt::YieldAboveTensile(ROOM_TEMPERATURE),
        ]
    );
    m.elasticity = elastic(Value::constant(5.0, Unit::MPa), 0.499);
    assert!(doubts(&m).contains(&Doubt::NearlyIncompressible(0.499)));
}
