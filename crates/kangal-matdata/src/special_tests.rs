// SPDX-License-Identifier: AGPL-3.0-or-later
//! The special law of a material: its numbers over temperature, what is
//! missing, what is read and written; softening, cords and relaxation over
//! temperature beside it.

use crate::special::{curve_text, read_curve};
use crate::*;

const ROOM: f64 = ROOM_TEMPERATURE;

fn material() -> Material {
    Material::new("Mine", Family::Metal)
}

fn drifting() -> SpecialLaw {
    let mut law = SpecialLaw::new(LawKind::DriftingYield);
    let mut give = |key: &str, v| law.numbers.insert(key.into(), LawNumber::One(v));
    give("first", 200.0);
    give("stiffness1", 60_000.0);
    give("forgets1", 600.0);
    law
}

#[test]
fn a_special_law_has_its_usual_numbers_and_names_the_others() {
    let mut m = material();
    assert_eq!(
        m.special_law_at(ROOM).unwrap_err().error,
        DataError::NotGiven
    );
    m.special_law = Some(drifting());
    assert!(m.has(Property::SpecialLaw));
    let law = m.special_law_at(ROOM).unwrap();
    assert_eq!(law.all(["first", "gain", "forgets1"]), [200.0, 0.0, 600.0]);
    assert!(law.number("nothing").is_nan());
    let own = m.special_law.as_mut().unwrap();
    own.numbers.remove("first");
    assert_eq!(
        m.special_law_at(ROOM).unwrap_err().error,
        DataError::PartMissing("First yield stress")
    );
    let own = m.special_law.as_mut().unwrap();
    own.numbers.insert("first".into(), LawNumber::One(-1.0));
    assert!(m.first_error().is_some());
    let own = m.special_law.as_mut().unwrap();
    own.numbers.insert("first".into(), LawNumber::One(200.0));
    own.numbers.insert("else".into(), LawNumber::One(1.0));
    assert_eq!(
        m.special_law_at(ROOM).unwrap_err().error,
        DataError::UnknownPart("else".into())
    );
}

#[test]
fn a_number_goes_over_temperature_and_through_its_text() {
    let hot = LawNumber::read("200 at 20; 150 at 300").unwrap();
    assert_eq!(hot, LawNumber::Over(vec![[20.0, 200.0], [300.0, 150.0]]));
    let kelvin = |c: f64| TemperatureUnit::Celsius.to_kelvin(c);
    assert!((hot.at(kelvin(160.0)).unwrap() - 175.0).abs() < 1e-9);
    assert!((hot.at(kelvin(300.0)).unwrap() - 150.0).abs() < 1e-9);
    assert!(hot.at(kelvin(301.0)).is_err());
    assert_eq!(LawNumber::read(&hot.text()), Some(hot));
    assert_eq!(LawNumber::read("0,5"), Some(LawNumber::One(0.5)));
    assert_eq!(LawNumber::read("fast"), None);
    let curve = vec![[0.0, 0.0], [0.1, 5.0]];
    assert_eq!(read_curve(&curve_text(&curve)), Some(curve));
    assert_eq!(read_curve("0 0; 1"), None);
}

#[test]
fn a_special_law_comes_back_from_a_file_and_counts_for_a_stamp() {
    let mut m = material();
    let mut law = drifting();
    let hot = LawNumber::read("200 at 20; 150 at 300").unwrap();
    law.numbers.insert("first".into(), hot);
    m.special_law = Some(law);
    let text = serde_json::to_string(&m).unwrap();
    assert_eq!(serde_json::from_str::<Material>(&text).unwrap(), m);
    // A material without one is written as before.
    assert!(!serde_json::to_string(&material())
        .unwrap()
        .contains("special"));
    let mut needs = Needs::default();
    needs.refining.insert(Property::SpecialLaw);
    let first = m.stamp_text(&needs);
    let own = m.special_law.as_mut().unwrap();
    own.source = "Another report".into();
    assert_eq!(m.stamp_text(&needs), first);
    let own = m.special_law.as_mut().unwrap();
    own.numbers.insert("gain".into(), LawNumber::One(50.0));
    assert_ne!(m.stamp_text(&needs), first);
}

/// Every key of a law is there once, and every curve asked for is named.
#[test]
fn the_numbers_of_every_law_have_names_of_their_own() {
    for kind in LawKind::ALL.into_iter().chain(LawKind::BREAKING) {
        let mut keys: Vec<&str> = kind.numbers().iter().map(|n| n.key).collect();
        keys.extend(kind.curves().iter().map(|c| c.key));
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count, "{kind:?}");
        assert!(!kind.label().is_empty() && count > 0);
    }
}

#[test]
fn how_a_metal_breaks_is_kept_beside_its_law() {
    let mut m = material();
    let mut rule = SpecialLaw::new(LawKind::BreaksByFormula);
    for (key, v) in [("d1", 0.015), ("d2", 0.24), ("d3", -1.5)] {
        rule.numbers.insert(key.into(), LawNumber::One(v));
    }
    m.breaking_by_state = Some(rule.clone());
    assert!(m.has(Property::BreakingByState));
    let own = m.breaking_by_state_at(ROOM).unwrap();
    assert_eq!(own.all(["d2", "d5", "energy"]), [0.24, 0.0, 0.0]);
    // One is no law, and a law does not say how it breaks.
    m.special_law = Some(rule);
    assert!(m.special_law_at(ROOM).is_err());
    m.breaking_by_state = Some(drifting());
    assert!(m.breaking_by_state_at(ROOM).is_err());
}

#[test]
fn a_relaxation_goes_faster_when_it_is_hot() {
    let one = |v: f64| Some(Value::constant(v, Unit::One));
    let mut m = Material::new("Plastic", Family::Plastic);
    m.relaxation.share1 = one(0.3);
    m.relaxation.time1 = Some(Value::constant(1.0, Unit::Second));
    m.relaxation.shift1 = one(17.44);
    m.relaxation.shift2 = Some(Value::constant(51.6, Unit::Kelvin));
    m.relaxation.shift_from = Some(Value::constant(ROOM, Unit::Kelvin));
    for (over, wanted) in [(10.0, 1.475_133e-3), (20.0, 1.344_286e-5), (0.0, 1.0)] {
        let time = m.relaxation_at(ROOM + over).unwrap().branches[0][1];
        assert!((time / wanted - 1.0).abs() < 1e-6, "{time}");
    }
    // Below the temperature of the formula an energy is needed.
    assert!(m.relaxation_at(ROOM - 10.0).is_err());
    m.relaxation.shift_energy = Some(Value::constant(100.0, Unit::KJPerMol));
    let slow = m.relaxation_at(ROOM - 10.0).unwrap().branches[0][1];
    let wanted = (1e5 / 8.314_462_618 * (1.0 / (ROOM - 10.0) - 1.0 / ROOM)).exp();
    assert!((slow / wanted - 1.0).abs() < 1e-9, "{slow}");
}

/// Shares 0.3 and 0.4 at 0.01 and 1 s, a modulus of 10 at once.
#[test]
fn a_plastic_swings_softer_and_loses() {
    let law = RelaxationAt {
        branches: vec![[0.3, 0.01], [0.4, 1.0]],
    };
    let cases = [
        (1.0, 5.000_299_970, 2.029_997_000),
        (100.0, 8.499_600_040, 1.539_996_000_4),
    ];
    for (omega, own, lost) in cases {
        let [a, b] = law.swinging(omega);
        assert!((10.0 * a - own).abs() < 1e-8 && (10.0 * b - lost).abs() < 1e-8);
    }
}

#[test]
fn rubber_softens_and_has_cords_when_their_numbers_are_there() {
    let mpa = |v: f64| Some(Value::constant(v, Unit::MPa));
    let one = |v: f64| Some(Value::constant(v, Unit::One));
    let mut m = Material::new("Hose", Family::Other);
    m.rubber.c10 = mpa(0.5);
    let plain = m.rubber_at(ROOM).unwrap();
    assert!(plain.softens.is_none() && plain.cords.is_none());
    m.rubber.soft_ratio = one(2.0);
    assert_eq!(
        m.rubber_at(ROOM).unwrap_err().error,
        DataError::PartMissing(Slot::RubberSoftEnergy.label())
    );
    m.rubber.soft_energy = mpa(0.6);
    m.rubber.cord_stiffness = mpa(1.0);
    assert!(m.rubber_at(ROOM).is_err(), "cords without a direction");
    m.rubber.cord_x = one(3.0);
    m.rubber.cord_z = one(4.0);
    let law = m.rubber_at(ROOM).unwrap();
    assert_eq!(law.softens, Some([2.0, 0.6, 0.0]));
    let along = law.cords.unwrap().along;
    assert!((along[0] - 0.6).abs() < 1e-12 && (along[2] - 0.8).abs() < 1e-12);
    m.rubber.soft_ratio = one(0.9);
    assert!(m.rubber_at(ROOM).is_err());
}
