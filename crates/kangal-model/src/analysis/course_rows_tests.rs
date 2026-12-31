// SPDX-License-Identifier: AGPL-3.0-or-later
//! Courses in the schedules of described loads.

use super::super::forms::{Filled, RUNNING_GAP, TURNING_SURFACE};
use super::super::{Analysis, OverTime};
use super::*;

const AIR: f64 = 0.101_325;

fn disc() -> Item<Load> {
    let usual = Filled::usual(&TURNING_SURFACE);
    let (id, name) = Analysis::new().name_new("Turning Surface");
    Item {
        id,
        name,
        supports: Vec::new(),
        groups: Vec::new(),
        what: Load::Form(usual),
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    }
}

/// The speed comes from a shaft, temperature and pressure stay as typed.
#[test]
fn one_column_follows_and_the_others_stay() {
    let mut l = disc();
    let speeds = [[0.0, 0.0], [5.0, 9000.0]];
    assert!(follow(&mut l, Speed, &speeds, Moment::Last, true));
    assert_eq!(
        l.rows,
        [vec![0.0, 0.0, 293.15, AIR], vec![5.0, 9000.0, 293.15, AIR]]
    );
    // Then the air beside it, with times of its own and a jump.
    let warm = [[0.0, 300.0], [2.5, 400.0], [2.5, 600.0]];
    assert!(follow(&mut l, Temperature, &warm, Moment::Last, true));
    let own: Vec<[f64; 3]> = l.rows.iter().map(|r| [r[0], r[1], r[2]]).collect();
    assert_eq!(
        own,
        [
            [0.0, 0.0, 300.0],
            [2.5, 4500.0, 400.0],
            [2.5, 4500.0, 600.0],
            [5.0, 9000.0, 600.0]
        ]
    );
}

#[test]
fn a_steady_study_has_one_state() {
    let mut l = disc();
    let speeds = [[0.0, 0.0], [10.0, 9000.0]];
    assert!(follow(&mut l, Speed, &speeds, Moment::At(5.0), false));
    assert_eq!(l.rows, [vec![0.0, 4500.0, 293.15, AIR]]);
    // It has no flow to follow, and no temperature below nothing.
    assert!(!follow(&mut l, Flow, &speeds, Moment::Last, false));
    assert!(!follow(
        &mut l,
        Temperature,
        &[[0.0, -1.0]],
        Moment::Last,
        false
    ));
}

/// Every schedule fits the table its load asks for.
#[test]
fn schedules_have_the_columns_of_their_tables() {
    let gap = RUNNING_GAP.loads[0];
    let loads = [disc().what, Load::Form(Filled::usual(gap))];
    for l in loads {
        let mut item = disc();
        item.what = l;
        for q in quantities(&l) {
            assert!(
                follow(&mut item, *q, &[[0.0, 1.0], [1.0, 2.0]], Moment::Last, true),
                "{q:?}"
            );
        }
    }
    let kind = StudyKind::Form(Filled::usual(&RUNNING_GAP));
    assert!(has_schedule(kind, &loads[1]));
    assert!(!has_schedule(StudyKind::HeatSteady, &loads[0]));
    assert!(has_schedule(
        StudyKind::HeatOverTime(OverTime::USUAL),
        &loads[0]
    ));
}
