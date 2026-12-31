// SPDX-License-Identifier: AGPL-3.0-or-later
//! Orders of taking apart by hand: a stack of plates with a screw and a knob,
//! and two hooks in a box.

use super::blocks::Piece;
use super::order::{find, Order, Part};
use super::{eased, Explosion};
use crate::product::ComponentId;
use glam::DVec3;

pub(super) type Bounds = [[f64; 3]; 2];

/// Plain blocks as the triangles of one part.
pub(super) fn piece(blocks: &[Bounds]) -> Piece {
    let mut tris = Vec::new();
    for [lo, hi] in blocks {
        let at = |k: usize| {
            let pick = |axis: usize| {
                if k >> axis & 1 == 0 {
                    lo[axis]
                } else {
                    hi[axis]
                }
            };
            DVec3::new(pick(0), pick(1), pick(2))
        };
        // Seen from outside, counter-clockwise.
        for [a, b, c, d] in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            tris.push([at(a), at(b), at(c)]);
            tris.push([at(a), at(c), at(d)]);
        }
    }
    Piece::new(tris).unwrap()
}

/// A plate of 100 x 60 with a square hole of 8 in its middle.
fn plate(from: f64, to: f64) -> Vec<Bounds> {
    vec![
        [[0.0, 0.0, from], [46.0, 60.0, to]],
        [[54.0, 0.0, from], [100.0, 60.0, to]],
        [[46.0, 0.0, from], [54.0, 26.0, to]],
        [[46.0, 34.0, from], [54.0, 60.0, to]],
    ]
}

fn part(id: ComponentId, blocks: &[Bounds]) -> Part {
    Part {
        id,
        piece: piece(blocks),
        fixed: false,
    }
}

const BASE: u64 = 1;
const GASKET: u64 = 2;
const COVER: u64 = 3;
const SCREW: u64 = 4;
const KNOB: u64 = 5;

fn stack() -> Order {
    let mut base = plate(10.0, 20.0);
    base.push([[0.0, 0.0, 0.0], [100.0, 60.0, 10.0]]);
    let screw = [
        [[46.0, 26.0, 12.0], [54.0, 34.0, 32.0]],
        [[43.0, 23.0, 32.0], [57.0, 37.0, 40.0]],
    ];
    let parts = [
        part(BASE, &base),
        part(GASKET, &plate(20.0, 22.0)),
        part(COVER, &plate(22.0, 32.0)),
        part(SCREW, &screw),
        part(KNOB, &[[[10.0, 20.0, 32.0], [20.0, 30.0, 42.0]]]),
    ];
    find(&parts, &[], &Vec::new(), None).unwrap()
}

#[test]
fn a_stack_comes_off_from_the_top_and_goes_together_backwards() {
    let order = stack();
    let got: Vec<_> = order.steps.iter().map(|s| (s.parts[0], s.by)).collect();
    let want = [(KNOB, 10.0), (SCREW, 30.0), (COVER, 10.0), (GASKET, 10.0)];
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(g.0 == w.0 && (g.1 - w.1).abs() < 1e-9, "{got:?}");
    }
    assert!(order.steps.iter().all(|s| s.along == [0.0, 0.0, 1.0]));
    assert!(order.locked.is_empty());

    let e = Explosion {
        id: 9,
        name: "Exploded.1".into(),
        steps: order.steps,
        with: order.with,
    };
    let up = |part, progress: &[f64]| e.movement(part, progress).point(DVec3::ZERO).z;
    let all = [1.0; 4];
    for (part, far) in [
        (BASE, 0.0),
        (GASKET, 10.0),
        (COVER, 20.0),
        (KNOB, 30.0),
        (SCREW, 50.0),
    ] {
        assert!((up(part, &all) - far).abs() < 1e-9, "{part}");
    }
    // One step and a half: the knob is off, the screw half way.
    let half = e.progress(1.5);
    assert_eq!(half, [1.0, 0.5, 0.0, 0.0]);
    assert!((up(KNOB, &half) - 10.0).abs() < 1e-9);
    assert!((up(SCREW, &half) - 15.0).abs() < 1e-9);
    assert_eq!(up(COVER, &half), 0.0);
    assert!((e.seconds() - 4.0).abs() < 1e-12);
    assert!((eased(0.5) - 0.5).abs() < 1e-12);
    assert_eq!((eased(0.0), eased(1.0)), (0.0, 1.0));
}

/// The first hook has its foot under the other and its arm above it: neither
/// comes out alone.
#[test]
fn parts_that_hold_each_other_go_together_and_are_opened_after() {
    let case = [
        [[-2.0, -2.0, 0.0], [22.0, 12.0, 2.0]],
        [[-2.0, -2.0, 2.0], [0.0, 12.0, 20.0]],
        [[20.0, -2.0, 2.0], [22.0, 12.0, 20.0]],
        [[0.0, -2.0, 2.0], [20.0, 0.0, 20.0]],
        [[0.0, 10.0, 2.0], [20.0, 12.0, 20.0]],
    ];
    let first = [
        [[0.0, 0.0, 2.0], [20.0, 10.0, 4.0]],
        [[0.0, 0.0, 4.0], [4.0, 10.0, 18.0]],
        [[4.0, 0.0, 14.0], [12.0, 10.0, 18.0]],
    ];
    let second = [
        [[4.0, 0.0, 4.0], [20.0, 10.0, 8.0]],
        [[4.0, 0.0, 8.0], [8.0, 10.0, 14.0]],
    ];
    let lid = [[[-2.0, -2.0, 20.0], [22.0, 12.0, 22.0]]];
    let mut parts = [
        part(1, &case),
        part(2, &first),
        part(3, &second),
        part(4, &lid),
    ];
    parts[0].fixed = true;
    let order = find(&parts, &[], &Vec::new(), Some(1.0)).unwrap();
    let went: Vec<_> = order.steps.iter().map(|s| s.parts.clone()).collect();
    assert_eq!(went[..2], [vec![4], vec![2, 3]], "{went:?}");
    assert_eq!(order.steps[1].along, [0.0, 0.0, 1.0]);
    assert!((order.steps[1].by - 19.0).abs() < 1e-9);
    // Out of the box they slide off each other, sideways.
    assert_eq!(went.len(), 3);
    assert_eq!(order.steps[2].parts.len(), 1);
    assert!(order.steps[2].along[1].abs() == 1.0);
    assert!(order.locked.is_empty());

    // Without the way out through the top nothing but the lid comes off it.
    parts[3].fixed = true;
    let order = find(&parts, &[], &Vec::new(), Some(1.0)).unwrap();
    assert!(order.steps.is_empty());
    assert_eq!(order.locked, [2, 3]);
}

/// A screw that goes along with its cover is in the file of the product.
#[test]
fn a_product_taken_apart_is_read_as_it_was_saved() {
    use crate::doc::Document;
    use crate::product::Product;
    let e = Explosion {
        id: 9,
        name: "Exploded.1".into(),
        steps: Vec::new(),
        with: [(5, 3), (12, 3)].into(),
    };
    let mut doc = Document::new_product("Cover".into());
    let own = doc.state.product.as_deref().unwrap().clone();
    let own = Product {
        explosions: vec![e],
        next_id: 13,
        ..own
    };
    doc.state.product = Some(own.into());
    let back = Document::read(&doc.to_json_at(None)).unwrap();
    assert_eq!(back.state, doc.state);
}
