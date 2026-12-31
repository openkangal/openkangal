// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of units and temperatures against their definitions.

use crate::*;

fn near(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} instead of {b}");
}

#[test]
fn conversions_agree_with_known_pairs() {
    near(
        Unit::Ksi.convert(1.0, Unit::MPa).unwrap(),
        6.894_757_293,
        1e-9,
    );
    near(
        Unit::GPa.convert(210.0, Unit::MPa).unwrap(),
        210_000.0,
        1e-15,
    );
    // Water: 62.428 lb/ft³ = 0.036 127 lb/in³.
    near(
        Unit::KgPerM3.convert(1000.0, Unit::LbPerIn3).unwrap(),
        0.036_127_3,
        1e-5,
    );
    near(
        Unit::KgPerM3.convert(7850.0, Unit::TonnePerMm3).unwrap(),
        7.85e-9,
        1e-14,
    );
    near(
        Unit::BtuPerHFtF.convert(1.0, Unit::WPerMK).unwrap(),
        1.730_735,
        1e-6,
    );
    near(
        Unit::BtuPerLbF.convert(1.0, Unit::JPerKgK).unwrap(),
        4186.8,
        1e-12,
    );
    near(
        Unit::MicroPerF.convert(10.0, Unit::PerK).unwrap(),
        1.8e-5,
        1e-14,
    );
    near(Unit::Percent.convert(2.0, Unit::One).unwrap(), 0.02, 1e-15);
    near(
        Unit::BtuPerLb.convert(1.0, Unit::KJPerKg).unwrap(),
        2.326,
        1e-12,
    );
    // 1 uohm.m = 1 ohm.mm2/m = 1000 nohm.m.
    near(
        Unit::OhmMm2PerM.convert(1.0, Unit::MicroOhmM).unwrap(),
        1.0,
        1e-15,
    );
    near(
        Unit::OhmM.convert(1e-6, Unit::NanoOhmM).unwrap(),
        1000.0,
        1e-12,
    );
}

#[test]
fn a_unit_of_another_kind_is_refused() {
    assert_eq!(
        Unit::MPa.convert(1.0, Unit::PerK),
        Err(DataError::WrongUnit {
            unit: Unit::MPa,
            needed: Dimension::PerTemperature
        })
    );
    let v = Value::constant(210.0, Unit::KgPerM3);
    assert!(matches!(
        v.at(ROOM_TEMPERATURE, Dimension::Stress),
        Err(DataError::WrongUnit { .. })
    ));
}

#[test]
fn units_are_read_as_people_write_them() {
    assert_eq!(Unit::parse("kg/m³"), Some(Unit::KgPerM3));
    assert_eq!(Unit::parse(" W/(m·K) "), Some(Unit::WPerMK));
    assert_eq!(Unit::parse("Btu/(h·ft·°F)"), Some(Unit::BtuPerHFtF));
    // Megapascal and millipascal differ by nine orders: no guessing.
    assert_eq!(Unit::parse("mPa"), None);
    for &u in Unit::ALL {
        assert_eq!(Unit::parse(u.text()), Some(u));
        assert!(u.dimension().units().any(|x| x == u));
    }
}

#[test]
fn temperature_scales_meet_at_the_fixed_points() {
    use TemperatureUnit::*;
    assert_eq!(Celsius.to_kelvin(0.0), 273.15);
    near(Fahrenheit.to_kelvin(212.0), 373.15, 1e-14);
    near(Fahrenheit.of_kelvin(ROOM_TEMPERATURE), 68.0, 1e-12);
}

#[test]
fn heat_and_mass_units_fit_together() {
    // 7850 kg/m³ · 460 J/(kg·K) = 3.611 MJ/(m³·K) = 3.611 N·mm/(mm³·K).
    let steel = builtin::find("Steel").unwrap();
    near(
        steel.volumetric_heat_capacity_at(ROOM_TEMPERATURE).unwrap(),
        3.611,
        1e-12,
    );
    // 1 kg under 1 m/s² is 1 N: in mm and s, 0.001 t · 1000 mm/s².
    near(
        steel.mass_density_at(ROOM_TEMPERATURE).unwrap(),
        7.85e-9,
        1e-12,
    );
}
