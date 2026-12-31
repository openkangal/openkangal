// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of switching restraints and loads off and on.

use super::*;

fn item<T>(id: ItemId, what: T) -> Item<T> {
    Item {
        id,
        name: format!("Item {id}"),
        supports: Vec::new(),
        groups: Vec::new(),
        what,
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    }
}

fn analysis() -> Analysis {
    let mut a = Analysis::with_static_case();
    let study = &mut a.studies[0];
    study.restraints = vec![item(50, Restraint::Clamp)];
    study.loads = vec![item(51, Load::Pressure(1.0)), item(52, Load::Pressure(2.0))];
    a.next_id = 60;
    a
}

#[test]
fn what_is_off_is_kept_and_does_not_count() {
    let mut a = analysis();
    let before = a.clone();
    assert!(a.switch(&[51], false));
    assert!(!a.switch(&[51], false), "it is off already");
    let study = &a.studies[0];
    assert_eq!(study.loads.len(), 1);
    assert!(study.is_off(51) && study.holds(51));
    assert_eq!(a.is_switched_off(51), Some(true));
    assert_eq!(a.is_switched_off(52), Some(false));
    assert_eq!(a.is_switched_off(study.id), None);
    assert_eq!(a.name_of(51), Some("Item 51"));
    assert!(a.switch(&[51], true));
    // It comes back at the end, with its values.
    let loads = &a.studies[0].loads;
    assert_eq!(loads[1], before.studies[0].loads[0]);
}

#[test]
fn a_file_keeps_what_is_off() {
    let mut a = analysis();
    let plain = serde_json::to_string(&a).unwrap();
    assert!(!plain.contains("\"off\""));
    a.switch(&[50, 52], false);
    let text = serde_json::to_string(&a).unwrap();
    let back: Analysis = serde_json::from_str(&text).unwrap();
    assert_eq!(back.studies[0].off, a.studies[0].off);
    assert!(a.remove(&[52]));
    assert_eq!(a.is_switched_off(52), None);
    assert_eq!(a.is_switched_off(50), Some(true));
}
