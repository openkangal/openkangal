// SPDX-License-Identifier: AGPL-3.0-or-later
//! Puts a feature that was found into a document: its face and its edges are
//! looked up in the body it is made on, so that they have the names they have
//! there.

use super::plan::{Outline, Plan, Stroke};
use crate::body::Body;
use crate::build::{build_cached, sketch_plane};
use crate::doc::{
    Chamfer, ChamferObject, Document, EdgeFillet, Extrusion, FeatureId, FeatureKind, Hole,
};
use crate::naming::{FaceName, SubName, SubRef};
use crate::sketch::{Sketch, SketchEntity, Support};
use crate::update::UpdateCache;
use glam::DVec3;
use kangal_kernel::brep::{EdgeId, FaceId};
use kangal_kernel::face_grid::FaceGrid;
use kangal_kernel::geom::Plane;

/// A point lies on a face or an edge within this, mm.
const ON: f64 = 1e-3;

/// Adds the features of `plan` at the end of body `home`; `None` when its faces
/// or edges are not there.
pub(super) fn add(
    plan: &Plan,
    doc: &mut Document,
    home: FeatureId,
    cache: &mut UpdateCache,
) -> Option<FeatureId> {
    let body = build_cached(doc, cache).body(home)?;
    let objects = |edges: &[DVec3]| -> Option<Vec<ChamferObject>> {
        let one = |p: &DVec3| match body.edge_name(edge_at(&body, *p)?) {
            SubName::Edge(name) => Some(ChamferObject::Edge(name)),
            _ => None,
        };
        edges.iter().map(one).collect()
    };
    let (base, kind) = match plan {
        Plan::Hole {
            hole,
            is_curved,
            normal,
            places,
        } => {
            let first = *places.first()?;
            let face = face_at(&body, first, *normal)?;
            let support = match is_curved {
                true => Support::TangentAt {
                    face,
                    at: first.to_array(),
                },
                false => Support::Face(face),
            };
            let point = |plane: &Plane, p: &DVec3| SketchEntity::Point {
                p: plane.project(*p),
            };
            let draw = |plane: &Plane| places.iter().map(|p| point(plane, p)).collect();
            let sketch = sketch(doc, home, cache, support, &draw)?;
            let hole = Hole {
                sketch,
                all_points: places.len() > 1,
                ..(**hole).clone()
            };
            ("Hole", FeatureKind::Hole(hole))
        }
        Plan::Round { edges, radius } => {
            let round = EdgeFillet {
                radius: *radius,
                ..EdgeFillet::new(objects(edges)?)
            };
            ("EdgeFillet", FeatureKind::EdgeFillet(round))
        }
        Plan::Chamfer { edges, chamfer } => {
            let chamfer = Chamfer {
                objects: objects(edges)?,
                ..(**chamfer).clone()
            };
            ("Chamfer", FeatureKind::Chamfer(chamfer))
        }
        Plan::Outline(outline) => {
            let face = face_at(&body, outline.at, outline.normal)?;
            let draw = |plane: &Plane| strokes(outline, plane);
            let sketch = sketch(doc, home, cache, Support::Face(face), &draw)?;
            let extrusion = Extrusion {
                first: outline.limit,
                ..Extrusion::new(sketch, outline.limit.length)
            };
            match outline.is_raised {
                true => ("Pad", FeatureKind::Pad(extrusion)),
                false => ("Pocket", FeatureKind::Pocket(extrusion)),
            }
        }
    };
    Some(doc.add_to(Some(home), base, kind))
}

/// A hidden sketch on `support` with what `draw` gives for its plane.
fn sketch(
    doc: &mut Document,
    home: FeatureId,
    cache: &mut UpdateCache,
    support: Support,
    draw: &dyn Fn(&Plane) -> Vec<SketchEntity>,
) -> Option<FeatureId> {
    let kind = FeatureKind::Sketch(Sketch::new(support));
    let id = doc.add_to(Some(home), "Sketch", kind);
    doc.feature_mut(id)?.hidden = true;
    let built = build_cached(doc, cache);
    let plane = sketch_plane(doc, &built, id).ok()?;
    let sketch = doc.sketch_mut(id)?;
    for curve in draw(&plane) {
        sketch.add(curve);
    }
    Some(id)
}

fn strokes(outline: &Outline, plane: &Plane) -> Vec<SketchEntity> {
    let at = |p: DVec3| plane.project(p);
    // Seen from behind, an arc runs the other way.
    let same = plane.normal().dot(outline.normal) > 0.0;
    let one = |s: &Stroke| match *s {
        Stroke::Line([a, b]) => SketchEntity::Line { a: at(a), b: at(b) },
        Stroke::Circle(c, radius) => SketchEntity::Circle {
            center: at(c),
            radius,
        },
        Stroke::Arc(c, [a, b]) => {
            let (start, end) = if same { (a, b) } else { (b, a) };
            SketchEntity::Arc {
                center: at(c),
                start: at(start),
                end: at(end),
            }
        }
    };
    outline.strokes.iter().map(one).collect()
}

/// The name of the face of `body` through `p` whose way out is `normal`: of
/// several in one plane the one `p` lies in.
fn face_at(body: &Body, p: DVec3, normal: DVec3) -> Option<FaceName> {
    let solid = &body.solid;
    let on = |f: &FaceId| {
        let face = &solid.faces[*f];
        let (uv, q) = face.surface.closest(p);
        q.distance(p) < ON && face.normal(uv).dot(normal) > 1.0 - 1e-6
    };
    let holds =
        |f: &FaceId| FaceGrid::new(solid, *f).is_ok_and(|grid| grid.contains(grid.uv_of(p)));
    let all: Vec<FaceId> = (0..solid.faces.len()).filter(on).collect();
    let face = all.iter().copied().find(holds).or(all.first().copied())?;
    match body.named().name_of(SubRef::Face(face)) {
        SubName::Face(name) => Some(name),
        _ => None,
    }
}

/// The edge of `body` through `p`.
fn edge_at(body: &Body, p: DVec3) -> Option<EdgeId> {
    let edges = body.solid.edges.iter().enumerate();
    let mut best: Option<(f64, EdgeId)> = None;
    for (k, e) in edges.filter(|(_, e)| !e.seam) {
        let (mut t, q) = e.curve.closest(p);
        if let Some(turn) = e.curve.period() {
            t += ((e.t0 - t) / turn).ceil().max(0.0) * turn;
        }
        let away = q.distance(p);
        let slack = 1e-6 * (e.t1 - e.t0);
        if t < e.t0 - slack || t > e.t1 + slack || away > ON {
            continue;
        }
        if best.is_none_or(|b| away < b.0) {
            best = Some((away, k));
        }
    }
    best.map(|b| b.1)
}
