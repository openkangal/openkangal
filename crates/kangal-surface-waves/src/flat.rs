// SPDX-License-Identifier: AGPL-3.0-or-later
//! What `1/R` comes to over a flat triangle, by hand.

use crate::skin::Triangle;
use kangal_field::vec3::{add, cross, dot, norm, sub, V3};

/// `∫ dS' / R` and `∫ r' dS' / R` for the distance `R` from `r` to `r'`.
pub(crate) fn over(t: &Triangle, r: V3) -> (f64, V3) {
    let height = dot(sub(r, t.corners[0]), t.normal);
    let mut foot = r;
    add(&mut foot, -height, t.normal);
    let far = height.abs();
    let (mut whole, mut along) = (0.0, [0.0; 3]);
    for i in 0..3 {
        let (a, b) = (t.corners[i], t.corners[(i + 1) % 3]);
        let length = norm(sub(b, a));
        let way = sub(b, a).map(|v| v / length);
        let out = cross(way, t.normal);
        let before = sub(a, foot);
        let (p, low) = (dot(before, out), dot(before, way));
        let high = low + length;
        let square = p * p + far * far;
        let [to_low, to_high] = [low, high].map(|l| (square + l * l).sqrt());
        // Two forms of one number, each good on its side of the foot.
        let grows = if square < 1e-24 * length * length {
            0.0
        } else if low + high > 0.0 {
            ((to_high + high) / (to_low + low)).ln()
        } else {
            ((to_low - low) / (to_high - high)).ln()
        };
        let turn = |l: f64, to: f64| (p * l).atan2(square + far * to);
        whole += p * grows - far * (turn(high, to_high) - turn(low, to_low));
        let part = 0.5 * (square * grows + high * to_high - low * to_low);
        add(&mut along, part, out);
    }
    add(&mut along, whole, foot);
    (whole, along)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::place;

    /// Against many small pieces.
    #[test]
    fn it_is_the_sum_over_small_pieces() {
        let t = Triangle::of([[0.0; 3], [2.0, 0.1, 0.0], [0.4, 1.3, 0.2]]).unwrap();
        for r in [[0.7, 0.5, 0.9], [3.0, -1.0, 0.4], [0.8, 0.4, -0.6]] {
            const CUT: usize = 200;
            let (mut whole, mut along) = (0.0, [0.0; 3]);
            let share = t.area / (CUT * CUT) as f64;
            for i in 0..CUT {
                for j in 0..CUT - i {
                    for up in [false, true] {
                        if up && i + j + 1 == CUT {
                            continue;
                        }
                        let more = if up { 2.0 / 3.0 } else { 1.0 / 3.0 };
                        let [u, v] = [i, j].map(|n| (n as f64 + more) / CUT as f64);
                        let p = place(&t.corners, [1.0 - u - v, u, v]);
                        let over = share / norm(sub(p, r));
                        whole += over;
                        add(&mut along, over, p);
                    }
                }
            }
            let (found, by_place) = over(&t, r);
            assert!((found / whole - 1.0).abs() < 1e-5, "{found} {whole}");
            for k in 0..3 {
                assert!(
                    (by_place[k] - along[k]).abs() < 1e-4,
                    "{by_place:?} {along:?}"
                );
            }
        }
    }

    /// In the middle of an even triangle with edges 1: `√3 ln(2 + √3)`.
    #[test]
    fn it_is_finite_on_the_triangle() {
        let high = 0.75f64.sqrt();
        let t = Triangle::of([[0.0; 3], [1.0, 0.0, 0.0], [0.5, high, 0.0]]).unwrap();
        let known = 3f64.sqrt() * (2.0 + 3f64.sqrt()).ln();
        assert!((over(&t, t.centre).0 - known).abs() < 1e-12);
    }
}
