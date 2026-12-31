// SPDX-License-Identifier: AGPL-3.0-or-later
//! The forces of joints that turn: slopes of their energy, with a stiffness
//! that is the slope of the forces, and none when all moves as one.

use super::*;
use crate::coupling::Linked;

/// Nodes about `middle`; `flat`: in a plane across x. One share is below
/// zero, as that of a part of a face can be.
fn nodes(first: usize, middle: V3, flat: bool) -> Vec<Linked> {
    let arms = [
        [1.0, 4.0, -2.0],
        [-0.5, -3.0, -3.0],
        [0.8, 2.5, 4.0],
        [-1.2, -4.0, 3.5],
        [0.3, 0.5, -1.0],
    ];
    let shares = [2.0, 1.0, 1.5, 2.5, -0.3];
    let of = |(i, (arm, share)): (usize, (V3, f64))| {
        let x = if flat { 0.0 } else { arm[0] };
        (
            first + i,
            add_scaled(middle, 1.0, [x, arm[1], arm[2]]),
            share,
        )
    };
    arms.into_iter().zip(shares).enumerate().map(of).collect()
}

const COUNT: usize = 5;
const MIDDLES: [V3; 2] = [[0.0; 3], [15.0, 1.0, 0.0]];

fn joint(flat: bool, line: bool) -> Turning {
    let [from, to] = [0, 1].map(|i| Grip::new(&nodes(i * COUNT, MIDDLES[i], flat)).unwrap());
    let (at, axes) = if line {
        let at = [[1.0, 0.0, 0.0], [14.0, 1.0, 0.0]];
        (at, Axes::Line(norm(sub(at[1], at[0]))))
    } else {
        let turn = about([0.3, -0.7, 0.4]);
        ([[7.0, 1.0, 2.0]; 2], Axes::First(turn))
    };
    Turning {
        from,
        to: Some(to),
        at,
        axes,
        young: 1.0,
    }
}

/// Both ends turned far and apart by different turnings, and strained.
fn moved(flat: bool, turns: [V3; 2]) -> Vec<f64> {
    let mut out = Vec::new();
    for (end, turn) in turns.into_iter().enumerate() {
        let turn = about(turn);
        for (i, node) in nodes(0, MIDDLES[end], flat).into_iter().enumerate() {
            let now = add_scaled(times(&turn, node.1), 1.0, [1.0, -2.0, 0.5]);
            let off = sub(now, node.1);
            let more = [0, 1, 2].map(|k| 0.1 * ((7 * i + 3 * k + end) as f64).sin());
            out.extend(add_scaled(off, 1.0, more));
        }
    }
    out
}

/// One end held to the ground.
fn grounded(flat: bool) -> Turning {
    let turn = about([0.3, -0.7, 0.4]);
    Turning {
        from: Grip::new(&nodes(0, MIDDLES[0], flat)).unwrap(),
        to: None,
        at: [[7.0, 1.0, 2.0]; 2],
        axes: Axes::Ground(turn),
        young: 1.0,
    }
}

/// The directions of the ground stay, however far the end turns.
#[test]
fn the_ground_keeps_its_directions() {
    let turning = grounded(true);
    let way = [2.0, -1.0, 0.5];
    let turn = about([0.4, -1.1, 0.8]);
    let from = turning.at[0];
    let u: Vec<f64> = (nodes(0, MIDDLES[0], true).iter())
        .flat_map(|n| {
            let arm = times(&turn, sub(n.1, from));
            sub(add_scaled(add_scaled(from, 1.0, way), 1.0, arm), n.1)
        })
        .collect();
    let motion = turning.motion(&u);
    let Axes::Ground(axes) = &turning.axes else {
        unreachable!()
    };
    for (k, axis) in axes.iter().enumerate() {
        assert!((motion[k] + dot(*axis, way)).abs() < 1e-12, "{motion:?}");
    }
}

#[test]
fn a_hold_to_the_ground_pulls_by_the_slope_of_its_energy() {
    let turning = grounded(false);
    let u = moved(false, [[0.4, -1.1, 0.8], [0.0; 3]])[..3 * COUNT].to_vec();
    let (force, stiffness) = forces(&turning, false, &u);
    let largest = |v: &[f64]| v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let (size, stiff) = (largest(&force), largest(&stiffness));
    for i in 0..u.len() {
        let at = |by: f64| {
            let mut near = u.clone();
            near[i] += by;
            near
        };
        let (more, less) = (at(1e-5), at(-1e-5));
        let slope = |a: f64, b: f64| (a - b) / 2e-5;
        let pull = -slope(
            energy(&turning, false, &more),
            energy(&turning, false, &less),
        );
        assert!((pull - force[i]).abs() < 1e-6 * size, "{pull} {}", force[i]);
        let (a, b) = (
            forces(&turning, false, &more).0,
            forces(&turning, false, &less).0,
        );
        for j in 0..u.len() {
            let want = -slope(a[j], b[j]);
            let got = stiffness[j * u.len() + i];
            assert!((want - got).abs() < 1e-6 * stiff, "{got} is not {want}");
        }
    }
}

fn law(line: bool) -> impl Fn(&Six) -> Answer {
    let stiffness = if line {
        [3e3, 0.0, 0.0, 0.0, 0.0, 0.0]
    } else {
        [3e3, 2e3, 1e3, 9e4, 5e4, 2e4]
    };
    move |motion| {
        let (mut force, k) = apart(stiffness)(motion);
        force[0] += 100.0;
        (force, k)
    }
}

/// The energy of [`law`].
fn energy(turning: &Turning, line: bool, u: &[f64]) -> f64 {
    let motion = turning.motion(u);
    let force = law(line)(&motion).0;
    let own = force.iter().zip(&motion).map(|(f, m)| 0.5 * f * m);
    own.sum::<f64>() + 50.0 * motion[0]
}

fn forces(turning: &Turning, line: bool, u: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let (mut out, mut stiffness) = (vec![0.0; u.len()], Vec::new());
    turning.push(u, law(line), true, &mut out, &mut |at, k| {
        assert!(at.iter().enumerate().all(|(i, f)| i as u32 == *f));
        stiffness = k.to_vec();
    });
    (out, stiffness)
}

#[test]
fn forces_and_stiffness_are_the_slopes_of_an_energy() {
    for (flat, line) in [(false, false), (false, true), (true, false), (true, true)] {
        let turning = joint(flat, line);
        let u = moved(flat, [[0.4, -1.1, 0.8], [0.9, -0.6, 1.3]]);
        let (force, stiffness) = forces(&turning, line, &u);
        let largest = |v: &[f64]| v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let (size, stiff) = (largest(&force), largest(&stiffness));
        for i in 0..u.len() {
            let at = |by: f64| {
                let mut near = u.clone();
                near[i] += by;
                near
            };
            let (more, less) = (at(1e-5), at(-1e-5));
            let slope = |a: f64, b: f64| (a - b) / 2e-5;
            let pull = -slope(energy(&turning, line, &more), energy(&turning, line, &less));
            assert!((pull - force[i]).abs() < 1e-6 * size, "{pull} {}", force[i]);
            let (a, b) = (
                forces(&turning, line, &more).0,
                forces(&turning, line, &less).0,
            );
            for j in 0..u.len() {
                let want = -slope(a[j], b[j]);
                let got = stiffness[j * u.len() + i];
                assert!((want - got).abs() < 1e-6 * stiff, "{got} is not {want}");
            }
        }
        // What acts on one end comes back at the other.
        for k in 0..3 {
            let sum: f64 = force.iter().skip(k).step_by(3).sum();
            assert!(sum.abs() < 1e-9 * size, "{sum} is left");
        }
    }
}

/// All turned as one, by more than half a turn: nothing pulls.
#[test]
fn a_turn_of_everything_strains_nothing() {
    let turning = joint(true, false);
    let turn = about([1.0, 2.0, 2.5]);
    let all = [0, 1].map(|i| nodes(0, MIDDLES[i], true)).concat();
    let each = all.iter().flat_map(|n| sub(times(&turn, n.1), n.1));
    let motion = turning.motion(&each.collect::<Vec<f64>>());
    assert!(motion.iter().all(|m| m.abs() < 1e-12), "{motion:?}");
}

#[test]
fn a_turning_and_back() {
    let near = |a: V3, b: V3, by: f64| assert!(norm(sub(a, b)) < by, "{a:?} is not {b:?}");
    let half = std::f64::consts::PI;
    for by in [[1e-6, 0.0, 2e-6], [0.3, -1.1, 0.7], [0.0, 0.0, half - 1e-8]] {
        near(logarithm(&about(by)), by, 1e-9);
    }
    // A small turn after a large one.
    let (by, little) = ([0.3, -1.1, 0.7], [1e-6, 2e-6, -1e-6]);
    let after = logarithm(&product(&about(little), &about(by)));
    near(sub(after, by), times(&slope(by), little), 1e-11);
}
