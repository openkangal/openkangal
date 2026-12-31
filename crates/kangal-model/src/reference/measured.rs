// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points that a measure gives (docs/design/small-helps.md, "Points from
//! measures"): the middle of a face or of the body it belongs to, and the
//! point of one element nearest to another. They read the bodies as they are
//! at their place in the update order.

use super::{Item, PointDef, Resolver, EPS};
use crate::body::Body;
use crate::doc::Reference;
use crate::naming::{SubName, SubRef};
use glam::DVec3;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::curve::{Curve, Line};
use kangal_kernel::measure::{closest, face_properties, solid_properties, Target};
use std::sync::Arc;

/// How far from parallel two directions may be to count as parallel.
const PARALLEL: f64 = 1e-9;

/// Which way an element lies: along a line, or flat across a normal.
enum Lie {
    Along(DVec3),
    Flat(DVec3),
}

/// One of the two elements: what is measured, with the body it is part of.
enum Side {
    Face(Arc<Body>, usize),
    Point(DVec3),
    Curve(Curve, [f64; 2]),
    Plane(kangal_kernel::geom::Plane),
}

impl Side {
    fn target(&self) -> Target<'_> {
        match self {
            Side::Face(body, face) => Target::Face {
                solid: &body.solid,
                face: *face,
            },
            Side::Point(p) => Target::Point(*p),
            Side::Curve(curve, range) => Target::Curve {
                curve: curve.clone(),
                range: *range,
            },
            Side::Plane(p) => Target::Plane(*p),
        }
    }
}

/// The middle of the stretch two parallel segments lie side by side on, as a
/// point of the first one; `None` where they do not.
fn beside([a, b]: [DVec3; 2], [c, d]: [DVec3; 2]) -> Option<DVec3> {
    let along = (b - a).try_normalize()?;
    if along.cross((d - c).try_normalize()?).length() > PARALLEL {
        return None;
    }
    let at = |p: DVec3| (p - a).dot(along);
    let (from, to) = (at(c).min(at(d)).max(0.0), at(c).max(at(d)).min(at(b)));
    (to - from > EPS).then(|| a + along * (0.5 * (from + to)))
}

impl Resolver<'_> {
    fn face(&self, r: &Reference) -> Result<Option<(Arc<Body>, usize)>, &'static str> {
        let Reference::Sub(name @ SubName::Face(_)) = r else {
            return Ok(None);
        };
        let owner = r.features().last().copied().ok_or("err_ref_missing")?;
        let body = (self.body)(owner).ok_or("err_upstream")?;
        match body.resolve(name)? {
            SubRef::Face(f) => Ok(Some((body, f))),
            _ => Ok(None),
        }
    }

    fn side(&self, r: &Reference) -> Result<(Side, Option<Lie>), &'static str> {
        let item = self.item(r)?;
        let lie = match &item {
            Item::Segment(a, b) => (*b - *a).try_normalize().map(Lie::Along),
            Item::Axis(_, d) => Some(Lie::Along(*d)),
            Item::Plane(p) => Some(Lie::Flat(p.normal())),
            _ => None,
        };
        if let Some((body, face)) = self.face(r)? {
            return Ok((Side::Face(body, face), lie));
        }
        let side = match item {
            Item::Point(p) => Side::Point(p),
            Item::Segment(a, b) => {
                let dir = (b - a).try_normalize().ok_or("err_ref_not_curve")?;
                let line = Line { origin: a, dir };
                Side::Curve(Curve::Line(line), [0.0, a.distance(b)])
            }
            Item::Arc { circle, t0, t1 } => Side::Curve(Curve::Circle(circle), [t0, t1]),
            Item::Curve(chain) => match chain.as_slice() {
                [(curve, range)] => Side::Curve(curve.clone(), *range),
                _ => return Err("err_point_nearest_kind"),
            },
            Item::Plane(p) => Side::Plane(p),
            _ => return Err("err_point_nearest_kind"),
        };
        Ok((side, lie))
    }

    /// The point `PointDef::Middle` or `PointDef::Nearest` defines.
    pub(super) fn measured_point(&self, def: &PointDef) -> Result<DVec3, &'static str> {
        match def {
            PointDef::Middle { face, whole } => {
                let (body, f) = self.face(face)?.ok_or("err_point_middle_face")?;
                if !whole {
                    let of = face_properties(&body.solid, f).ok_or("err_point_middle_none")?;
                    return Ok(of.centroid);
                }
                if body.solid.kind() != Some(BodyKind::Solid) {
                    return Err("err_point_middle_solid");
                }
                let of = solid_properties(&body.solid).ok_or("err_point_middle_none")?;
                Ok(of.centroid)
            }
            PointDef::Nearest { first, second } => {
                if let (Ok(Item::Segment(a, b)), Ok(Item::Segment(c, d))) =
                    (self.item(first), self.item(second))
                {
                    if let Some(middle) = beside([a, b], [c, d]) {
                        return Ok(middle);
                    }
                }
                let ((a, a_lies), (b, b_lies)) = (self.side(first)?, self.side(second)?);
                // Side by side every point along them is as near as another.
                let segments = matches!((&a, &b), (Side::Curve(..), Side::Curve(..)));
                let level = match (a_lies, b_lies) {
                    (Some(Lie::Along(d)), Some(Lie::Along(e)))
                    | (Some(Lie::Flat(d)), Some(Lie::Flat(e))) => {
                        !segments && d.cross(e).length() < PARALLEL
                    }
                    (Some(Lie::Along(d)), Some(Lie::Flat(n)))
                    | (Some(Lie::Flat(n)), Some(Lie::Along(d))) => d.dot(n).abs() < PARALLEL,
                    _ => false,
                };
                if level {
                    return Err("err_point_nearest_level");
                }
                let near = closest(&a.target(), &b.target()).ok_or("err_point_nearest_kind")?;
                Ok(near.a)
            }
            _ => Err("err_bool_input"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_segments_meet_in_the_middle_of_what_they_share() {
        let v = DVec3::new;
        let first = [v(0.0, 0.0, 0.0), v(10.0, 0.0, 0.0)];
        // 4 to 16 beside 0 to 10: shared 4 to 10.
        let second = [v(16.0, 5.0, 0.0), v(4.0, 5.0, 0.0)];
        assert!(beside(first, second).unwrap().distance(v(7.0, 0.0, 0.0)) < 1e-12);
        // One after the other, and crossing: no shared stretch.
        assert_eq!(beside(first, [v(11.0, 5.0, 0.0), v(20.0, 5.0, 0.0)]), None);
        assert_eq!(beside(first, [v(5.0, 5.0, 0.0), v(5.0, 9.0, 0.0)]), None);
    }
}
