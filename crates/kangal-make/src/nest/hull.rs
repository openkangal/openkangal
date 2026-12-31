// SPDX-License-Identifier: AGPL-3.0-or-later
//! The convex hull of points in the plane.

use glam::DVec2;

/// A corner this near to the line through its neighbours is none, mm.
const STRAIGHT: f64 = 1e-9;

/// The convex hull, counter-clockwise, without corners on straight sides
/// (Andrew's chains).
pub(crate) fn hull(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.retain(|p| p.is_finite());
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup_by(|a, b| a.distance(*b) < STRAIGHT);
    if points.len() < 3 {
        return points;
    }
    // No tolerance here: rounding shuffles the points of an upright side, and
    // with one a true corner would go for a point farther back on its side.
    let chain = |of: &mut dyn Iterator<Item = DVec2>| {
        let mut out: Vec<DVec2> = Vec::new();
        for p in of {
            while let [.., a, b] = out[..] {
                if (b - a).perp_dot(p - a) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut out = chain(&mut points.iter().copied());
    out.extend(chain(&mut points.iter().rev().copied()));
    // Once round: corners that only rounding makes.
    let mut i = 0;
    for _ in 0..out.len() {
        let n = out.len();
        if n < 3 {
            break;
        }
        i %= n;
        let [a, q, b] = [out[(i + n - 1) % n], out[i], out[(i + 1) % n]];
        let side = b - a;
        if side.perp_dot(q - a) >= -STRAIGHT * side.length() {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points along the sides of 200 x 60, off them by no more than rounding.
    #[test]
    fn points_along_a_side_are_no_corners() {
        for off in [0.0, 1e-15, 1e-14, 1e-12, 1e-10] {
            let shake = |k: usize| off * [0.3, -1.0, 0.7, -0.2, 1.0][k % 5];
            let mut all = Vec::new();
            for k in 0..=10 {
                let t = k as f64 / 10.0;
                for (n, p) in [
                    (200.0 * t, 0.0),
                    (200.0, 60.0 * t),
                    (200.0 * t, 60.0),
                    (0.0, 60.0 * t),
                ]
                .into_iter()
                .enumerate()
                {
                    all.push(DVec2::new(p.0 + shake(k + n), p.1 + shake(3 * k + n)));
                }
            }
            let made = hull(all);
            assert_eq!(made.len(), 4, "{off}: {made:?}");
            for corner in [(0.0, 0.0), (200.0, 0.0), (200.0, 60.0), (0.0, 60.0)] {
                let corner = DVec2::from(corner);
                assert!(made.iter().any(|p| p.distance(corner) < 1e-8), "{off}");
            }
        }
    }
}
