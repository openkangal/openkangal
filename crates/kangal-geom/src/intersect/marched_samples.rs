// SPDX-License-Identifier: AGPL-3.0-or-later
//! The points a marched curve is drawn, charted and checked by
//! (docs/design/intersections.md, "Points along an edge").
//!
//! Every point off the skeleton is refined onto both surfaces, and the same
//! edge is sampled again and again: by the check of a solid, by the boolean
//! that takes it (twice, coarsely and finely), by the check of the result and
//! by its triangles. The last samples are kept by a digest of the curve and
//! the range.

use super::marched::MarchedCurve;
use crate::kept::Kept;
use crate::recent::Digest;
use glam::DVec3;
use std::hash::Hash;
use std::sync::Arc;

type Points = Arc<[DVec3]>;

/// About 24 MB of points.
static KEPT: Kept<Points> = Kept::new(1 << 19);

impl MarchedCurve {
    /// The points of the curve at [`MarchedCurve::sample_params`].
    pub fn sample_points(self: &Arc<Self>, t0: f64, t1: f64, segments: usize) -> Points {
        let mut d = Digest::new();
        (
            super::marched_digest::digest(self),
            t0.to_bits(),
            t1.to_bits(),
            segments,
        )
            .hash(&mut d);
        let key = d.key();
        if let Some(points) = KEPT.get(key) {
            return points;
        }
        let made: Points = self
            .sample_params(t0, t1, segments)
            .into_iter()
            .map(|t| {
                crate::interrupt::stop_here();
                self.eval(t)
            })
            .collect();
        KEPT.put(key, made.clone(), made.len());
        made
    }
}
