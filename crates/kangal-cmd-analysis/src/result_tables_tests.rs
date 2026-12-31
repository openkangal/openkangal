// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of modes, balance, connections and bolts.

use super::*;
use crate::analysis::{BoltValues, Connection, JointCondition, Origin, Side, Start};

fn connection(id: u64, name: &str, behaviour: Behaviour) -> Connection {
    Connection {
        id,
        name: name.into(),
        first: Side::default(),
        second: Side::default(),
        behaviour,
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
        line: Vec::new(),
    }
}

fn joint(connection: u64, tension: Option<f64>, state: JointCondition) -> JointValue {
    JointValue {
        connection,
        at: [0.0; 3],
        // The third is only rounding.
        force: [0.0, 1200.0, 1e-7],
        moment: [2.0, 0.0, 0.0],
        area: 500.0,
        pressure: 3.5,
        gap: 0.02,
        tension,
        state,
        detail: None,
        demands: Vec::new(),
        remarks: Vec::new(),
    }
}

#[test]
fn bolts_stand_apart_from_the_faces_that_touch() {
    let format = NumberFormat::default();
    let words = crate::test_words::words();
    let bolt = BoltValues {
        preload: Some(25_000.0),
        ..Default::default()
    };
    let a = Analysis {
        connections: vec![
            connection(7, "Flange", Behaviour::Friction(0.2)),
            connection(8, "Bolt.1", Behaviour::Bolt(bolt)),
        ],
        ..Analysis::with_static_case()
    };
    let joints = [
        joint(7, None, JointCondition::PartlyOpen),
        joint(8, Some(26_000.0), JointCondition::Holding),
    ];
    let texts = |t: &Table| -> Vec<String> {
        assert!(t.rows.iter().all(|r| r.len() == t.heads.len()));
        t.rows[0].iter().map(|c| c.shown().to_owned()).collect()
    };
    let faces = connections(&words, &a, &joints);
    let own = texts(&faces);
    assert_eq!(faces.rows.len(), 1);
    assert_eq!(own[0], "Flange");
    assert_eq!(own[4], format.result_number(Q::Force, 1200.0));
    assert_eq!(own[5], format.result_number(Q::Force, 0.0));
    let bolted = bolts(&words, &a, &joints);
    assert_eq!(bolted.rows.len(), 1);
    assert_eq!(texts(&bolted)[1], format.result_number(Q::Force, 25_000.0));
    assert_eq!(texts(&bolted)[2], format.result_number(Q::Force, 26_000.0));
}

#[test]
fn a_mode_is_named_by_what_moves() {
    let lang = crate::test_words::words().lang;
    let mode = |participation, turning| ModeValue {
        frequency: 10.0,
        participation,
        turning: Some(turning),
    };
    let step = Step {
        displacement: vec![DVec3::new(0.1, 0.0, 1.0), DVec3::new(0.1, 0.0, -1.0)],
        ..Step::default()
    };
    let named = |m: ModeValue, key: &'static str| {
        let words = mode_words(lang, &m, None, Some(&step));
        let start = crate::i18n::tr(lang, key).split("{}").next().unwrap();
        assert!(!start.is_empty() && words.starts_with(start), "{words}");
        words
    };
    let moves = named(mode([0.0, 0.6, 0.0], [0.5, 0.0, 0.0]), "ana_mode_along");
    let turns = named(mode([0.02, 0.0, 0.0], [0.5, 0.0, 0.0]), "ana_mode_about");
    let bends = named(mode([0.0; 3], [0.0; 3]), "ana_mode_shape");
    assert!(moves != turns && turns != bends);
}

/// Loads that cancel each other leave no sum to compare with: the force that
/// does their work is, and a rest of a real size stays one.
#[test]
fn what_is_left_of_loads_that_cancel_is_rounding() {
    let of = |rest: f64| StaticValues {
        applied: Some([0.0; 3]),
        reaction: [rest, 0.0, 0.0],
        // 100 N over 0.02 mm.
        energy: Some(0.001),
        max_displacement: 0.02,
        ..StaticValues::default()
    };
    assert!(unbalanced(&of(1e-6)).unwrap().1 < 1e-6);
    assert!(unbalanced(&of(1.0)).unwrap().1 > 0.5);
    assert_eq!(unbalanced(&of(0.0)).unwrap(), (0.0, 0.0));
}
