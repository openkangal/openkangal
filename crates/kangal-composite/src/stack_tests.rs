// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::{CompositeError, Layer, Stack};

fn angles(text: &str) -> Vec<f64> {
    let s = Stack::read(text, 0).unwrap();
    s.layers.iter().map(|l| l.angle).collect()
}

#[test]
fn reads_what_people_write() {
    assert_eq!(angles("[0/90]"), [0.0, 90.0]);
    assert_eq!(angles("0/90"), [0.0, 90.0]);
    assert_eq!(angles("[0/90]s"), [0.0, 90.0, 90.0, 0.0]);
    assert_eq!(angles("[0 / ~90] S"), [0.0, 90.0, 0.0]);
    assert_eq!(angles("[±45/0_2]"), [45.0, -45.0, 0.0, 0.0]);
    assert_eq!(angles("[+-30]"), [30.0, -30.0]);
    assert_eq!(angles("[(0/90)_2/45]"), [0.0, 90.0, 0.0, 90.0, 45.0]);
    assert_eq!(
        angles("[0/45]_2s"),
        [0.0, 45.0, 0.0, 45.0, 45.0, 0.0, 45.0, 0.0]
    );
    assert_eq!(angles("[22.5/-22.5]"), [22.5, -22.5]);
    let two = Stack::read("[45/0:3/45]", 0).unwrap();
    assert_eq!(two.layers[1], Layer::new(2, 0.0));
}

#[test]
fn says_where_it_cannot_read() {
    let at = |text: &str| match Stack::read(text, 0) {
        Err(CompositeError::Written { at, .. }) => at,
        other => panic!("{text}: {other:?}"),
    };
    assert_eq!(at("[0/&]"), 3);
    assert_eq!(at("[0/90"), 5);
    assert_eq!(at("[0/90]t"), 6);
    assert_eq!(at("[~0/90]s"), 3);
    assert_eq!(at("[0/~90]"), 7);
    at("[0_0]");
    at("[(0/90)_9999]_9999");
    at("");
}

#[test]
fn writes_what_it_reads() {
    for text in [
        "[45/-45/0_2/90]s",
        "[0/~90]s",
        "[0/30/60]",
        "[0:2/90]",
        "[0]",
        "[0_2/45_3]",
    ] {
        assert_eq!(Stack::read(text, 0).unwrap().written(0), text);
    }
    assert_eq!(Stack::of(0, &[180.0, -90.0, -0.0]).written(0), "[0/~90]s");
}

#[test]
fn mirrored_with_and_without_middle() {
    let s = Stack::of(0, &[45.0, 0.0, 90.0]);
    assert_eq!(s.mirrored(false).layers.len(), 6);
    assert_eq!(s.mirrored(true).layers.len(), 5);
    assert!(s.mirrored(true).is_symmetric() && s.mirrored(false).is_symmetric());
    assert!(!s.is_symmetric());
    assert_eq!(s.flipped().flipped(), s);
}

fn with_names(text: &str) -> Result<Vec<f64>, CompositeError> {
    let named = [
        ("skin", "[45/-45]"),
        ("both", "[skin/0]s"),
        ("round", "[0/ring]"),
        ("ring", "round"),
    ];
    let named = named.map(|(name, laminate)| crate::NamedStack {
        name: name.into(),
        laminate: laminate.into(),
    });
    let own = Stack::read_with(text, 0, &named)?;
    Ok(own.layers.iter().map(|l| l.angle).collect())
}

#[test]
fn stacks_with_names_stand_in_others() {
    assert_eq!(
        with_names("[skin/0/skin]").unwrap(),
        [45.0, -45.0, 0.0, 45.0, -45.0]
    );
    assert_eq!(
        with_names("[skin_2/~90]s").unwrap(),
        [45.0, -45.0, 45.0, -45.0, 90.0, -45.0, 45.0, -45.0, 45.0]
    );
    assert_eq!(
        with_names("both").unwrap(),
        [45.0, -45.0, 0.0, 0.0, -45.0, 45.0]
    );
    assert_eq!(with_names("[skin@45]").unwrap(), [90.0, 0.0]);
    let twice = [0.0, 45.0, -45.0, 90.0, 0.0, 45.0, -45.0, 90.0];
    let all: Vec<f64> = twice.iter().chain(twice.iter().rev()).copied().collect();
    assert_eq!(with_names("[0/45/-45/90]_2s").unwrap(), all);
}

#[test]
fn a_ring_of_names_and_an_unknown_one_are_refused() {
    assert_eq!(with_names("ring"), Err(CompositeError::Ring("ring".into())));
    assert_eq!(
        with_names("[0/web]"),
        Err(CompositeError::UnknownStack("web".into()))
    );
}
