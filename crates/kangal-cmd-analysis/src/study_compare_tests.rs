// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::analysis::{ItemId, StudyKind};
use crate::i18n::Lang;
use crate::units::NumberFormat;

fn told(a: &Analysis, first: ItemId, second: ItemId) -> Vec<Difference> {
    let f = NumberFormat::metric(3);
    let w = Words {
        f: &f,
        lang: Lang::default(),
    };
    let two = [first, second].map(|id| a.study(id).unwrap());
    differences(a, two, None, w)
}

/// A static case under 2 MPa and the same once more, by a template.
fn twice() -> (Analysis, ItemId, ItemId) {
    let mut a = Analysis::with_static_case();
    a.meshes[0].size = Some(5.0);
    let first = a.studies[0].id;
    for (base, what) in [("Clamp", None), ("Pressure", Some(Load::Pressure(2.0)))] {
        let (id, name) = a.name_new(base);
        let study = a.study_mut(first).unwrap();
        match what {
            Some(what) => study.loads.push(item(id, name, what)),
            None => study.restraints.push(item(id, name, Restraint::Clamp)),
        }
    }
    let t = a.template_of("Twice", &[first]);
    let second = a.bring(&t).unwrap().studies[0];
    (a, first, second)
}

fn item<T>(id: ItemId, name: String, what: T) -> Item<T> {
    Item {
        id,
        name,
        supports: Vec::new(),
        groups: Vec::new(),
        what,
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    }
}

#[test]
fn one_model_twice_shows_no_difference() {
    let (a, first, second) = twice();
    assert_eq!(told(&a, first, second), []);
    assert_eq!(told(&a, first, first), []);
}

/// Each change is told once, by what it is and with both values.
#[test]
fn what_was_changed_is_told() {
    let (mut a, first, second) = twice();
    let mesh = a.study(second).unwrap().mesh;
    a.mesh_mut(mesh).unwrap().size = Some(4.0);
    a.study_mut(second).unwrap().loads[0].what = Load::Pressure(3.0);
    let all = told(&a, first, second);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all[0].values[0].starts_with('5') && all[0].values[1].starts_with('4'));
    assert_eq!(all[1].what, "Pressure.1");
    let [was, is] = &all[1].values;
    assert!(was.contains('2') && is.contains('3'), "{was} {is}");
    // The other way round the values change places.
    let back = told(&a, second, first);
    assert_eq!(back[0].values[0], all[0].values[1]);
}

#[test]
fn what_only_one_has_or_is_switched_off_is_told() {
    let (mut a, first, second) = twice();
    let clamp = a.study_mut(second).unwrap().restraints.pop().unwrap();
    let all = told(&a, first, second);
    assert_eq!((all.len(), all[0].what.as_str()), (1, "Clamp.1"));
    assert_eq!(all[0].values[1], NOTHING);
    a.study_mut(second).unwrap().off.restraints.push(clamp);
    let all = told(&a, first, second);
    assert_eq!(all.len(), 1, "{all:?}");
}

/// Less apart than the decimals shown, and still no silence.
#[test]
fn a_difference_too_small_for_the_decimals_is_told() {
    let (mut a, first, second) = twice();
    a.study_mut(second).unwrap().loads[0].what = Load::Pressure(2.000_000_1);
    let all = told(&a, first, second);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_ne!(all[0].values[0], all[0].values[1]);
}

#[test]
fn two_kinds_are_told_apart_and_their_settings_only_within_one() {
    let mut a = Analysis::with_static_case();
    let first = a.studies[0].id;
    let mesh = a.meshes[0].id;
    let six = a.add_study(StudyKind::Frequency { modes: 6 }, mesh, None);
    let ten = a.add_study(StudyKind::Frequency { modes: 10 }, mesh, None);
    assert_eq!(told(&a, first, six).len(), 1);
    let all = told(&a, six, ten);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].values, ["6".to_owned(), "10".to_owned()]);
}

/// The last digit of a number is no difference, the next load in the list no
/// other load.
#[test]
fn neither_the_last_digit_nor_the_order_is_a_difference() {
    let (mut a, first, second) = twice();
    let (id, name) = a.name_new("Pressure");
    let more = item(id, name, Load::Pressure(7.0));
    a.study_mut(first).unwrap().loads.push(more.clone());
    let study = a.study_mut(second).unwrap();
    study.loads.insert(0, more);
    study.loads[1].what = Load::Pressure(2.0 * (1.0 + 1e-14));
    assert_eq!(told(&a, first, second), []);
}
