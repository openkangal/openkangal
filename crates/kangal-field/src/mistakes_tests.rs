// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two elements with fields whose mistakes are worked out by hand.

use super::*;

const NODES: [V3; 5] = [
    [0.0; 3],
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
    [1.0, 1.0, 1.0],
];
/// They share the face with the corners 1, 2 and 3.
const TETS: [[u32; 4]; 2] = [[0, 1, 2, 3], [1, 4, 2, 3]];

struct Two {
    own: [Option<Local>; 2],
    edge: Edge,
}

impl Solved for Two {
    fn elements(&self) -> usize {
        2
    }
    fn nodes(&self, t: usize) -> [u32; 4] {
        TETS[t]
    }
    fn place(&self, node: u32) -> V3 {
        NODES[node as usize]
    }
    fn local(&self, t: usize) -> Option<Local> {
        self.own[t]
    }
    fn edge(&self, _: usize, _: [u32; 3], _: Option<usize>) -> Edge {
        self.edge
    }
}

fn flow(v: V3, strength: f64) -> Option<Local> {
    Some(Local {
        flowing: Some(Flowing {
            flow: [[v, [0.0; 3]]; 4],
            strength,
            source: [0.0; 2],
        }),
        ..Local::default()
    })
}

fn turning(t: usize, of: impl Fn(V3) -> V3) -> Option<Turning> {
    let field = TETS[t].map(|v| [of(NODES[v as usize]), [0.0; 3]]);
    Some(Turning {
        field,
        stiffness: 2.0,
    })
}

#[track_caller]
fn close(value: f64, wanted: f64) {
    assert!((value - wanted).abs() < 1e-12, "{value} is not {wanted}");
}

#[test]
fn a_flow_that_jumps_counts_on_both_sides() {
    let two = Two {
        own: [flow([1.0, 0.0, 0.0], 2.0), flow([0.0; 3], 2.0)],
        edge: Edge::Held,
    };
    // ½ hF / b times (n · F)² times the area: ½ √2 / 2 · 1/3 · √3/2.
    let wanted = 0.25 * 2f64.sqrt() * 3f64.sqrt() / 6.0;
    let found = mistakes(&two);
    close(found[0], wanted);
    close(found[1], wanted);
    // An even flow has no mistakes but at the outside, where it may not go.
    let even = Two {
        own: [flow([1.0, 0.0, 0.0], 2.0); 2],
        edge: Edge::Held,
    };
    assert_eq!(mistakes(&even), [0.0; 2]);
    let free = Two {
        edge: Edge::Free,
        ..even
    };
    // Of the first element the side across X: √2 / 2 · 1 · 1/2.
    close(mistakes(&free)[0], 0.25 * 2f64.sqrt());
}

#[test]
fn a_flow_beside_nothing_ends_at_the_edge() {
    let two = Two {
        own: [flow([1.0, 0.0, 0.0], 2.0), None],
        edge: Edge::Free,
    };
    let found = mistakes(&two);
    // The slanted side, whole, and the one across X.
    let slanted = 0.5 * 2f64.sqrt() * 3f64.sqrt() / 6.0;
    close(found[0], slanted + 0.25 * 2f64.sqrt());
    assert_eq!(found[1], 0.0);
}

/// `H = (-y, x, 0) / 2` turns round an even current of 1 along Z.
#[test]
fn a_field_that_turns_round_its_current_has_no_mistakes() {
    let round = |p: V3| [-0.5 * p[1], 0.5 * p[0], 0.0];
    let own = |current: f64| {
        [0, 1].map(|t| {
            Some(Local {
                turning: turning(t, round),
                given: [[0.0, 0.0, current], [0.0; 3]],
                ..Local::default()
            })
        })
    };
    let good = Two {
        own: own(1.0),
        edge: Edge::Held,
    };
    mistakes(&good).iter().for_each(|e| close(*e, 0.0));
    // Without the current: h² / X · V = 2 / 2 · 1/6 and 2 / 2 · 1/3.
    let bare = Two {
        own: own(0.0),
        edge: Edge::Held,
    };
    let found = mistakes(&bare);
    close(found[0], 1.0 / 6.0);
    close(found[1], 1.0 / 3.0);
}

#[test]
fn the_current_may_be_a_flow_and_the_edge_may_have_a_law() {
    let along = |p: V3| [0.0, p[0], 0.0];
    let up = [[0.0, 0.0, 1.0], [0.0; 3]];
    let own = |t| {
        Some(Local {
            turning: turning(t, along),
            flowing: Some(Flowing {
                flow: [up; 4],
                strength: 1.0,
                source: [0.0; 2],
            }),
            given: Pair::default(),
        })
    };
    let two = Two {
        own: [own(0), own(1)],
        edge: Edge::Held,
    };
    mistakes(&two).iter().for_each(|e| close(*e, 0.0));
    // A law that asks for nothing where the field is not nothing.
    let lacks = Two {
        edge: Edge::Turned([Pair::default(); 3]),
        ..two
    };
    assert!(mistakes(&lacks).iter().all(|e| *e > 0.05));
}

#[test]
fn a_linear_field_is_squared_exactly() {
    // x over the unit triangle: ∫ x² = 1/12 of an area of 1/2.
    let x = [0.0, 1.0, 0.0].map(|v| [[v, 0.0, 0.0], [0.0; 3]]);
    close(mean_square(&x), 1.0 / 6.0);
    let x = [0.0, 1.0, 0.0, 0.0].map(|v| [[v, 0.0, 0.0], [0.0; 3]]);
    // ∫ x² = 1/60 of a volume of 1/6.
    close(mean_square(&x), 0.1);
}
