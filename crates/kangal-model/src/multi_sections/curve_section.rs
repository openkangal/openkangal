// SPDX-License-Identifier: AGPL-3.0-or-later
//! A closed planar curve feature as a section of a Multi-sections Solid
//! (docs/design/multi_sections.md): curves joined, read from a table, the
//! boundary of a face.

use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, Feature, FeatureId, Reference};
use crate::operations::BodyOf;
use glam::DVec3;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::bspline::BsplineCurve;
use kangal_kernel::loft::cut_at_corners;
use kangal_kernel::tol;

/// Points looked at along each curve.
const SAMPLES: usize = 24;

/// Whether feature `id` is a curve; an open one is refused later, by name.
pub(super) fn is_curve(doc: &Document, geometry: BodyOf, id: FeatureId) -> bool {
    let wire = |b: &Body| b.solid.kind() == Some(BodyKind::Wire);
    let made = |f: &Feature| f.kind.is_geometry_feature();
    doc.sketch(id).is_none()
        && doc.feature(id).is_some_and(made)
        && geometry(id).is_some_and(|b| wire(&b))
}

/// The curves of the closed planar curve `r` in their order, cut at their
/// corners, and the normal of its plane.
pub(super) fn curve_section(
    doc: &Document,
    built: &Build,
    geometry: BodyOf,
    r: &Reference,
) -> Result<(Vec<BsplineCurve>, DVec3), Failure> {
    let chain = crate::gsd_surface::curves(doc, built, geometry, &[r], "err_ms_section_kind")?;
    if !chain.closed {
        return Err("err_ms_not_closed".into());
    }
    let curves: Vec<BsplineCurve> = chain.curves.iter().flat_map(cut_at_corners).collect();
    let points: Vec<DVec3> = (curves.iter())
        .flat_map(|c| {
            let [a, b] = c.domain();
            (0..SAMPLES).map(move |k| c.eval(a + (b - a) * k as f64 / SAMPLES as f64))
        })
        .collect();
    let centre = points.iter().sum::<DVec3>() / points.len() as f64;
    let area = (points.iter().zip(points.iter().cycle().skip(1)))
        .map(|(p, q)| (*p - centre).cross(*q - centre))
        .sum::<DVec3>();
    let normal = area.normalize_or_zero();
    let flat = |p: &DVec3| (*p - centre).dot(normal).abs() <= 10.0 * tol::LINEAR;
    if normal == DVec3::ZERO || !points.iter().all(flat) {
        return Err("err_ms_not_planar".into());
    }
    Ok((curves, normal))
}
