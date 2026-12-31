// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the boundary of a face is coarser than its inside may be.
//!
//! The samples of the edges are given; a mesher asks for elements far larger
//! than the tolerance of a picture. No split inside the face brings the chord
//! between two samples nearer to the surface: splitting a triangle on such a
//! chord towards it again and again puts points within a millionth of the edge,
//! in needles that no tetrahedra fit to. So a triangle at the boundary need not
//! lie nearer to the surface than the boundary itself does.
//!
//! Design: `docs/design/mesher-robustness.md`, "The first skin".

use super::*;

/// How far the chords at each point of the boundary lie off the surface;
/// nothing where that is within the tolerance.
pub(super) struct CoarseBoundary {
    off: Vec<f64>,
}

impl CoarseBoundary {
    /// `uv` and `p` hold the points of the rings one after the other, `lens`
    /// how many each ring has.
    pub(super) fn new(chart: &Chart, uv: &[DVec2], p: &[DVec3], lens: &[usize], tol: f64) -> Self {
        let mut off = vec![0.0f64; p.len()];
        let mut first = 0;
        for &n in lens {
            for i in 0..n {
                let (a, b) = (first + i, first + (i + 1) % n);
                let middle = (uv[a] + uv[b]) / 2.0;
                let gap = chart.eval(middle) - (p[a] + p[b]) / 2.0;
                let gap = gap.dot(chart.normal(middle)).abs();
                if gap > tol {
                    off[a] = off[a].max(gap);
                    off[b] = off[b].max(gap);
                }
            }
            first += n;
        }
        CoarseBoundary { off }
    }

    /// The gap allowed to an edge or a triangle between `points` on account
    /// of the boundary they touch; 0 inside the face.
    pub(super) fn allows(&self, points: &[usize]) -> f64 {
        let off = |v: &usize| self.off.get(*v).copied().unwrap_or(0.0);
        points.iter().map(off).fold(0.0, f64::max)
    }

    /// Is the chord between the neighbours `a` and `b` of the boundary such a
    /// coarse one?
    pub(super) fn holds(&self, a: usize, b: usize) -> bool {
        self.allows(&[a]).min(self.allows(&[b])) > 0.0
    }
}
