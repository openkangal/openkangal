// SPDX-License-Identifier: AGPL-3.0-or-later
//! How large a cloud of points is: along a direction, in the plane across it
//! and in the smallest circle around it (docs/design/small-detail.md, "Size").

use glam::{DVec2, DVec3};

/// `points` seen along `n`, in the plane of `x` and `y`.
pub(super) fn flat(points: &[DVec3], x: DVec3, y: DVec3) -> Vec<DVec2> {
    points
        .iter()
        .map(|p| DVec2::new(p.dot(x), p.dot(y)))
        .collect()
}

/// From where to where `points` reach along `d`.
pub(super) fn reach(points: &[DVec3], d: DVec3) -> [f64; 2] {
    points
        .iter()
        .map(|p| p.dot(d))
        .fold([f64::MAX, f64::MIN], |[lo, hi], v| [lo.min(v), hi.max(v)])
}

/// The corners of the convex outline of `points`, counter-clockwise
/// (Andrew 1979); fewer than three where they lie on a line.
pub(super) fn outline(mut points: Vec<DVec2>) -> Vec<DVec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let half = |points: &mut dyn Iterator<Item = DVec2>| {
        let mut out: Vec<DVec2> = Vec::new();
        for p in points {
            while let [.., a, b] = out[..] {
                if (b - a).perp_dot(p - a) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        // The last one starts the other half.
        out.pop();
        out
    };
    let mut out = half(&mut points.iter().copied());
    out.extend(half(&mut points.iter().rev().copied()));
    out
}

/// A rectangle around points of a plane.
#[derive(Clone, Copy, Debug)]
pub(super) struct Around {
    /// The direction of its first side.
    pub along: DVec2,
    pub lo: DVec2,
    pub hi: DVec2,
}

impl Around {
    pub fn sides(&self) -> DVec2 {
        self.hi - self.lo
    }

    pub fn area(&self) -> f64 {
        self.sides().x * self.sides().y
    }
}

/// The smallest rectangle around `outline`: one of its sides lies on a side of
/// the outline (Freeman and Shapira 1975). Of equal ones the first counts, so
/// that the answer is the same every time.
pub(super) fn rectangle(outline: &[DVec2]) -> Option<Around> {
    let n = outline.len();
    let mut best: Option<Around> = None;
    for i in 0..n {
        let Some(along) = (outline[(i + 1) % n] - outline[i]).try_normalize() else {
            continue;
        };
        let start = (DVec2::MAX, DVec2::MIN);
        let (lo, hi) = outline.iter().fold(start, |(lo, hi), p| {
            let q = DVec2::new(p.dot(along), p.dot(along.perp()));
            (lo.min(q), hi.max(q))
        });
        let one = Around { along, lo, hi };
        if best.is_none_or(|b| one.area() < b.area() * (1.0 - 1e-9)) {
            best = Some(one);
        }
    }
    best
}

/// The smallest circle around `points`: its middle and its radius (Welzl
/// 1991, without the shuffling: a point outside starts again with it on the
/// circle).
pub(super) fn circle(points: &[DVec2]) -> Option<(DVec2, f64)> {
    let first = *points.first()?;
    let size = points.iter().fold(0.0_f64, |m, p| m.max(p.distance(first)));
    let slack = 1e-10 * size.max(1.0);
    let outside = |c: (DVec2, f64), p: DVec2| p.distance(c.0) > c.1 + slack;
    let mut c = (first, 0.0);
    for (i, &p) in points.iter().enumerate() {
        if !outside(c, p) {
            continue;
        }
        c = (p, 0.0);
        for (j, &q) in points[..i].iter().enumerate() {
            if !outside(c, q) {
                continue;
            }
            c = on_two(p, q);
            for &r in &points[..j] {
                if outside(c, r) {
                    c = on_three(p, q, r).unwrap_or(c);
                }
            }
        }
    }
    Some(c)
}

fn on_two(a: DVec2, b: DVec2) -> (DVec2, f64) {
    (0.5 * (a + b), 0.5 * a.distance(b))
}

/// `None` for three points on a line.
fn on_three(a: DVec2, b: DVec2, c: DVec2) -> Option<(DVec2, f64)> {
    let (u, v) = (b - a, c - a);
    let twice = 2.0 * u.perp_dot(v);
    if twice.abs() <= 1e-14 * u.length() * v.length() {
        return None;
    }
    let (uu, vv) = (u.length_squared(), v.length_squared());
    let to = DVec2::new(v.y * uu - u.y * vv, u.x * vv - v.x * uu) / twice;
    Some((a + to, to.length()))
}

/// The three sides of the smallest box around `points` that has `n` as one
/// of its directions, the longest first. `farthest`: more points that lie
/// farthest along a direction, asked for along the sides that were found. The
/// corners of triangles alone make a round boss a little too narrow.
pub(super) fn sides(
    points: &[DVec3],
    n: DVec3,
    farthest: &dyn Fn(DVec3) -> Vec<DVec3>,
) -> [f64; 3] {
    let (x, y) = n.any_orthonormal_pair();
    let [lo, hi] = reach(points, n);
    let around = rectangle(&outline(flat(points, x, y)));
    let across = around.map_or(DVec2::ZERO, |a| {
        let wide = |lo: f64, hi: f64, d: DVec2| {
            let d = x * d.x + y * d.y;
            let [low, high] = reach(&farthest(d), d);
            hi.max(high) - lo.min(low)
        };
        let (d, e) = (a.along, a.along.perp());
        DVec2::new(wide(a.lo.x, a.hi.x, d), wide(a.lo.y, a.hi.y, e))
    });
    let mut out = [(hi - lo).max(0.0), across.x, across.y];
    out.sort_by(|a, b| b.total_cmp(a));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turned(points: &[[f64; 2]], by: f64) -> Vec<DVec2> {
        let turn = DVec2::from_angle(by);
        points
            .iter()
            .map(|p| turn.rotate(DVec2::from(*p)) + DVec2::new(7.0, -3.0))
            .collect()
    }

    #[test]
    fn a_turned_rectangle_keeps_its_sides() {
        let corners = [
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 8.0],
            [0.0, 8.0],
            [11.0, 5.0],
        ];
        let hull = outline(turned(&corners, 0.4));
        assert_eq!(hull.len(), 4);
        let sides = rectangle(&hull).unwrap().sides();
        let (long, short) = (sides.max_element(), sides.min_element());
        assert!((long - 30.0).abs() < 1e-9 && (short - 8.0).abs() < 1e-9);
    }

    /// 3-4-5: the circle stands on the longest side of a right triangle; the
    /// one around an acute triangle passes through all three.
    #[test]
    fn the_smallest_circle_stands_on_two_points_or_three() {
        let (c, r) = circle(&turned(&[[0.0, 0.0], [3.0, 0.0], [0.0, 4.0]], 0.0)).unwrap();
        assert!((r - 2.5).abs() < 1e-12);
        assert!(c.distance(DVec2::new(8.5, -1.0)) < 1e-12);
        let h = 0.75_f64.sqrt();
        let (_, r) = circle(&turned(&[[0.0, 0.0], [1.0, 0.0], [0.5, h]], 1.1)).unwrap();
        assert!((r - 1.0 / 3.0_f64.sqrt()).abs() < 1e-12);
    }

    #[test]
    fn points_on_a_line_have_no_width() {
        let line: Vec<DVec3> = (0..5).map(|k| DVec3::X * f64::from(k)).collect();
        for n in [DVec3::X, DVec3::Z] {
            let [a, b, c] = sides(&line, n, &|_| Vec::new());
            assert!((a - 4.0).abs() < 1e-12 && b < 1e-12 && c < 1e-12);
        }
    }
}
