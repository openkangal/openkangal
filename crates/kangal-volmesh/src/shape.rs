// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shape measure the improvement works with: the square of the sine of
//! the worst dihedral angle of a tet. It orders tets exactly like
//! `min(smallest angle, 180° - largest angle)` but needs four cross products
//! and no square root or arc cosine.
//!
//! Design: `docs/design/mesher-robustness.md`.

use crate::predicates::orient;
use glam::DVec3;

/// Shape of a tet in `[0, 1]`, 0 when flat; -1 when it is not positively
/// oriented (exact sign).
#[inline]
pub(crate) fn shape(p: [DVec3; 4]) -> f64 {
    if orient(p[0], p[1], p[2], p[3]) <= 0.0 {
        return -1.0;
    }
    let (u, v, w) = (p[1] - p[0], p[2] - p[0], p[3] - p[0]);
    // Area vectors of the faces opposite corners 1, 2, 3 and 0; they sum to
    // zero.
    let a = v.cross(w);
    let b = w.cross(u);
    let c = u.cross(v);
    let d = -(a + b + c);
    let (la, lb, lc, ld) = (
        a.length_squared(),
        b.length_squared(),
        c.length_squared(),
        d.length_squared(),
    );
    let cos2 = |x: DVec3, y: DVec3, l: f64| {
        let t = x.dot(y);
        t * t / l
    };
    let worst = cos2(a, b, la * lb)
        .max(cos2(a, c, la * lc))
        .max(cos2(b, c, lb * lc))
        .max(cos2(a, d, la * ld))
        .max(cos2(b, d, lb * ld))
        .max(cos2(c, d, lc * ld));
    // A face without area makes a NaN, which `max` drops: such a tet is
    // flat for every purpose here.
    if la.min(lb).min(lc).min(ld) <= 0.0 || !worst.is_finite() {
        return 0.0;
    }
    (1.0 - worst).max(0.0)
}

/// The shape value of a worst dihedral angle of `degrees`.
pub(crate) fn level(degrees: f64) -> f64 {
    degrees.to_radians().sin().powi(2)
}

#[cfg(test)]
#[path = "shape_tests.rs"]
mod tests;
