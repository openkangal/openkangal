// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored connections: checks, ids and the file form.

use super::*;

fn side(body: u64, faces: &[usize]) -> Side {
    vec![BodyFaces {
        body,
        faces: faces.to_vec(),
    }]
}

fn bonded(a: Side, b: Side) -> Connection {
    Connection {
        id: ConnectionId(0),
        name: "Foot - Base".into(),
        kind: ConnectionKind::Bonded,
        a,
        b,
        on: true,
        settings: Settings::default(),
        origin: Origin::User,
        reason: String::new(),
        measured: None,
    }
}

fn bolt() -> Connection {
    Connection {
        kind: ConnectionKind::Bolted(BoltData {
            origin: DVec3::new(1.0, 2.0, 0.1 + 0.2),
            axis: DVec3::NEG_Z,
            diameter: 10.0,
            clamped_length: 22.0,
            bearing: [8.0, 9.0],
            threaded_hole: false,
            fasteners: vec![7, 8],
            clamped: vec![1, 2],
        }),
        settings: Settings {
            preload: Some(25_000.0),
            ..Settings::default()
        },
        ..bonded(side(1, &[4]), side(2, &[0]))
    }
}

#[test]
fn ids_are_never_given_twice() {
    let mut set = ConnectionSet::default();
    let a = set.add(bonded(side(1, &[0]), side(2, &[1]))).unwrap();
    let b = set.add(bolt()).unwrap();
    assert_ne!(a, b);
    assert!(set.remove(b).is_some());
    let c = set.add(bolt()).unwrap();
    assert!(c > b);
    assert_eq!(set.remove(b), None);
}

#[test]
fn what_cannot_be_used_is_refused_and_changes_nothing() {
    let mut set = ConnectionSet::default();
    let same = bonded(side(1, &[0]), side(1, &[1]));
    assert_eq!(set.add(same), Err(ConnectionError::SameBody(1)));
    let empty = bonded(side(1, &[]), side(2, &[1]));
    assert_eq!(set.add(empty), Err(ConnectionError::EmptySide));
    let id = set.add(bonded(side(1, &[0]), side(2, &[1]))).unwrap();
    let before = set.clone();
    assert_eq!(
        set.change(id, |c| c.settings.preload = Some(10.0)),
        Err(ConnectionError::PreloadWithoutBolt)
    );
    assert!(set
        .change(id, |c| c.settings.conductance = Some(f64::NAN))
        .is_err());
    assert_eq!(set, before);
    set.change(id, |c| c.on = false).unwrap();
    assert_eq!(set.active().count(), 0);
    assert_eq!(set.all().len(), 1);
}

#[test]
fn a_set_reads_back_as_it_was_written() {
    let mut set = ConnectionSet::default();
    set.add(bolt()).unwrap();
    let mut soft = bonded(side(1, &[0, 3]), side(2, &[1]));
    soft.kind = ConnectionKind::Sliding;
    soft.settings.stiffness = Some(Stiffness {
        normal: 1e5,
        tangential: 0.0,
    });
    soft.measured = Some(Measured {
        area: 1.0 / 3.0,
        gap: [-0.01, 0.02],
    });
    set.add(soft).unwrap();
    let text = serde_json::to_string(&set).unwrap();
    let back: ConnectionSet = serde_json::from_str(&text).unwrap();
    assert_eq!(back, set);
}
