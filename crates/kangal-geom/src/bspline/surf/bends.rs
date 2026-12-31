// SPDX-License-Identifier: AGPL-3.0-or-later
//! How sharply a B-spline surface bends in a part of it
//! (docs/design/intersections.md §5, "Free-form surfaces bend in places").
//!
//! The skin of a wing bends to a few millimetres at its nose and is almost
//! flat everywhere else. One bound for the whole surface, the nose's, makes
//! the search for intersections cut the flat parts as finely as the nose. The
//! samples behind [`BsplineSurface::min_radius`] are kept on their grid, so
//! that a part of the surface is asked for its own bound.

use super::*;

/// What is known at a sample of the grid.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sample {
    /// The larger principal curvature (where there is none, the largest of
    /// the surface).
    curvature: f64,
    /// How fast a step of each parameter leads away from the line of the
    /// other: `|Su × Sv| / |Sv|` and `|Su × Sv| / |Su|`.
    away: [f64; 2],
}

/// The samples on their grid of parameters, row by row.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Bending {
    at: [Vec<f64>; 2],
    samples: Vec<Sample>,
}

impl Bending {
    /// From the derivatives and curvatures over the grid `us` by `vs`.
    pub(super) fn new(
        [us, vs]: [Vec<f64>; 2],
        found: &[([DVec3; 2], Option<f64>)],
        largest: f64,
    ) -> Bending {
        let samples = (found.iter())
            .map(|([su, sv], k)| {
                let area = su.cross(*sv).length();
                let by = |length: f64| if length > 0.0 { area / length } else { 0.0 };
                Sample {
                    curvature: k.unwrap_or(largest),
                    away: [by(sv.length()), by(su.length())],
                }
            })
            .collect();
        Bending {
            at: [us, vs],
            samples,
        }
    }

    /// The indices of the samples round `range` of direction `dir`, one
    /// more on both sides (counted on over the seam of a periodic direction).
    fn round(&self, dir: usize, range: [f64; 2], periodic: bool) -> [usize; 2] {
        let at = &self.at[dir];
        let last = at.len() - 1;
        let below = |t: f64| at.partition_point(|&x| x <= t).saturating_sub(1);
        let above = |t: f64| at.partition_point(|&x| x < t).min(last);
        // Written so that a range that is no number, or runs backwards, takes them all.
        if !(range[0] <= range[1]) {
            return [0, last];
        }
        if !periodic {
            return [
                below(range[0]).saturating_sub(1),
                (above(range[1]) + 1).min(last),
            ];
        }
        let period = at[last] - at[0];
        let length = range[1] - range[0];
        if !(length < period) {
            return [0, last];
        }
        let from = at[0] + (range[0] - at[0]).rem_euclid(period);
        let to = from + length;
        let end = if to > at[last] {
            above(to - period) + last
        } else {
            above(to)
        };
        // One turn before, so that the sample in front has an index.
        let [a, b] = [below(from) + last - 1, end + last + 1];
        if b - a >= last {
            [0, last]
        } else {
            [a, b]
        }
    }

    /// The largest curvature and the least steps away over a rectangle.
    fn over(&self, [u, v]: [[f64; 2]; 2], periodic: [bool; 2]) -> Sample {
        let mut out = Sample {
            curvature: 0.0,
            away: [f64::INFINITY; 2],
        };
        let columns = self.at[1].len();
        let place = |dir: usize, k: usize| {
            let last = self.at[dir].len() - 1;
            if periodic[dir] {
                k % last
            } else {
                k
            }
        };
        let [i0, i1] = self.round(0, u, periodic[0]);
        let [j0, j1] = self.round(1, v, periodic[1]);
        for i in i0..=i1 {
            let row = place(0, i) * columns;
            for j in j0..=j1 {
                let s = &self.samples[row + place(1, j)];
                out.curvature = out.curvature.max(s.curvature);
                for k in 0..2 {
                    out.away[k] = out.away[k].min(s.away[k]);
                }
            }
        }
        out
    }
}

/// The radius of curvature allowed for the sampled curvature `k`: halved for
/// what lies between the samples.
pub(super) fn radius(k: f64) -> f64 {
    if k > 0.0 {
        (0.5 / k).max(10.0 * tol::LINEAR)
    } else {
        f64::INFINITY
    }
}

/// Most times the part looked at grows.
const GROWINGS: usize = 6;

impl BsplineSurface {
    /// [`Self::min_radius`] of the part over the rectangle `u` by `v`: never
    /// less than that of the whole surface.
    pub fn min_radius_in(&self, u: [f64; 2], v: [f64; 2]) -> f64 {
        radius(self.cache.bending.over([u, v], self.periodic).curvature)
    }

    /// [`Self::min_radius`] of the part within the distance `reach` of the
    /// surface's point at `uv`, measured along it.
    pub fn min_radius_near(&self, uv: DVec2, reach: f64) -> f64 {
        let mut grown = [[uv.x; 2], [uv.y; 2]];
        for _ in 0..GROWINGS {
            let found = self.cache.bending.over(grown, self.periodic);
            // Half as fast between the samples.
            let needed = [0, 1].map(|k| {
                let step = 2.0 * reach / found.away[k];
                [uv[k] - step, uv[k] + step]
            });
            let holds = (grown.iter().zip(&needed)).all(|(g, n)| g[0] <= n[0] && g[1] >= n[1]);
            if holds {
                return radius(found.curvature);
            }
            for (g, n) in grown.iter_mut().zip(&needed) {
                *g = [g[0].min(n[0]), g[1].max(n[1])];
            }
        }
        self.min_radius()
    }
}

#[cfg(test)]
#[path = "bends_tests.rs"]
mod tests;
