// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closest points between unbounded elements: points, infinite lines and
//! infinite planes (Measure Between in the "Any geometry, infinite" mode,
//! docs/design/measure.md). Every case is a closed form, so every result is
//! exact:
//!
//! - point / point, point / line (the foot of the perpendicular), point /
//!   plane (the projection);
//! - line / line: parallel lines are at the distance of either one from the
//!   other; skew or crossing lines at the length of their common
//!   perpendicular;
//! - line / plane: parallel, the distance of the line from the plane;
//!   otherwise they cross (distance 0, the crossing point);
//! - plane / plane: parallel, the distance between them; otherwise they
//!   cross (distance 0, a point of the crossing line).
//!
//! Parallelism is judged with [`crate::tol::ANGULAR`] on unit directions.

use super::Closest;
use crate::geom::Plane;
use crate::tol::ANGULAR;
use glam::DVec3;

/// An unbounded element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unbounded {
    Point(DVec3),
    /// The infinite line through `origin` along `dir` (any length but 0).
    Line {
        origin: DVec3,
        dir: DVec3,
    },
    /// The infinite plane.
    Plane(Plane),
}

/// `c` with its two points' roles swapped.
fn swap(c: Closest) -> Closest {
    Closest {
        a: c.b,
        b: c.a,
        ..c
    }
}

fn pair(a: DVec3, b: DVec3) -> Closest {
    Closest {
        distance: a.distance(b),
        a,
        b,
        exact: true,
    }
}

/// The foot of the perpendicular from `p` on the line through `origin`
/// along the unit `dir`.
fn foot(origin: DVec3, dir: DVec3, p: DVec3) -> DVec3 {
    origin + dir * dir.dot(p - origin)
}

/// The projection of `p` on the plane through `origin` with the unit
/// normal `n`.
fn onto(origin: DVec3, n: DVec3, p: DVec3) -> DVec3 {
    p - n * n.dot(p - origin)
}

/// Are the unit directions `u` and `v` parallel (or anti-parallel)?
fn parallel(u: DVec3, v: DVec3) -> bool {
    u.cross(v).length() <= ANGULAR
}

/// Are the unit vectors `u` and `v` perpendicular?
fn perpendicular(u: DVec3, v: DVec3) -> bool {
    u.dot(v).abs() <= ANGULAR
}

/// The closest points of two unbounded elements, the first on `a`, the
/// second on `b`. Where many pairs are closest (parallel lines or planes)
/// the first point is the given origin of `a` (or its projection, for a
/// plane against a line). `None` for a line of zero direction.
pub fn closest_unbounded(a: &Unbounded, b: &Unbounded) -> Option<Closest> {
    use Unbounded as U;
    Some(match (*a, *b) {
        (U::Point(p), U::Point(q)) => pair(p, q),
        (U::Point(p), U::Line { origin, dir }) => {
            let dir = dir.try_normalize()?;
            pair(p, foot(origin, dir, p))
        }
        (U::Point(p), U::Plane(pl)) => pair(p, onto(pl.origin, pl.normal().normalize(), p)),
        (
            U::Line { origin, dir },
            U::Line {
                origin: o2,
                dir: d2,
            },
        ) => {
            let (u, v) = (dir.try_normalize()?, d2.try_normalize()?);
            if parallel(u, v) {
                pair(origin, foot(o2, v, origin))
            } else {
                // The common perpendicular: p = origin + s u, q = o2 + t v
                // with (q - p) normal to both.
                let w = origin - o2;
                let (b, d, e) = (u.dot(v), u.dot(w), v.dot(w));
                let den = 1.0 - b * b;
                let s = (b * e - d) / den;
                let t = (e - b * d) / den;
                pair(origin + u * s, o2 + v * t)
            }
        }
        (U::Line { origin, dir }, U::Plane(pl)) => {
            let u = dir.try_normalize()?;
            let n = pl.normal().normalize();
            if perpendicular(u, n) {
                pair(origin, onto(pl.origin, n, origin))
            } else {
                let t = n.dot(pl.origin - origin) / n.dot(u);
                let x = origin + u * t;
                pair(x, x)
            }
        }
        (U::Plane(p1), U::Plane(p2)) => {
            let (n1, n2) = (p1.normal().normalize(), p2.normal().normalize());
            if parallel(n1, n2) {
                pair(p1.origin, onto(p2.origin, n2, p1.origin))
            } else {
                // The point of the crossing line nearest the first origin:
                // the first origin projected on the second plane along the
                // first plane's direction normal to the crossing line.
                let along = n1.cross(n2);
                let towards = along.cross(n1).normalize();
                let t = n2.dot(p2.origin - p1.origin) / n2.dot(towards);
                let x = p1.origin + towards * t;
                pair(x, x)
            }
        }
        (U::Line { .. }, U::Point(_))
        | (U::Plane(_), U::Point(_))
        | (U::Plane(_), U::Line { .. }) => swap(closest_unbounded(b, a)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn about(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-12 * (1.0 + b.abs()), "{a} vs {b}");
    }

    fn plane(origin: DVec3, n: DVec3) -> Plane {
        let n = n.normalize();
        let x = n.any_orthonormal_vector();
        Plane {
            origin,
            x,
            y: n.cross(x),
        }
    }

    #[test]
    fn parallel_axes_are_at_the_distance_of_their_offset() {
        // Two bores 100 apart along X, axes along Z, at different heights.
        let a = Unbounded::Line {
            origin: DVec3::new(20.0, 25.0, 0.0),
            dir: DVec3::Z,
        };
        let b = Unbounded::Line {
            origin: DVec3::new(120.0, 25.0, 37.0),
            dir: -DVec3::Z * 3.0,
        };
        let c = closest_unbounded(&a, &b).unwrap();
        about(c.distance, 100.0);
        assert!(c.exact);
        assert_eq!(c.a, DVec3::new(20.0, 25.0, 0.0));
        about(c.b.x, 120.0);
        about(c.b.z, 0.0);
    }

    #[test]
    fn skew_lines_are_at_the_length_of_their_common_perpendicular() {
        // X axis and a line along Y at height 7, shifted along X: the
        // common perpendicular is the Z segment at x = 5.
        let a = Unbounded::Line {
            origin: DVec3::new(-3.0, 0.0, 0.0),
            dir: DVec3::X,
        };
        let b = Unbounded::Line {
            origin: DVec3::new(5.0, 11.0, 7.0),
            dir: DVec3::new(0.0, 2.0, 0.0),
        };
        let c = closest_unbounded(&a, &b).unwrap();
        about(c.distance, 7.0);
        about(c.a.distance(DVec3::new(5.0, 0.0, 0.0)), 0.0);
        about(c.b.distance(DVec3::new(5.0, 0.0, 7.0)), 0.0);
        // A general skew pair: |w . (u x v)| / |u x v|.
        let (o1, d1) = (DVec3::new(1.0, 2.0, 3.0), DVec3::new(1.0, 1.0, 0.0));
        let (o2, d2) = (DVec3::new(-4.0, 0.5, 9.0), DVec3::new(0.0, 1.0, 1.0));
        let n = d1.cross(d2);
        let expected = (o2 - o1).dot(n).abs() / n.length();
        let c = closest_unbounded(
            &Unbounded::Line {
                origin: o1,
                dir: d1,
            },
            &Unbounded::Line {
                origin: o2,
                dir: d2,
            },
        )
        .unwrap();
        about(c.distance, expected);
        // The joining segment is normal to both lines.
        let j = c.b - c.a;
        assert!(j.dot(d1).abs() < 1e-12 && j.dot(d2).abs() < 1e-12);
    }

    #[test]
    fn lines_planes_and_points() {
        let xy = plane(DVec3::ZERO, DVec3::Z);
        // A line parallel to the plane, 4 above it.
        let l = Unbounded::Line {
            origin: DVec3::new(1.0, 2.0, 4.0),
            dir: DVec3::new(1.0, 1.0, 0.0),
        };
        let c = closest_unbounded(&l, &Unbounded::Plane(xy)).unwrap();
        about(c.distance, 4.0);
        // The same pair the other way round swaps the points.
        let r = closest_unbounded(&Unbounded::Plane(xy), &l).unwrap();
        assert_eq!((r.a, r.b), (c.b, c.a));
        // A tilted line crosses the plane.
        let t = Unbounded::Line {
            origin: DVec3::new(0.0, 0.0, 6.0),
            dir: DVec3::new(1.0, 0.0, -2.0),
        };
        let c = closest_unbounded(&t, &Unbounded::Plane(xy)).unwrap();
        about(c.distance, 0.0);
        about(c.a.distance(DVec3::new(3.0, 0.0, 0.0)), 0.0);
        // Parallel planes 12 apart (opposite normals), crossing planes.
        let top = plane(DVec3::new(5.0, 5.0, 12.0), -DVec3::Z);
        about(
            closest_unbounded(&Unbounded::Plane(xy), &Unbounded::Plane(top))
                .unwrap()
                .distance,
            12.0,
        );
        let tilted = plane(DVec3::new(10.0, 0.0, 0.0), DVec3::new(1.0, 0.0, 1.0));
        let c = closest_unbounded(&Unbounded::Plane(xy), &Unbounded::Plane(tilted)).unwrap();
        about(c.distance, 0.0);
        about(c.a.z, 0.0);
        about((c.a - tilted.origin).dot(tilted.normal()), 0.0);
        // A point against a line and a plane.
        let p = Unbounded::Point(DVec3::new(3.0, 4.0, 9.0));
        let z = Unbounded::Line {
            origin: DVec3::ZERO,
            dir: DVec3::Z,
        };
        about(closest_unbounded(&p, &z).unwrap().distance, 5.0);
        about(closest_unbounded(&z, &p).unwrap().distance, 5.0);
        about(
            closest_unbounded(&p, &Unbounded::Plane(xy))
                .unwrap()
                .distance,
            9.0,
        );
        // A line without a direction is refused.
        assert!(closest_unbounded(
            &p,
            &Unbounded::Line {
                origin: DVec3::ZERO,
                dir: DVec3::ZERO
            }
        )
        .is_none());
    }
}
