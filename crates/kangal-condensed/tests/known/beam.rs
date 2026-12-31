// SPDX-License-Identifier: AGPL-3.0-or-later
//! A free beam 1000 long, 20 by 10, that bends over the 10, whole and as two
//! halves joined at their ends.

use crate::assert_near;
use kangal_condensed::{
    condense, join, rest_inside, swings, too_high, CondenseError, Condensed, Full, Member, Motions,
    Part, Request, Way,
};
use kangal_linsolve::{never, Coo, Csr};
use std::f64::consts::TAU;

const LENGTH: f64 = 1000.0;
/// `E I`, and the mass of a mm.
const STIFF: f64 = 210_000.0 * 20.0 * 1000.0 / 12.0;
const HEAVY: f64 = 7.85e-9 * 200.0;
/// The first five that bend it, Hz.
const WHOLE: [f64; 5] = [53.1660, 146.5543, 287.3059, 474.9345, 709.4795];

/// `count` pieces, a way and a turn at each end of each.
fn beam(count: usize, length: f64) -> [Csr; 2] {
    let l = length / count as f64;
    let k = [
        [12.0, 6.0 * l, -12.0, 6.0 * l],
        [6.0 * l, 4.0 * l * l, -6.0 * l, 2.0 * l * l],
        [-12.0, -6.0 * l, 12.0, -6.0 * l],
        [6.0 * l, 2.0 * l * l, -6.0 * l, 4.0 * l * l],
    ];
    let m = [
        [156.0, 22.0 * l, 54.0, -13.0 * l],
        [22.0 * l, 4.0 * l * l, 13.0 * l, -3.0 * l * l],
        [54.0, 13.0 * l, 156.0, -22.0 * l],
        [-13.0 * l, -3.0 * l * l, -22.0 * l, 4.0 * l * l],
    ];
    let size = 2 * count + 2;
    let mut out = [Coo::new(size, size), Coo::new(size, size)];
    for e in 0..count {
        for (i, j) in (0..16).map(|n| (n / 4, n % 4)) {
            out[0].push(2 * e + i, 2 * e + j, STIFF / l.powi(3) * k[i][j]);
            out[1].push(2 * e + i, 2 * e + j, HEAVY * l / 420.0 * m[i][j]);
        }
    }
    out.map(|c| c.to_csr())
}

fn rows(which: &[usize], size: usize) -> Csr {
    let mut out = Coo::new(which.len(), size);
    for (r, c) in which.iter().enumerate() {
        out.push(r, *c, 1.0);
    }
    out.to_csr()
}

/// Half of it, with both its ends kept.
fn half() -> Part {
    let [stiffness, mass] = beam(20, 0.5 * LENGTH);
    let size = stiffness.nrows;
    Part {
        stiffness,
        mass,
        kept: rows(&[0, 1, size - 2, size - 1], size),
    }
}

/// Going across and turning about its first end.
fn rigid(nodes: usize, l: f64) -> Vec<Vec<f64>> {
    let across = (0..2 * nodes).map(|i| [1.0, 0.0][i % 2]);
    let turning = (0..2 * nodes).map(|i| [l * (i / 2) as f64, 1.0][i % 2]);
    vec![across.collect(), turning.collect()]
}

fn made(way: Way, count: usize, rigid: &[Vec<f64>]) -> Condensed {
    let request = Request {
        way,
        motions: Motions::Count(count),
        rigid,
        loads: &[],
        memory: usize::MAX,
        stopped: &never,
    };
    condense(&half(), &request).unwrap()
}

/// How far the first five of two joined halves are too high, as a part.
fn too_high_by(half: &Condensed) -> [f64; 5] {
    let own = half.size() - 4;
    // The ends 0, 1 and 2 have the numbers 0 to 5, then come the motions.
    let numbers = [0, 1].map(|k| -> Vec<usize> {
        let ends = 2 * k..2 * k + 4;
        ends.chain(6 + k * own..6 + (k + 1) * own).collect()
    });
    let members = numbers.each_ref().map(|numbers| Member {
        stiffness: &half.stiffness,
        mass: &half.mass,
        numbers,
    });
    let [k, m] = join(6 + 2 * own, &members).unwrap();
    let (squares, _) = swings(&k, &m).unwrap();
    std::array::from_fn(|i| squares[i + 2].sqrt() / TAU / WHOLE[i] - 1.0)
}

#[test]
fn the_whole_beam_has_the_known_frequencies() {
    let [k, m] = beam(40, LENGTH);
    let full = |a: &Csr| Full {
        size: a.nrows,
        values: a.to_dense(),
    };
    let (squares, _) = swings(&full(&k), &full(&m)).unwrap();
    for (square, want) in squares[2..].iter().zip(WHOLE) {
        assert_near(square.sqrt() / TAU, want, 1e-4);
    }
}

#[test]
fn two_halves_with_their_ends_held_are_as_much_too_high_as_known() {
    let known = [
        (2, [8.1e-5, 4.4e-4, 7.4e-3, 1.0e-2, 2.4e-2]),
        (4, [1.1e-5, 6.6e-5, 6.7e-4, 8.1e-4, 1.5e-3]),
    ];
    for (count, want) in known {
        let own = made(Way::Held, count, &[]);
        assert_eq!((own.kept, own.size()), (4, 4 + count));
        for (got, want) in too_high_by(&own).into_iter().zip(want) {
            // `WHOLE` is given to 1e-6 of itself.
            assert_near(got, want, 0.1 * want + 1e-6);
        }
        assert!(own.left_out.unwrap() > *own.squares.last().unwrap());
        // The motions stand by themselves in the stiffness, and all the mass is there.
        for i in 0..count {
            let square = own.squares[i];
            assert_near(own.stiffness.at(4 + i, 4 + i), square, 1e-9 * square);
            for j in 0..4 {
                assert!(own.stiffness.at(j, 4 + i).abs() < 1e-7 * own.stiffness.at(0, 0));
            }
        }
        let mut across = vec![0.0; 4 + count];
        (across[0], across[2]) = (1.0, 1.0);
        let felt = own.mass.times(&across);
        assert_near(felt[0] + felt[2], 0.5 * HEAVY * LENGTH, 1e-9);
    }
}

#[test]
fn free_motions_and_what_the_others_do_at_rest_come_nearer() {
    let own = made(Way::Free, 4, &rigid(21, 25.0));
    assert_eq!(own.size(), 4 + 2 + 4);
    assert_eq!(own.squares[..2], [0.0, 0.0]);
    let most = [2e-6, 1e-6, 1.5e-6, 1.5e-6, 1e-5];
    for (got, most) in too_high_by(&own).into_iter().zip(most) {
        assert!(got.abs() < most, "{got}");
    }
}

#[test]
fn a_part_that_can_still_float_and_wrong_motions_are_refused() {
    let mut part = half();
    part.kept = rows(&[0], part.size());
    let request = Request {
        way: Way::Free,
        motions: Motions::Count(2),
        rigid: &rigid(21, 25.0),
        loads: &[],
        memory: usize::MAX,
        stopped: &never,
    };
    assert_eq!(condense(&part, &request).unwrap_err(), CondenseError::Loose);
    let bent = [vec![1.0; 42]];
    let wrong = Request {
        rigid: &bent,
        ..request
    };
    assert!(matches!(
        condense(&half(), &wrong).unwrap_err(),
        CondenseError::BadInput(_)
    ));
    let small = Request {
        memory: 10,
        way: Way::Held,
        ..request
    };
    assert!(matches!(
        condense(&half(), &small).unwrap_err(),
        CondenseError::TooLarge(_)
    ));
}

/// A force in the middle of the half, its ends held: `F l³ / (192 E I)`.
#[test]
fn a_load_inside_keeps_its_way_at_rest() {
    let part = half();
    let mut load = vec![0.0; part.size()];
    load[20] = 10.0;
    let loads = [load.clone()];
    let request = Request {
        way: Way::Held,
        motions: Motions::Count(2),
        rigid: &[],
        loads: &loads,
        memory: usize::MAX,
        stopped: &never,
    };
    let want = 10.0 * (0.5 * LENGTH).powi(3) / (192.0 * STIFF);
    // At rest with the ends held each inner unknown stands by itself.
    let at_rest = |c: &Condensed| {
        let mut q = vec![0.0; c.size()];
        for i in c.kept..c.size() {
            let f: f64 = c.shapes[i].iter().zip(&load).map(|(s, f)| s * f).sum();
            q[i] = f / c.stiffness.at(i, i);
        }
        c.whole(&q)
    };
    let with = condense(&part, &request).unwrap();
    assert_eq!(with.size(), 4 + 2 + 1);
    assert_near(at_rest(&with)[20], want, 1e-9 * want);
    // Without its shape a part is missing, which the rest inside brings.
    let without = condense(
        &part,
        &Request {
            loads: &[],
            ..request
        },
    )
    .unwrap();
    let mut u = at_rest(&without);
    assert!(u[20] < 0.999 * want);
    let still = [0.0; 4];
    let more = rest_inside(&part, &without, &load, &still, usize::MAX, &never).unwrap();
    u.iter_mut().zip(&more).for_each(|(u, m)| *u += m);
    assert_near(u[20], want, 1e-9 * want);
}

/// One step with the whole matrices tells how far a frequency is too high.
#[test]
fn the_error_of_a_frequency_is_told() {
    let part = half();
    let own = made(Way::Held, 2, &[]);
    let (squares, vectors) = swings(&own.stiffness, &own.mass).unwrap();
    let motions: Vec<(f64, Vec<f64>)> = squares.into_iter().zip(vectors).skip(2).collect();
    let free = rigid(21, 25.0);
    let told = too_high(&part, &own, &free, &motions, usize::MAX, &never).unwrap();
    for (i, (told, m)) in told.iter().zip(&motions).take(2).enumerate() {
        // A half swings four times as fast as the whole.
        let exact = (4.0 * WHOLE[i] * TAU).powi(2);
        let off = (m.0 - exact) / m.0;
        assert_near(*told, off, 0.1 * off + 2e-6);
    }
}
