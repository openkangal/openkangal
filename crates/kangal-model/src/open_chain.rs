// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sketch that is one open chain, and what closes it: the material its
//! ends lie on, or a frame far around the body that its ends are carried on
//! to (docs/design/features.md §2, docs/design/revolve.md §5).

use crate::body::Body;
use crate::build::SKETCH_TOL;
use crate::sketch::{Element, ElementId, SketchEntity};
use glam::DVec2;
use kangal_kernel::geom::Plane;

/// One curve of an open chain, in chain order: the sketch element and
/// whether the chain runs through it from its end to its start.
pub(crate) struct Link<'a> {
    pub curve: &'a SketchEntity,
    pub element: ElementId,
    pub reversed: bool,
}

/// The two ends of a sketch curve that can be part of an open chain.
fn curve_ends(c: &SketchEntity) -> Option<[DVec2; 2]> {
    use SketchEntity as C;
    match c {
        C::Line { a, b } => Some([*a, *b]),
        C::Arc { start, end, .. } => Some([*start, *end]),
        C::Spline {
            points,
            closed: false,
            ..
        } if points.len() >= 2 => Some([points[0], points[points.len() - 1]]),
        _ => None,
    }
}

/// The unit direction of `c` at its start (`at_end` false) or its end, as
/// the curve runs from start to end.
fn curve_tangent(c: &SketchEntity, at_end: bool) -> DVec2 {
    use SketchEntity as C;
    let t = match c {
        C::Line { a, b } => *b - *a,
        C::Arc { center, start, end } => {
            let r = if at_end {
                *end - *center
            } else {
                *start - *center
            };
            DVec2::new(-r.y, r.x)
        }
        C::Spline { points, .. } => {
            let n = points.len();
            if at_end {
                points[n - 1] - points[n - 2]
            } else {
                points[1] - points[0]
            }
        }
        _ => DVec2::X,
    };
    t.normalize_or_zero()
}

impl Link<'_> {
    /// The chain's ends of this curve: where the chain enters and leaves.
    pub fn ends(&self) -> [DVec2; 2] {
        let [a, b] = curve_ends(self.curve).expect("chain curves have ends");
        if self.reversed {
            [b, a]
        } else {
            [a, b]
        }
    }

    /// The chain's direction where it enters (`false`) or leaves the curve.
    pub fn tangent(&self, leaving: bool) -> DVec2 {
        if self.reversed {
            -curve_tangent(self.curve, !leaving)
        } else {
            curve_tangent(self.curve, leaving)
        }
    }

    /// Points along the curve in chain order (for the area of a loop).
    pub fn points(&self) -> Vec<DVec2> {
        let mut p = self.curve.polyline();
        if self.reversed {
            p.reverse();
        }
        p
    }
}

/// The profile elements as one open chain, in chain order: from the free
/// end of the element drawn first (its start when both its ends are
/// free). `None` when they are not exactly one open chain.
pub(crate) fn open_chain<'a>(elements: &[&'a Element]) -> Option<Vec<Link<'a>>> {
    let tol = SKETCH_TOL;
    let ends: Vec<[DVec2; 2]> = elements
        .iter()
        .map(|e| curve_ends(&e.curve))
        .collect::<Option<_>>()?;
    let meets = |p: DVec2| -> usize {
        ends.iter()
            .flatten()
            .filter(|q| p.distance(**q) <= tol)
            .count()
    };
    let free: Vec<(usize, usize)> = (0..ends.len())
        .flat_map(|i| [(i, 0), (i, 1)])
        .filter(|&(i, k)| meets(ends[i][k]) == 1)
        .collect();
    if free.len() != 2 {
        return None;
    }
    let &(first, k) = free
        .iter()
        .min_by_key(|(i, k)| (elements[*i].id, *k))
        .expect("two free ends");
    let mut chain = Vec::with_capacity(elements.len());
    let mut used = vec![false; elements.len()];
    let (mut at, mut current) = (ends[first][1 - k], first);
    used[first] = true;
    chain.push(Link {
        curve: &elements[first].curve,
        element: elements[first].id,
        reversed: k == 1,
    });
    loop {
        let next = (0..ends.len()).find_map(|i| {
            if used[i] || i == current {
                return None;
            }
            (0..2)
                .find(|&k| ends[i][k].distance(at) <= tol)
                .map(|k| (i, k))
        });
        let Some((i, k)) = next else { break };
        used[i] = true;
        current = i;
        at = ends[i][1 - k];
        chain.push(Link {
            curve: &elements[i].curve,
            element: elements[i].id,
            reversed: k == 1,
        });
    }
    (chain.len() == elements.len()).then_some(chain)
}

/// Twice the signed area of the closed polygon `points` (positive when
/// counter-clockwise).
pub(crate) fn signed_area(points: &[DVec2]) -> f64 {
    (0..points.len())
        .map(|i| points[i].perp_dot(points[(i + 1) % points.len()]))
        .sum()
}

/// Does the segment from the chain's end `end` back to its start lie on
/// material, so that it closes the chain? Just beyond it, away from the
/// region on the chain's left or right, on either side of `plane`.
pub(crate) fn closes_on_material(
    body: &Body,
    plane: &Plane,
    start: DVec2,
    end: DVec2,
    left: bool,
) -> bool {
    let d = (start - end).normalize_or_zero();
    let into_region = if left {
        DVec2::new(-d.y, d.x)
    } else {
        DVec2::new(d.y, -d.x)
    };
    let mid = (start + end) / 2.0;
    let size = start.distance(end).max(1.0);
    let probe = mid - into_region * (1e-3 * size);
    [1.0, -1.0].iter().any(|h| {
        let p = plane.point(probe, h * 1e-3 * size);
        kangal_kernel::boolean::point_in_solid(&body.solid, p) == Some(true)
    })
}

/// A rectangle far around what a chain cuts, its corners counter-clockwise.
pub(crate) struct Frame(pub [DVec2; 4]);

impl Frame {
    /// Where the ray from `p`, a point inside, along the unit `d` leaves.
    pub fn exit(&self, p: DVec2, d: DVec2) -> DVec2 {
        let t = (0..4)
            .filter_map(|i| {
                let (a, b) = (self.0[i], self.0[(i + 1) % 4]);
                let inward = (b - a).perp().normalize_or_zero();
                let speed = -d.dot(inward);
                (speed > 1e-12).then(|| (p - a).dot(inward) / speed)
            })
            .fold(f64::INFINITY, f64::min);
        p + d * t
    }

    /// Where a point of the boundary is, going round it from its first
    /// corner: 0 to 4.
    fn along(&self, p: DVec2) -> f64 {
        (0..4)
            .map(|i| {
                let (a, b) = (self.0[i], self.0[(i + 1) % 4]);
                let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                (a.lerp(b, t).distance(p), i as f64 + t)
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map_or(0.0, |x| x.1)
    }

    /// The corners passed from `from` round to `to`, two points of the
    /// boundary, counter-clockwise or the other way.
    pub fn corners_between(&self, from: DVec2, to: DVec2, counter_clockwise: bool) -> Vec<usize> {
        let (a, b) = (self.along(from), self.along(to));
        let mut out = Vec::new();
        if counter_clockwise {
            let stop = if b > a { b } else { b + 4.0 };
            let mut k = a.floor() + 1.0;
            while k < stop {
                out.push((k as usize) % 4);
                k += 1.0;
            }
        } else {
            let stop = if b < a { b } else { b - 4.0 };
            let mut k = a.ceil() - 1.0;
            while k > stop {
                out.push(k.rem_euclid(4.0) as usize);
                k -= 1.0;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Frame = Frame([
        DVec2::new(0.0, 0.0),
        DVec2::new(10.0, 0.0),
        DVec2::new(10.0, 4.0),
        DVec2::new(0.0, 4.0),
    ]);

    #[test]
    fn a_ray_leaves_the_frame_at_the_first_side_it_meets() {
        let at = FRAME.exit(DVec2::new(5.0, 1.0), DVec2::X);
        assert!(at.abs_diff_eq(DVec2::new(10.0, 1.0), 1e-12));
        let slanted = DVec2::new(1.0, 1.0).normalize();
        let at = FRAME.exit(DVec2::new(5.0, 1.0), slanted);
        assert!(at.abs_diff_eq(DVec2::new(8.0, 4.0), 1e-12));
    }

    #[test]
    fn both_ways_round_pass_every_corner_once() {
        let (a, b) = (DVec2::new(10.0, 1.0), DVec2::new(0.0, 1.0));
        assert_eq!(FRAME.corners_between(a, b, true), [2, 3]);
        assert_eq!(FRAME.corners_between(a, b, false), [1, 0]);
        // Along one side: straight, or all the way round.
        let (a, b) = (DVec2::new(3.0, 0.0), DVec2::new(7.0, 0.0));
        assert!(FRAME.corners_between(a, b, true).is_empty());
        assert_eq!(FRAME.corners_between(a, b, false), [0, 3, 2, 1]);
    }
}
