// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the tables of welds, joints and glue show.

use super::*;
use crate::analysis::{Connection, JointCondition, MotionValues, Origin, Side, Start, WeldValues};

fn connection(id: u64, name: &str, behaviour: Behaviour) -> Connection {
    Connection {
        id,
        name: name.into(),
        first: Side::default(),
        second: Side::default(),
        behaviour,
        line: Vec::new(),
        start: Start::Closed,
        reach: None,
        same_size: None,
        same_mesh: false,
        heat: Default::default(),
        contact_resistance: None,
        most_friction: None,
        wear: None,
        enters: None,
        on: true,
        origin: Origin::User,
        reason: String::new(),
        measured: None,
        bolt: None,
        alike: None,
    }
}

fn joint(connection: u64, detail: Option<JointDetail>) -> JointValue {
    JointValue {
        connection,
        at: [0.0; 3],
        force: [0.0; 3],
        moment: [0.0; 3],
        area: 0.0,
        pressure: 0.0,
        gap: 0.0,
        tension: None,
        state: JointCondition::Holding,
        detail,
        demands: Vec::new(),
        remarks: vec!["To be checked".into()],
    }
}

fn demand(what: &str, acting: f64, of: DemandOf) -> Demand {
    Demand {
        what: what.into(),
        acting,
        allowed: 100.0,
        of,
    }
}

fn texts(t: &Table) -> Vec<Vec<String>> {
    assert!(t.rows.iter().all(|r| r.len() == t.heads.len()));
    let row = |r: &Vec<Cell>| r.iter().map(|c| c.shown().to_owned()).collect();
    t.rows.iter().map(row).collect()
}

#[test]
fn welds_and_joints_have_their_rows() {
    let words = crate::test_words::words();
    let a = Analysis {
        connections: vec![
            connection(3, "Rib", Behaviour::Weld(WeldValues::default())),
            connection(4, "Pin", Behaviour::Joint(MotionValues::default())),
        ],
        ..Analysis::with_static_case()
    };
    let piece = |x, used| WeldPieceValue {
        at: [x, 0.0, 0.0],
        length: 5.0,
        force: [0.0, 30.0, 40.0],
        bending: 2.0,
        used: Some(used),
    };
    let seam = JointDetail::Weld {
        pieces: vec![piece(1.0, 0.2), piece(6.0, 0.7)],
        averaged_over: Some(8.0),
    };
    let turned = JointDetail::Motion {
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        motion: [0.0, 0.0, 0.0, std::f64::consts::PI, 0.0, 0.0],
        force: [0.0, 500.0, 0.0, 0.0, 0.0, 0.0],
    };
    let mut first = joint(3, Some(seam.clone()));
    first.demands = vec![
        demand("Small", 10.0, DemandOf::Force),
        demand("Large", 70.0, DemandOf::Stress),
    ];
    let joints = [first, joint(3, Some(seam)), joint(4, Some(turned))];

    assert_eq!(names(&a, &joints), ["Rib (1)", "Rib (2)", "Pin"]);
    let asked = texts(&demands(&words, &a, &joints));
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0][1], "Large", "what uses most stands first");
    let f = words.format;
    let seams = texts(&welds(&words, &a, &joints));
    assert_eq!(seams.len(), 2);
    assert_eq!(seams[0][1], "2");
    assert_eq!(seams[0][2], f.result_number(Q::Length, 6.0));
    assert_eq!(seams[0][5], format!("{}/mm", f.result(Q::Force, 50.0)));
    let moved = texts(&motions(&words, &a, &joints));
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0][5], f.result_number(Q::Real, 180.0));
    assert_eq!(moved[0][9], f.result_number(Q::Force, 500.0));
    // Said of all three, it stands once.
    let known = texts(&remarks(&words, &a, &joints));
    assert_eq!(known, [["To be checked", "Rib (1), Rib (2), Pin"]]);
    assert!(glue(&words, &a, &joints).rows.is_empty());
}

#[test]
fn the_report_says_the_values() {
    let words = crate::test_words::words();
    let weld = Behaviour::Weld(WeldValues::default());
    let throat = words.format.result(Q::Length, 4.0);
    assert!(values_said(&words, &weld).ends_with(&throat));
    assert_eq!(values_said(&words, &Behaviour::Bonded), "");
}
