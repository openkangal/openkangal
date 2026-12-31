// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the references of a positioned sketch give
//! (docs/design/sketch-positioning.md).

use super::{Item, Resolver};
use crate::body::Body;
use crate::doc::Reference;
use crate::naming::{SubName, SubRef};
use glam::DVec3;
use kangal_kernel::geom::Plane;
use std::sync::Arc;

impl Resolver<'_> {
    /// The origin a point or line reference gives on `plane`: the point's
    /// foot, or where the line pierces the plane.
    pub(crate) fn sketch_origin(
        &self,
        reference: &Reference,
        plane: &Plane,
    ) -> Result<DVec3, &'static str> {
        let normal = plane.x.cross(plane.y).normalize_or_zero();
        let (from, along) = match self.item(reference)? {
            Item::Point(p) => return Ok(p - normal * normal.dot(p - plane.origin)),
            Item::Segment(a, b) => (a, b - a),
            Item::Axis(a, d) => (a, d),
            // What has a centre gives it.
            Item::Arc { circle, .. } => return Ok(foot(circle.center, plane)),
            Item::Sphere(c) => return Ok(foot(c, plane)),
            _ => return Err("err_pos_origin"),
        };
        let rate = normal.dot(along.normalize_or_zero());
        if rate.abs() < 1.0e-9 {
            return Err("err_pos_parallel");
        }
        let t = normal.dot(plane.origin - from) / rate;
        Ok(from + along.normalize_or_zero() * t)
    }

    /// The body and the index of the face `reference` names.
    fn sketch_face(&self, reference: &Reference) -> Result<(Arc<Body>, usize), &'static str> {
        let Reference::Sub(name @ SubName::Face(face)) = reference else {
            return Err("err_pos_face");
        };
        let body = (self.body)(face.feature).ok_or("err_upstream")?;
        match body.resolve(name)? {
            SubRef::Face(f) => Ok((body, f)),
            _ => Err("err_pos_face"),
        }
    }

    /// The centre of area of a face, seen square to `plane`.
    pub(crate) fn sketch_centre(
        &self,
        reference: &Reference,
        plane: &Plane,
    ) -> Result<DVec3, &'static str> {
        let (body, f) = self.sketch_face(reference)?;
        let face = kangal_kernel::measure::face_properties(&body.solid, f).ok_or("err_pos_face")?;
        Ok(foot(face.centroid, plane))
    }

    /// The normal of a face at its point nearest the origin of `plane`.
    pub(crate) fn sketch_normal(
        &self,
        reference: &Reference,
        plane: &Plane,
    ) -> Result<DVec3, &'static str> {
        let (body, f) = self.sketch_face(reference)?;
        let face = &body.solid.faces[f];
        let uv = face.surface.project(plane.origin);
        face.normal(uv).try_normalize().ok_or("err_pos_direction")
    }

    /// The middle of an edge, line or arc, seen square to `plane`.
    pub(crate) fn sketch_middle(
        &self,
        reference: &Reference,
        plane: &Plane,
    ) -> Result<DVec3, &'static str> {
        Ok(match self.item(reference)? {
            Item::Segment(a, b) => foot((a + b) / 2.0, plane),
            Item::Arc { circle, t0, t1 } => foot(circle.eval((t0 + t1) / 2.0), plane),
            _ => return Err("err_pos_middle"),
        })
    }

    /// Where two lines cross, seen square to `plane`.
    pub(crate) fn sketch_crossing(
        &self,
        first: &Reference,
        second: &Reference,
        plane: &Plane,
    ) -> Result<DVec3, &'static str> {
        let line = |r: &Reference| match self.item(r)? {
            Item::Segment(a, b) => Ok((a, b - a)),
            Item::Axis(a, d) => Ok((a, d)),
            _ => Err("err_pos_crossing"),
        };
        let normal = plane.x.cross(plane.y).normalize_or_zero();
        let flat = |(p, d): (DVec3, DVec3)| (foot(p, plane), d - normal * d.dot(normal));
        let ((p, d), (q, e)) = (flat(line(first)?), flat(line(second)?));
        let turn = d.cross(e).dot(normal);
        if turn.abs() <= 1.0e-9 * d.length() * e.length() {
            return Err("err_pos_crossing");
        }
        Ok(p + d * ((q - p).cross(e).dot(normal) / turn))
    }

    /// The direction a line, edge, axis or plane gives (a plane its normal,
    /// or with `trace` the line it cuts the sketch's plane in), or the one
    /// from the origin of `plane` to a point.
    pub(crate) fn sketch_direction(
        &self,
        reference: &Reference,
        plane: &Plane,
        trace: bool,
    ) -> Result<DVec3, &'static str> {
        let normal = plane.x.cross(plane.y);
        match self.item(reference)? {
            Item::Segment(a, b) => Ok(b - a),
            Item::Axis(_, d) => Ok(d),
            Item::Point(p) => Ok(p - plane.origin),
            Item::Plane(p) if trace => Ok(normal.cross(p.x.cross(p.y))),
            Item::Plane(p) => Ok(p.x.cross(p.y)),
            _ => Err("err_pos_direction"),
        }
    }
}

/// The foot of `p` on `plane`.
fn foot(p: DVec3, plane: &Plane) -> DVec3 {
    let normal = plane.x.cross(plane.y).normalize_or_zero();
    p - normal * normal.dot(p - plane.origin)
}
