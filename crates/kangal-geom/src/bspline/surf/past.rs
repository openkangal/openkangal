// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a surface may be continued past an end of its domain.
//!
//! The end span's polynomials continue the surface, but they know nothing of it
//! beyond that span. A wing whose skin ends at a blunt edge in spans a
//! hundredth of the length each slows down towards the edge; its polynomials
//! come to rest a little past it, turn round and run back over the skin, a few
//! ten-thousandths off. A point of the skin would get parameters of the
//! continuation, whose normal shows the other way, and a ray would go through
//! the skin without meeting it. So the continuation ends where it slows down
//! so.

use super::*;

/// Places across the end from which the continuation is looked at.
const ACROSS: usize = 9;
/// The first look, as a share of the extension, and how much farther each next
/// one is; then the same where it turned back.
const COARSE: [f64; 2] = [1e-3, 2.0];
const FINE: [f64; 2] = [1e-4, 1.03];
/// A continuation that comes to rest is slower than this share of its speed at
/// the end before it turns back. One that only bends round (a scroll, a
/// thread) keeps its speed.
const SLOW: f64 = 0.5;
/// Of the fastest place across an end, what counts as standing still.
const STILL: f64 = 1e-6;

/// The shares of an extension looked at.
fn shares([first, times]: [f64; 2]) -> impl Iterator<Item = f64> {
    std::iter::successors(Some(first), move |x| {
        (*x < 1.0).then_some((x * times).min(1.0))
    })
}

impl BsplineSurface {
    /// `far`, or less where the surface continued past an end of direction
    /// `dir` turns back over itself within it.
    pub(super) fn past_ends(&self, dir: usize, far: f64) -> f64 {
        let d = self.domain();
        let across = |k: usize| {
            let [lo, hi] = d[1 - dir];
            lo + (hi - lo) * k as f64 / (ACROSS - 1) as f64
        };
        let mut far = far;
        for (end, way) in [(d[dir][0], -1.0), (d[dir][1], 1.0)] {
            let along = |k: usize, past: f64| {
                let mut uv = DVec2::splat(across(k));
                uv[dir] = end + way * past;
                self.d1(uv)[dir]
            };
            let speeds: Vec<f64> = (0..ACROSS).map(|k| along(k, 0.0).length()).collect();
            let most = speeds.iter().copied().fold(0.0, f64::max);
            for (k, speed) in speeds.iter().enumerate() {
                // A pole, or a corner where the end is a point.
                if *speed <= STILL * most.max(self.length_at(dir, across(k))) {
                    continue;
                }
                let start = along(k, 0.0);
                let back = |share: &f64| along(k, share * far).dot(start) <= 0.0;
                if !shares(COARSE).any(|share| back(&share)) {
                    continue;
                }
                let slow = shares(FINE)
                    .take_while(|share| !back(share))
                    .find(|share| along(k, share * far).length() < SLOW * speed);
                far *= slow.unwrap_or(1.0);
            }
        }
        far
    }

    /// The straight distance between the ends of direction `dir`, per unit of
    /// its parameter, at `other` of the other direction.
    fn length_at(&self, dir: usize, other: f64) -> f64 {
        let [lo, hi] = self.domain()[dir];
        let at = |t: f64| {
            let mut uv = DVec2::splat(other);
            uv[dir] = t;
            self.eval(uv)
        };
        at(lo).distance(at(hi)) / (hi - lo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The skin of a wing: from the upper edge of its blunt end round the nose
    /// to the lower one, the spans short beside the end.
    fn wing() -> BsplineSurface {
        let upper = [
            [0.0, 0.3],
            [0.053, 0.306],
            [0.289, 0.331],
            [1.041, 0.414],
            [2.78, 0.592],
            [6.366, 1.003],
            [17.413, 1.775],
            [32.617, 4.838],
            [113.845, 0.0],
        ];
        let lower = upper.iter().rev().skip(1).map(|&[x, y]| [x, -y]);
        let chord: Vec<[f64; 2]> = upper.iter().copied().chain(lower).collect();
        let knots = [0.0, 0.0, 0.0, 0.0, 0.005, 0.01, 0.02, 0.04, 0.08, 0.2, 0.5];
        let mirrored = knots.iter().rev().skip(1).map(|k| 1.0 - k);
        let u: Vec<f64> = knots.iter().copied().chain(mirrored).collect();
        let points = chord
            .iter()
            .flat_map(|&[x, y]| [0.0, 40.0].map(|z| DVec3::new(x, y, z)))
            .collect();
        let knots = [u, vec![0.0, 0.0, 1.0, 1.0]];
        BsplineSurface::new([3, 1], knots, [17, 2], points, None).unwrap()
    }

    #[test]
    fn a_continuation_that_turns_back_is_cut_off() {
        let s = wing();
        assert!(s.extension(0) < 0.05, "{}", s.extension(0));
        assert_eq!(s.extension(1), EXTENSION);
        // Every point of the skin gets parameters of the skin.
        for k in 0..=2000 {
            let uv = DVec2::new(k as f64 / 2000.0, 0.37);
            let p = s.eval(uv);
            for off in [0.0, 1e-4, -1e-4] {
                let found = s.project(p + s.normal(uv) * off);
                let (q, n) = (s.eval(found), s.normal(found));
                assert!(q.distance(p) <= 1e-6, "{uv}: {found}");
                assert!(n.dot(s.normal(uv)) > 0.99, "{uv}: {found}");
            }
        }
    }

    /// A line through the skin beside its end meets it.
    #[test]
    fn a_line_through_the_skin_beside_its_end_meets_it() {
        use crate::curve::{Curve, Line};
        use crate::intersect::curve_surface_in;
        let s = wing();
        let surface = Surface::Bspline(std::sync::Arc::new(s.clone()));
        for x in [0.02, 0.05, 0.1, 0.3, 0.7, 1.2, 2.0, 5.0] {
            for lean in [-0.4, 0.0, 0.3] {
                let line = Curve::Line(Line {
                    origin: DVec3::new(x, 0.0, 11.0),
                    dir: DVec3::new(lean * x, 1.0, 0.1).normalize(),
                });
                let up = curve_surface_in(&line, 0.0, 200.0, &surface).unwrap();
                assert_eq!(up.hits.len(), 1, "{x} {lean}: {:?}", up.hits);
            }
        }
    }
}
