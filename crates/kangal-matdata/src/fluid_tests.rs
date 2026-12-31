// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of gases and liquids.

use crate::*;

fn near(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} instead of {b}");
}

/// A gas with round numbers.
fn gas() -> Material {
    let k = |v| Some(Value::constant(v, Unit::Kelvin));
    Material {
        gas_constant: Some(Value::constant(287.0, Unit::JPerKgK)),
        heat_capacity: Some(Value::constant(1004.5, Unit::JPerKgK)),
        conductivity: Some(Directional::Same(Value::constant(0.026, Unit::WPerMK))),
        sutherland: Sutherland {
            viscosity: Some(Value::constant(17.0, Unit::MicroPaS)),
            reference: k(273.0),
            constant: k(111.0),
        },
        ..Material::new("Gas", Family::Fluid)
    }
}

#[test]
fn a_gas_follows_pressure_and_temperature() {
    let g = gas();
    let state = g.fluid_at(300.0, 2.0 * ATMOSPHERE).unwrap();
    near(state.density, 2.0 * 101_325.0 / (287.0 * 300.0), 1e-12);
    near(state.expansion.unwrap(), 1.0 / 300.0, 1e-12);
    near(state.heat_ratio().unwrap(), 1.4, 1e-12);
    near(g.fluid_at(273.0, 1e5).unwrap().viscosity, 17e-6, 1e-12);
    // (546/273)^1.5 (273 + 111) / (546 + 111).
    let hot = 17e-6 * 2f64.powf(1.5) * 384.0 / 657.0;
    near(g.fluid_at(546.0, 1e5).unwrap().viscosity, hot, 1e-12);
    // Without a pressure: that of the atmosphere, also for the plain number.
    near(g.basic_at(300.0).density, 101_325.0 / 86_100.0, 1e-12);
    let bad = g.fluid_at(300.0, 0.0).unwrap_err().error;
    assert_eq!(bad, DataError::BadArgument(0.0));
}

#[test]
fn a_flow_needs_density_and_viscosity_and_no_note_about_laws() {
    let range = TemperatureRange::between(300.0, 900.0).unwrap();
    let r = gas().check_for(&Needs::of(StudyKind::Flow), range);
    assert_eq!((r.is_ready(), r.notes), (true, vec![]));
    let steel = builtin::find("Steel").unwrap();
    let r = steel.check_for(&Needs::of(StudyKind::FlowHeat), range);
    let missing: Vec<Property> = r.missing.iter().map(|e| e.property).collect();
    assert_eq!(missing, [Property::Viscosity]);
    let mut half = gas();
    half.sutherland.constant = None;
    let e = half.viscosity_at(300.0).unwrap_err().error;
    assert_eq!(e, DataError::PartMissing("Sutherland, constant"));
}

#[test]
fn the_expansion_of_a_liquid_is_the_slope_of_its_density() {
    let table = |points: &[(f64, f64)]| Table::new(TemperatureUnit::Kelvin, points);
    let density = table(&[(300.0, 1000.0), (400.0, 900.0)]);
    let viscosity = table(&[(300.0, 1.0), (400.0, 0.5)]);
    let liquid = Material {
        density: Some(Value::table(density, Unit::KgPerM3)),
        viscosity: Some(Value::table(viscosity, Unit::MilliPaS)),
        ..Material::new("Oil", Family::Fluid)
    };
    for t in [300.0, 350.0, 400.0] {
        let state = liquid.fluid_at(t, 1e5).unwrap();
        near(state.expansion.unwrap(), 1.0 / state.density, 1e-9);
        assert_eq!((state.conductivity, state.prandtl()), (None, None));
    }
    near(
        liquid.fluid_at(350.0, 1e5).unwrap().viscosity,
        0.75e-3,
        1e-12,
    );
    // A solid tells it by its linear expansion.
    let steel = builtin::find("Steel").unwrap();
    near(steel.volume_expansion_at(300.0).unwrap(), 3.6e-5, 1e-12);
}
