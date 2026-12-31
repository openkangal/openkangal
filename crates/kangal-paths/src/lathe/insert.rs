// SPDX-License-Identifier: AGPL-3.0-or-later
//! The insert: a round nose between two straight edges (docs/design/
//! turning-paths.md, "What the insert reaches", "The way of the nose").

use super::outline::Outline;
use glam::DVec2;
use std::f64::consts::FRAC_PI_2;

/// Of an edge from the walls it passes, radians.
const PLAY: f64 = 2.0 * std::f64::consts::PI / 180.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Insert {
    /// Radius of its nose.
    pub nose: f64,
    /// Of the edge behind it (towards the front of the part) to the axis, radians.
    pub behind: f64,
    /// Of the edge before it (towards the chuck); a right angle or more gets to
    /// any shoulder.
    pub before: f64,
}

/// How high the ridge is that a nose leaves at a feed (mm a turn).
pub fn ridge(nose: f64, feed: f64) -> Option<f64> {
    (nose > 0.0 && feed >= 0.0 && feed <= 2.0 * nose)
        .then(|| nose - (nose * nose - 0.25 * feed * feed).sqrt())
}

/// The mean height Ra of these ridges, for a feed small against the nose.
pub fn mean_height(nose: f64, feed: f64) -> f64 {
    feed * feed / (18.0 * 3f64.sqrt() * nose)
}

/// `outline`, filled up where a wall falls towards the chuck by more than
/// `steep` (the tangent of an angle).
fn filled(points: &[DVec2], steep: f64) -> Vec<DVec2> {
    let mut out: Vec<DVec2> = points.first().copied().into_iter().collect();
    for p in points.windows(2) {
        let from = out[out.len() - 1];
        let long = p[0].x - p[1].x;
        let ray = from.y - steep * long;
        // Both are straight from here on: they cross once at the most.
        let (gap, end) = (from.y - p[0].y, ray - p[1].y);
        if gap <= 1e-12 && end <= 1e-12 {
            if from.distance(p[0]) > 1e-12 {
                out.push(p[0]);
            }
            out.push(p[1]);
        } else if end >= 0.0 {
            // The ray begins where the outline begins to fall faster.
            if gap <= 0.0 && from.distance(p[0]) > 1e-12 {
                out.push(p[0]);
            }
            out.push(DVec2::new(p[1].x, ray.max(p[1].y)));
        } else {
            let t = gap / (gap - end);
            out.push(p[0].lerp(p[1], t));
            out.push(p[1]);
        }
    }
    out
}

fn mirrored(points: &[DVec2]) -> Vec<DVec2> {
    points.iter().rev().map(|p| DVec2::new(-p.x, p.y)).collect()
}

impl Insert {
    /// What it can make of `outline` at the best.
    pub fn reaches(&self, outline: &Outline) -> Outline {
        self.with_play(outline, PLAY)
    }

    fn with_play(&self, outline: &Outline, play: f64) -> Outline {
        let mut points = outline.points.clone();
        if self.behind < FRAC_PI_2 {
            points = filled(&points, (self.behind - play).max(0.0).tan());
        }
        if self.before < FRAC_PI_2 {
            let own = filled(&mirrored(&points), (self.before - play).max(0.0).tan());
            points = mirrored(&own);
        }
        Outline::new(points)
    }

    /// The outline its edges touch without play: what is lower is cut into.
    pub(super) fn touches(&self, outline: &Outline) -> Outline {
        self.with_play(outline, 0.0)
    }

    /// From the middle of the nose to the point that is measured.
    pub fn point(&self, middle: DVec2) -> DVec2 {
        middle - self.nose
    }

    pub fn middle(&self, point: DVec2) -> DVec2 {
        point + self.nose
    }

    /// How low it reaches `off` from the middle of its nose, above that middle;
    /// `None`: not there.
    pub(super) fn low(&self, off: f64) -> Option<f64> {
        let edge = if off >= 0.0 { self.behind } else { self.before };
        let far = off.abs();
        if edge < FRAC_PI_2 && far > self.nose * edge.sin() {
            return Some(far * edge.tan() - self.nose / edge.cos());
        }
        let under = self.nose * self.nose - far * far;
        (under >= 0.0).then(|| -under.sqrt())
    }
}

/// How near to the axis the middle of a circle of `round` may be at `z`, over
/// `outline`; beyond its ends as far as the circle hangs over it.
pub fn rest(outline: &Outline, round: f64, z: f64) -> f64 {
    let mut out = 0.0f64;
    let mut put = |s: f64, r: f64| {
        let under = round * round - (s - z) * (s - z);
        if under >= 0.0 {
            out = out.max(r + under.sqrt());
        }
    };
    for p in outline.points.windows(2) {
        let (a, b) = (p[0], p[1]);
        let long = a.x - b.x;
        if long < 1e-12 {
            put(a.x, a.y.max(b.y));
            continue;
        }
        let (lo, hi) = ((z - round).max(b.x), (z + round).min(a.x));
        if lo > hi {
            continue;
        }
        let up = (a.y - b.y) / long;
        let s = (z + round * up / (1.0 + up * up).sqrt()).clamp(lo, hi);
        put(s, b.y + up * (s - b.x));
    }
    out
}

/// The way of the middle of a circle of `round` along `outline` from `from` down
/// to `to`, within `sag`; a shoulder is a straight way outwards.
pub fn way(outline: &Outline, round: f64, from: f64, to: f64, sag: f64) -> Vec<DVec2> {
    fn halve(at: &dyn Fn(f64) -> DVec2, a: DVec2, b: DVec2, sag: f64, out: &mut Vec<DVec2>) {
        let m = 0.5 * (a + b);
        let there = at(m.x);
        if (there.y - m.y).abs() <= sag || a.x - b.x <= 1e-6 {
            return;
        }
        halve(at, a, there, sag, out);
        out.push(there);
        halve(at, there, b, sag, out);
    }
    let at = |z: f64| DVec2::new(z, rest(outline, round, z));
    let base = (0.5 * round).max(0.2);
    let n = ((from - to) / base).ceil().max(1.0) as usize;
    let mut out = vec![at(from)];
    for k in 1..=n {
        let last = out[out.len() - 1];
        let next = at(from + (to - from) * k as f64 / n as f64);
        halve(&at, last, next, sag, &mut out);
        out.push(next);
    }
    Outline::new(out).points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ridges_and_mean_heights() {
        assert!((ridge(0.8, 0.2).unwrap() - 0.006_275).abs() < 5e-7);
        assert!((mean_height(0.8, 0.2) - 0.001_604).abs() < 1e-6);
        assert_eq!(ridge(0.8, 1.7), None);
    }

    /// 5 deep and 20 long: behind an edge of 34 degrees, 2 of them play, a
    /// triangle stays.
    #[test]
    fn a_groove_keeps_a_triangle_behind_the_insert() {
        let p = [
            (0.0, 20.0),
            (-10.0, 20.0),
            (-10.0, 15.0),
            (-30.0, 15.0),
            (-30.0, 20.0),
            (-40.0, 20.0),
        ];
        let groove = Outline::new(p.map(DVec2::from).to_vec());
        let insert = Insert {
            nose: 0.8,
            behind: 34f64.to_radians(),
            before: 93f64.to_radians(),
        };
        let can = insert.reaches(&groove);
        let area = |o: &Outline| {
            let one = |p: &[DVec2]| 0.5 * (p[0].x - p[1].x) * (p[0].y + p[1].y);
            o.points.windows(2).map(one).sum::<f64>()
        };
        assert!((area(&can) - area(&groove) - 20.0042).abs() < 1e-4);
        let wide = -10.0
            - can
                .points
                .iter()
                .find(|p| (p.y - 15.0).abs() < 1e-9)
                .unwrap()
                .x;
        assert!((wide - 8.002).abs() < 1e-3, "{wide}");
        // An edge that leans forward leaves one before the shoulder, too.
        let both = Insert {
            before: 34f64.to_radians(),
            ..insert
        };
        let left = area(&both.reaches(&groove)) - area(&groove);
        assert!((left - 40.0084).abs() < 1e-3, "{left}");
    }

    /// Along a wall that leans by 45 degrees the measured point is off by
    /// e (sin + cos - 1), a cylinder it touches.
    #[test]
    fn the_nose_touches_and_its_point_does_not() {
        let cone = Outline::new(vec![
            DVec2::new(0.0, 10.0),
            DVec2::new(-10.0, 10.0),
            DVec2::new(-30.0, 30.0),
        ]);
        let insert = Insert {
            nose: 0.8,
            behind: 0.5,
            before: 1.7,
        };
        for p in way(&cone, 0.8, -1.0, -28.0, 1e-4) {
            let on = insert.point(p);
            if p.x > -9.0 {
                assert!((on.y - 10.0).abs() < 1e-9);
            } else if p.x < -11.0 {
                // From the point to the wall, square to it.
                let off = ((on.y - 10.0) - (-10.0 - on.x)) / 2f64.sqrt();
                assert!((off - (0.8 - 0.8 * 2f64.sqrt())).abs() < 1e-3, "{off}");
            }
        }
    }
}
