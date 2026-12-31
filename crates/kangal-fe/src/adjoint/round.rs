// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies whose material axes go round a line (docs/design/adjoint.md, "Axes
//! of the material"). Each element has the stiffness of the axes in the middle
//! of its corners. When that middle goes round the line by an angle, the axes
//! turn with it: with `W` the matrix that turns by a unit angle and the strain
//! `e` held, the stress changes by `W s - s W + D (e W - W e)`.

use super::domain::stress;
use crate::conditions::vector::{add, cross, dot, scale, sub, M3, V3};

/// The stiffness of the elements of a body with axes round a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    /// Stress for a unit strain of each element, MPa.
    pub stiffness: Vec<[[f64; 6]; 6]>,
    /// The line: a point of it and its unit direction.
    pub point: V3,
    pub direction: V3,
}

impl Round {
    /// The angle by which the axes of an element turn for each mm that one of its
    /// corners goes along x, y and z. On the line itself they have no
    /// way round, and none.
    pub(super) fn by_corner(&self, nodes: &[V3], conn: &[u32]) -> V3 {
        let corners = conn[..4].iter().map(|n| nodes[*n as usize]);
        let middle = scale(corners.fold([0.0; 3], add), 0.25);
        let off = sub(middle, self.point);
        let arm = sub(off, scale(self.direction, dot(off, self.direction)));
        let far = dot(arm, arm);
        match far > 1e-18 {
            true => scale(cross(self.direction, arm), 0.25 / far),
            false => [0.0; 3],
        }
    }

    /// How the stress of the displacement gradient `h` changes when the axes of
    /// element `e` turn by a unit angle.
    pub(super) fn turned(&self, e: usize, h: &M3) -> M3 {
        let d = &self.stiffness[e];
        let [x, y, z] = self.direction;
        let w = [[0.0, -z, y], [z, 0.0, -x], [-y, x, 0.0]];
        let strain = [0, 1, 2].map(|i| [0, 1, 2].map(|j| 0.5 * (h[i][j] + h[j][i])));
        let s = stress(d, h);
        let own = less(&times(&w, &s), &times(&s, &w));
        let more = stress(d, &less(&times(&strain, &w), &times(&w, &strain)));
        [0, 1, 2].map(|i| add(own[i], more[i]))
    }
}

fn times(a: &M3, b: &M3) -> M3 {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

fn less(a: &M3, b: &M3) -> M3 {
    [0, 1, 2].map(|i| sub(a[i], b[i]))
}

/// `a : b`.
pub(super) fn both(a: &M3, b: &M3) -> f64 {
    a.iter().zip(b).map(|(a, b)| dot(*a, *b)).sum()
}
