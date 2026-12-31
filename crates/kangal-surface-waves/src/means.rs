// SPDX-License-Identifier: AGPL-3.0-or-later
//! Means of the wave `G = exp(-jkR) / 4πR` over a triangle, seen from a point.

use crate::element::turned;
use crate::flat;
use crate::skin::{place, Triangle};
use faer::c64;
use kangal_field::vec3::{norm, sub, V3};
use kangal_waves::C3;
use std::f64::consts::PI;

/// Closer than so many longest edges `1/R` is taken by hand.
pub(crate) const NEAR: f64 = 2.5;
/// Parts of each side of a triangle that is near.
const PARTS: usize = 4;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Means {
    /// Of `G`.
    pub whole: c64,
    /// Of `G r'`.
    pub along: C3,
    /// Of `grad G`, by the point it is seen from.
    pub slope: C3,
}

/// The shares of the corners for the points of a near triangle.
pub(crate) fn inner() -> Vec<V3> {
    let mut out = Vec::with_capacity(3 * PARTS * PARTS);
    let parts = PARTS as f64;
    let corner = |i: usize, j: usize| -> V3 {
        let (i, j) = (i as f64, j as f64);
        [(parts - i - j) / parts, i / parts, j / parts]
    };
    let mut part = |c: [V3; 3]| {
        for own in 0..3 {
            let share = |n: usize| if n == own { 2.0 / 3.0 } else { 1.0 / 6.0 };
            out.push(place(&c, [share(0), share(1), share(2)]));
        }
    };
    for i in 0..PARTS {
        for j in 0..PARTS - i {
            part([corner(i, j), corner(i + 1, j), corner(i, j + 1)]);
            if i + j + 1 < PARTS {
                part([corner(i + 1, j + 1), corner(i, j + 1), corner(i + 1, j)]);
            }
        }
    }
    out
}

fn add(to: &mut C3, factor: c64, v: V3) {
    for (to, v) in to.iter_mut().zip(v) {
        *to += factor * v;
    }
}

impl Means {
    /// Of a triangle far from `r`, by its three points.
    pub fn far(points: &[V3; 3], r: V3, k: f64) -> Means {
        let mut out = Means::default();
        for p in points {
            let way = sub(r, *p);
            let far = norm(way);
            let wave = turned(k * far) * (1.0 / (12.0 * PI * far));
            out.whole += wave;
            add(&mut out.along, wave, *p);
            let falls = c64::new(1.0, k * far) * wave * (-1.0 / (far * far));
            add(&mut out.slope, falls, way);
        }
        out
    }

    /// Of one near `r`; `shares` are those of [`inner`]. `own`: `r` lies on it, and
    /// what the slope adds there is counted elsewhere.
    pub fn near(t: &Triangle, shares: &[V3], r: V3, k: f64, own: bool) -> Means {
        let mut out = Means::default();
        let share = 1.0 / (4.0 * PI * shares.len() as f64);
        for s in shares {
            let p = place(&t.corners, *s);
            let way = sub(r, p);
            let far = norm(way);
            let turn = turned(k * far);
            // `(exp(-jkR) - 1) / R` goes to `-jk`.
            let rest = if k * far < 1e-9 {
                c64::new(0.0, -k * share)
            } else {
                (turn - 1.0) * (share / far)
            };
            out.whole += rest;
            add(&mut out.along, rest, p);
            if !own {
                let falls = c64::new(1.0, k * far) * turn * (-share / (far * far * far));
                add(&mut out.slope, falls, way);
            }
        }
        let (whole, along) = flat::over(t, r);
        let by = 1.0 / (4.0 * PI * t.area);
        out.whole += whole * by;
        add(&mut out.along, c64::new(by, 0.0), along);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_points_of_a_near_triangle_are_even() {
        let all = inner();
        assert_eq!(all.len(), 48);
        for k in 0..3 {
            let mean = all.iter().map(|s| s[k]).sum::<f64>() / 48.0;
            assert!((mean - 1.0 / 3.0).abs() < 1e-14);
        }
    }

    /// Both ways agree where both are good.
    #[test]
    fn near_and_far_meet() {
        let t = Triangle::of([[0.0; 3], [1.0, 0.0, 0.0], [0.3, 0.9, 0.0]]).unwrap();
        let (r, k) = ([2.0, 3.0, 4.0], 0.7);
        let near = Means::near(&t, &inner(), r, k, false);
        let far = Means::far(&t.points(), r, k);
        let off = |a: c64, b: c64| (a - b).norm();
        assert!(off(near.whole, far.whole) < 1e-4 * far.whole.norm());
        for i in 0..3 {
            assert!(off(near.along[i], far.along[i]) < 1e-3 * far.whole.norm());
            assert!(off(near.slope[i], far.slope[i]) < 1e-3 * far.slope[2].norm());
        }
    }
}
