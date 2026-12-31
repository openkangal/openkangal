// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the faces of a chain of tolerances lie: the way across its gap and
//! how far two elements are from each other along it.

use crate::asm_constraint::Element;
use glam::DVec3;

/// Two directions within this of square or parallel count as such.
const SAME: f64 = 1e-6;

/// A point of `e`, the normal of a plane and the axis of a round face or an
/// edge.
fn parts(e: &Element) -> (DVec3, Option<DVec3>, Option<DVec3>) {
    match *e {
        Element::Point(p) | Element::Sphere { center: p, .. } => (p, None, None),
        Element::Plane { origin, normal } => (origin, Some(normal.normalize_or_zero()), None),
        Element::Frame { origin, .. } => (origin, None, None),
        Element::Line { origin, dir }
        | Element::Cylinder { origin, dir, .. }
        | Element::Cone {
            tip: origin, dir, ..
        } => (origin, None, Some(dir.normalize_or_zero())),
    }
}

/// A point of `e`.
pub(super) fn point(e: &Element) -> DVec3 {
    parts(e).0
}

/// The way from `a` to `b` across a gap, a unit vector. Two faces that look
/// at each other give the way out of the first, so that a gap below zero, an
/// overlap, keeps its sign.
pub(super) fn way(a: &Element, b: &Element) -> Result<DVec3, &'static str> {
    let ((p, na, axis_a), (q, nb, axis_b)) = (parts(a), parts(b));
    let to = q - p;
    let towards = |n: DVec3| if to.dot(n) < 0.0 { -n } else { n };
    let found = match (na, nb) {
        (Some(n), Some(m)) if n.dot(m) < 0.0 => n,
        (Some(n), _) | (None, Some(n)) => towards(n),
        (None, None) => {
            let square = [axis_a, axis_b].into_iter().flatten();
            let across = square.fold(to, |v, axis| v - axis * v.dot(axis));
            across.try_normalize().ok_or("err_chain_no_way")?
        }
    };
    along(a, b, found).map(|_| found)
}

/// How far `b` is from `a` along `way`, mm; below zero when it lies behind.
/// Both must stand square to the way, or the distance is none.
pub(super) fn along(a: &Element, b: &Element, way: DVec3) -> Result<f64, &'static str> {
    let ((p, ..), (q, ..)) = (parts(a), parts(b));
    let stands = |e: &Element| {
        let (_, normal, axis) = parts(e);
        normal.is_none_or(|n| n.cross(way).length() < SAME)
            && axis.is_none_or(|d| d.dot(way).abs() < SAME)
    };
    if !stands(a) || !stands(b) {
        return Err("err_chain_aslant");
    }
    Ok((q - p).dot(way))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(x: f64, n: f64) -> Element {
        Element::Plane {
            origin: DVec3::new(x, 7.0 * x, -3.0),
            normal: DVec3::X * n,
        }
    }

    #[test]
    fn faces_that_look_at_each_other_keep_the_sign_of_an_overlap() {
        let far = |a: &Element, b: &Element| along(a, b, way(a, b).unwrap()).unwrap();
        assert_eq!(far(&plane(0.0, 1.0), &plane(2.0, -1.0)), 2.0);
        assert_eq!(far(&plane(0.0, 1.0), &plane(-0.5, -1.0)), -0.5);
        // The two ends of one part, and two steps that look the same way.
        assert_eq!(far(&plane(0.0, -1.0), &plane(5.0, 1.0)), -5.0);
        assert_eq!(far(&plane(5.0, 1.0), &plane(0.0, 1.0)), 5.0);
        let axis = |y: f64, z: f64| Element::Line {
            origin: DVec3::new(9.0 * z, y, z),
            dir: DVec3::X,
        };
        assert!((far(&axis(0.0, 0.0), &axis(3.0, 4.0)) - 5.0).abs() < 1e-12);
        let leaning = Element::Plane {
            origin: DVec3::ZERO,
            normal: DVec3::new(1.0, 0.1, 0.0).normalize(),
        };
        let why = way(&plane(1.0, 1.0), &leaning);
        assert_eq!(why, Err("err_chain_aslant"));
    }
}
