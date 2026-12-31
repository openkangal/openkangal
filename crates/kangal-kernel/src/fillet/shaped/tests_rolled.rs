// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corners of three fillets of different radii that the balls close
//! (docs/design/fillet-setback.md §3a), against volumes worked out apart.

use super::super::tests::*;
use super::super::*;
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use std::f64::consts::PI;

/// `edges` of `s` filleted, each with its radius.
fn own(s: &Solid, edges: [EdgeId; 3], radii: [f64; 3]) -> Filleted {
    let spec = FilletSpec {
        own_size: edges.into_iter().zip(radii).collect(),
        ..FilletSpec::new(0.5)
    };
    fillet_spec(s, &edges, &spec).unwrap_or_else(|e| panic!("{radii:?}: {e}"))
}

/// The three edges at the corner `d` of a block from the origin to there.
fn at_corner(s: &Solid, d: [f64; 3]) -> [EdgeId; 3] {
    [0, 1, 2].map(|k| {
        let mut far = d;
        far[k] = 0.0;
        edge(s, d, far)
    })
}

fn integral(f: impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    let n = 2000;
    let h = (b - a) / n as f64;
    let weight = |i: usize| match i {
        0 => 1.0,
        i if i == n => 1.0,
        i if i % 2 == 1 => 4.0,
        _ => 2.0,
    };
    (0..=n)
        .map(|i| weight(i) * f(a + h * i as f64))
        .sum::<f64>()
        * h
        / 3.0
}

/// What a corner of a block loses to a fillet of `large` that runs through and
/// a ball going round it whose radius changes from `one` to `two`: in every
/// half plane through the axis a square corner less a quarter of a disc.
fn round(large: f64, [one, two]: [f64; 2]) -> f64 {
    let root = 2f64.sqrt();
    let step = |u: f64| {
        // A rational quarter of a circle by its parameter.
        let (v, both) = (1.0 - u, root * u * (1.0 - u));
        let w = v * v + both + u * u;
        let (x, y) = (v * v + both, u * u + both);
        let (dx, dy) = (
            root * (1.0 - 2.0 * u) - 2.0 * v,
            root * (1.0 - 2.0 * u) + 2.0 * u,
        );
        let turned = (x * dy - y * dx) / (w * w);
        let r = one + (two - one) * u.powi(3) * (10.0 - 15.0 * u + 6.0 * u * u);
        corner_area(r) * (large - centroid(r)) * turned
    };
    integral(step, 0.0, 1.0)
}

#[test]
fn equal_radii_of_their_own_leave_the_ball() {
    let d = [10.0; 3];
    let s = bx([0.0; 3], d);
    let expected = 1000.0 - 27.0 * (1.0 - PI / 4.0) - (1.0 - PI / 6.0);
    let f = own(&s, at_corner(&s, d), [1.0; 3]);
    close(exact(&s, &f), expected, 1e-9);
    assert_eq!((fillets(&f), corners(&f)), (3, 1));
    // The same with one more edge of another radius, away from the corner.
    let mut edges = at_corner(&s, d).to_vec();
    edges.push(edge(&s, [0.0; 3], [10.0, 0.0, 0.0]));
    let spec = FilletSpec {
        own_size: vec![(edges[3], 2.0)],
        ..FilletSpec::new(1.0)
    };
    let f = fillet_spec(&s, &edges, &spec).unwrap();
    close(exact(&s, &f), expected - corner_area(2.0) * 10.0, 1e-9);
}

#[test]
fn a_ball_goes_round_the_largest_of_three_fillets() {
    let d = [12.0, 14.0, 16.0];
    let s = bx([0.0; 3], d);
    let edges = at_corner(&s, d);
    for radii in [
        [1.0, 2.0, 3.0],
        [3.0, 1.0, 2.0],
        [1.3, 1.6, 1.5],
        [1.0, 1.0, 3.0],
        [2.0, 3.0, 2.0],
    ] {
        let f = own(&s, edges, radii);
        let v = exact(&s, &f);
        assert_eq!((fillets(&f), corners(&f)), (3, 1), "{radii:?}");
        let k = (0..3)
            .max_by(|&a, &b| radii[a].total_cmp(&radii[b]))
            .unwrap();
        let (one, two) = ((k + 1) % 3, (k + 2) % 3);
        let big = radii[k];
        let off = corner_area(big) * d[k]
            + corner_area(radii[one]) * (d[one] - big)
            + corner_area(radii[two]) * (d[two] - big)
            + round(big, [radii[one], radii[two]]);
        close(v, d.iter().product::<f64>() - off, 1e-8);
    }
}

/// The hollow corner of a room gains what the corner of a block loses.
#[test]
fn a_hollow_corner_gains_what_a_raised_one_loses() {
    let d = [12.0, 14.0, 16.0];
    let block = bx([0.0; 3], d);
    let room = solid_of(crate::boolean::subtract(
        &bx([-5.0; 3], [27.0, 29.0, 31.0]),
        &block,
    ));
    for radii in [[1.0; 3], [1.0, 2.0, 3.0], [3.0, 1.0, 3.0]] {
        let lost = integrated(&block) - exact(&block, &own(&block, at_corner(&block, d), radii));
        let made = own(&room, at_corner(&room, d), radii);
        close(exact(&room, &made) - integrated(&room), lost, 1e-6);
    }
}

/// The volumes are integrals over the balls' way, worked out apart: what lies
/// between the ball and the two earlier rounds, in planes square to its way.
#[test]
fn a_smaller_ball_rolls_down_the_crease_of_two_rounds() {
    let block = bx([0.0; 3], [20.0, 20.0, 10.0]);
    let top = [
        edge(&block, [0.0, 0.0, 10.0], [20.0, 0.0, 10.0]),
        edge(&block, [0.0, 0.0, 10.0], [0.0, 20.0, 10.0]),
    ];
    let rounds = fillet(&block, &top, 2.0).unwrap().solid;
    let upright = edge(&rounds, [0.0; 3], [0.0, 0.0, 8.0]);
    for (r, expected) in [
        (1.0, 3964.435582487),
        (1.5, 3961.932877406),
        // A hair under the two rounds: the crease is some thousandths of a
        // micrometre long.
        (1.999998, 3958.418883049),
        (2.0, 3958.418866963),
    ] {
        let f = fillet(&rounds, &[upright], r).unwrap();
        close(exact(&rounds, &f), expected, 1e-9);
        assert_eq!((fillets(&f), corners(&f)), (1, 1));
        // The body is the same with all three at once.
        let edges = [top[0], top[1], edge(&block, [0.0; 3], [0.0, 0.0, 10.0])];
        let f = own(&block, edges, [2.0, 2.0, r]);
        close(exact(&block, &f), expected, 1e-9);
    }
}

/// The corner of 60 degrees of a prism 20 high on a triangle of side 30.
#[test]
fn a_crease_at_a_sharper_corner() {
    let high = 30.0 * (PI / 3.0).sin();
    let points = [(0.0, 0.0), (30.0, 0.0), (15.0, high)];
    let side = |k: usize| Curve2::Line {
        a: points[k].into(),
        b: points[(k + 1) % 3].into(),
    };
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let area = regions(&find_loops(&[0, 1, 2].map(side), 1e-9));
    let s = prism(&plane, &area, 0.0, 20.0).0;
    let up = [0.0, 0.0, 20.0];
    let edges = [
        edge(&s, up, [30.0, 0.0, 20.0]),
        edge(&s, up, [15.0, high, 20.0]),
        edge(&s, up, [0.0; 3]),
    ];
    let f = own(&s, edges, [3.0, 3.0, 1.5]);
    close(exact(&s, &f), 7655.209565646, 1e-9);
    // Round the upright edge instead.
    let f = own(&s, edges, [1.0, 2.0, 3.0]);
    exact(&s, &f);
    assert_eq!((fillets(&f), corners(&f)), (3, 1));
    // The large fillet leans over the side the ball goes round it on.
    let turned = |one: f64, two: f64| {
        let f = own(&s, edges, [3.0, one, two]);
        assert_eq!((fillets(&f), corners(&f)), (3, 1));
        exact(&s, &f)
    };
    close(turned(1.5, 1.5), 7694.291838334, 1e-9);
    let between = turned(1.0, 2.0);
    assert!(turned(2.0, 2.0) < between && between < turned(1.0, 1.0));
}
