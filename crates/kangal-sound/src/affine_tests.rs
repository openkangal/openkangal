// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use kangal_linsolve::{never, Coo};

/// A chain of springs and equal masses with a damper at its end.
fn chain(n: usize) -> Affine {
    let (mut k, mut m, mut c) = (Coo::new(n, n), Coo::new(n, n), Coo::new(n, n));
    for i in 0..n {
        k.push(i, i, 2.0);
        m.push(i, i, 1.0);
        c.push(i, i, if i + 1 == n { 1.0 } else { 0.0 });
        if i + 1 < n {
            for (r, col) in [(i, i + 1), (i + 1, i)] {
                k.push(r, col, -1.0);
                m.push(r, col, 0.0);
                c.push(r, col, 0.0);
            }
        }
    }
    let mut force = vec![0.0; n];
    force[0] = 1.0;
    Affine {
        matrices: vec![k.to_csr(), m.to_csr(), c.to_csr()],
        forces: vec![force],
    }
}

fn factors(w: f64) -> Factors {
    let real = |v: f64| c64::new(v, 0.0);
    Factors {
        frequency: w,
        matrices: vec![real(1.0), real(-w * w), c64::new(0.0, w)],
        forces: vec![real(2.0)],
    }
}

#[test]
fn few_solutions_give_all_frequencies() {
    let affine = chain(300);
    let at: Vec<Factors> = (0..200).map(|i| factors(0.01 + 5e-4 * i as f64)).collect();
    let all = solve(&affine, &at, &never).unwrap();
    assert!(all.remainder <= LEFT, "{}", all.remainder);
    assert!(all.solutions() < 40, "{}", all.solutions());
    let analysis = Analysis::of(&affine.matrices[0]).unwrap();
    for i in [7, 101, 163] {
        let known = full(&affine, &analysis, &at[i], &never).unwrap();
        let got = all.at(i);
        let off: Vec<c64> = got.iter().zip(&known).map(|(a, b)| *a - *b).collect();
        assert!(length(&off) < 1e-3 * length(&known));
        // Read at one node, and as a square.
        let one = all.read(&[(5, 1.0), (9, -2.0)])[i];
        assert!((one - (got[5] - got[9] * 2.0)).norm() < 1e-9 * length(&got));
        let square = all.square(1)[i];
        assert!((square / length(&got).powi(2) - 1.0).abs() < 1e-9);
    }
}

#[test]
fn one_frequency_alone_is_one_solution() {
    let all = solve(&chain(20), &[factors(0.3)], &never).unwrap();
    assert_eq!(all.solutions(), 1);
    assert!(all.remainder < 1e-7);
    let none = solve(&chain(20), &[], &never).unwrap();
    assert_eq!(none.solutions(), 0);
}

#[test]
fn it_can_be_stopped() {
    let run = solve(&chain(20), &[factors(0.3)], &|| true);
    assert_eq!(run.err(), Some(SoundError::Stopped));
}

/// A closed pipe of `n` nodes pushed at one end, the wave turned by `phase` from one
/// node to the next: both ends are free and nothing is lost.
fn pipe(n: usize, phase: f64) -> Result<Combined, SoundError> {
    let (mut k, mut m) = (Coo::new(n, n), Coo::new(n, n));
    for i in 0..n {
        let part = if i == 0 || i + 1 == n { 0.5 } else { 1.0 };
        k.push(i, i, 2.0 * part);
        m.push(i, i, part);
        if i + 1 < n {
            for (r, col) in [(i, i + 1), (i + 1, i)] {
                k.push(r, col, -1.0);
                m.push(r, col, 0.0);
            }
        }
    }
    let mut force = vec![0.0; n];
    force[0] = 1.0;
    let pipe = Affine {
        matrices: vec![k.to_csr(), m.to_csr()],
        forces: vec![force],
    };
    let real = |v: f64| c64::new(v, 0.0);
    let at = Factors {
        frequency: 20.0,
        // The waves of a chain: 2 - 2 cos(phase) stands for the square of w h / c.
        matrices: vec![real(1.0), real(-4.0 * (0.5 * phase).sin().powi(2))],
        forces: vec![real(1.0)],
    };
    solve(&pipe, &[at], &never)
}

/// 20 Hz in a pipe of 6 mm with nodes 0.02 mm apart is far from every resonance: the
/// air is pressed evenly, by the push over the mass it moves. It was called a
/// resonance, for rounding leaves 1e-7 of so small a push.
#[test]
fn a_slow_push_in_a_small_room_is_no_resonance() {
    let phase = std::f64::consts::TAU * 20.0 * 0.02 / 343_000.0;
    let all = pipe(300, phase).unwrap();
    let known = -1.0 / (phase * phase * 299.0);
    for p in all.at(0) {
        assert!((p.re / known - 1.0).abs() < 1e-4, "{p} for {known}");
    }
}

#[test]
fn a_resonance_is_told_by_its_name() {
    // Seven half waves in the pipe.
    let phase = std::f64::consts::PI * 7.0 / 299.0;
    for off in [0.0, 1e-12] {
        let found = pipe(300, phase * (1.0 + off)).err();
        assert_eq!(found, Some(SoundError::AtResonance(20.0)));
    }
}
