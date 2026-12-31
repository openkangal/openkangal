// SPDX-License-Identifier: AGPL-3.0-or-later
//! The motion that brings points onto their partners (B. K. P. Horn, 1987):
//! the turn is the eigenvector of a 4 by 4 matrix, so it is never a mirror.

use super::eigen::eigen;
use super::Pose;
use glam::{DMat3, DQuat, DVec3};

/// Below this share of the longer extent points count as lying on one line.
const LINE: f64 = 1e-6;

/// The best motion of `from` onto `to`, pair by pair. `None` for fewer than
/// three pairs and for points on one line, which leave a turn open.
pub fn of_pairs(from: &[DVec3], to: &[DVec3]) -> Option<Pose> {
    let n = from.len();
    if n < 3 || to.len() != n {
        return None;
    }
    let middle = |p: &[DVec3]| p.iter().sum::<DVec3>() / n as f64;
    let (a, b) = (middle(from), middle(to));
    for (points, m) in [(from, a), (to, b)] {
        let (values, _) = spread(points.iter().map(|p| *p - m));
        if values[1] <= LINE * LINE * values[2] || !values[2].is_normal() {
            return None;
        }
    }
    // s[i][j] = sum of (from - a)_i (to - b)_j.
    let mut s = [[0.0; 3]; 3];
    for (p, q) in from.iter().zip(to) {
        let (p, q) = ((*p - a).to_array(), (*q - b).to_array());
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += p[i] * q[j];
            }
        }
    }
    let trace = s[0][0] + s[1][1] + s[2][2];
    let across = [s[1][2] - s[2][1], s[2][0] - s[0][2], s[0][1] - s[1][0]];
    let mut m = [[0.0; 4]; 4];
    m[0][0] = trace;
    for i in 0..3 {
        m[0][i + 1] = across[i];
        m[i + 1][0] = across[i];
        for j in 0..3 {
            m[i + 1][j + 1] = s[i][j] + s[j][i] - if i == j { trace } else { 0.0 };
        }
    }
    let q = eigen(m).1[3];
    let turn = DMat3::from_quat(DQuat::from_xyzw(q[1], q[2], q[3], q[0]).normalize());
    Some(Pose {
        turn,
        shift: b - turn * a,
    })
}

/// The eigenvalues, the least first, and directions of the spread of `points`
/// about the origin.
pub(super) fn spread(points: impl Iterator<Item = DVec3>) -> ([f64; 3], [DVec3; 3]) {
    let mut m = [[0.0; 3]; 3];
    for p in points {
        let p = p.to_array();
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += p[i] * p[j];
            }
        }
    }
    let (values, vectors) = eigen(m);
    (values, vectors.map(DVec3::from_array))
}
