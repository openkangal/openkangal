// SPDX-License-Identifier: AGPL-3.0-or-later
//! Courses of a network in the loads of other studies.

use super::super::forms::{Filled, CREEP_LIFE};
use super::super::{Analysis, OverTime};
use super::*;
use std::collections::BTreeMap;

fn network() -> (Analysis, ItemId, Values) {
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let id = a.add_study(StudyKind::Form(Filled::usual(&NETWORK)), mesh, None);
    let line = |name: &str, points: &[[f64; 2]]| (name.to_owned(), points.to_vec());
    let around = a.study(id).unwrap().kind.form().unwrap();
    let around = around.settings.get("around");
    let charts = BTreeMap::from([
        (
            "speed".to_owned(),
            vec![line("Shaft.1", &[[0.0, 0.0], [10.0, 50_000.0]])],
        ),
        (
            "metal".to_owned(),
            vec![line("Wheel", &[[0.0, 293.15], [10.0, 893.15]])],
        ),
        (
            "pressure".to_owned(),
            vec![line("Point 3", &[[0.0, around], [10.0, around + 0.2]])],
        ),
    ]);
    let v = FormValues {
        form: NETWORK.id.to_owned(),
        numbers: BTreeMap::new(),
        tables: BTreeMap::new(),
        charts,
        said: Vec::new(),
        step: 0,
        body: None,
        file: None,
    };
    (a, id, Values::Form(v))
}

fn load(a: &mut Analysis, study: ItemId, what: Load) -> ItemId {
    let (id, name) = a.name_new(what.base());
    a.study_mut(study).unwrap().loads.push(Item {
        id,
        name,
        supports: Vec::new(),
        groups: Vec::new(),
        what,
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    });
    id
}

const TURNING: Load = Load::Rotation {
    speed: 0.0,
    spin_up: 0.0,
    point: [0.0; 3],
    direction: [0.0, 0.0, 1.0],
};

fn follow(a: &mut Analysis, study: ItemId, net: ItemId, v: &Values) {
    let from = a.study(net).unwrap().clone();
    let study = a.study_mut(study).unwrap();
    for input in study.inputs.clone() {
        let points = course_points(v, input.course.as_ref().unwrap()).unwrap();
        study.follow_course(&input, &points, around(&from)).unwrap();
    }
}

#[test]
fn a_static_case_turns_as_fast_as_the_shaft_at_a_moment() {
    let (mut a, net, v) = network();
    let still = a.studies[0].id;
    let turn = load(&mut a, still, TURNING);
    let push = load(&mut a, still, Load::Pressure(0.0));
    let warm = load(&mut a, still, Load::Temperature(0.0));
    let study = a.study_mut(still).unwrap();
    let at = |i: Input| Input {
        moment: Moment::At(5.0),
        ..i
    };
    study.give_courses(turn, [at(Input::course(net, "speed", "Shaft.1", None))]);
    study.give_courses(push, [Input::course(net, "pressure", "Point 3", None)]);
    study.give_courses(warm, [at(Input::course(net, "metal", "Wheel", None))]);
    assert_eq!(a.links_hold(), Ok(()));
    follow(&mut a, still, net, &v);
    let study = a.study(still).unwrap();
    let Load::Rotation { speed, .. } = study.loads[0].what else {
        panic!()
    };
    assert_eq!(speed, 25_000.0);
    let Load::Pressure(p) = study.loads[1].what else {
        panic!()
    };
    assert!((p - 0.2).abs() < 1e-12);
    // 320 °C, free of stress at 20.
    let Load::Temperature(rise) = study.loads[2].what else {
        panic!()
    };
    assert!((rise - 300.0).abs() < 1e-9);
}

#[test]
fn heat_over_time_follows_the_whole_course() {
    let (mut a, net, v) = network();
    let mesh = a.studies[0].mesh;
    let heat = a.add_study(StudyKind::HeatOverTime(OverTime::USUAL), mesh, None);
    let gas = load(
        &mut a,
        heat,
        Load::Convection {
            film: 100.0,
            around: 20.0,
            film_over_time: false,
        },
    );
    let study = a.study_mut(heat).unwrap();
    study.give_courses(gas, [Input::course(net, "metal", "Wheel", None)]);
    assert_eq!(a.links_hold(), Ok(()));
    follow(&mut a, heat, net, &v);
    let own = &a.study(heat).unwrap().loads[0].over_time;
    assert_eq!(own.len(), 2);
    assert!((own[0][1] - 20.0).abs() < 1e-9 && (own[1][1] - 620.0).abs() < 1e-9);
}

/// 36 000 s are 10 h; half the speed gives a quarter of the stress.
#[test]
fn creep_takes_the_square_of_the_speed_over_hours() {
    let (mut a, net, _) = network();
    let mesh = a.studies[0].mesh;
    let kind = StudyKind::Form(Filled::usual(&CREEP_LIFE).with("loads", 1.0).unwrap());
    let creep = a.add_study(kind, mesh, None);
    let mut input = Input::course(net, "speed", "Shaft.1", None);
    input.factor = 50_000.0;
    input.course.as_mut().unwrap().into = Some("loads".into());
    let study = a.study_mut(creep).unwrap();
    assert!(study.lacks_course());
    study.inputs.push(input.clone());
    assert!(!study.lacks_course());
    assert_eq!(a.links_hold(), Ok(()));
    let study = a.study_mut(creep).unwrap();
    let points = [[0.0, 25_000.0], [36_000.0, 50_000.0]];
    study.follow_course(&input, &points, 0.0).unwrap();
    assert_eq!(study.course("loads"), &[[0.0, 0.25], [10.0, 1.0]]);
    // One state makes no table.
    assert!(study.follow_course(&input, &points[..1], 0.0).is_err());
}

#[test]
fn a_course_goes_only_where_it_fits_and_once() {
    let (mut a, net, _) = network();
    let still = a.studies[0].id;
    let turn = load(&mut a, still, TURNING);
    let speed = Input::course(net, "speed", "Shaft.1", Some(turn));
    let holds = |inputs: Vec<Input>| {
        let mut a = a.clone();
        a.study_mut(still).unwrap().inputs = inputs;
        a.links_hold().is_ok()
    };
    assert!(holds(vec![speed.clone()]));
    assert!(!holds(vec![speed.clone(), speed.clone()]));
    assert!(!holds(vec![Input::course(
        net,
        "pressure",
        "Point 3",
        Some(turn)
    )]));
    assert!(!holds(vec![Input::course(net, "speed", "Shaft.1", None)]));
    assert_eq!(a.join(net, still, COURSE), Err("err_ana_join_course"));
}

#[test]
fn a_value_at_a_moment() {
    let points = [[1.0, 10.0], [2.0, 20.0], [2.0, 50.0], [3.0, 60.0]];
    let at = |t| course_at(&points, Moment::At(t)).unwrap();
    assert_eq!(
        [at(0.0), at(1.5), at(2.0), at(9.0)],
        [10.0, 15.0, 50.0, 60.0]
    );
    assert_eq!(course_at(&points, Moment::Last), Some(60.0));
    assert_eq!(course_at(&[], Moment::Last), None);
}
