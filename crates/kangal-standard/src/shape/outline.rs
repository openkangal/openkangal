// SPDX-License-Identifier: AGPL-3.0-or-later
//! A closed outline of lines and arcs in a plane, drawn point by point.

use glam::DVec2;
use kangal_kernel::bspline::BsplineCurve2;
use kangal_kernel::profile::{Loop, LoopKind, Region, Seg};
use std::sync::Arc;

/// Lines and arcs from corner to corner; the last one closes the outline.
#[derive(Clone, Debug)]
pub struct Outline {
    points: Vec<DVec2>,
    segs: Vec<Seg>,
}

impl Outline {
    pub fn start(x: f64, y: f64) -> Outline {
        Outline {
            points: vec![DVec2::new(x, y)],
            segs: Vec::new(),
        }
    }

    /// Of nothing yet; its area is empty.
    fn empty() -> Outline {
        Outline {
            points: Vec::new(),
            segs: Vec::new(),
        }
    }

    /// The polygon through `points`.
    pub fn polygon(points: &[[f64; 2]]) -> Outline {
        let Some((first, rest)) = points.split_first() else {
            return Outline::empty();
        };
        let first = Outline::start(first[0], first[1]);
        rest.iter().fold(first, |o, p| o.line(p[0], p[1]))
    }

    pub fn line(mut self, x: f64, y: f64) -> Outline {
        self.segs.push(Seg::Line);
        self.points.push(DVec2::new(x, y));
        self
    }

    /// An arc about `center`, counter-clockwise or not, to (x, y), which
    /// must be as far from the centre as the point before.
    pub fn arc(mut self, center: [f64; 2], ccw: bool, x: f64, y: f64) -> Outline {
        let center = DVec2::from(center);
        let radius = center.distance(self.points[self.points.len() - 1]);
        self.segs.push(Seg::Arc {
            center,
            radius,
            ccw,
        });
        self.points.push(DVec2::new(x, y));
        self
    }

    /// The curve `spline`, which starts where the outline is.
    pub fn spline(mut self, spline: BsplineCurve2) -> Outline {
        self.points.push(spline.end());
        self.segs.push(Seg::Spline {
            curve: Arc::new(spline),
            reversed: false,
        });
        self
    }

    /// The polygon through `corners`, each rounded by its radius (0: sharp).
    pub fn rounded(corners: &[([f64; 2], f64)]) -> Outline {
        let n = corners.len();
        let at = |k: usize| DVec2::from(corners[k % n].0);
        let mut outline: Option<Outline> = None;
        for k in 0..n {
            let (before, corner, after) = (at(k + n - 1), at(k), at(k + 1));
            let round = Rounding::at(before, corner, after, corners[k].1);
            let start = outline.map_or_else(
                || Outline::start(round.from.x, round.from.y),
                |o| o.line_to_another_point(round.from),
            );
            outline = Some(round.append(start));
        }
        outline.unwrap_or_else(Outline::empty)
    }

    /// A line, unless the outline is already there (two arcs that meet).
    fn line_to_another_point(self, p: DVec2) -> Outline {
        if self.points[self.points.len() - 1].distance(p) < 1e-9 {
            self
        } else {
            self.line(p.x, p.y)
        }
    }

    /// The area between this outline and `inner`, whose curves are numbered
    /// from [`HOLE`] on.
    pub fn around(self, inner: Outline) -> Region {
        let mut region = self.region();
        let mut hole = inner.region().outer.reversed();
        for number in &mut hole.src {
            *number += HOLE;
        }
        region.holes.push(hole);
        region
    }

    /// The area inside, with a last line to the first point unless the
    /// outline already ends there. Curve `i` runs from point `i`.
    pub fn region(mut self) -> Region {
        let ends = self.points.first().zip(self.points.last());
        match ends.map(|(first, last)| first.distance(*last) < 1e-9) {
            Some(true) => drop(self.points.pop()),
            Some(false) => self.segs.push(Seg::Line),
            None => {}
        }
        let mut outer = Loop {
            src: (0..self.points.len()).collect(),
            points: self.points,
            kind: LoopKind::Chain,
            segs: self.segs,
        };
        if !outer.points.is_empty() && outer.exact_area() < 0.0 {
            outer = outer.reversed();
        }
        Region {
            outer,
            holes: Vec::new(),
        }
    }
}

/// The first number of the curves of a hole.
const HOLE: usize = 50;

/// The arc that rounds a corner.
struct Rounding {
    from: DVec2,
    to: DVec2,
    /// `None`: the corner stays sharp.
    center: Option<DVec2>,
    ccw: bool,
}

impl Rounding {
    fn at(before: DVec2, corner: DVec2, after: DVec2, radius: f64) -> Rounding {
        let (back, on) = ((before - corner).normalize(), (after - corner).normalize());
        if radius <= 0.0 {
            return Rounding {
                from: corner,
                to: corner,
                center: None,
                ccw: false,
            };
        }
        let half = 0.5 * back.angle_to(on).abs();
        let reach = radius / half.tan();
        Rounding {
            from: corner + back * reach,
            to: corner + on * reach,
            center: Some(corner + (back + on).normalize() * (radius / half.sin())),
            ccw: (-back).perp_dot(on) > 0.0,
        }
    }

    fn append(&self, outline: Outline) -> Outline {
        match self.center {
            None => outline,
            Some(c) => outline.arc(c.to_array(), self.ccw, self.to.x, self.to.y),
        }
    }
}

/// A full circle.
pub fn circle(center: DVec2, radius: f64) -> Region {
    Region {
        outer: Loop {
            points: kangal_kernel::profile::circle_points(center, radius),
            kind: LoopKind::Circle { center, radius },
            src: vec![0],
            segs: Vec::new(),
        },
        holes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_without_corners_is_empty() {
        for outline in [Outline::polygon(&[]), Outline::rounded(&[])] {
            let region = outline.region();
            assert!(region.outer.points.is_empty() && region.outer.segs.is_empty());
        }
        let square = Outline::polygon(&[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]);
        assert!((square.region().outer.exact_area() - 4.0).abs() < 1e-12);
    }
}
