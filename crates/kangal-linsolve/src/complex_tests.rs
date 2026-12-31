// SPDX-License-Identifier: AGPL-3.0-or-later
//! Complex symmetric systems: waves in a box with losses, near and at a
//! resonance, on enough unknowns for wide supernodes and branches.

use crate::{c64, never, Analysis, ComplexCsr, Coo, Csr, SolveError};

/// The Laplacian of a grid of `n`³ points and the unit matrix, both on the
/// structure of the first.
fn grid(n: usize) -> [Csr; 2] {
    let id = |i: usize, j: usize, k: usize| i + n * (j + n * k);
    let size = n * n * n;
    let (mut k, mut m) = (Coo::new(size, size), Coo::new(size, size));
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let own = id(x, y, z);
                k.push(own, own, 6.0);
                m.push(own, own, 1.0);
                let next = [(x + 1, y, z), (x, y + 1, z), (x, y, z + 1)];
                for (a, b, c) in next.into_iter().filter(|p| p.0.max(p.1).max(p.2) < n) {
                    let other = id(a, b, c);
                    for (r, c) in [(own, other), (other, own)] {
                        k.push(r, c, -1.0);
                        m.push(r, c, 0.0);
                    }
                }
            }
        }
    }
    [k.to_csr(), m.to_csr()]
}

fn side(n: usize) -> Vec<c64> {
    (0..n)
        .map(|i| c64::new((i * 7 % 11) as f64 - 3.0, (i * 5 % 13) as f64 - 6.0))
        .collect()
}

fn remainder(a: &ComplexCsr, x: &[c64], b: &[c64]) -> f64 {
    let mut y = vec![c64::default(); b.len()];
    a.matvec(x, &mut y);
    let off: f64 = y.iter().zip(b).map(|(y, b)| (*y - *b).norm_sqr()).sum();
    (off / b.iter().map(|b| b.norm_sqr()).sum::<f64>()).sqrt()
}

/// The lowest eigenvalue of the grid along each axis is `2 - 2 cos(pi/(n+1))`.
fn eigenvalue(n: usize, waves: [usize; 3]) -> f64 {
    let of = |w: usize| 2.0 - 2.0 * (std::f64::consts::PI * w as f64 / (n + 1) as f64).cos();
    waves.into_iter().map(of).sum()
}

#[test]
fn a_wave_with_losses_is_solved_far_from_definite() {
    for n in [3, 17] {
        let [k, m] = grid(n);
        let analysis = Analysis::of(&k).unwrap();
        // Between the eigenvalues, with half of them below.
        let shift = c64::new(-6.03, 0.2);
        let a = ComplexCsr::sum(&[(c64::new(1.0, 0.0), &k), (shift, &m)]).unwrap();
        let factor = analysis.factor_complex(&a, &never).unwrap();
        let b = side(n * n * n);
        let x = factor.solve_checked(&a, &b, 1e-12).unwrap();
        assert!(remainder(&a, &x, &b) < 1e-11, "{}", remainder(&a, &x, &b));
        // Several sides at once are the same as one after the other.
        let twice: Vec<c64> = b.iter().map(|b| *b * 2.0).collect();
        let both = factor.solve_all(&[b.clone(), twice]).unwrap();
        for (one, two) in both[0].iter().zip(&both[1]) {
            assert!((*one * 2.0 - *two).norm() < 1e-9 * (1.0 + two.norm()));
        }
    }
}

/// A sine of the grid answers with one over its distance to its eigenvalue.
#[test]
fn a_mode_answers_by_its_distance() {
    let n = 9;
    let [k, m] = grid(n);
    let own = eigenvalue(n, [1, 2, 1]);
    let wave =
        |w: usize, i: usize| (std::f64::consts::PI * (w * (i + 1)) as f64 / (n + 1) as f64).sin();
    let b: Vec<c64> = (0..n * n * n)
        .map(|i| {
            c64::new(
                wave(1, i % n) * wave(2, i / n % n) * wave(1, i / n / n),
                0.0,
            )
        })
        .collect();
    let shift = c64::new(-own + 0.01, 0.003);
    let a = ComplexCsr::sum(&[(c64::new(1.0, 0.0), &k), (shift, &m)]).unwrap();
    let factor = Analysis::of(&k)
        .unwrap()
        .factor_complex(&a, &never)
        .unwrap();
    let x = factor.solve_checked(&a, &b, 1e-12).unwrap();
    let factor = c64::new(1.0, 0.0) / c64::new(0.01, 0.003);
    for (x, b) in x.iter().zip(&b) {
        assert!((*x - *b * factor).norm() < 1e-8 * factor.norm());
    }
}

/// A chain of 20 000 links held at one end, each pulled alike: the sum of what is
/// behind it moves each link. Rounding alone leaves 3e-8 of the pull, more than is
/// asked for, and the answer is right all the same; with both kinds of factor.
#[test]
fn a_slender_chain_is_solved_as_well_as_numbers_allow() {
    let n = 20_000;
    let mut k = Coo::new(n, n);
    for i in 0..n {
        k.push(i, i, if i + 1 == n { 1.0 } else { 2.0 });
        if i + 1 < n {
            k.push(i, i + 1, -1.0);
            k.push(i + 1, i, -1.0);
        }
    }
    let k = k.to_csr();
    let stiff = c64::new(813.7, 32.5);
    let a = ComplexCsr::sum(&[(stiff, &k)]).unwrap();
    let b = vec![c64::new(0.7, 0.0); n];
    let analysis = Analysis::of(&k).unwrap();
    let one = analysis.factor_complex(&a, &never).unwrap();
    let other = analysis.factor_general(&a, &never).unwrap();
    for x in [
        one.solve_checked(&a, &b, 1e-10).unwrap(),
        other.solve_checked(&a, &b, 1e-10).unwrap(),
    ] {
        for (i, x) in x.iter().enumerate() {
            let links = (i + 1) as f64;
            let known =
                c64::new(0.7, 0.0) / stiff * (links * n as f64 - links * (links - 1.0) / 2.0);
            assert!(
                (*x - known).norm() < 1e-8 * known.norm(),
                "{i}: {x} for {known}"
            );
        }
    }
}

/// At a natural frequency without losses, and so near to it that not five digits would
/// hold, there is still no answer.
#[test]
fn a_resonance_has_no_answer() {
    let n = 9;
    let [k, m] = grid(n);
    let own = eigenvalue(n, [1, 2, 1]);
    let analysis = Analysis::of(&k).unwrap();
    for off in [0.0, 1e-13, 1e-11] {
        let shift = c64::new(-own * (1.0 + off), 0.0);
        let a = ComplexCsr::sum(&[(c64::new(1.0, 0.0), &k), (shift, &m)]).unwrap();
        let factor = analysis.factor_complex(&a, &never).unwrap();
        let found = factor.solve_checked(&a, &side(n * n * n), 1e-8);
        assert!(matches!(found, Err(SolveError::NoConvergence(_))), "{off}");
    }
}

/// Nothing on the diagonal: without exchanges the first pivot is nothing.
#[test]
fn a_pivot_of_nothing_is_put_right() {
    let mut c = Coo::new(2, 2);
    for (r, col, v) in [(0, 0, 0.0), (1, 1, 0.0), (0, 1, 1.0), (1, 0, 1.0)] {
        c.push(r, col, v);
    }
    let m = c.to_csr();
    let a = ComplexCsr::sum(&[(c64::new(1.0, 0.0), &m)]).unwrap();
    let factor = Analysis::of(&m)
        .unwrap()
        .factor_complex(&a, &never)
        .unwrap();
    let b = [c64::new(2.0, 1.0), c64::new(0.0, 3.0)];
    let x = factor.solve_checked(&a, &b, 1e-12).unwrap();
    assert!((x[0] - b[1]).norm() < 1e-11 && (x[1] - b[0]).norm() < 1e-11);
}

#[test]
fn what_does_not_fit_or_is_stopped_is_an_error() {
    let [k, _] = grid(3);
    let [other, _] = grid(4);
    let one = c64::new(1.0, 0.0);
    let two = ComplexCsr::sum(&[(one, &k), (one, &other)]);
    assert_eq!(two.err(), Some(SolveError::Shape));
    let analysis = Analysis::of(&k).unwrap();
    let a = ComplexCsr::sum(&[(one, &other)]).unwrap();
    assert_eq!(
        analysis.factor_complex(&a, &never).err(),
        Some(SolveError::Shape)
    );
    let a = ComplexCsr::sum(&[(one, &k)]).unwrap();
    assert_eq!(
        analysis.factor_complex(&a, &|| true).err(),
        Some(SolveError::Stopped)
    );
}
