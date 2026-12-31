// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the single values of a material and of its plain numbers.

use crate::*;

fn find(name: &str) -> Material {
    builtin::find(name).unwrap()
}

fn mpa(v: f64) -> Option<Value> {
    Some(Value::constant(v, Unit::MPa))
}

#[test]
fn every_value_of_every_material_has_a_slot() {
    for m in builtin::materials() {
        let shown: Vec<&Value> = m.slots().iter().filter_map(|s| m.slot(*s)).collect();
        // The pairs of friction are a list of their own.
        let single = Property::ALL.iter().filter(|p| **p != Property::Friction);
        let all: usize = single.map(|p| m.values(*p).len()).sum();
        assert_eq!(shown.len(), all, "{}", m.name);
        let mut copy = m.clone();
        for s in m.slots() {
            if let Some(v) = m.slot(s) {
                copy.set_slot(s, Some(v.clone())).unwrap();
            }
        }
        assert_eq!(&copy, m);
    }
}

#[test]
fn a_direction_makes_the_property_one_along_the_axes() {
    let mut m = find("Steel");
    m.set_slot(Slot::YoungY, mpa(100_000.0)).unwrap();
    assert!(m.is_directional(Property::Elasticity));
    assert_eq!(m.slot(Slot::Young), None);
    assert_eq!(
        m.slot(Slot::YoungX).unwrap().data,
        Data::Constant(210_000.0)
    );
    assert_eq!(
        m.slot(Slot::ShearXy).unwrap().data,
        Data::Constant(210_000.0 / 2.6)
    );
    assert_eq!(m.first_error(), None);
    m.set_directional(Property::Elasticity, false);
    assert_eq!(m, find("Steel"));
}

#[test]
fn what_makes_no_sense_alone_is_refused() {
    let mut m = Material::new("Mine", Family::Metal);
    let ratio = Some(Value::constant(0.3, Unit::One));
    assert_eq!(m.set_slot(Slot::Poisson, ratio), Err(SlotError::NeedsYoung));
    m.set_slot(Slot::Young, mpa(70_000.0)).unwrap();
    assert_eq!(m.quality(Property::Elasticity), Some(Quality::Example));
    assert_eq!(
        m.set_slot(Slot::Poisson, None),
        Err(SlotError::BelongsTogether)
    );
    assert_eq!(
        m.set_slot(Slot::Density, mpa(1.0)),
        Err(SlotError::WrongUnit)
    );
    m.set_slot(Slot::Young, None).unwrap();
    assert!(!m.has(Property::Elasticity));
}

#[test]
fn plain_numbers_are_the_ones_typed_and_follow_the_temperature() {
    let steel = find("Steel").basic_at(ROOM_TEMPERATURE);
    assert_eq!(
        (steel.density, steel.young, steel.poisson, steel.expansion),
        (7850.0, 210_000.0, 0.3, 1.2e-5)
    );
    let hot = find("Steel S355, 20 to 600 °C");
    let at = |c| hot.basic_at(TemperatureUnit::Celsius.to_kelvin(c));
    assert_eq!(at(400.0).young, 147_000.0);
    assert!((at(500.0).yield_strength - 276.9).abs() < 1e-9);
    // 1.2e-5 T + 4e-9 T² - 2.416e-4 over 380 K.
    let mean = (1.2e-5 * 400.0 + 4e-9 * 160_000.0 - 2.416e-4) / 380.0;
    assert!((at(400.0).expansion / mean - 1.0).abs() < 1e-9);
    // Beyond the table nothing is known.
    assert_eq!(at(700.0).young, 0.0);
    let oak = find("Oak").basic_at(ROOM_TEMPERATURE);
    assert_eq!((oak.young, oak.poisson), (11_000.0, 0.35));
    assert!((oak.expansion / 5e-6 - 1.0).abs() < 1e-12);
}
