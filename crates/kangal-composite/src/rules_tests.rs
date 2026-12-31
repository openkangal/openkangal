// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::order::{arrange, Count};
use crate::rules::{shares, Finding, Rules};
use crate::test_materials::{close, fabric, foam, thin_carbon};
use crate::{Laminate, Layer, Stack};

fn laminate(stack: &Stack) -> Laminate {
    Laminate::new(stack, &[thin_carbon(), fabric(), foam()]).unwrap()
}

fn found(written: &str, rules: Rules) -> Vec<Finding> {
    let stack = Stack::read(written, 0).unwrap();
    rules.check(&laminate(&stack)).unwrap()
}

#[test]
fn a_good_laminate_passes() {
    assert_eq!(found("[45/-45/0/90]s", Rules::default()), []);
    assert_eq!(found("[45/-45/0_2/~90]s", Rules::default()), []);
}

#[test]
fn each_rule_finds_its_fault() {
    let f = found("[45/-45/0/90/90/0/45/-45]", Rules::default());
    assert_eq!(
        f,
        [Finding::NotSymmetric {
            pairs: vec![[0, 7], [1, 6]]
        }]
    );

    let f = found("[45/45/0/90]s", Rules::default());
    let Finding::NotBalanced { angle, surplus } = f[0] else {
        panic!("{f:?}");
    };
    close(surplus, 4.0 * 0.125, 1e-9);
    assert_eq!((angle, f.len()), (45.0, 1));

    let f = found("[45/-45/0_5]s", Rules::default());
    assert!(matches!(f[0], Finding::ShareTooSmall { angle, .. } if angle == 90.0));
    assert!(matches!(f[1], Finding::ShareTooLarge { angle, .. } if angle == 0.0));
    let together = Finding::TooManyTogether {
        first: 2,
        count: 10,
        most: 4,
    };
    assert_eq!(f[2..], [together]);

    let f = found("[0/45/-45/90]s", Rules::default());
    assert_eq!(
        f,
        [
            Finding::OuterNot45 { layer: 0 },
            Finding::OuterNot45 { layer: 7 }
        ]
    );

    let near = Rules {
        neighbours: Some(60.0),
        ..Rules::default()
    };
    let f = found("[45/-45/0/90]s", near);
    assert_eq!(
        f.iter()
            .filter(|f| matches!(f, Finding::Neighbours { .. }))
            .count(),
        4
    );
}

#[test]
fn fabrics_count_in_both_directions() {
    let l = laminate(&Stack::new(vec![
        Layer::new(1, 45.0),
        Layer::new(1, 0.0),
        Layer::new(2, 0.0),
        Layer::new(1, 90.0),
        Layer::new(1, -45.0),
    ]));
    let s = shares(&l);
    assert_eq!(s.len(), 4);
    for (_, t) in &s {
        close(*t, 0.25, 1e-9);
    }
    // The core takes no part and a quarter turn of the weave is none.
    assert_eq!(Rules::default().check(&l).unwrap(), []);
}

#[test]
fn numbers_of_layers_become_a_good_order() {
    let count = |angle, layers| Count {
        material: 0,
        angle,
        layers,
    };
    let stack = arrange(&[
        count(0.0, 6),
        count(45.0, 4),
        count(-45.0, 4),
        count(90.0, 3),
    ]);
    assert_eq!(stack.layers.len(), 17);
    assert_eq!(Rules::default().check(&laminate(&stack)).unwrap(), []);
    let most = Rules {
        together: Some(1),
        ..Rules::default()
    };
    assert_eq!(
        most.check(&laminate(&stack)).unwrap(),
        [],
        "{}",
        stack.written(0)
    );
    assert!(arrange(&[]).layers.is_empty());
}
