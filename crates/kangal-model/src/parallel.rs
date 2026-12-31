// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Parallel Curve lies on and how it runs there
//! (docs/design/surface-options.md, Parallel Curve): in a plane, on one
//! curved surface without its borders, or over the faces of a surface.

use crate::body::{Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, Reference};
use crate::wireframe::{self as wf, BodyOf};
use glam::DVec3;
use kangal_kernel::brep::Face;
use kangal_kernel::curve_offset::{self as flat, Corners};
use kangal_kernel::curve_on_surface::{self as curved, support::Support as Faces};
use kangal_kernel::geom::Plane;
use kangal_kernel::wireframe::{Piece, WireError};

pub(crate) enum Support {
    Plane(Plane),
    Faces(Faces),
}

impl Support {
    /// The plane, the face or the faces `r` stands for.
    pub fn of(
        doc: &Document,
        built: &Build,
        body_of: BodyOf,
        r: &Reference,
    ) -> Result<Support, Failure> {
        if let Ok(plane) = wf::plane(doc, built, body_of, r) {
            return Ok(Support::Plane(plane));
        }
        let mut on = wf::Geo::default();
        wf::gather(doc, built, body_of, r, &mut on)?;
        if on.faces.is_empty()
            || !(on.curves.is_empty() && on.points.is_empty() && on.planes.is_empty())
        {
            return Err("err_gsd_parallel_support".into());
        }
        // One curved face counts without its borders: a curve on it may have
        // a parallel beyond them.
        if let [(body, f)] = on.faces.as_slice() {
            return Ok(Support::face(&body.solid.faces[*f]));
        }
        let faces = on.faces.iter().map(|(body, f)| (&body.solid, *f));
        Ok(Support::Faces(Faces::faces(faces).map_err(failure)?))
    }

    /// One face without its borders.
    pub fn face(face: &Face) -> Support {
        match face.plane() {
            Some(plane) => Support::Plane(plane),
            None => Support::Faces(Faces::surface(&face.surface)),
        }
    }

    pub fn parallel(
        &self,
        curves: &[Piece],
        distance: f64,
        geodesic: bool,
        corners: Corners,
    ) -> Result<Vec<Piece>, WireError> {
        match self {
            Support::Plane(p) => {
                flat::parallel_in_plane_with(curves, p.origin, p.normal(), distance, corners)
            }
            Support::Faces(on) => curved::parallel_on(curves, on, distance, geodesic, corners),
        }
    }

    pub fn distance_through(
        &self,
        curves: &[Piece],
        point: DVec3,
        geodesic: bool,
        corners: Corners,
    ) -> Result<f64, WireError> {
        match self {
            Support::Plane(p) => {
                flat::distance_through_in_plane(curves, p.origin, p.normal(), point, corners)
            }
            Support::Faces(on) => curved::distance_through(curves, on, point, geodesic),
        }
    }
}

/// The parallel of a chain of curves on a face, corners outside round.
pub(crate) fn parallel_on_face(
    curves: &[Piece],
    face: &Face,
    distance: f64,
    geodesic: bool,
) -> Result<Vec<Piece>, WireError> {
    Support::face(face).parallel(curves, distance, geodesic, Corners::Round)
}

pub(crate) fn failure(e: WireError) -> Failure {
    match e {
        WireError::BadValue("off_support") => "err_gsd_parallel_off_support".into(),
        WireError::BadValue("radius" | "too_far") => "err_gsd_parallel_too_far".into(),
        WireError::BadValue("corner") => "err_gsd_parallel_corner".into(),
        WireError::BadValue("distance") => "err_gsd_parallel_distance".into(),
        WireError::BadValue("through") => "err_gsd_parallel_through".into(),
        other => Failure {
            key: "err_gsd_failed",
            detail: Some(Detail::raw(other.to_string())),
        },
    }
}
