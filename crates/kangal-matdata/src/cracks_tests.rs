// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of toughness and crack growth.

use crate::*;

const T: f64 = ROOM_TEMPERATURE;

fn near(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} instead of {b}");
}

#[test]
fn steel_grows_as_the_rules_for_welds_say() {
    let m = builtin::find("Steel S355").unwrap();
    let g = m.crack_growth_at(T).unwrap();
    // The same rule in N and mm: 5.21e-13, and 171 and 63 N/mm^1.5.
    near(g.factor, 5.21e-13, 2e-3);
    near(g.threshold, 170.8, 1e-3);
    near(g.least_threshold, 63.2, 1e-3);
    assert_eq!((g.exponent, g.ratio_weight), (3.0, None));
}

#[test]
fn only_what_the_rule_covers_has_it() {
    let has = |name: &str| builtin::find(name).unwrap().has(Property::CrackGrowth);
    for name in [
        "Steel S235",
        "Steel C45",
        "Stainless steel 304",
        "Aluminium 7075-T6",
    ] {
        assert!(has(name), "{name}");
    }
    // No grade, too strong, not a metal.
    for name in ["Steel", "Steel S690", "Aluminium nitride", "PEEK"] {
        assert!(!has(name), "{name}");
    }
    // A third of the stiffness: 27 times as fast.
    let m = builtin::find("Aluminium 6061-T6").unwrap();
    let ratio = m.isotropic_at(T).unwrap().0 / 207_000.0;
    let steel = builtin::find("Steel S235")
        .unwrap()
        .crack_growth_at(T)
        .unwrap();
    let own = m.crack_growth_at(T).unwrap();
    near(own.factor * ratio.powi(3), steel.factor, 1e-9);
    assert_eq!(m.quality(Property::CrackGrowth), Some(Quality::Estimated));
}

#[test]
fn a_study_of_cracks_names_what_is_missing() {
    let needs = Needs::of(StudyKind::Crack);
    let missing = |name: &str, needs: &Needs| {
        let m = builtin::find(name).unwrap();
        let r = m.check_for(needs, TemperatureRange::default());
        r.missing.iter().map(|e| e.property).collect::<Vec<_>>()
    };
    assert_eq!(missing("Aluminium 7075-T6", &needs), []);
    assert_eq!(missing("Steel", &needs), [Property::FractureToughness]);
    let grows = needs.require(Property::CrackGrowth);
    assert_eq!(missing("Steel S690", &grows).len(), 2);
}

#[test]
fn a_threshold_does_not_rise_with_the_load_ratio() {
    let mut m = builtin::find("Steel S355").unwrap();
    let high = Value::constant(9.0, Unit::MPaSqrtM);
    m.set_slot(Slot::CrackLeastThreshold, Some(high)).unwrap();
    assert_eq!(
        m.crack_growth_at(T).unwrap_err().error,
        DataError::ThresholdRises
    );
    m.set_slot(Slot::CrackLeastThreshold, None).unwrap();
    let g = m.crack_growth_at(T).unwrap();
    assert_eq!(g.threshold, g.least_threshold);
}

#[test]
fn a_file_without_cracks_stays_without() {
    let text = serde_json::to_string(&builtin::find("Steel").unwrap()).unwrap();
    assert!(!text.contains("crack"), "{text}");
}
