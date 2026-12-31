// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::radiation::ball;

fn piece() -> Piece {
    Piece::of([[0.0, 0.0, 0.0], [1.0, 0.1, 0.0], [0.2, 0.8, 0.3]]).unwrap()
}

/// The same integrals by brute force: the triangle in `4^times` parts, each
/// by three points.
fn parts(p: &Piece, x: V3, n: V3, k: f64, times: usize) -> Influence {
    if times == 0 {
        return far(p, x, n, k);
    }
    let [a, b, c] = p.corners;
    let half = |a: V3, b: V3| [0, 1, 2].map(|i| 0.5 * (a[i] + b[i]));
    let (d, e, f) = (half(a, b), half(b, c), half(c, a));
    let mut out = Influence::default();
    for corners in [[a, d, f], [d, b, e], [f, e, c], [d, e, f]] {
        let part = Piece::of(corners).unwrap();
        out.add(1.0, &parts(&part, x, n, k, times - 1));
    }
    out
}

fn same(a: &Influence, b: &Influence, limit: f64) {
    for (a, b, what) in [
        (a.single, b.single, "single"),
        (a.double, b.double, "double"),
        (a.adjoint, b.adjoint, "adjoint"),
        (a.hyper, b.hyper, "hyper"),
    ] {
        assert!((a - b).norm() < limit, "{what}: {a} for {b}");
    }
}

/// The borders grow from the size on: without one they would never get
/// anywhere.
#[test]
fn an_edge_without_a_size_ends_as_no_number() {
    let sum = |a: f64, b: f64, scale: f64| {
        let mut sum = 0.0;
        graded(a, b, scale, |_, w| sum += w);
        sum
    };
    assert!((sum(-2.0, 5.0, 1e-6) - 7.0).abs() < 1e-12);
    for scale in [0.0, -1.0, f64::NAN] {
        assert!(sum(0.0, 1.0, scale).is_nan(), "{scale}");
    }
    assert!(sum(0.0, f64::INFINITY, 1.0).is_nan());
}

#[test]
fn the_edges_give_what_the_whole_triangle_gives() {
    let p = piece();
    let n = [0.6, 0.0, 0.8];
    for x in [
        [0.3, 0.3, 0.6],
        [0.4, 0.2, -0.3],
        [1.2, 0.9, 0.1],
        [-0.5, 0.4, 0.0],
    ] {
        for k in [0.0, 1.0, 4.0] {
            same(&near(&p, x, n, k), &parts(&p, x, n, k, 6), 2e-4);
        }
    }
}

#[test]
fn near_and_far_agree_where_they_meet() {
    let p = piece();
    for x in [[3.2, 1.0, 1.0], [-1.0, -3.0, 0.5]] {
        let n = [0.0, 0.6, -0.8];
        same(&near(&p, x, n, 1.5), &far(&p, x, n, 1.5), 1e-4);
    }
}

/// On the triangle itself, against the closed form of a disc: with the
/// radius `a` the integral of `G` is `(1 - e^(-jka)) / (2jk)` and the finite
/// part of the second derivative `-jk/2 - e^(-jka) / (2a)`. A disc of many
/// triangles around the point.
#[test]
fn the_finite_part_of_a_disc_is_its_closed_form() {
    let (a, k) = (0.7, 2.0);
    let at = |i: usize| {
        let t = PI * i as f64 / 60.0;
        [a * t.cos(), a * t.sin(), 0.0]
    };
    let up = [0.0, 0.0, 1.0];
    let mut sum = Influence::default();
    for i in 0..120 {
        let p = Piece::of([[0.0; 3], at(i), at(i + 1)]).unwrap();
        // A little beside the middle, on none of the edges: what they give
        // cancels between neighbours.
        sum.add(1.0, &near(&p, [1e-3 * a, 4e-4 * a, 0.0], up, k));
    }
    let end = c64::from_polar(1.0, -k * a);
    let single = (1.0 - end) / (J * 2.0 * k);
    let hyper = -J * 0.5 * k - end / (2.0 * a);
    assert!((sum.single - single).norm() < 1e-3, "{}", sum.single);
    assert!((sum.hyper - hyper).norm() < 3e-3, "{}", sum.hyper);
    assert!(sum.double.norm() < 1e-12 && sum.adjoint.norm() < 1e-9);
}

/// A closed skin is seen from inside under the whole solid angle, from
/// outside under none.
#[test]
fn a_closed_skin_has_its_solid_angle() {
    let skin = ball([0.0; 3], 1.0, 1);
    let seen = |x: V3| -> c64 {
        let mut sum = c64::default();
        for p in skin.pieces() {
            sum += influence(&p, x, [1.0, 0.0, 0.0], 0.0).double;
        }
        sum
    };
    assert!((seen([0.3, 0.2, -0.5]) + 1.0).norm() < 1e-4);
    assert!(seen([1.3, 0.2, -0.5]).norm() < 1e-4);
}
