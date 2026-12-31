// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outlines of a curved face as sketch elements
//! (docs/design/sketch-projection.md, "Silhouettes"): what the face shows of
//! itself to an eye square above the sketch plane, hidden or not.

use super::{fit, project, Source};
use crate::sketch::SketchEntity;
use kangal_kernel::brep::{Solid, Surface};
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;
use kangal_kernel::hlr::{outlines, Outline, OutlinePath};

/// How far the points of an outline without a closed form lie from it, mm:
/// a tenth of what the fitted spline may stray.
const CHORD: f64 = 1.0e-4;

pub(super) fn of_face(
    plane: &Plane,
    solid: &Solid,
    f: usize,
) -> Result<Vec<SketchEntity>, &'static str> {
    if matches!(solid.faces[f].surface, Surface::Plane(_)) {
        return Err("err_s3d_flat");
    }
    let normal = plane.x.cross(plane.y);
    let found = outlines(solid, f, normal, CHORD).map_err(|_| "err_s3d_outline")?;
    if found.is_empty() {
        return Err("err_s3d_none");
    }
    found.into_iter().map(|o| element(plane, o)).collect()
}

fn element(plane: &Plane, o: Outline) -> Result<SketchEntity, &'static str> {
    let Outline {
        path,
        t0,
        t1,
        closed,
    } = o;
    match path {
        OutlinePath::Curve(Curve::Line(l)) => {
            project(plane, Source::Segment(l.eval(t0), l.eval(t1), true))
        }
        OutlinePath::Curve(Curve::Circle(circle)) => project(
            plane,
            Source::Arc {
                circle,
                t0,
                t1,
                closed,
            },
        ),
        OutlinePath::Curve(curve) => project(
            plane,
            Source::Free {
                curve,
                t0,
                t1,
                closed,
            },
        ),
        points => fit::spline(&|t| plane.project(points.eval(t)), [t0, t1], closed),
    }
}
