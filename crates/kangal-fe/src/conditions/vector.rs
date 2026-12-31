// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small vectors and 3x3 matrices of the conditions.

pub(crate) type V3 = [f64; 3];
pub(crate) type M3 = [[f64; 3]; 3];

pub(crate) fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(crate) fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(crate) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn scale(a: V3, s: f64) -> V3 {
    a.map(|x| x * s)
}

pub(crate) fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

pub(crate) fn finite(a: V3) -> bool {
    a.iter().all(|x| x.is_finite())
}

/// `a` with length one; `None` for a zero or not finite vector.
pub(crate) fn unit(a: V3) -> Option<V3> {
    let n = norm(a);
    (n > 0.0 && n.is_finite()).then(|| scale(a, 1.0 / n))
}

/// Two unit vectors that make a right-handed frame `(u, v, w)` with the
/// unit vector `w`.
pub(crate) fn perpendiculars(w: V3) -> [V3; 2] {
    let smallest = (0..3)
        .min_by(|&i, &j| w[i].abs().total_cmp(&w[j].abs()))
        .unwrap_or(0);
    let mut axis = [0.0; 3];
    axis[smallest] = 1.0;
    let u = cross(axis, w);
    let u = scale(u, 1.0 / norm(u));
    [u, cross(w, u)]
}

pub(crate) fn times(m: &M3, v: V3) -> V3 {
    m.map(|r| dot(r, v))
}

/// `sum k_i a_i a_iᵀ` over the unit vectors `axes`.
pub(crate) fn from_axes(axes: &M3, k: V3) -> M3 {
    let mut m = [[0.0; 3]; 3];
    for (a, k) in axes.iter().zip(k) {
        for (row, x) in m.iter_mut().zip(a) {
            for (c, y) in row.iter_mut().zip(a) {
                *c += k * x * y;
            }
        }
    }
    m
}

/// Solves `m x = b`; `None` when `m` is singular for its size.
pub(crate) fn solve3(m: &M3, b: V3) -> Option<V3> {
    let size = m.iter().flatten().fold(0.0f64, |a, x| a.max(x.abs()));
    let [r0, r1, r2] = *m;
    let cofactors = [cross(r1, r2), cross(r2, r0), cross(r0, r1)];
    let det = dot(r0, cofactors[0]);
    if !(det.abs() > 1e-12 * size.powi(3)) {
        return None;
    }
    let mut x = [0.0; 3];
    for (c, b) in cofactors.iter().zip(b) {
        x = add(x, scale(*c, b / det));
    }
    Some(x)
}
