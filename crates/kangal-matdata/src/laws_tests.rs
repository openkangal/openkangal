// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the laws, lists and shares of a material, and that a file without
//! them opens.

use crate::*;

const T: f64 = ROOM_TEMPERATURE;

fn number(v: f64) -> Option<Value> {
    Some(Value::constant(v, Unit::One))
}

fn mpa(v: f64) -> Option<Value> {
    Some(Value::constant(v, Unit::MPa))
}

fn metal() -> Material {
    Material::new("Mine", Family::Metal)
}

fn near(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} instead of {b}");
}

fn why<A: std::fmt::Debug>(r: Result<A, PropertyError>) -> DataError {
    r.unwrap_err().error
}

/// A stored material without any of the laws.
const PLAIN: &str = r#"{
  "name": "Plain steel", "family": "Metal", "color": [1, 2, 3],
  "density": {"data": {"constant": 7850.0}, "unit": "kg/m3", "quality": "typical", "source": "A book"},
  "elasticity": {"isotropic": {
    "young": {"data": {"constant": 210.0}, "unit": "GPa", "quality": "user"},
    "poisson": {"data": {"constant": 0.3}, "unit": "1"}}},
  "sn_curve": {"stress": "range", "unit": "MPa", "after_last": "endless",
    "curves": [{"points": [[1e4, 400.0], [1e6, 200.0]]}], "source": "B"}
}"#;

#[test]
fn a_material_without_laws_opens_and_is_written_back_the_same() {
    let m: Material = serde_json::from_str(PLAIN).unwrap();
    assert_eq!(m.isotropic_at(T).unwrap(), (210_000.0, 0.3));
    assert!(m.has(Property::SnCurve) && !m.has(Property::StrainLife));
    assert_eq!(m.first_error(), None);
    // Nothing is written for what is not given.
    let text = serde_json::to_string(&m).unwrap();
    for new in ["creep", "strain_life", "friction", "sutherland", "ratios"] {
        assert!(!text.contains(new), "{new} in {text}");
    }
    for m in builtin::materials() {
        let text = serde_json::to_string(m).unwrap();
        assert_eq!(&serde_json::from_str::<Material>(&text).unwrap(), m);
    }
}

#[test]
fn a_law_with_a_gap_names_what_is_missing() {
    let mut m = metal();
    assert_eq!(why(m.strain_life_at(T)), DataError::NotGiven);
    m.set_slot(Slot::FatigueStrength, mpa(1000.0)).unwrap();
    let missing = DataError::PartMissing("Fatigue strength exponent");
    assert_eq!(why(m.strain_life_at(T)), missing);
    assert!(m.first_error().is_some());
    m.set_slot(Slot::FatigueStrengthExponent, number(0.09))
        .unwrap();
    assert_eq!(why(m.strain_life_at(T)), DataError::NotFalling(0.09));
    m.set_slot(Slot::FatigueStrengthExponent, number(-0.09))
        .unwrap();
    m.set_slot(Slot::FatigueDuctility, number(0.6)).unwrap();
    m.set_slot(Slot::FatigueDuctilityExponent, number(-0.6))
        .unwrap();
    assert_eq!(m.first_error(), None);
    // One part goes without the others, the last one takes the law along.
    m.set_slot(Slot::FatigueDuctility, None).unwrap();
    assert!(m.has(Property::StrainLife) && m.first_error().is_some());
    m.clear(Property::StrainLife);
    assert_eq!(m, metal());
}

#[test]
fn the_cyclic_curve_follows_from_the_strain_life() {
    let mut m = metal();
    m.strain_life = StrainLife {
        strength: mpa(1000.0),
        strength_exponent: number(-0.09),
        ductility: number(0.6),
        ductility_exponent: number(-0.6),
    };
    let c = m.cyclic_curve_at(T).unwrap();
    assert!(c.derived);
    near(c.exponent, 0.15, 1e-12);
    // At one life both laws share the elastic and the plastic strain.
    let reversals: f64 = 2e4;
    let stress = 1000.0 * reversals.powf(-0.09);
    let plastic = 0.6 * reversals.powf(-0.6);
    near((stress / c.strength).powf(1.0 / c.exponent), plastic, 1e-9);
    m.cyclic_curve.strength = mpa(1100.0);
    let missing = DataError::PartMissing("Cyclic hardening exponent");
    assert_eq!(why(m.cyclic_curve_at(T)), missing);
    m.cyclic_curve.exponent = number(0.2);
    let given = m.cyclic_curve_at(T).unwrap();
    assert_eq!(
        (given.strength, given.exponent, given.derived),
        (1100.0, 0.2, false)
    );
}

#[test]
fn creep_rate_rubber_and_shares_come_in_the_units_of_their_laws() {
    let mut m = metal();
    m.creep_rate = CreepRate {
        log_factor: number(25.0),
        stress_exponent: number(5.0),
        activation: Some(Value::constant(400.0, Unit::KJPerMol)),
        time_exponent: None,
    };
    let c = m.creep_rate_at(T).unwrap();
    near(c.activation, 400_000.0, 1e-12);
    assert_eq!(c.time_exponent, 1.0);
    m.creep_rate.time_exponent = number(1.2);
    assert_eq!(why(m.creep_rate_at(T)), DataError::AboveOne(1.2));
    m.rubber.c10 = mpa(0.5);
    let r = m.rubber_at(T).unwrap();
    assert_eq!((r.c10, r.c01, r.bulk), (0.5, 0.0, None));
    m.emissivity = number(1.1);
    assert_eq!(why(m.emissivity_at(T)), DataError::AboveOne(1.1));
    m.kinematic_share = number(1.0);
    let breaks = Value::constant(12.0, Slot::BreakingStrain.usual_unit());
    m.set_slot(Slot::BreakingStrain, Some(breaks)).unwrap();
    assert!((m.breaking_strain_at(T).unwrap() - 0.12).abs() < 1e-12);
    assert_eq!(m.kinematic_share_at(T), Ok(1.0));
    let table = Table::new(TemperatureUnit::Celsius, &[(20.0, 0.3), (120.0, 0.5)]);
    m.emissivity = Some(Value::table(table, Unit::One));
    near(m.emissivity_at(T + 50.0).unwrap(), 0.4, 1e-12);
}

#[test]
fn temperatures_and_toughness_convert() {
    let mut m = metal();
    m.set_slot(
        Slot::MeltingTemperature,
        Some(Value::constant(1260.0, Unit::DegreeC)),
    )
    .unwrap();
    near(m.melting_temperature().unwrap(), 1533.15, 1e-12);
    let f = Unit::DegreeC.convert(1260.0, Unit::DegreeF).unwrap();
    near(f, 2300.0, 1e-12);
    m.service_temperature = Some(Value::constant(1600.0, Unit::Kelvin));
    let doubts = m.check();
    let above = |f: &Finding| f.problem == Problem::Doubtful(Doubt::UsedAboveMelting);
    assert!(doubts.iter().any(above), "{doubts:?}");
    m.fracture_toughness = Some(Value::constant(1.0, Unit::KsiSqrtIn));
    // 1 ksi.in^0.5 = 1.0988 MPa.m^0.5.
    let k = m.fracture_toughness_at(T).unwrap();
    near(k / Unit::MPaSqrtM.factor(), 1.098_843, 1e-6);
}

#[test]
fn melting_has_a_start_an_end_and_a_heat() {
    let celsius = |v| Some(Value::constant(v, Unit::DegreeC));
    let mut m = metal();
    m.melting_temperature = celsius(555.0);
    let (start, end) = m.melting_range().unwrap();
    assert_eq!(start, end);
    m.melting_end = celsius(615.0);
    let (start, end) = m.melting_range().unwrap();
    near(end - start, 60.0, 1e-9);
    assert_eq!(m.melting_temperature(), Ok(start));
    m.melting_end = celsius(500.0);
    assert!(matches!(
        why(m.try_at(Property::MeltingTemperature, T)),
        DataError::MeltingEnds { .. }
    ));
    m.melting_end = None;
    m.latent_heat = Some(Value::constant(389.0, Unit::KJPerKg));
    near(m.latent_heat().unwrap(), 389e6, 1e-12);
    // One kilogram of ice takes up 333.4 kJ.
    let ice = builtin::find("Ice").unwrap();
    near(ice.latent_heat().unwrap(), 333.4e6, 1e-12);
    assert_eq!(
        ice.latent_heat(),
        builtin::find("Water").unwrap().latent_heat()
    );
}

#[test]
fn a_current_meets_the_resistivity() {
    let copper = builtin::find("Copper Cu-ETP").unwrap();
    // 0.018 ohm mm2/m: a wire of 1 mm2 and 1 m has 18 milliohm.
    let rho = copper.resistivity_at(T).unwrap();
    near(rho * 1000.0 / 1.0, 0.018, 1e-9);
    let hot = copper.resistivity_at(T + 80.0).unwrap();
    near(hot, 0.023e-3, 1e-9);
    let needs = Needs::of(StudyKind::ThermalSteady).with(Extra::Current);
    let bare = Material::new("Bare", Family::Metal);
    let r = bare.check_for(&needs, TemperatureRange::default());
    assert!(r
        .missing
        .iter()
        .any(|e| e.property == Property::Resistivity));
}

#[test]
fn partners_and_processes_are_there_once() {
    let mut m = metal();
    let pair = |partner: &str, state: &str| FrictionPair {
        partner: partner.into(),
        state: state.into(),
        sticking: number(0.2),
        sliding: None,
    };
    m.friction = vec![pair("Steel", "dry"), pair("Steel", "oiled")];
    assert_eq!(m.first_error(), None);
    assert_eq!(m.friction_against("steel").unwrap().state, "dry");
    m.friction.push(pair("steel", "Dry"));
    assert!(matches!(
        why(m.try_at(Property::Friction, T)),
        DataError::Twice(_)
    ));
    m.friction = vec![pair(" ", "")];
    assert!(m.first_error().is_some());
    m.friction.clear();
    m.processes = vec![ProcessFit::default(), ProcessFit::default()];
    assert_eq!(
        why(m.try_at(Property::Processes, T)),
        DataError::Twice("Milling".into())
    );
}

#[test]
fn other_stress_ratios_need_a_ratio_each() {
    let mut m = builtin::find("Steel S355").unwrap();
    let mut curve = m.sn_curve.clone().unwrap();
    curve.stress_ratio = Some(0.0);
    m.sn_other_ratios.push(curve);
    // The curve of the welded detail holds for every ratio.
    assert_eq!(why(m.try_at(Property::SnCurve, T)), DataError::StressRatios);
    m.sn_curve.as_mut().unwrap().stress_ratio = Some(-1.0);
    assert_eq!(m.try_at(Property::SnCurve, T), Ok(()));
    assert_eq!(m.sources(Property::SnCurve).len(), 2);
}

#[test]
fn a_stamp_sees_the_laws_but_not_their_sources() {
    let mut m = metal();
    m.creep_rupture.master = Some(crate::creep_tests::master());
    let needs = Needs::of(StudyKind::Creep);
    let first = m.stamp_text(&needs);
    let mark = m.marks_mut(Property::CreepRupture).remove(0);
    *mark.source = "Another report".into();
    *mark.quality = Quality::Measured;
    assert_eq!(m.stamp_text(&needs), first);
    m.creep_rupture.master.as_mut().unwrap().constant = 21.0;
    assert_ne!(m.stamp_text(&needs), first);
}

#[test]
fn further_values_go_through_a_file_of_rows() {
    let mut m = builtin::find("Steel").unwrap();
    m.name = "Mine".into();
    m.emissivity = number(0.8);
    m.melting_temperature = Some(Value::constant(1450.0, Unit::DegreeC));
    m.creep_rate.log_factor = number(20.0);
    m.creep_rate.stress_exponent = number(5.0);
    m.creep_rate.activation = Some(Value::constant(350.0, Unit::KJPerMol));
    let text = csv::write_materials(std::slice::from_ref(&m));
    assert!(text.starts_with("name,") && text.contains("melting_temperature [C]"));
    let rows = csv::read_materials(&text, "a sheet").unwrap();
    assert_eq!(rows.refused, []);
    let back = &rows.materials[0];
    assert_eq!(back.emissivity_at(T), Ok(0.8));
    assert_eq!(back.creep_rate_at(T), m.creep_rate_at(T));
    near(back.melting_temperature().unwrap(), 1723.15, 1e-12);
    // A material without them writes only the common columns.
    let mut plain = builtin::find("Steel").unwrap();
    plain.resistivity = None;
    let plain = csv::write_materials(&[plain]);
    assert_eq!(plain.lines().next().unwrap().split(',').count(), 12);
}

#[test]
fn insulators_and_conductors_are_told_apart() {
    let ptfe = builtin::find("PTFE").unwrap();
    near(ptfe.permittivity_at(T).unwrap(), 2.05, 1e-12);
    // 50 kV/mm.
    near(ptfe.dielectric_strength_at(T).unwrap(), 50_000.0, 1e-12);
    near(ptfe.loss_tangent_at(T).unwrap(), 2.8e-4, 1e-12);
    assert!(builtin::find("PA6").unwrap().loss_tangent_at(T).is_err());
    assert!(!ptfe.conducts_at(T));
    assert!(builtin::find("Copper Cu-ETP").unwrap().conducts_at(T));
    // A metal whose resistivity nobody gave conducts all the same.
    assert!(Material::new("Bare", Family::Metal).conducts_at(T));
    assert!(!Material::new("Bare", Family::Plastic).conducts_at(T));
}

#[test]
fn rubber_with_more_constants_needs_both_halves_of_a_pair() {
    let mut m = Material::new("Seal", Family::Other);
    m.rubber.m1 = mpa(0.6);
    // The exponent is missing, and the law says so.
    assert!(matches!(
        why(m.rubber_at(T)),
        DataError::PartMissing("Rubber, Ogden a1")
    ));
    m.rubber.a1 = number(1.5);
    m.rubber.m2 = mpa(-0.01);
    m.rubber.a2 = number(-2.0);
    let law = m.rubber_at(T).unwrap();
    assert_eq!(law.ogden, [[0.6, 1.5], [-0.01, -2.0]]);
    near(law.shear(), 0.5 * (0.9 + 0.02), 1e-12);
    // Neo-Hooke, with the constants of Yeoh beside it.
    m.rubber = Rubber {
        c10: mpa(0.4),
        c20: mpa(-0.01),
        c30: mpa(0.001),
        ..Rubber::default()
    };
    let law = m.rubber_at(T).unwrap();
    assert_eq!((law.c20, law.c30, law.shear()), (-0.01, 0.001, 0.8));
    m.rubber.c10 = mpa(-0.4);
    assert!(matches!(why(m.rubber_at(T)), DataError::NotPositive(_)));
}

#[test]
fn a_relaxation_leaves_something_and_comes_in_seconds() {
    let mut m = Material::new("Plastic", Family::Plastic);
    assert_eq!(why(m.relaxation_at(T)), DataError::NotGiven);
    m.relaxation.share1 = number(0.3);
    m.relaxation.time1 = Some(Value::constant(2.0, Unit::Minute));
    let law = m.relaxation_at(T).unwrap();
    assert_eq!(law.branches, [[0.3, 120.0]]);
    m.relaxation.share2 = number(0.7);
    m.relaxation.time2 = Some(Value::constant(1.0, Unit::Hour));
    assert_eq!(why(m.relaxation_at(T)), DataError::AboveOne(1.0));
}

#[test]
fn strength_at_speed_is_one_whole_law() {
    use crate::FastFlowAt;
    let mut m = metal();
    assert_eq!(why(m.fast_flow_at(T)), DataError::NotGiven);
    let speed = |v| Some(Value::constant(v, Unit::PerSecond));
    m.fast_flow.reference = speed(40.4);
    let missing = DataError::PartMissing(Slot::FastExponent.label());
    assert_eq!(why(m.fast_flow_at(T)), missing);
    m.fast_flow.exponent = number(5.0);
    let (reference, exponent) = (40.4, 5.0);
    let power = FastFlowAt::Power {
        reference,
        exponent,
    };
    assert_eq!(m.fast_flow_at(T), Ok(power));
    m.fast_flow.factor = number(0.014);
    assert_eq!(why(m.fast_flow_at(T)), DataError::TwoLaws);
    (m.fast_flow.reference, m.fast_flow.exponent) = (None, None);
    let log = |from| FastFlowAt::Log {
        factor: 0.014,
        from,
    };
    assert_eq!(m.fast_flow_at(T), Ok(log(1.0)));
    m.fast_flow.from = speed(0.002);
    assert_eq!(m.fast_flow_at(T), Ok(log(0.002)));
    // What was written is read again.
    let text = serde_json::to_string(&m).unwrap();
    assert_eq!(serde_json::from_str::<Material>(&text).unwrap(), m);
}
