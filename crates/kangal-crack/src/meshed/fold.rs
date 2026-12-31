// SPDX-License-Identifier: AGPL-3.0-or-later
//! A crack that has left its plane (docs/design/cracks.md, "Turning"): the
//! flat crack it began as, with a strip of triangles for each step it went on
//! by. Beyond its front it is taken to go on straight, so a height above it
//! and a distance beyond its front are known everywhere, as of a flat one.

use super::contour::Contour;
use glam::DVec3;
use kangal_geom::bvh::Bvh;
use kangal_geom::triangle::closest_on_triangle;

/// Two distances this near each other, as a part, are the same.
const SAME: f64 = 1e-9;
/// Pieces that meet at a larger angle than this, radians, make a corner.
const CORNER: f64 = 0.35;

#[derive(Clone, Debug)]
pub(super) struct Fold {
    /// The flat crack at the start.
    base: Contour,
    /// The strips, seen against the normal of the crack.
    triangles: Vec<[DVec3; 3]>,
    tree: Bvh,
    front: Vec<Vertex>,
    /// The way along the front at which each piece starts, and its end.
    starts: Vec<f64>,
    /// The width of the last strip: where the search of the nearest triangle
    /// begins.
    reach: f64,
}

/// A point of the front, which is a closed line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Vertex {
    pub(super) at: DVec3,
    /// Out of the crack; longer than 1 where two sides meet in a corner.
    pub(super) out: DVec3,
    /// Square to the crack.
    pub(super) normal: DVec3,
}

impl PartialEq for Fold {
    fn eq(&self, other: &Fold) -> bool {
        self.base == other.base && self.triangles == other.triangles && self.front == other.front
    }
}

/// A point as seen from the crack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    /// Above the crack, or above the way it would go on.
    pub(crate) height: f64,
    /// How far it is beyond the front, below zero over the crack.
    pub(crate) beyond: f64,
    /// The way along the front.
    pub(crate) along: f64,
    /// Square to the crack there.
    pub(crate) normal: DVec3,
}

/// The place of the front nearest to a point.
struct OnFront {
    far: f64,
    at: DVec3,
    along: f64,
}

impl Fold {
    /// `front` went on to the points `new`, which have their ways out and
    /// normals already.
    pub(super) fn on(before: &Contour, front: &[Vertex], new: Vec<Vertex>) -> Fold {
        let (base, mut triangles) = match before.fold() {
            Some(f) => (f.base.clone(), f.triangles.clone()),
            None => (before.clone(), Vec::new()),
        };
        let count = front.len();
        let mut reach = 0.0f64;
        for i in 0..count {
            let next = (i + 1) % count;
            let [p, q] = [front[i].at, front[next].at];
            let [r, s] = [new[i].at, new[next].at];
            let small = 1e-12 * p.distance_squared(q);
            for t in [[p, r, q], [r, s, q]] {
                if (t[1] - t[0]).cross(t[2] - t[0]).length() > small {
                    triangles.push(t);
                }
            }
            reach = reach.max(p.distance(r));
        }
        let boxes: Vec<(DVec3, DVec3)> = triangles
            .iter()
            .map(|[a, b, c]| (a.min(*b).min(*c), a.max(*b).max(*c)))
            .collect();
        let mut starts = vec![0.0];
        for i in 0..count {
            starts.push(starts[i] + new[i].at.distance(new[(i + 1) % count].at));
        }
        Fold {
            base,
            tree: Bvh::new(&boxes),
            triangles,
            front: new,
            starts,
            reach,
        }
    }

    pub(super) fn front(&self) -> &[Vertex] {
        &self.front
    }

    pub(super) fn starts(&self) -> &[f64] {
        &self.starts
    }

    /// The way out and the normal at the part `t` of piece `i`, both of
    /// length 1.
    pub(super) fn axes(&self, i: usize, t: f64) -> [DVec3; 2] {
        let [a, b] = [&self.front[i], &self.front[(i + 1) % self.front.len()]];
        let normal = a.normal.lerp(b.normal, t).normalize_or(a.normal);
        let out = a.out.lerp(b.out, t).reject_from_normalized(normal);
        [out.normalize_or(a.out.normalize_or_zero()), normal]
    }

    /// One over the radius of the front at point `i`, as seen in the crack.
    pub(super) fn bend(&self, i: usize) -> f64 {
        let count = self.front.len();
        let at = |k: usize| self.front[k % count].at;
        let (before, after) = (at(i) - at(i + count - 1), at(i + 1) - at(i));
        let long = 0.5 * (before.length() + after.length());
        let (Some(a), Some(b)) = (before.try_normalize(), after.try_normalize()) else {
            return 0.0;
        };
        match a.angle_between(b) > CORNER {
            true => 0.0,
            // A round front turns away from the way out.
            false => -(b - a).dot(self.front[i % count].out.normalize_or_zero()) / long,
        }
    }

    fn on_front(&self, p: DVec3) -> OnFront {
        let mut least = OnFront {
            far: f64::INFINITY,
            at: p,
            along: 0.0,
        };
        let count = self.front.len();
        for i in 0..count {
            let (a, b) = (self.front[i].at, self.front[(i + 1) % count].at);
            let way = b - a;
            let square = way.length_squared();
            let t = match square > 0.0 {
                true => ((p - a).dot(way) / square).clamp(0.0, 1.0),
                false => 0.0,
            };
            let at = a + t * way;
            let far = p.distance_squared(at);
            if far < least.far {
                least = OnFront {
                    far,
                    at,
                    along: self.starts[i] + t * (self.starts[i + 1] - self.starts[i]),
                };
            }
        }
        least.far = least.far.sqrt();
        least
    }

    /// The point of the crack nearest to `p` and the normal there; none within
    /// `most`.
    fn on_crack(&self, p: DVec3, most: f64) -> Option<(f64, DVec3, DVec3)> {
        let normal = self.base.normal();
        let height = self.base.height(p);
        let over = self.base.near(p).beyond < 0.0 && height.abs() <= most;
        let mut best = over.then(|| (height.abs(), p - height * normal, normal));
        let mut reach = self.reach.min(most);
        loop {
            let grown = DVec3::splat(reach);
            for t in self.tree.overlapping(p - grown, p + grown) {
                let t = self.triangles[t];
                let at = closest_on_triangle(p, t);
                let far = p.distance(at);
                if far <= most && best.as_ref().is_none_or(|b| far < b.0) {
                    let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or(normal);
                    best = Some((far, at, normal));
                }
            }
            // What lies outside the box is further than `reach`.
            if best.as_ref().is_some_and(|b| b.0 <= reach) || reach >= most {
                return best;
            }
            reach = (2.0 * reach).min(most);
        }
    }

    pub(super) fn look(&self, p: DVec3) -> Look {
        let front = self.on_front(p);
        let crack = self.on_crack(p, front.far);
        if let Some((far, at, normal)) = crack.filter(|c| c.0 < front.far * (1.0 - SAME)) {
            let own = self.on_front(at);
            return Look {
                height: far.copysign((p - at).dot(normal)),
                beyond: -own.far,
                along: own.along,
                normal,
            };
        }
        let i = self.starts.partition_point(|s| *s <= front.along);
        let i = i.clamp(1, self.front.len()) - 1;
        let long = self.starts[i + 1] - self.starts[i];
        let t = if long > 0.0 {
            (front.along - self.starts[i]) / long
        } else {
            0.0
        };
        let [out, normal] = self.axes(i, t);
        let away = p - front.at;
        // Never over the crack here, also where the front has a corner.
        let (x, y) = (away.dot(out).max(1e-6 * front.far), away.dot(normal));
        let long = x.hypot(y);
        let times = if long > 0.0 { front.far / long } else { 0.0 };
        Look {
            height: y * times,
            beyond: x * times,
            along: front.along,
            normal,
        }
    }
}

/// The points of a front that moved to `places`, each in the direction
/// `ways`: their ways out and normals.
pub(super) fn vertices(places: &[DVec3], ways: &[DVec3]) -> Vec<Vertex> {
    let count = places.len();
    let of = |i: usize| {
        let before = places[(i + count - 1) % count];
        let after = places[(i + 1) % count];
        // No direction where it does not move on: then nothing is taken off.
        let along = (after - before).normalize_or_zero();
        let out = ways[i].reject_from_normalized(along).normalize_or_zero();
        Vertex {
            at: places[i],
            out,
            normal: out.cross(along),
        }
    };
    (0..count).map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;

    /// A crack in the plane z = 0 whose straight side at x = 0 goes on.
    fn flat() -> Contour {
        let ends = [DVec2::new(-10.0, -50.0), DVec2::new(0.0, 50.0)];
        Contour::rectangle(DVec3::ZERO, DVec3::X, DVec3::Y, ends).unwrap()
    }

    /// Of the outline: where it is near x = 0.
    fn along(c: &Contour, y: f64) -> f64 {
        c.near(DVec3::new(0.0, y, 0.0)).along
    }

    /// The side turned up by 45 degrees and went on by 2: heights are those
    /// over the strip, over the flat part and over its way on.
    #[test]
    fn a_side_that_turned_up_is_seen_as_two_planes() {
        let flat = flat();
        let places = [along(&flat, -20.0), along(&flat, 20.0)];
        let up = std::f64::consts::FRAC_PI_4;
        let c = flat.turned(&places, &[2.0; 2], &[up; 2]).unwrap();
        let s = 0.5f64.sqrt();
        let (out, normal) = (DVec3::new(s, 0.0, s), DVec3::new(-s, 0.0, s));
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} for {b}");
        // On the way on of the strip, and beside it.
        let p = 5.0 * out + 0.7 * normal;
        near(c.height(p), 0.7);
        near(c.near(p).beyond, 3.0);
        // Over the middle of the strip.
        let p = 1.0 * out - 0.3 * normal;
        near(c.height(p), -0.3);
        near(c.near(p).beyond, -1.0);
        // Over the flat part, on both sides.
        near(c.height(DVec3::new(-5.0, 0.0, 0.4)), 0.4);
        near(c.height(DVec3::new(-5.0, 3.0, -0.4)), -0.4);
        // Straight from the foot to the front.
        let foot = -(1.0 + 2.0 * s).hypot(2.0 * s);
        near(c.near(DVec3::new(-1.0, 0.0, -0.4)).beyond, foot);
        let at = c.near(2.0 * out).along;
        near(c.out(at).distance(out), 0.0);
        near(c.normal_along(at).distance(normal), 0.0);
        near(c.bend(at), 0.0);
    }

    /// Without an angle it stays flat, and a round one keeps its bend.
    #[test]
    fn one_that_does_not_turn_grows_as_a_flat_one() {
        let round = Contour::ellipse(DVec3::ZERO, DVec3::X, DVec3::Y, DVec2::splat(4.0)).unwrap();
        let places: Vec<f64> = (0..8)
            .map(|i| round.length() * f64::from(i) / 8.0)
            .collect();
        let c = round.turned(&places, &[1.0; 8], &[0.0; 8]).unwrap();
        for p in [DVec3::new(6.0, 1.0, 0.3), DVec3::new(1.0, -4.5, -0.2)] {
            assert!((c.height(p) - p.z).abs() < 1e-3);
            let beyond = p.truncate().length() - 5.0;
            assert!((c.near(p).beyond - beyond).abs() < 2e-3);
        }
        assert!((c.bend(c.length() / 3.0) - 0.2).abs() < 0.01);
        assert!((c.length() / (10.0 * std::f64::consts::PI) - 1.0).abs() < 1e-3);
    }
}
