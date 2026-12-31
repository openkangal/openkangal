// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curves a sketch-based feature takes as its profile, on their plane
//! (docs/design/part-options.md §2): the whole sketch, the outlines of it
//! some elements lie on, the boundary of a planar face, or a planar curve of
//! a surface workbench.
//!
//! Whatever the source, the profile is handed on as a [`Sketch`]: a face's
//! edges and a curve's pieces become elements 1, 2, ... in their order, so
//! the closed, open and thick profiles need to know no other kind. The plane
//! of a face looks out of the material, as a sketch on it would.

use crate::body::{Body, Failure};
use crate::build::{Build, SKETCH_TOL};
use crate::doc::{Document, FeatureId, ProfileSource, Reference};
use crate::naming::{SubName, SubRef};
use crate::operations::BodyOf;
use crate::sketch::{Element, ElementId, ElementRole, Sketch, SketchEntity, Support};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::geom::Plane;
use kangal_kernel::tol;
use std::borrow::Cow;
use std::sync::Arc;

/// A profile's curves and their plane.
#[derive(Clone, Debug)]
pub struct Found<'a> {
    pub plane: Plane,
    /// The curves as sketch elements.
    pub sketch: Cow<'a, Sketch>,
}

/// The whole sketch as the profile.
pub fn of_sketch<'a>(
    doc: &'a Document,
    built: &Build,
    sketch: FeatureId,
) -> Result<Found<'a>, Failure> {
    let sk = doc.sketch(sketch).ok_or("err_no_profile")?;
    let plane = crate::build::profile_plane(doc, built, sketch).map_err(|_| "err_upstream")?;
    Ok(Found {
        plane,
        sketch: Cow::Borrowed(sk),
    })
}

/// The profile `source` of a feature on `sketch`. A face or an edge is
/// looked up in `input` (the body before the feature) first, then in the
/// result of the feature that made it (`geometry`).
pub fn find<'a>(
    doc: &'a Document,
    built: &Build,
    sketch: FeatureId,
    source: &Option<ProfileSource>,
    input: Option<&Body>,
    geometry: BodyOf,
) -> Result<Found<'a>, Failure> {
    match source {
        None => of_sketch(doc, built, sketch),
        Some(ProfileSource::Elements(picked)) => {
            let whole = of_sketch(doc, built, sketch)?;
            let kept = outlines(&whole.sketch, picked)?;
            Ok(Found {
                plane: whole.plane,
                sketch: Cow::Owned(kept),
            })
        }
        Some(ProfileSource::Geometry(r)) => {
            let (plane, curves) = boundary(doc, built, r, input, geometry)?;
            let mut sk = Sketch::new(Support::Plane(sketch));
            sk.elements = curves
                .into_iter()
                .zip(1..)
                .map(|(curve, id)| Element {
                    id: ElementId(id),
                    curve,
                    role: ElementRole::Standard,
                    infinite: false,
                })
                .collect();
            Ok(Found {
                plane,
                sketch: Cow::Owned(sk),
            })
        }
    }
}

/// The ends of an open curve (none of a closed one).
fn ends(c: &SketchEntity) -> Vec<DVec2> {
    match c {
        SketchEntity::Line { a, b } => vec![*a, *b],
        SketchEntity::Arc { start, end, .. } => vec![*start, *end],
        SketchEntity::Spline {
            points,
            closed: false,
            ..
        } => points
            .first()
            .into_iter()
            .chain(points.last())
            .copied()
            .collect(),
        SketchEntity::Ellipse {
            arc: Some([a, b]), ..
        } => vec![*a, *b],
        _ => Vec::new(),
    }
}

/// `sketch` with only the profile curves joined, end to end, to one of
/// `picked`. An element that is gone is an error only when none is left.
pub fn outlines(sketch: &Sketch, picked: &[ElementId]) -> Result<Sketch, Failure> {
    let elements = sketch.profile_elements();
    let mut kept: Vec<bool> = elements.iter().map(|e| picked.contains(&e.id)).collect();
    let mut queue: Vec<usize> = (0..elements.len()).filter(|&i| kept[i]).collect();
    if queue.is_empty() {
        return Err("err_profile_elements_lost".into());
    }
    while let Some(i) = queue.pop() {
        for p in ends(&elements[i].curve) {
            for j in 0..elements.len() {
                if !kept[j]
                    && ends(&elements[j].curve)
                        .iter()
                        .any(|q| q.distance(p) <= SKETCH_TOL)
                {
                    kept[j] = true;
                    queue.push(j);
                }
            }
        }
    }
    let mut out = sketch.clone();
    out.elements = elements
        .iter()
        .zip(&kept)
        .filter(|(_, k)| **k)
        .map(|(e, _)| (*e).clone())
        .collect();
    out.links.clear();
    out.constraints.clear();
    Ok(out)
}

/// The curves around a planar face, or of a planar wire, on their plane.
fn boundary(
    doc: &Document,
    built: &Build,
    r: &Reference,
    input: Option<&Body>,
    geometry: BodyOf,
) -> Result<(Plane, Vec<SketchEntity>), Failure> {
    match r {
        Reference::Sub(name @ SubName::Face(face)) => {
            if let Some(body) = input {
                if let Ok(SubRef::Face(f)) = body.resolve(name) {
                    return face_boundary(&body.solid, f);
                }
            }
            let body = geometry(face.feature).ok_or("err_ref_missing")?;
            match body.resolve(name)? {
                SubRef::Face(f) => face_boundary(&body.solid, f),
                _ => Err("err_profile_kind".into()),
            }
        }
        // A curve picked in the view stands for the whole wire it is of.
        Reference::Sub(SubName::Edge(names)) => {
            let of = names.first().ok_or("err_profile_kind")?.feature;
            whole(doc, built, of, geometry)
        }
        Reference::Plane(id) => whole(doc, built, *id, geometry),
        _ => Err("err_profile_kind".into()),
    }
}

/// The whole result of a surface or curve feature as a profile: a wire, or
/// a sheet of one planar face.
fn whole(
    doc: &Document,
    built: &Build,
    id: FeatureId,
    geometry: BodyOf,
) -> Result<(Plane, Vec<SketchEntity>), Failure> {
    if !doc
        .feature(id)
        .is_some_and(|f| f.kind.is_geometry_feature())
    {
        return Err("err_profile_kind".into());
    }
    let body: Arc<Body> = crate::operations::input(doc, built, &Reference::Plane(id), geometry)?;
    match (body.solid.kind(), body.solid.faces.len()) {
        (Some(BodyKind::Wire), _) => wire(&body.solid),
        (Some(BodyKind::Sheet), 1) => face_boundary(&body.solid, 0),
        _ => Err("err_profile_kind".into()),
    }
}

/// The edges `edges` of `solid` on `plane`.
fn on_plane(
    plane: &Plane,
    solid: &Solid,
    edges: impl Iterator<Item = usize>,
) -> Result<Vec<SketchEntity>, Failure> {
    edges
        .map(|e| {
            crate::projection::edge_on_plane(plane, solid, e)
                .map_err(|_| Failure::from("err_profile_curve"))
        })
        .collect()
}

/// The boundary of planar face `f`, on its plane.
fn face_boundary(solid: &Solid, f: usize) -> Result<(Plane, Vec<SketchEntity>), Failure> {
    let face = &solid.faces[f];
    let plane = face.plane().ok_or("err_profile_not_planar")?;
    let mut seen = Vec::new();
    for ce in face.loops.iter().flatten() {
        if !seen.contains(&ce.edge) {
            seen.push(ce.edge);
        }
    }
    let curves = on_plane(&plane, solid, seen.into_iter())?;
    Ok((plane, curves))
}

/// The curves of a wire, on the plane they lie in.
fn wire(solid: &Solid) -> Result<(Plane, Vec<SketchEntity>), Failure> {
    const STEPS: u32 = 16;
    let points: Vec<DVec3> = solid
        .edges
        .iter()
        .flat_map(|e| {
            (0..=STEPS).map(move |k| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / f64::from(STEPS)))
        })
        .collect();
    let plane = plane_through(&points).ok_or("err_profile_not_planar")?;
    let curves = on_plane(&plane, solid, 0..solid.edges.len())?;
    Ok((plane, curves))
}

/// The plane all `points` lie in: its normal looks to the side its largest
/// coordinate is positive on, whichever way the curve runs. `None` when
/// they lie in no plane, or on a line.
fn plane_through(points: &[DVec3]) -> Option<Plane> {
    let o = *points.first()?;
    let far = *points
        .iter()
        .max_by(|a, b| a.distance(o).total_cmp(&b.distance(o)))?;
    let x = (far - o).try_normalize()?;
    let normal = points
        .iter()
        .map(|p| x.cross(*p - o))
        .max_by(|a, b| a.length().total_cmp(&b.length()))
        .filter(|n| n.length() > 10.0 * tol::LINEAR)?
        .normalize();
    if points
        .iter()
        .any(|p| (*p - o).dot(normal).abs() > 10.0 * tol::LINEAR)
    {
        return None;
    }
    let largest = [normal.z, normal.y, normal.x]
        .into_iter()
        .max_by(|a, b| (a.abs() - 1e-9).total_cmp(&b.abs()))?;
    let normal = if largest < 0.0 { -normal } else { normal };
    Some(Plane {
        origin: o,
        x,
        y: normal.cross(x),
    })
}

#[cfg(test)]
#[path = "profile_source_tests.rs"]
mod tests;
