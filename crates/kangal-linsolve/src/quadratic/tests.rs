// SPDX-License-Identifier: AGPL-3.0-or-later
//! Motions with damping against closed answers. Units: mm, N, s, t.

use super::*;
use crate::{never, Coo};
use std::f64::consts::PI;

fn real(v: f64) -> c64 {
    c64::new(v, 0.0)
}

fn matrix(rows: &[&[f64]]) -> Csr {
    let mut out = Coo::new(rows.len(), rows.len());
    for (r, row) in rows.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            out.push(r, c, *v);
        }
    }
    out.to_csr()
}

fn all(q: &Quadratic, near: c64) -> Vec<DampedMotion> {
    motions(&q.with(&[real(1.0)]).unwrap(), near, 2 * q.size(), &never).unwrap()
}

/// Is `l` among them, to `part` of it?
fn has(all: &[DampedMotion], l: c64, part: f64) {
    let nearest = all
        .iter()
        .map(|m| (m.l - l).norm())
        .fold(f64::INFINITY, f64::min);
    let found: Vec<c64> = all.iter().map(|m| m.l).collect();
    assert!(nearest <= part * l.norm(), "{l:?} is not in {found:?}");
}

/// Two masses of 2e-3 t, each on 800 N/mm to the ground, a damper between
/// them. Together they never lose anything; against each other
/// `m l² + 2 c l + k = 0`. The damper as numbers and as a pull.
#[test]
fn two_masses_with_a_strong_damper() {
    let mass = matrix(&[&[2e-3, 0.0], &[0.0, 2e-3]]);
    let stiff = matrix(&[&[800.0, 0.0], &[0.0, 800.0]]);
    let own = (800.0f64 / 2e-3).sqrt();
    let apart = |c: f64| {
        let mean: f64 = -c / 2e-3;
        let half = real(mean * mean - own * own).sqrt();
        [real(mean) + half, real(mean) - half]
    };
    for c in [0.1, 1.0, 2.0] {
        let damper = matrix(&[&[c, -c], &[-c, c]]);
        let pull = Pull {
            size: c,
            along: vec![1.0, -1.0],
        };
        for q in [
            Quadratic::new(&mass, Some(&damper), &[&stiff], Vec::new()).unwrap(),
            Quadratic::new(&mass, None, &[&stiff], vec![pull]).unwrap(),
        ] {
            let found = all(&q, c64::new(0.0, 500.0));
            assert_eq!(found.len(), 4);
            has(&found, c64::new(0.0, own), 1e-9);
            has(&found, c64::new(0.0, -own), 1e-9);
            apart(c).iter().for_each(|l| has(&found, *l, 1e-9));
            let found = told(found, true);
            // The pair that never dies, then the other one or its two halves.
            assert!(found.iter().all(|m| !m.grows()));
            assert_eq!(found.len(), if c < 1.5 { 2 } else { 3 });
        }
    }
}

/// A stiffness without symmetry, as friction makes it: at `s = 2` two motions
/// become one, and beyond it one of them grows.
#[test]
fn a_stiffness_without_symmetry_makes_a_motion_grow() {
    let mass = matrix(&[&[1.0, 0.0], &[0.0, 1.0]]);
    let stiff = |s: f64| matrix(&[&[3.0, -s], &[0.5, 1.0]]);
    let q = |s| Quadratic::new(&mass, None, &[&stiff(s)], Vec::new()).unwrap();
    let below = all(&q(1.9), c64::new(0.0, 1.0));
    has(&below, c64::new(0.0, 1.332_814), 1e-6);
    has(&below, c64::new(0.0, 1.491_176), 1e-6);
    let above = all(&q(2.1), c64::new(0.0, 1.0));
    has(&above, c64::new(0.078_934, 1.416_415), 1e-6);
    has(&above, c64::new(-0.078_934, 1.416_415), 1e-6);

    let damper = matrix(&[&[0.1, 0.0], &[0.0, 0.3]]);
    let q = Quadratic::new(&mass, Some(&damper), &[&stiff(3.0)], Vec::new()).unwrap();
    let own = all(&q, c64::new(0.0, 1.0));
    has(&own, c64::new(0.156_248_51, 1.499_245_68), 1e-8);
    has(&own, c64::new(-0.356_248_51, 1.361_465_75), 1e-8);
    assert!(own
        .iter()
        .all(|m| m.remainder < 1e-10 && !m.left.is_empty()));
    // The answer to a swing is the sum over all of them.
    let first = sum_of_motions(&own, c64::new(0.0, 1.7), &[real(1.0), real(0.0)]);
    let second = sum_of_motions(&own, c64::new(0.0, 1.7), &[real(0.0), real(1.0)]);
    assert!((first[0] - c64::new(-1.584_340_57, 0.074_525_37)).norm() < 1e-7);
    assert!((second[0] - c64::new(2.373_893_55, 0.522_280_21)).norm() < 1e-7);
    assert!(told(own, true)[0].grows());
}

/// Two motions tied by friction (N. Hoffmann, S. Bieser, L. Gaul, Technische Mechanik 24
/// (2004) 185): they meet at a friction of `(5 + 0.25 / 20) / 18` = 0.278472 and part into one
/// that grows and one that dies. Even dampers shift that up; one alone lets it grow
/// earlier than none.
#[test]
fn two_motions_meet_as_the_friction_rises() {
    let mass = matrix(&[&[1.0, 0.0], &[0.0, 1.0]]);
    let grows = |friction: f64, dampers: [f64; 2]| {
        let stiff = matrix(&[&[22.5, -5.0 + 18.0 * friction], &[-5.0, 23.0]]);
        let [a, b] = [dampers[0] * 22.5f64.sqrt(), dampers[1] * 23f64.sqrt()];
        let damper = matrix(&[&[2.0 * a, 0.0], &[0.0, 2.0 * b]]);
        let q = Quadratic::new(&mass, Some(&damper), &[&stiff], Vec::new()).unwrap();
        all(&q, c64::new(0.0, 4.5))
    };
    let none = [0.0; 2];
    let below = grows(0.2, none);
    has(&below, c64::new(0.0, 4.482_462), 1e-6);
    has(&below, c64::new(0.0, 5.040_589), 1e-6);
    for (friction, growth, swing) in [(0.3, 0.145_847, 4.771_925), (0.4, 0.345_780, 4.782_213)] {
        let above = grows(friction, none);
        has(&above, c64::new(growth, swing), 1e-6);
        has(&above, c64::new(-growth, swing), 1e-6);
    }
    let most = |friction, dampers| {
        let all = grows(friction, dampers);
        all.iter().map(|m| m.l.re).fold(f64::MIN, f64::max)
    };
    let even = [0.0105, 0.0104];
    assert!((most(0.3, even) - 0.096_014).abs() < 1e-5);
    assert!(most(0.2808, even) < 0.0 && most(0.2812, even) > 0.0);
    let one = [0.0315, 0.0];
    assert!(most(0.2776, one) < 0.0 && most(0.278, one) > 0.0);
}

/// A steel bar of 1000 mm and 100 mm², held at one end, 400 elements along.
struct Bar {
    mass: Csr,
    stiff: Csr,
    /// Of waves in it, mm/s.
    speed: f64,
    /// The damper that takes a wave up as a whole, N s/mm.
    matched: f64,
}

const LENGTH: f64 = 1000.0;
const NODES: usize = 400;

fn bar(follower: f64) -> Bar {
    let (young, density, area) = (210_000.0, 7.85e-9, 100.0);
    let h = LENGTH / NODES as f64;
    let (k, m) = (young * area / h, density * area * h / 6.0);
    let (mut mass, mut stiff) = (Coo::new(NODES, NODES), Coo::new(NODES, NODES));
    // Node 0 is the one after the held end.
    for e in 0..NODES {
        for (a, b, k, m) in [
            (e, e, k, 2.0 * m),
            (e + 1, e + 1, k, 2.0 * m),
            (e, e + 1, -k, m),
            (e + 1, e, -k, m),
        ] {
            if a > 0 && b > 0 {
                stiff.push(a - 1, b - 1, k);
                mass.push(a - 1, b - 1, m);
            }
        }
    }
    if follower != 0.0 {
        stiff.push(NODES - 1, NODES / 2, follower * young * area / LENGTH);
    }
    Bar {
        mass: mass.to_csr(),
        stiff: stiff.to_csr(),
        speed: (young / density).sqrt(),
        matched: area * (young * density).sqrt(),
    }
}

impl Bar {
    fn damped(&self, part: f64) -> Quadratic {
        let mut along = vec![0.0; NODES];
        along[NODES - 1] = 1.0;
        let end = Pull {
            size: part * self.matched,
            along,
        };
        Quadratic::new(&self.mass, None, &[&self.stiff], vec![end]).unwrap()
    }
}

/// `tanh(l L / c) = -1 / r` for a damper `r` times the matched one: half of it
/// and twice as much die out equally fast.
#[test]
fn a_damper_at_the_end_of_a_bar() {
    let bar = bar(0.0);
    let near = c64::new(0.0, 3.0 * bar.speed / LENGTH);
    for (part, swings) in [
        (0.5, [8_124.463_577, 24_373.390_731]),
        (2.0, [16_248.927_154, 32_497.854_308]),
    ] {
        let q = bar.damped(part);
        let equations = q.with(&[real(1.0)]).unwrap();
        let own = motions(&equations, near, 6, &never).unwrap();
        assert!(own.len() >= 5, "{}", own.len());
        assert!(own.iter().all(|m| m.remainder < 1e-10));
        for swing in swings {
            has(&own, c64::new(-2_841.118_028, swing), 1e-4);
        }
        if part > 1.0 {
            has(&own, real(-2_841.118_028), 1e-4);
        }
    }
    // All of a wave is taken up: no motion is left, and that is told.
    let q = bar.damped(1.0);
    let equations = q.with(&[real(1.0)]).unwrap();
    let ended = motions(&equations, near, 6, &never);
    assert!(!matches!(ended, Err(SolveError::Stopped)));
}

/// The swing of the end under 1 N at the middle, from the small space and
/// from the full equations at places that were not taken.
#[test]
fn a_small_space_answers_for_all_frequencies() {
    let q = bar(0.0).damped(2.0);
    let mut force = vec![0.0; NODES];
    force[NODES / 2] = 1.0;
    let one = vec![real(1.0)];
    let at = |i: usize| 2.0 * PI * (200.0 + 7_800.0 * i as f64 / 300.0);
    let places: Vec<_> = (0..=300).map(|i| (at(i), one.clone())).collect();
    let small = q.small(&places, &force, &never).unwrap();
    assert!(small.vectors.len() < 60 && small.remainder <= 1e-6);
    let whole: Vec<c64> = force.iter().map(|f| real(*f)).collect();
    for i in [13, 77, 131, 206, 289] {
        let z = small.answer(at(i), &one).unwrap();
        let end =
            (small.vectors.iter().zip(&z)).fold(c64::default(), |s, (v, z)| s + *z * v[NODES - 1]);
        let equations = q.with(&one).unwrap();
        let s = c64::new(0.0, at(i));
        let x = equations.at(s, &never).unwrap();
        let x = x.solve(&whole, false, 1e-12).unwrap();
        assert!((end - x[NODES - 1]).norm() < 1e-4 * x[NODES - 1].norm());
    }
}

/// The same bar whose end is pushed by how far its middle moves: the left
/// vectors stand square to the motions, `yᵢᴴ ((lᵢ + lⱼ) M + C) xⱼ = 0`.
#[test]
fn left_vectors_stand_square_to_the_motions() {
    let bar = bar(1.5);
    let near = c64::new(0.0, 3.0 * bar.speed / LENGTH);
    let q = bar.damped(2.0);
    assert!(!q.symmetric);
    let equations = q.with(&[real(1.0)]).unwrap();
    let own = motions(&equations, near, 6, &never).unwrap();
    has(&own, real(-5_111.959_14), 1e-6);
    has(&own, c64::new(-1_419.588_86, 16_127.675_6), 1e-6);
    for (i, a) in own.iter().enumerate() {
        assert!(!a.left.is_empty());
        for (j, b) in own.iter().enumerate() {
            let by = [a.l + b.l, real(1.0), c64::default()];
            let along = product(&a.left, &equations.times(by, &b.shape, false));
            let wanted = if i == j { 1.0 } else { 0.0 };
            assert!((along - real(wanted)).norm() < 1e-7, "{i} {j}: {along:?}");
        }
    }
}

/// Solutions without symmetry, straight on and with the conjugate transpose.
#[test]
fn both_ways_of_a_factor_without_symmetry() {
    let q = bar(1.5).damped(0.7);
    let equations = q.with(&[c64::new(1.0, 0.04)]).unwrap();
    let s = c64::new(-300.0, 9_000.0);
    let own = equations.at(s, &never).unwrap();
    let b: Vec<c64> = (0..NODES)
        .map(|i| c64::new((i as f64).sin(), (0.3 * i as f64).cos()))
        .collect();
    for across in [false, true] {
        let x = own.solve(&b, across, 1e-11).unwrap();
        let mut left = equations.value(s, &x, across);
        left.iter_mut().zip(&b).for_each(|(l, b)| *l -= *b);
        assert!(length(&left) < 1e-9 * length(&b));
    }
}

/// A chain of 20 000 links, held at one end, with the same force on every one: the
/// terms of its equations are 10⁸ times the force, so about 3e-8 of that is left by
/// rounding, whatever is done (the same in a script apart from the program). The
/// answer is right all the same: `u = f / k (i n - i (i - 1) / 2)`.
#[test]
fn a_long_chain_is_solved_as_well_as_numbers_allow() {
    const LINKS: usize = 20_000;
    let (k, f) = (813.7, 0.7);
    let (mut mass, mut stiff) = (Coo::new(LINKS, LINKS), Coo::new(LINKS, LINKS));
    for i in 0..LINKS {
        mass.push(i, i, 1e-9);
        stiff.push(i, i, if i + 1 < LINKS { 2.0 * k } else { k });
        if i > 0 {
            stiff.push(i, i - 1, -k);
            stiff.push(i - 1, i, -k);
        }
    }
    let q = Quadratic::new(&mass.to_csr(), None, &[&stiff.to_csr()], Vec::new()).unwrap();
    let loses = c64::new(1.0, 0.04);
    let equations = q.with(&[loses]).unwrap();
    let own = equations.at(c64::default(), &never).unwrap();
    let x = own.solve(&vec![real(f); LINKS], false, 1e-10).unwrap();
    for i in [1, 77, 5_000, LINKS] {
        let (at, n) = (i as f64, LINKS as f64);
        let wanted = real(f / k * (at * n - 0.5 * at * (at - 1.0))) / loses;
        assert!((x[i - 1] - wanted).norm() < 1e-8 * wanted.norm(), "{i}");
    }
}

/// Circles find every swing of a band once: the bar has them evenly spaced.
#[test]
fn a_band_is_searched_as_a_whole() {
    let bar = bar(0.0);
    let q = bar.damped(0.5);
    let equations = q.with(&[real(1.0)]).unwrap();
    let step = PI * bar.speed / LENGTH;
    let (own, complete) = motions_between(&equations, [0.0, 9.0 * step], 100, &never).unwrap();
    assert!(complete);
    let own = told(own, true);
    let inside = own.iter().filter(|m| m.l.im < 9.0 * step).count();
    assert_eq!(inside, 9);
}
