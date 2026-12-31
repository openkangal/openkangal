// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of an analysis as parameters.

use super::*;
use crate::analysis::{Item, Restraint};

fn item<T>(id: ItemId, name: &str, what: T) -> Item<T> {
    Item {
        id,
        name: name.into(),
        supports: Vec::new(),
        groups: Vec::new(),
        what,
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    }
}

fn with(load: Load) -> Analysis {
    let mut a = Analysis::with_static_case();
    a.studies[0].loads.push(item(900, "Load.1", load));
    a
}

fn named(a: &Analysis, name: &str) -> AnalysisNumber {
    let all = a.own_numbers();
    let names: Vec<String> = all.iter().map(|n| n.row.name.clone()).collect();
    let found = all.into_iter().find(|n| n.row.name == name);
    found.unwrap_or_else(|| panic!("no {name} in {names:?}"))
}

#[test]
fn a_load_has_its_numbers_with_what_they_measure() {
    let mut a = with(Load::DistributedForce([0.0, 0.0, -100.0]));
    let down = named(&a, "Load.1\\Z");
    assert_eq!((down.row.value, down.quantity), (-100.0, Quantity::Force));
    assert!(a.set_own_number(&down.row.target, -250.0));
    let now = a.studies[0].loads[0].what;
    assert_eq!(now, Load::DistributedForce([0.0, 0.0, -250.0]));
    assert_eq!(
        a.own_number(&down.row.target),
        Some((-250.0, Quantity::Force))
    );
}

#[test]
fn a_temperature_goes_in_and_out_as_it_is_held() {
    let mut a = with(Load::FixedTemperature(20.0));
    let warm = named(&a, "Load.1\\value");
    assert_eq!(warm.quantity, Quantity::Temperature);
    assert!((warm.row.value - 293.15).abs() < 1e-9);
    assert!(a.set_own_number(&warm.row.target, 373.15));
    let Load::FixedTemperature(t) = a.studies[0].loads[0].what else {
        panic!("the load stays what it is");
    };
    assert!((t - 100.0).abs() < 1e-9);
}

#[test]
fn a_value_a_table_takes_the_place_of_is_not_offered() {
    let mut a = with(Load::HeatFlow(5.0));
    let flow = named(&a, "Load.1\\value").row.target;
    a.studies[0].loads[0].over_time = vec![[0.0, 1.0], [2.0, 4.0]];
    assert_eq!(a.own_number(&flow), None);
}

#[test]
fn settings_of_every_kind_can_be_given_and_wrong_ones_change_nothing() {
    for kind in StudyKind::all_new() {
        let mut a = Analysis::with_static_case();
        a.studies[0].kind = kind;
        let id = a.studies[0].id;
        for n in a.own_numbers() {
            if n.row.target.feature_id() == Some(FeatureId(id)) {
                assert!(
                    a.set_own_number(&n.row.target, n.row.value),
                    "{}",
                    n.row.name
                );
                assert_eq!(a.studies[0].kind, kind, "{}", n.row.name);
            }
        }
    }
    let mut a = Analysis::with_static_case();
    a.studies[0].kind = StudyKind::Frequency { modes: 6 };
    let modes = named(&a, &format!("{}\\modes", a.studies[0].name));
    assert_eq!(modes.row.kind, ParamKind::Integer);
    assert!(!a.set_own_number(&modes.row.target, 2.5));
    assert_eq!(a.studies[0].kind, StudyKind::Frequency { modes: 6 });
}

#[test]
fn an_element_size_is_given_where_there_was_none() {
    let mut a = Analysis::with_static_case();
    let size = ParamRef::feature(FeatureId(a.meshes[0].id), SIZE);
    assert_eq!(a.own_number(&size), None);
    assert!(!a.set_own_number(&size, 0.0));
    assert!(a.set_own_number(&size, 4.0));
    assert_eq!(a.own_number(&size), Some((4.0, Quantity::Length)));
    a.studies[0]
        .restraints
        .push(item(901, "Clamp.1", Restraint::Clamp));
    assert!(!a.set_own_number(&ParamRef::feature(FeatureId(901), "Clamp"), 1.0));
}
