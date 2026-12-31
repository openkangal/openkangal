// SPDX-License-Identifier: AGPL-3.0-or-later
//! The offset of a sheet whose faces meet at sharp edges
//! (docs/design/cutting-tools.md, "Corners of a wall").
//!
//! The topology stays, as with a solid: the moved faces run on until they
//! meet, on the outer side of a corner as on the inner one. An edge between
//! two faces is where these cut each other. What a solid does not have is the
//! border: every point of it moves along the normal of its face, and where a
//! corner ends at the border, both its ends go to the place the moved faces
//! have in common that is nearest to the old one.

use super::offset::{
    check_tangent_edges, fits, mapped, moved_surfaces, range_on, rebuild, OffsetError,
};
use crate::brep::{EdgeId, Solid};
use crate::curve::Curve;
use crate::gsd_ops::Rail;
use crate::intersect::signed_distance;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;
use std::sync::Arc;

/// `sheet` with face `f` moved by `distances[f]` along its outward normal,
/// the faces run on to where they meet. Faces that go over smoothly need the
/// same distance. Passes [`check_sheet`](crate::check::check_sheet).
pub fn offset_corners(sheet: &Solid, distances: &[f64]) -> Result<Solid, OffsetError> {
    if distances.iter().all(|d| d.abs() <= tol::LINEAR) {
        return Ok(sheet.clone());
    }
    let (along, surfaces) = moved_surfaces(sheet, distances)?;
    check_tangent_edges(sheet, distances)?;
    crate::diag::refused(
        module_path!(),
        "offset_corners",
        rebuild(sheet, &along, &surfaces),
    )
}

/// The new curve and range of free edge `e`: the old one moved along the
/// normals of its face, its ends drawn to the new vertices.
pub(super) fn border_edge(
    sheet: &Solid,
    e: EdgeId,
    surfaces: &[Surface],
    along: &[f64],
    vertices: &[DVec3],
) -> Result<(Curve, f64, f64), OffsetError> {
    let edge = &sheet.edges[e];
    let f = sheet.edge_faces(e)[0];
    let (old, new) = (&sheet.faces[f].surface, &surfaces[f]);
    let (a, b) = (vertices[edge.start], vertices[edge.end]);
    let closed = edge.is_closed();
    if let Some(curve) = mapped(&edge.curve, a) {
        if let Some(range) = range_on(&curve, a, b, closed) {
            if fits(&curve, range, a, b, new, new) {
                return Ok((curve, range[0], range[1]));
            }
        }
    }
    let moved = |p: DVec3| p + old.normal(old.project(p)) * along[f];
    // How far the ends have to be drawn beside the normal: to the corner.
    let drawn = [a - moved(edge.eval(edge.t0)), b - moved(edge.eval(edge.t1))];
    let by = |p: DVec3| {
        let t = edge.curve.project_in(p, edge.t0, edge.t1);
        let share = (t - edge.t0) / (edge.t1 - edge.t0);
        let q = moved(p) + drawn[0] * (1.0 - share) + drawn[1] * share;
        // Drawn over a bent face it would lie off it.
        q - new.normal(new.project(q)) * signed_distance(new, q)
    };
    let failed = |what| OffsetError::Edge {
        edge: e,
        faces: [f, f],
        what,
    };
    let fitted = Rail::new(edge, &[old])
        .and_then(|rail| rail.moved(&by))
        .ok_or_else(|| failed("no offset of the border could be fitted"))?;
    let [t0, t1] = fitted.domain();
    let curve = Curve::Bspline(Arc::new(fitted));
    // A border shorter than what the corners take from it runs back.
    let back = |t: f64, u: f64| curve.d1(t).dot(edge.curve.d1(u)) <= 0.0;
    if back(t0, edge.t0) || back(t1, edge.t1) {
        return Err(OffsetError::DoesNotFit { faces: vec![f] });
    }
    if !fits(&curve, [t0, t1], a, b, new, new) {
        return Err(failed("the offset of the border does not meet its corners"));
    }
    Ok((curve, t0, t1))
}
