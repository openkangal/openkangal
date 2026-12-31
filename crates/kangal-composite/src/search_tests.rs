// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::typical::typical;

fn counts(of: &[(f64, usize)]) -> Vec<Count> {
    let one = |(angle, layers): &(f64, usize)| Count {
        material: 0,
        angle: *angle,
        layers: *layers,
    };
    of.iter().map(one).collect()
}

fn number(stack: &Stack, angle: f64) -> usize {
    let own = stack.layers.iter();
    own.filter(|l| same_direction(l.angle, angle)).count()
}

#[test]
fn twenty_layers_find_an_order() {
    // In the half: five of 0, two of each 45, one of 90.
    let asked = counts(&[(0.0, 10), (45.0, 4), (-45.0, 4), (90.0, 2)]);
    let stack = ordered(&asked, &typical(), &Rules::default())
        .unwrap()
        .unwrap();
    let found = [0.0, 45.0, -45.0, 90.0].map(|a| number(&stack, a));
    assert_eq!(found, [10, 4, 4, 2]);
    let laminate = Laminate::new(&stack, &typical()).unwrap();
    assert_eq!(Rules::default().check(&laminate).unwrap(), Vec::new());
}

/// Nine of 0 in the half, held apart by one of each 45 alone.
#[test]
fn the_rules_without_which_there_is_an_order_are_named() {
    let asked = counts(&[(0.0, 18), (45.0, 2), (-45.0, 2)]);
    let none = ordered(&asked, &typical(), &Rules::default()).unwrap();
    let Err(NoOrder::Rules(blamed)) = none else {
        panic!("{none:?}");
    };
    assert!(blamed.contains(&Rule::Together));
    assert!(!blamed.contains(&Rule::Neighbours));
}

#[test]
fn two_odd_numbers_cannot_be_symmetric() {
    let asked = counts(&[(0.0, 3), (90.0, 3)]);
    let none = ordered(&asked, &typical(), &Rules::default()).unwrap();
    assert_eq!(none, Err(NoOrder::Odd(vec![0.0, 90.0])));
    let free = Rules {
        symmetric: false,
        outer_45: false,
        ..Rules::default()
    };
    let stack = ordered(&asked, &typical(), &free).unwrap().unwrap();
    assert_eq!(stack.layers.len(), 6);
}
