// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of what studies need, of materials per body and of stamps.

use crate::*;

fn find(name: &str) -> Material {
    builtin::find(name).unwrap()
}

fn missing(r: &Readiness) -> Vec<(Property, DataError)> {
    let pair = |e: &PropertyError| (e.property, e.error.clone());
    r.missing.iter().map(pair).collect()
}

fn celsius(a: f64, b: f64) -> TemperatureRange {
    let k = |t| TemperatureUnit::Celsius.to_kelvin(t);
    TemperatureRange::between(k(a), k(b)).unwrap()
}

#[test]
fn an_empty_material_lacks_everything_a_study_reads() {
    let empty = Material::new("New", Family::Metal);
    let room = TemperatureRange::default();
    let not_given = |kind| missing(&empty.check_for(&Needs::of(kind), room));
    let lacks = |p| (p, DataError::NotGiven);
    use Property::*;
    assert_eq!(not_given(StudyKind::Static), [lacks(Elasticity)]);
    assert_eq!(
        not_given(StudyKind::Frequency),
        [lacks(Density), lacks(Elasticity)]
    );
    assert_eq!(not_given(StudyKind::ThermalSteady), [lacks(Conductivity)]);
    assert_eq!(
        not_given(StudyKind::ThermalTransient),
        [lacks(Density), lacks(Conductivity), lacks(HeatCapacity)]
    );
    assert_eq!(not_given(StudyKind::Fatigue), [lacks(SnCurve)]);
    for p in Property::ALL {
        let e = empty.try_at(p, ROOM_TEMPERATURE).unwrap_err();
        assert_eq!(e.error, DataError::NotGiven, "{p:?}");
    }
}

#[test]
fn a_load_adds_what_it_reads() {
    let resin = find("Photopolymer resin");
    let room = TemperatureRange::default();
    let needs = Needs::of(StudyKind::Static)
        .with(Extra::BodyForce)
        .with(Extra::Temperature);
    let r = resin.check_for(&needs, room);
    assert!(r.is_ready());
    assert!(r.notes.contains(&Note::Example(Property::Density)));
    let brittle = needs.with(Extra::BreakSafety);
    assert_eq!(
        missing(&resin.check_for(&brittle, room)),
        [(Property::TensileStrength, DataError::NotGiven)]
    );
}

#[test]
fn no_built_in_material_claims_a_damping_but_the_study_can_give_it() {
    let needs = Needs::of(StudyKind::Response);
    let room = TemperatureRange::default();
    let steel = find("Steel");
    assert_eq!(
        missing(&steel.check_for(&needs, room)),
        [(Property::Damping, DataError::NotGiven)]
    );
    let given = needs.without(Property::Damping);
    assert!(steel.check_for(&given, room).is_ready());
}

#[test]
fn the_temperatures_of_the_study_must_be_covered() {
    let hot = find("Steel S355, 20 to 600 °C");
    let needs = Needs::of(StudyKind::Static).with(Extra::Temperature);
    let inside = hot.check_for(&needs, celsius(20.0, 600.0));
    assert!(inside.is_ready() && inside.notes.is_empty(), "{inside:?}");
    let beyond = hot.check_for(&needs, celsius(20.0, 700.0));
    let properties: Vec<Property> = beyond.missing.iter().map(|e| e.property).collect();
    assert_eq!(properties, [Property::Elasticity, Property::Expansion]);
    assert_eq!(beyond.notes, [Note::Without(Property::YieldStrength)]);
    // A single value is usable, but the user learns that it is constant.
    let plain = find("Steel").check_for(&needs, celsius(20.0, 600.0));
    assert!(plain.is_ready());
    let constant = Note::ConstantOverTemperature(Property::Elasticity);
    assert!(plain.notes.contains(&constant));
}

#[test]
fn a_table_used_outside_its_range_is_told() {
    let mut m = find("Steel");
    let table = |rule| {
        let t = Table::new(TemperatureUnit::Celsius, &[(20.0, 50.0), (100.0, 45.0)]);
        let v = Value::table(t.outside(rule), Unit::WPerMK);
        Some(Directional::Same(v))
    };
    let needs = Needs::of(StudyKind::ThermalSteady);
    let p = Property::Conductivity;
    m.conductivity = table(Outside::Hold);
    let r = m.check_for(&needs, celsius(20.0, 300.0));
    assert_eq!((r.is_ready(), r.notes), (true, vec![Note::Held(p)]));
    m.conductivity = table(Outside::Extrapolate);
    let r = m.check_for(&needs, celsius(20.0, 300.0));
    assert_eq!((r.is_ready(), r.notes), (true, vec![Note::Extrapolated(p)]));
    // Continued far enough the conductivity is negative: 50 - 780/16 at 800.
    let r = m.check_for(&needs, celsius(20.0, 900.0));
    assert!(matches!(r.missing[0].error, DataError::NotPositive(_)));
}

#[test]
fn bodies_take_their_own_material_or_the_default() {
    let mut a = Assignment::<u32>::default();
    let needs = Needs::of(StudyKind::Static);
    let room = TemperatureRange::default();
    let none = a.check_for(&[1, 2], &needs, room);
    assert!(none.iter().all(|b| b.state.is_none() && !b.is_ready()));
    a.set_default(Some(find("Steel").into()));
    a.set(7, Some(find("Oak").into()));
    a.set(2, Some(find("PC").into()));
    assert_eq!(a.of(&1).unwrap().material.name, "Steel");
    assert_eq!(a.of(&2).unwrap().material.name, "PC");
    assert!(a.assigned().map(|(b, _)| *b).eq([2, 7]));
    // Wood without the direction of its grain has no usable stiffness.
    let r = a.check_for(&[1, 2, 7], &needs, room);
    assert!(r[0].is_ready() && r[1].is_ready());
    let lacks = missing(r[2].state.as_ref().unwrap());
    assert_eq!(lacks, [(Property::Elasticity, DataError::NoFrame)]);
    let mut oak = a.of(&7).unwrap().clone();
    oak.frame = Some(Frame::new([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]).unwrap());
    a.set(7, Some(oak));
    assert!(a.check_for(&[7], &needs, room)[0].is_ready());
    let text = serde_json::to_string(&a).unwrap();
    assert_eq!(serde_json::from_str::<Assignment<u32>>(&text).unwrap(), a);
    a.set(2, None);
    assert_eq!(a.of(&2).unwrap().material.name, "Steel");
}

#[test]
fn a_body_answers_in_the_axes_of_the_model() {
    let mut oak = MaterialUse::from(find("Oak"));
    let t = ROOM_TEMPERATURE;
    assert_eq!(
        oak.conductivity_at(t).unwrap_err().error,
        DataError::NoFrame
    );
    // The grain along model z.
    oak.frame = Some(Frame::new([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]).unwrap());
    let k = oak.conductivity_at(t).unwrap();
    assert!((k[2][2] - 0.35).abs() < 1e-12 && (k[0][0] - 0.18).abs() < 1e-12);
    let e = oak.thermal_strain_at(t + 10.0, t).unwrap();
    assert!((e[2] - 5e-5).abs() < 1e-14 && (e[0] - 3e-4).abs() < 1e-14);
    let d = oak.stiffness_at(t).unwrap();
    assert!(d[2][2] > 11_000.0 && d[0][0] < 3000.0);
}

#[test]
fn a_stamp_sees_only_the_numbers_the_study_reads() {
    let steel = find("Steel");
    let needs = Needs::of(StudyKind::Static);
    let stamp = |m: &Material| m.stamp_text(&needs);
    let mut other = steel.clone();
    other.name = "Another name".into();
    other.density = None;
    if let Some(Elasticity::Isotropic { young, .. }) = &mut other.elasticity {
        young.source = "Our own tests".into();
        young.quality = Quality::User;
    }
    assert_eq!(stamp(&steel), stamp(&other));
    let with_mass = needs.clone().with(Extra::BodyForce);
    assert_ne!(steel.stamp_text(&with_mass), other.stamp_text(&with_mass));
    if let Some(Elasticity::Isotropic { young, .. }) = &mut other.elasticity {
        young.data = Data::Constant(209_000.0);
    }
    assert_ne!(stamp(&steel), stamp(&other));
}
