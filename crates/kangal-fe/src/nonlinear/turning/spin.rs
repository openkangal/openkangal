// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turnings of any size: as matrices, as vectors whose length is the angle,
//! and how the vector changes with a further turn. Design:
//! `docs/design/nonlinear.md`, "Joints that turn".

use super::super::tensor::{product, M3, UNIT};
use crate::coupling::vec3::{norm, V3};

pub(super) fn times(m: &M3, v: V3) -> V3 {
    m.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
}

/// `v ×` as a matrix.
pub(super) fn skew([x, y, z]: V3) -> M3 {
    [[0.0, -z, y], [z, 0.0, -x], [-y, x, 0.0]]
}

/// `1 + one [v] + two [v]²`.
fn series(v: V3, one: f64, two: f64) -> M3 {
    let first = skew(v);
    let second = product(&first, &first);
    let mut out = UNIT;
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] += one * first[i][j] + two * second[i][j];
        }
    }
    out
}

/// The turning about `by` (O. Rodrigues).
pub(super) fn about(by: V3) -> M3 {
    let angle = norm(by);
    if angle < 1e-4 {
        let square = angle * angle;
        return series(by, 1.0 - square / 6.0, 0.5 - square / 24.0);
    }
    let half = (0.5 * angle).sin() / (0.5 * angle);
    series(by, angle.sin() / angle, 0.5 * half * half)
}

/// What [`about`] makes `m` from, at most half a turn.
pub(super) fn logarithm(m: &M3) -> V3 {
    let half = [
        0.5 * (m[2][1] - m[1][2]),
        0.5 * (m[0][2] - m[2][0]),
        0.5 * (m[1][0] - m[0][1]),
    ];
    let (sine, cosine) = (norm(half), 0.5 * (m[0][0] + m[1][1] + m[2][2] - 1.0));
    if sine < 1e-6 && cosine < 0.0 {
        return half_a_turn(m, half, sine.atan2(cosine));
    }
    let factor = if sine > 1e-9 {
        sine.atan2(cosine) / sine
    } else {
        1.0
    };
    half.map(|v| factor * v)
}

/// The same next to half a turn, where only the squares tell the axis.
fn half_a_turn(m: &M3, half: V3, angle: f64) -> V3 {
    let most = (0..3).fold(0, |b, k| if m[k][k] > m[b][b] { k } else { b });
    let axis: V3 = std::array::from_fn(|k| {
        0.5 * (m[k][most] + m[most][k]) + if k == most { 1.0 } else { 0.0 }
    });
    let along = half[0] * axis[0] + half[1] * axis[1] + half[2] * axis[2];
    let sign = if along < 0.0 { -1.0 } else { 1.0 };
    let size = sign * angle / norm(axis);
    axis.map(|v| size * v)
}

/// How the vector `by` of a turning changes when a small turn about the axes
/// of the space follows it.
pub(super) fn slope(by: V3) -> M3 {
    let angle = norm(by);
    let two = if angle < 1e-2 {
        1.0 / 12.0 + angle * angle / 720.0
    } else {
        (1.0 - 0.5 * angle / (0.5 * angle).tan()) / (angle * angle)
    };
    series(by, -0.5, two)
}
