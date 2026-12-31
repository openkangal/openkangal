// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Spline does beside its points and tangents
//! (docs/design/surface-options.md, Spline): the tension and the radius of
//! curvature at a point, and the curve laid onto a surface.
//!
//! A shaped spline keeps its points and the directions of its tangents. Each
//! stretch between two points becomes a curve of degree 5 with the first two
//! derivatives of the plain spline at its ends, changed where the user says:
//! a tension multiplies the speed (the curvature stays), a radius replaces
//! the curvature, on the side the spline bends to anyway. Both stretches at
//! a point take the same values, so the curve stays smooth to the second
//! derivative.

use crate::body::{Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, Reference};
use crate::wireframe::{self as wf, BodyOf};
use glam::DVec3;
use kangal_kernel::bspline::{join_chain, BsplineCurve};
use kangal_kernel::curve::Curve;
use kangal_kernel::wireframe::Piece;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Tension and curvature at point `point` (index from 0) of a Spline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointShape {
    pub point: usize,
    /// 1: as the spline runs; more holds the tangent longer.
    pub tension: f64,
    /// mm; the radius of curvature there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
}

impl PointShape {
    pub fn plain(point: usize) -> PointShape {
        PointShape {
            point,
            tension: 1.0,
            radius: None,
        }
    }

    pub fn is_plain(&self) -> bool {
        self.tension == 1.0 && self.radius.is_none()
    }
}

fn failed(what: impl std::fmt::Display) -> Failure {
    Failure {
        key: "err_gsd_failed",
        detail: Some(Detail::raw(what.to_string())),
    }
}

/// `curve`, which runs through `points` with parameters in step with the
/// chords, shaped at the points `shapes` name (indices into `points`).
pub fn shaped(
    curve: BsplineCurve,
    points: &[DVec3],
    shapes: &[PointShape],
) -> Result<BsplineCurve, Failure> {
    if shapes.iter().all(PointShape::is_plain) {
        return Ok(curve);
    }
    if shapes
        .iter()
        .any(|s| !(s.tension > 0.0 && s.tension.is_finite()))
        || shapes
            .iter()
            .filter_map(|s| s.radius)
            .any(|r| !(r > 0.0 && r.is_finite()))
    {
        return Err("err_bad_value".into());
    }
    let mut breaks = vec![0.0];
    for w in points.windows(2) {
        breaks.push(breaks[breaks.len() - 1] + w[0].distance(w[1]));
    }
    let total = breaks[breaks.len() - 1];
    let [a, b] = curve.domain();
    let speed = (b - a) / total;
    let curve = Curve::Bspline(Arc::new(curve));
    // The point and the first two derivatives, by the length of the chords.
    let mut knots = Vec::with_capacity(points.len());
    for (i, (p, s)) in points.iter().zip(&breaks).enumerate() {
        let t = a + s * speed;
        if curve.eval(t).distance(*p) > 1e-5 * (1.0 + total) {
            return Err(failed("the spline misses its point"));
        }
        let (mut d1, mut d2) = (curve.d1(t) * speed, curve.d2(t) * speed * speed);
        if let Some(shape) = shapes.iter().find(|x| x.point == i) {
            d1 *= shape.tension;
            d2 *= shape.tension * shape.tension;
            if let Some(r) = shape.radius {
                let along = d1.try_normalize().ok_or("err_spline_no_side")?;
                let across = d2 - along * d2.dot(along);
                // A straight stretch bends to neither side.
                if across.length() <= 1e-9 * d1.length_squared() {
                    return Err("err_spline_no_side".into());
                }
                d2 = along * d2.dot(along) + across.normalize() * (d1.length_squared() / r);
            }
        }
        knots.push((*p, d1, d2));
    }
    let pieces = knots
        .windows(2)
        .zip(breaks.windows(2))
        .map(|(w, s)| {
            let h = s[1] - s[0];
            let (p, d, dd) = w[0];
            let (q, e, ee) = w[1];
            let near = p + d * (h / 5.0);
            let far = q - e * (h / 5.0);
            let points = vec![
                p,
                near,
                2.0 * near - p + dd * (h * h / 20.0),
                2.0 * far - q + ee * (h * h / 20.0),
                far,
                q,
            ];
            BsplineCurve::bezier(points, None).map_err(failed)
        })
        .collect::<Result<Vec<_>, _>>()?;
    join_chain(&pieces, &breaks, 1e-6).map_err(failed)
}

/// The spline laid onto the faces of `support`, square to them; its points
/// must lie on the support.
pub fn laid(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    support: &Reference,
    curve: BsplineCurve,
    points: &[DVec3],
) -> Result<Vec<Piece>, Failure> {
    let mut on = wf::Geo::default();
    wf::gather(doc, built, body_of, support, &mut on)?;
    if !on.has_surfaces() || !on.curves.is_empty() || !on.points.is_empty() {
        return Err("err_gsd_input".into());
    }
    let targets = on.targets();
    for p in points {
        let foot = kangal_kernel::wireframe::project_point(*p, &targets, None).map_err(failed)?;
        if foot.is_none_or(|q| q.distance(*p) > 1e-4) {
            return Err("err_spline_support_points".into());
        }
    }
    let range = curve.domain();
    let whole = (Curve::Bspline(Arc::new(curve)), range);
    match kangal_kernel::wireframe::project_curve(&whole, &targets, None) {
        Ok(pieces) if pieces.len() == 1 => Ok(pieces),
        Ok(_)
        | Err(
            kangal_kernel::wireframe::WireError::NoResult
            | kangal_kernel::wireframe::WireError::Beside { .. },
        ) => Err("err_spline_leaves_support".into()),
        Err(e) => Err(failed(e)),
    }
}

#[cfg(test)]
#[path = "spline_shape_tests.rs"]
mod tests;
