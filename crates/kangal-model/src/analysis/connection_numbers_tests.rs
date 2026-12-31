// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of connections as parameters.

use super::*;
use crate::analysis::{BoltValues, MotionValues, Origin, Side, WeldValues};

fn connection(id: ItemId, behaviour: Behaviour, alike: Option<ItemId>) -> Connection {
    Connection {
        id,
        name: format!("Connection.{id}"),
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
        alike,
    }
}

fn bolt(id: ItemId, preload: f64) -> Connection {
    let values = BoltValues {
        preload: Some(preload),
        ..BoltValues::default()
    };
    connection(id, Behaviour::Bolt(values), Some(1))
}

fn with(connections: Vec<Connection>) -> Analysis {
    Analysis {
        connections,
        ..Analysis::with_static_case()
    }
}

#[test]
fn bolts_alike_are_tightened_together() {
    let mut a = with(vec![bolt(1, 5e3), bolt(2, 5e3), bolt(3, 8e3)]);
    let rows = a.connection_numbers();
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    // The third is alike but tightened by its own value.
    assert_eq!(
        names,
        ["Connection.1\\Preload (N)", "Connection.3\\Preload (N)"]
    );
    assert!(a.set_connection_number(&rows[0].target, 6e3));
    let preloads = a.connections.iter().map(|c| match c.behaviour {
        Behaviour::Bolt(b) => b.preload.unwrap_or(0.0),
        _ => 0.0,
    });
    assert_eq!(preloads.collect::<Vec<_>>(), [6e3, 6e3, 8e3]);
    assert_eq!(a.connection_number(&rows[0].target), Some(6e3));
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
    let weld = connection(4, Behaviour::Weld(WeldValues::default()), None);
    let mut a = with(vec![weld]);
    let throat = a.connection_numbers().remove(0);
    assert_eq!((throat.kind, throat.value), (ParamKind::Length, 4.0));
    let before = a.clone();
    assert!(!a.set_connection_number(&throat.target, 0.0));
    let gone = ParamRef::feature(FeatureId(9), "Throat");
    assert!(!a.set_connection_number(&gone, 5.0));
    assert_eq!(a, before);
}

#[test]
fn a_driven_turn_is_an_angle_and_a_free_motion_no_number() {
    let mut hinge = MotionValues::default();
    assert!(with(vec![connection(5, Behaviour::Joint(hinge), None)])
        .connection_numbers()
        .is_empty());
    hinge.motions[3] = Motion::Driven(0.1);
    let mut set_apart = connection(5, Behaviour::Joint(hinge), None);
    set_apart.start = Start::Gap(0.2);
    let rows = with(vec![set_apart]).connection_numbers();
    let kinds: Vec<_> = rows.iter().map(|r| (r.kind, r.value)).collect();
    assert_eq!(kinds, [(ParamKind::Angle, 0.1), (ParamKind::Length, 0.2)]);
}
