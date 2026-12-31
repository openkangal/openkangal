// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the faces and edges of a solid meet the sketch plane
//! (docs/design/sketch-projection.md, "Intersections"): any face, by the
//! kernel's trimmed surface intersection, and any curve. One source may give
//! several elements: a plane cuts the skin of a tube twice.

use super::{project, Source};
use crate::sketch::SketchEntity;
use kangal_kernel::brep::Solid;
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;
use kangal_kernel::wireframe::{self as kw, Piece, Section, Target, WireError};

/// Two ends this close (mm) are one point.
const MEET: f64 = 1.0e-5;

fn refusal(e: WireError) -> &'static str {
    match e {
        WireError::NoResult => "err_x3d_none",
        WireError::Coincident => "err_x3d_parallel",
        _ => "err_x3d_curve",
    }
}

/// Face `f` of `solid` cut by the plane.
pub(super) fn face(
    plane: &Plane,
    solid: &Solid,
    f: usize,
) -> Result<Vec<SketchEntity>, &'static str> {
    // The face alone: the kernel looks at the whole of what it is given.
    let alone = kangal_kernel::body::extract_faces(solid, &[f]).map_err(|_| "err_x3d_curve")?;
    let sheet = &alone.sheet;
    let found = kw::section(&kw::faces_of(sheet), &[Target::Plane(*plane)]).map_err(refusal)?;
    if found.curves.is_empty() {
        return Err("err_x3d_touch");
    }
    elements(plane, found)
}

/// A curve cut by the plane: the points it goes through, and any part of it
/// that lies in the plane.
pub(super) fn curve(plane: &Plane, piece: Piece) -> Result<Vec<SketchEntity>, &'static str> {
    let found = kw::curve_section(&[piece], &[Target::Plane(*plane)]).map_err(refusal)?;
    elements(plane, found)
}

fn elements(plane: &Plane, found: Section) -> Result<Vec<SketchEntity>, &'static str> {
    let mut out = Vec::new();
    for piece in joined(found.curves) {
        out.push(project(plane, as_source(piece))?);
    }
    out.extend(found.points.iter().map(|p| SketchEntity::Point {
        p: plane.project(*p),
    }));
    Ok(out)
}

/// The pieces with those that meet where a closed curve begins put together:
/// a circle whose first point lies in the face comes in two parts.
fn joined(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for (curve, [t0, t1]) in pieces {
        let earlier = curve.period().and_then(|period| {
            out.iter().position(|(c, r)| {
                *c == curve
                    && curve.eval(r[0]).distance(curve.eval(t1)) <= MEET
                    && (r[0] + period - t1).abs() <= 1.0e-6 * period
            })
        });
        match earlier {
            Some(k) => {
                let period = curve.period().unwrap_or_default();
                out[k].1 = [t0, out[k].1[1] + period];
            }
            None => out.push((curve, [t0, t1])),
        }
    }
    out
}

fn as_source((curve, [t0, t1]): Piece) -> Source {
    let closed = curve.eval(t0).distance(curve.eval(t1)) <= MEET
        && curve.eval(0.5 * (t0 + t1)).distance(curve.eval(t0)) > MEET;
    match curve {
        Curve::Line(_) => Source::Segment(curve.eval(t0), curve.eval(t1), true),
        Curve::Circle(circle) => Source::Arc {
            circle,
            t0,
            t1,
            closed,
        },
        curve => Source::Free {
            curve,
            t0,
            t1,
            closed,
        },
    }
}
