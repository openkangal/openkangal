// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plate 100 x 60 x 10 with holes, against versions of itself.

use super::*;
use std::f64::consts::PI;

fn item(
    kind: SeenKind,
    at: [f64; 3],
    size: f64,
    dir: [f64; 3],
    radius: f64,
    around: &[usize],
) -> Item {
    let seen = Seen {
        kind,
        at,
        dir,
        radius,
        size,
        of: 1,
        alike: 1,
        made: 0,
    };
    Item {
        seen,
        around: around.to_vec(),
    }
}

/// Faces x0, x1, y0, y1, z0, z1, then the holes `(x, y, radius)`.
fn plate(long: f64, holes: &[[f64; 3]]) -> Vec<Item> {
    let flat = |at, size, dir, around: &[usize]| item(SeenKind::Plane, at, size, dir, 0.0, around);
    let half = long / 2.0;
    let mut caps = vec![0, 1, 2, 3];
    caps.extend((0..holes.len()).map(|k| 6 + k));
    let mut out = vec![
        flat([0.0, 30.0, 5.0], 140.0, [-1.0, 0.0, 0.0], &[2, 3, 4, 5]),
        flat([long, 30.0, 5.0], 140.0, [1.0, 0.0, 0.0], &[2, 3, 4, 5]),
        flat(
            [half, 0.0, 5.0],
            2.0 * long + 20.0,
            [0.0, -1.0, 0.0],
            &[0, 1, 4, 5],
        ),
        flat(
            [half, 60.0, 5.0],
            2.0 * long + 20.0,
            [0.0, 1.0, 0.0],
            &[0, 1, 4, 5],
        ),
        flat(
            [half, 30.0, 0.0],
            2.0 * long + 120.0,
            [0.0, 0.0, -1.0],
            &caps,
        ),
        flat(
            [half, 30.0, 10.0],
            2.0 * long + 120.0,
            [0.0, 0.0, 1.0],
            &caps,
        ),
    ];
    for &[x, y, r] in holes {
        let around = [4, 5];
        out.push(item(
            SeenKind::Cylinder,
            [x, y, 5.0],
            2.0 * PI * r,
            [0.0, 0.0, 1.0],
            -r,
            &around,
        ));
    }
    out
}

/// The faces in the order `order` (old places).
fn shuffled(faces: &[Item], order: &[usize]) -> Vec<Item> {
    let place = |old: usize| order.iter().position(|&o| o == old).unwrap();
    let moved = |&o: &usize| Item {
        seen: faces[o].seen,
        around: faces[o].around.iter().map(|&k| place(k)).collect(),
    };
    order.iter().map(moved).collect()
}

const MIXED: [usize; 8] = [7, 3, 0, 6, 5, 1, 4, 2];
const TWO: [[f64; 3]; 2] = [[25.0, 30.0, 4.0], [75.0, 30.0, 4.0]];

/// Which old face each partner is, by its place before the mixing.
fn partner(m: &Match, order: &[usize]) -> Option<usize> {
    m.to.map(|j| order[j])
}

#[test]
fn another_order_changes_nothing() {
    let old = plate(100.0, &TWO);
    let all = matched(&old, &shuffled(&old, &MIXED), SURE);
    for (i, m) in all.iter().enumerate() {
        assert_eq!((m.verdict, partner(m, &MIXED)), (Verdict::Same, Some(i)));
    }
}

#[test]
fn a_moved_hole_and_a_longer_plate_are_proposed() {
    let old = plate(100.0, &TWO);
    let new = plate(110.0, &[[30.0, 30.0, 4.0], [75.0, 30.0, 4.0]]);
    let mut order = MIXED;
    for turn in 0..8 {
        order.rotate_left(1);
        order.swap(0, turn);
        let all = matched(&old, &shuffled(&new, &order), SURE);
        let told: Vec<_> = all.iter().map(|m| partner(m, &order)).collect();
        assert_eq!(told, (0..8).map(Some).collect::<Vec<_>>());
        assert_eq!(all[6].verdict, Verdict::Propose);
        assert!((all[6].score - 2.533).abs() < 1e-3, "{:?}", all[6]);
        assert!((all[6].margin - 13.467).abs() < 1e-3, "{:?}", all[6]);
        assert_eq!(all[1].verdict, Verdict::Propose);
        assert!((all[1].score - 0.327).abs() < 1e-3, "{:?}", all[1]);
        assert_eq!([all[0].verdict, all[7].verdict], [Verdict::Same; 2]);
    }
}

#[test]
fn a_hole_that_is_gone_is_not_taken_for_a_larger_one_elsewhere() {
    let new = plate(100.0, &[[75.0, 30.0, 4.0], [50.0, 50.0, 6.0]]);
    let all = matched(&plate(100.0, &TWO), &shuffled(&new, &MIXED), SURE);
    assert_eq!((all[6].verdict, all[6].to), (Verdict::Gone, None));
    assert_eq!(
        (all[7].verdict, partner(&all[7], &MIXED)),
        (Verdict::Same, Some(6))
    );
}

#[test]
fn two_as_near_as_each_other_are_asked_about() {
    let old = plate(100.0, &[[50.0, 30.0, 4.0]]);
    let new = plate(100.0, &[[46.0, 30.0, 4.0], [54.0, 30.0, 4.0]]);
    let all = matched(&old, &shuffled(&new, &MIXED), SURE);
    let hole = &all[6];
    assert_eq!((hole.verdict, hole.to), (Verdict::Ask, None));
    assert!(hole.margin < 1e-9, "{hole:?}");
    assert_eq!(hole.near.len(), 2);
    assert!((hole.near[0].1 - 1.621).abs() < 1e-3, "{hole:?}");
}

#[test]
fn a_boss_is_no_hole() {
    let (mut a, b) = (plate(100.0, &TWO), plate(100.0, &TWO));
    a[6].seen.radius = 4.0;
    assert_eq!(score(&a[6].seen, &b[6].seen), None);
    assert_eq!(matched(&a, &b, SURE)[6].verdict, Verdict::Gone);
}
