// SPDX-License-Identifier: AGPL-3.0-or-later
//! The point of a triangle nearest to a place.
//! C. Ericson, Real-Time Collision Detection (2005), 5.1.5.

use glam::DVec3;

/// As weights of its corners.
pub(crate) fn nearest(p: DVec3, [a, b, c]: [DVec3; 3]) -> [f64; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let whole = va + vb + vc;
    [va / whole, vb / whole, vc / whole]
}

/// That point itself.
pub(crate) fn foot(p: DVec3, corners: [DVec3; 3]) -> DVec3 {
    let w = nearest(p, corners);
    corners[0] * w[0] + corners[1] * w[1] + corners[2] * w[2]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Chance;

    /// No point of the triangle is nearer than the one found.
    #[test]
    fn nothing_of_the_triangle_is_nearer() {
        let mut chance = Chance::new(11);
        for _ in 0..200 {
            let corners = [chance.shift(), chance.shift(), chance.shift()];
            let p = 1.5 * chance.shift();
            let near = foot(p, corners).distance(p);
            for i in 0..=20 {
                for j in 0..=20 - i {
                    let (u, v) = (f64::from(i) / 20.0, f64::from(j) / 20.0);
                    let q = corners[0] * (1.0 - u - v) + corners[1] * u + corners[2] * v;
                    assert!(near <= q.distance(p) + 1e-12);
                }
            }
        }
    }
}
