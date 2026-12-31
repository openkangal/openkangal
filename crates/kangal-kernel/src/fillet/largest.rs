// SPDX-License-Identifier: AGPL-3.0-or-later
//! How large a round may become (docs/design/fillet.md, "The largest that
//! fits"): how much room the faces beside the edges leave, told before anything
//! is made, and the search for the largest radius that is really made.

use crate::brep::{EdgeId, Face, FaceId, Solid};
use crate::curve::Curve;
use crate::dressup::{local, propagate, uses};
use crate::surface::Surface;
use glam::DVec3;

/// The largest radius the faces leave room for, and the face that sets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub radius: f64,
    pub face: FaceId,
}

/// Places looked at on every edge.
const PLACES: usize = 16;

/// The largest radius of a ball between faces at the angle `a` whose contact
/// stays within `width` of the edge.
pub fn up_to_the_end(width: f64, a: f64) -> f64 {
    width * (0.5 * a).tan()
}

/// The same when a round of the same radius comes from the other end, at an
/// edge with the angle `b`.
pub fn up_to_each_other(width: f64, a: f64, b: f64) -> f64 {
    width / (1.0 / (0.5 * a).tan() + 1.0 / (0.5 * b).tan())
}

/// The faces along edge `e` at `p`, each with the direction into it, and the
/// angle between them on the side of the ball.
fn beside(solid: &Solid, e: EdgeId, p: DVec3, along: DVec3) -> Option<([(FaceId, DVec3); 2], f64)> {
    let [(f, forward), (g, back)] = uses(solid, e)[..] else {
        return None;
    };
    let into = |f, reversed| (f, local(solid, f, reversed, p, along).1);
    let sides = [into(f, forward), into(g, back)];
    let (x, y) = (sides[0].1, sides[1].1);
    Some((sides, x.cross(y).length().atan2(x.dot(y))))
}

/// The nearest place at which the ray from `p` along `dir` in planar `face`
/// leaves it: how far, and over which edge.
fn way_out(solid: &Solid, face: &Face, p: DVec3, dir: DVec3) -> Option<(f64, EdgeId)> {
    let across = face.plane()?.normal().cross(dir);
    let mut best: Option<(f64, EdgeId)> = None;
    for e in face.loops.iter().flatten().map(|ce| ce.edge) {
        let edge = &solid.edges[e];
        let steps = match edge.curve {
            Curve::Line(_) => 1,
            _ => 64,
        };
        let at = |k: u32| {
            let t = edge.t0 + (edge.t1 - edge.t0) * f64::from(k) / f64::from(steps);
            let d = edge.eval(t) - p;
            (d.dot(dir), d.dot(across))
        };
        for k in 0..steps {
            let ((u0, v0), (u1, v1)) = (at(k), at(k + 1));
            if (v0 > 0.0) == (v1 > 0.0) {
                continue;
            }
            let u = u0 + (u1 - u0) * v0 / (v0 - v1);
            if u > 1e-6 && best.is_none_or(|b| u < b.0) {
                best = Some((u, e));
            }
        }
    }
    best
}

/// The radius of a hollow the ball rolls in on `face`: it is no larger.
/// `raised`: the ball lies in the material.
fn hollow(face: &Face, raised: bool) -> Option<f64> {
    let radius = match &face.surface {
        Surface::Cylinder(c) => c.radius,
        Surface::Sphere(s) => s.radius,
        _ => return None,
    };
    (face.reversed != raised).then_some(radius)
}

/// How much room the faces beside `edges` (with those that go on
/// tangentially) leave for a round along all of them. An estimate that is
/// never too small where the faces are flat; `None`: nothing bounds it that is
/// known here. Neighbours that meet in a corner do not bound each other.
pub fn room(solid: &Solid, edges: &[EdgeId]) -> Option<Room> {
    let list = propagate(solid, edges);
    let mut least: Option<Room> = None;
    let mut keep = |radius: f64, face| {
        if radius.is_finite() && radius > 0.0 && least.is_none_or(|l| radius < l.radius) {
            least = Some(Room { radius, face });
        }
    };
    for &e in &list {
        let edge = &solid.edges[e];
        for k in 0..PLACES {
            let t = edge.t0 + (edge.t1 - edge.t0) * (k as f64 + 0.5) / PLACES as f64;
            let (p, along) = (edge.eval(t), edge.curve.d1(t).normalize_or_zero());
            let Some((sides, angle)) = beside(solid, e, p, along) else {
                continue;
            };
            // Flat on into each other: there is no round.
            if angle > std::f64::consts::PI - 1e-3 {
                continue;
            }
            let normal = solid.faces[sides[0].0].normal(solid.faces[sides[0].0].surface.project(p));
            let raised = normal.dot(sides[1].1) < 0.0;
            for (f, into) in sides {
                let face = &solid.faces[f];
                if let Some(radius) = hollow(face, raised) {
                    keep(radius, f);
                }
                let Some((width, out)) = way_out(solid, face, p, into) else {
                    continue;
                };
                let end = &solid.edges[out];
                let ends = [edge.start, edge.end];
                let touches = ends.contains(&end.start) || ends.contains(&end.end);
                if out != e && touches {
                    continue;
                }
                let q = p + width * into;
                let there = end.curve.project_in(q, end.t0, end.t1);
                let along = end.curve.d1(there).normalize_or_zero();
                let other = beside(solid, out, end.eval(there), along);
                keep(
                    match other.filter(|_| list.contains(&out)) {
                        Some((_, b)) => up_to_each_other(width, angle, b),
                        None => up_to_the_end(width, angle),
                    },
                    f,
                );
            }
        }
    }
    least
}

/// `v` with its first two digits, the others dropped.
pub fn two_digits(v: f64) -> f64 {
    if !(v.is_finite() && v > 0.0) {
        return 0.0;
    }
    let unit = 10f64.powi(v.log10().floor() as i32 - 1);
    // Written out and read again: 9.9, not 9.900000000000002.
    let decimals = (-unit.log10().round()).max(0.0) as usize;
    let down = (v / unit + 1e-9).floor() * unit;
    format!("{down:.decimals$}").parse().unwrap_or(down)
}

/// The largest radius up to `above` that `fits`, to two digits, rounded down;
/// `None`: none does. `above` itself is tried first, then halves; what is told
/// was made.
pub fn largest_that_fits(above: f64, fits: &mut dyn FnMut(f64) -> bool) -> Option<f64> {
    let first = two_digits(above);
    if first <= 0.0 {
        return None;
    }
    if fits(first) {
        return Some(first);
    }
    let (mut low, mut high) = (0.0, above);
    for _ in 0..7 {
        let middle = 0.5 * (low + high);
        match fits(middle) {
            true => low = middle,
            false => high = middle,
        }
    }
    let mut told = [1.0, 0.95, 0.9]
        .map(|part| two_digits(part * low))
        .into_iter();
    told.find(|&r| r > 0.0 && fits(r))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fillet::fillet;
    use crate::geom::Frame;
    use crate::primitive::{make_box, make_cylinder};

    #[test]
    fn a_face_sets_the_radius_by_its_width_and_angle() {
        let at = |degrees: f64| up_to_the_end(20.0, degrees.to_radians());
        assert!((at(60.0) - 11.547005).abs() < 1e-6);
        assert!((at(90.0) - 20.0).abs() < 1e-9);
        assert!((at(120.0) - 34.641016).abs() < 1e-6);
        let web = |a: f64, b: f64| up_to_each_other(10.0, a.to_radians(), b.to_radians());
        assert!((web(90.0, 90.0) - 5.0).abs() < 1e-9);
        assert!((web(90.0, 60.0) - 3.660254).abs() < 1e-6);
    }

    #[test]
    fn the_room_of_a_cube_and_of_a_disc() {
        let cube = make_box(&Frame::WORLD, 20.0, 20.0, 20.0).unwrap();
        let all: Vec<EdgeId> = (0..cube.edges.len()).collect();
        assert!((room(&cube, &all).unwrap().radius - 10.0).abs() < 1e-9);
        assert!((room(&cube, &all[..1]).unwrap().radius - 20.0).abs() < 1e-9);
        // The rim of a disc meets itself across the axis.
        let disc = make_cylinder(&Frame::WORLD, 8.0, 30.0).unwrap();
        let rim = |e: &EdgeId| matches!(disc.edges[*e].curve, Curve::Circle(_));
        let rim: Vec<EdgeId> = (0..disc.edges.len()).filter(rim).take(1).collect();
        assert!((room(&disc, &rim).unwrap().radius - 8.0).abs() < 1e-3);
    }

    #[test]
    fn the_largest_is_found_by_halves_and_rounded_down() {
        // Beside a hollow of 6.5 the ball must be smaller than that.
        assert_eq!(largest_that_fits(8.0, &mut |r| r < 6.5), Some(6.4));
        assert_eq!(largest_that_fits(8.0, &mut |r| r <= 8.0), Some(8.0));
        assert_eq!(largest_that_fits(8.0, &mut |_| false), None);
        assert_eq!([two_digits(9.99), two_digits(0.01234)], [9.9, 0.012]);
        assert_eq!([two_digits(123.4), two_digits(5.0)], [120.0, 5.0]);
    }

    #[test]
    fn all_edges_of_a_cube_of_twenty() {
        let cube = make_box(&Frame::WORLD, 20.0, 20.0, 20.0).unwrap();
        let all: Vec<EdgeId> = (0..cube.edges.len()).collect();
        assert!(fillet(&cube, &all, 9.9).is_ok());
        assert!(fillet(&cube, &all, 10.1).is_err());
        let mut fits = |r: f64| fillet(&cube, &all, r).is_ok();
        let found = largest_that_fits(10.0, &mut fits).unwrap();
        assert!((9.8..=10.0).contains(&found), "{found}");
    }
}
