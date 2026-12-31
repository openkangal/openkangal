// SPDX-License-Identifier: AGPL-3.0-or-later
//! A solid at its place, prepared for the search: its triangles by face,
//! boxes, round features and, when asked for, exact distances
//! (docs/design/connections.md).

use crate::round::Round;
use crate::skin::Skin;
use crate::Placed;
use glam::DVec3;
use kangal_geom::brep::{BodyKind, FaceId, Solid};
use kangal_geom::bvh::Bvh;
use kangal_geom::geom::Mesh;
use kangal_geom::measure::face_area_if_exact;
use kangal_geom::parallel;
use kangal_geom::solid_distance::SolidDistance;
use kangal_geom::surface::Surface;
use kangal_geom::tess::tessellate;
use std::sync::{Arc, OnceLock};

pub(crate) type Corners = [DVec3; 3];
pub(crate) type Bounds = (DVec3, DVec3);

/// The largest part of its box a curved face may bulge out of its
/// triangles' box (a circle of 64 segments: 0.0012 of the radius).
const BULGE: f64 = 0.01;

pub(crate) struct Body {
    pub name: String,
    /// As told ([`Placed::is_bolt`]).
    pub is_bolt: Option<bool>,
    pub solid: Solid,
    /// The triangles of each face.
    pub tris: Vec<Vec<Corners>>,
    /// A box holding each face.
    pub boxes: Vec<Option<Bounds>>,
    /// `None` for a body that is no solid: it takes no part.
    pub bounds: Option<Bounds>,
    pub rounds: Vec<Round>,
    /// The area of the triangles of each face.
    net_area: Vec<f64>,
    /// Numbers that do not change when the body is moved: what tells
    /// copies of one part.
    shape: Shape,
    distance: OnceLock<Option<SolidDistance>>,
    /// Of each face, once it was asked for.
    skins: Vec<OnceLock<Skin>>,
}

#[derive(Clone, Copy)]
struct Shape {
    /// The address of the solid given, the same for shared instances.
    source: usize,
    faces: usize,
    edges: usize,
    area: f64,
    volume: f64,
}

pub(crate) fn tri_area(t: &Corners) -> f64 {
    (t[1] - t[0]).cross(t[2] - t[0]).length() / 2.0
}

pub(crate) fn join(a: Option<Bounds>, b: Bounds) -> Option<Bounds> {
    Some(a.map_or(b, |a| (a.0.min(b.0), a.1.max(b.1))))
}

/// The distance between two boxes, 0 when they meet.
pub(crate) fn box_gap(a: &Bounds, b: &Bounds) -> f64 {
    (b.0 - a.1).max(a.0 - b.1).max(DVec3::ZERO).length()
}

impl Body {
    /// Every solid, moved to its place. A solid used several times is
    /// tessellated once.
    pub fn prepare(parts: &[Placed]) -> Vec<Body> {
        let address = |p: &Placed| p.solid as *const Solid as usize;
        let mut sources: Vec<(usize, &Solid)> = Vec::new();
        for p in parts {
            if !sources.iter().any(|s| s.0 == address(p)) {
                sources.push((address(p), p.solid));
            }
        }
        let meshes: Vec<Arc<Mesh>> =
            parallel::map(sources.len(), |k| Arc::new(tessellate(sources[k].1)));
        parallel::map(parts.len(), |k| {
            let i = sources
                .iter()
                .position(|s| s.0 == address(&parts[k]))
                .expect("every solid was listed");
            Body::new(&parts[k], sources[i].0, &meshes[i])
        })
    }

    fn new(part: &Placed, source: usize, mesh: &Mesh) -> Body {
        let solid = part.solid.transformed(&part.transform);
        let n = solid.faces.len();
        // A mirrored triangle is turned back to run around its outer side.
        let mirror = part.transform.is_mirror();
        let mut tris: Vec<Vec<Corners>> = vec![Vec::new(); n];
        for t in &mesh.tris {
            if let Some(f) = tris.get_mut(t.face as usize) {
                let [a, b, c] = t.p.map(|p| part.transform.point(p));
                f.push(if mirror { [a, c, b] } else { [a, b, c] });
            }
        }
        let is_solid = solid.kind() == Some(BodyKind::Solid);
        let boxes: Vec<Option<Bounds>> = tris
            .iter()
            .zip(&solid.faces)
            .map(|(tris, face)| {
                let b = tris.iter().flatten().fold(None, |b, &p| join(b, (p, p)))?;
                let grow = match face.surface {
                    Surface::Plane(_) => 0.0,
                    _ => BULGE * (b.1 - b.0).length(),
                };
                Some((b.0 - DVec3::splat(grow), b.1 + DVec3::splat(grow)))
            })
            .collect();
        let bounds = boxes
            .iter()
            .flatten()
            .fold(None, |b, &x| join(b, x))
            .filter(|_| is_solid);
        let net_area: Vec<f64> = tris.iter().map(|f| f.iter().map(tri_area).sum()).collect();
        let rounds = if is_solid {
            crate::round::rounds(&solid, &tris, &net_area)
        } else {
            Vec::new()
        };
        Body {
            name: part.name.clone(),
            is_bolt: part.is_bolt,
            shape: Shape {
                source,
                faces: n,
                edges: solid.edges.len(),
                area: net_area.iter().sum(),
                volume: mesh.volume(),
            },
            solid,
            tris,
            boxes,
            bounds,
            rounds,
            net_area,
            distance: OnceLock::new(),
            skins: (0..n).map(|_| OnceLock::new()).collect(),
        }
    }

    /// Exact distances and inside tests; `None` when the solid cannot be
    /// prepared for them.
    pub fn distance(&self) -> Option<&SolidDistance> {
        self.distance
            .get_or_init(|| SolidDistance::new(&self.solid).ok())
            .as_ref()
    }

    /// The triangles of a face, to ask what of it is near.
    pub fn skin(&self, f: FaceId) -> &Skin {
        self.skins[f].get_or_init(|| Skin::new(&self.tris[f]))
    }

    /// The area of a face: exact where that is quick, else that of its
    /// triangles.
    pub fn face_area(&self, f: FaceId) -> f64 {
        face_area_if_exact(&self.solid, f).map_or(self.net_area[f], |p| p.area)
    }

    pub fn net_area(&self, f: FaceId) -> f64 {
        self.net_area[f]
    }

    /// Whether two bodies are copies of one shape, at any place.
    pub fn alike(&self, o: &Body) -> bool {
        let (a, b) = (&self.shape, &o.shape);
        let close = |x: f64, y: f64| (x - y).abs() <= 1e-4 * x.abs().max(y.abs());
        a.source == b.source
            || (a.faces == b.faces
                && a.edges == b.edges
                && close(a.area, b.area)
                && close(a.volume, b.volume))
    }
}

/// The pairs of bodies whose boxes come within `reach`, in order.
pub(crate) fn near_pairs(bodies: &[Body], reach: f64) -> Vec<(usize, usize)> {
    let known: Vec<(usize, Bounds)> = bodies
        .iter()
        .enumerate()
        .filter_map(|(i, b)| Some((i, b.bounds?)))
        .collect();
    let boxes: Vec<Bounds> = known.iter().map(|k| k.1).collect();
    let tree = Bvh::new(&boxes);
    let r = DVec3::splat(reach);
    let mut out = Vec::new();
    for (i, (a, bx)) in known.iter().enumerate() {
        for j in tree.overlapping(bx.0 - r, bx.1 + r) {
            if j > i && box_gap(bx, &boxes[j]) <= reach {
                out.push((*a, known[j].0));
            }
        }
    }
    out
}
