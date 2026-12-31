// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results that go to one restraint or load.

use super::super::forms::Filled;
use super::super::graph::check_inputs;
use super::super::{Item, Speeds, StudyKind};
use super::*;

/// A rolling and a plain bearing case, and a rotor on two shaft bearings:
/// their ids.
fn rotor() -> (Analysis, [ItemId; 3], [ItemId; 2]) {
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let bearings = [&ROLLING_BEARING, &PLAIN_BEARING];
    let made = bearings.map(|f| a.add_study(StudyKind::Form(Filled::usual(f)), mesh, None));
    let rotor = a.add_study(StudyKind::Rotor(Speeds::USUAL), mesh, None);
    let seat = Restraint::ShaftBearing {
        stiffness: 0.0,
        damping: 0.0,
        faster: None,
        uneven: None,
    };
    let seats = [(); 2].map(|()| {
        let (id, name) = a.name_new(seat.base());
        a.study_mut(rotor).unwrap().restraints.push(Item {
            id,
            name,
            supports: Vec::new(),
            groups: Vec::new(),
            what: seat,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
        id
    });
    (a, [made[0], made[1], rotor], seats)
}

fn from(a: &Analysis, rotor: ItemId, seat: ItemId) -> Option<ItemId> {
    a.study(rotor).unwrap().given_to(seat).map(|i| i.from)
}

/// Joined, a case goes to the bearings that have none; each can have its own.
#[test]
fn a_rotor_stands_on_several_calculated_bearings() {
    let (mut a, [ball, film, rotor], seats) = rotor();
    let study = a.study_mut(rotor).unwrap();
    study.give(seats[0], Some((ball, BEARING, 1.0)));
    a.join(film, rotor, BEARING).unwrap();
    assert_eq!(from(&a, rotor, seats[0]), Some(ball));
    assert_eq!(from(&a, rotor, seats[1]), Some(film));
    assert_eq!(a.links_hold(), Ok(()));
    assert_eq!(a.join(film, rotor, BEARING), Err("err_ana_join_there"));
    assert!(a
        .study(rotor)
        .unwrap()
        .is_placed_well(&a.study(rotor).unwrap().inputs[0]));
    // The bearing goes with what it was given, the wire with all of it.
    assert!(a.remove(&[seats[0]]));
    assert_eq!(a.study(rotor).unwrap().inputs.len(), 1);
    a.part(film, rotor, BEARING);
    assert!(a.study(rotor).unwrap().inputs.is_empty());
}

#[test]
fn a_copy_of_the_bearings_keeps_what_they_take() {
    let (mut a, [ball, _, rotor], seats) = rotor();
    a.join(ball, rotor, BEARING).unwrap();
    let mesh = a.studies[0].mesh;
    let second = a.add_study(StudyKind::Rotor(Speeds::USUAL), mesh, None);
    a.copy_conditions(rotor, second);
    let copy = a.study(second).unwrap();
    assert_eq!(copy.inputs.len(), 2);
    for r in &copy.restraints {
        assert!(!seats.contains(&r.id));
        assert_eq!(copy.given_to(r.id).unwrap().from, ball);
    }
    assert_eq!(a.links_hold(), Ok(()));
    // A static case has no shaft bearings, and takes nothing of them.
    let still = a.studies[0].id;
    a.copy_conditions(rotor, still);
    assert!(a.study(still).unwrap().inputs.is_empty());
}

/// What a file can have wrong: no place, a place that is not there, a case
/// that is no bearing, two for one bearing.
#[test]
fn a_link_that_goes_nowhere_is_refused() {
    let (a, [ball, film, rotor], seats) = rotor();
    let still = a.studies[0].id;
    let holds = |inputs: Vec<Input>| {
        let mut a = a.clone();
        a.study_mut(rotor).unwrap().inputs = inputs;
        check_inputs(&a.studies).is_ok()
    };
    let to = |from, to| Input {
        to,
        ..Input::new(from, BEARING)
    };
    assert!(holds(vec![to(ball, Some(seats[0]))]));
    assert!(!holds(vec![to(ball, None)]));
    assert!(!holds(vec![to(ball, Some(ball))]));
    assert!(!holds(vec![to(still, Some(seats[0]))]));
    assert!(!holds(vec![
        to(ball, Some(seats[0])),
        to(film, Some(seats[0]))
    ]));
}

#[test]
fn without_a_bearing_there_is_no_place_for_it() {
    let (mut a, [ball, _, rotor], seats) = rotor();
    assert!(a.remove(&seats));
    assert_eq!(a.join(ball, rotor, BEARING), Err("err_ana_join_no_place"));
    // Nor is a rotor offered as what goes on from a bearing.
    assert!(a.follows(ball, StudyKind::Rotor(Speeds::USUAL)).is_empty());
}
