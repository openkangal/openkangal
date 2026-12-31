// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a mesh lies from a body or from another mesh
//! (docs/design/mesh-fit.md, *Deviation*).

use super::MeshInput;
use crate::build::ShapeData;
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::tess::tessellate_with;
use kangal_mesh::best_fit::Place;
use kangal_voxel::threads;
use kangal_voxel::triangle_tree::{Tree, Triangle};

/// Segments of a full turn in the triangles that find the nearest face.
const SEGMENTS: usize = 192;

/// What a mesh is compared with.
pub struct Reference {
    /// One tree for each face, or one for a mesh.
    whole: Tree,
    /// The faces by themselves, to measure to the exact surface.
    solid: Option<(Solid, Vec<Tree>)>,
    /// Closed: there is an inside.
    closed: bool,
}

impl Reference {
    pub fn body(shape: &ShapeData) -> Option<Reference> {
        Reference::solid(&shape.solid)
    }

    pub fn solid(solid: &Solid) -> Option<Reference> {
        let kind = solid.kind()?;
        if !matches!(kind, BodyKind::Solid | BodyKind::Sheet) {
            return None;
        }
        let mesh = tessellate_with(solid, SEGMENTS);
        let mut faces: Vec<Vec<Triangle>> = vec![Vec::new(); solid.faces.len()];
        for t in &mesh.tris {
            faces[t.face as usize].push(t.p);
        }
        Some(Reference {
            whole: Tree::new(faces.iter().flatten().copied().collect()),
            solid: Some((solid.clone(), faces.into_iter().map(Tree::new).collect())),
            closed: kind == BodyKind::Solid,
        })
    }

    /// Has it an inside?
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn mesh(mesh: &MeshInput) -> Reference {
        let (points, triangles) = mesh.parts();
        let own = triangles.iter().map(|t| t.map(|i| points[i as usize]));
        Reference {
            whole: Tree::new(own.collect()),
            solid: None,
            closed: crate::import::mesh::MeshData {
                triangles: triangles.to_vec(),
                vertices: points,
            }
            .is_closed(),
        }
    }

    /// The distance of `p`, negative inside or behind.
    pub fn at(&self, p: DVec3) -> Option<f64> {
        let near = self.whole.nearest(p, f64::MAX.sqrt())?;
        let mut d = near.distance;
        if let Some((solid, faces)) = &self.solid {
            // The faces whose triangles are about as near; the triangles lie
            // off a curved face by their sag, a small part of its size.
            let slack = 1e-3 + 0.01 * d;
            let mut exact = f64::INFINITY;
            for (face, tree) in solid.faces.iter().zip(faces) {
                let Some(on) = tree.nearest(p, d + slack) else {
                    continue;
                };
                let q = face.surface.eval(face.surface.project(p));
                // Beside the face the nearest place is on its border, which
                // the triangles have well enough.
                let beside = q.distance(on.at) > 0.05 * (1.0 + d) + slack;
                exact = exact.min(if beside { on.distance } else { q.distance(p) });
            }
            if exact.is_finite() {
                d = exact;
            }
        }
        let inside = if self.closed && near.distance > 1e-2 {
            self.whole.winding(p) > 0.5
        } else {
            (p - near.at).dot(near.normal) < 0.0
        };
        Some(if inside { -d } else { d })
    }

    /// The place nearest to `p` with its outward direction; none beside an open
    /// border, and none when it lies on another face than `only` (empty: all).
    pub(crate) fn place(&self, p: DVec3, only: &[usize]) -> Option<Place> {
        let near = self.whole.nearest(p, f64::MAX.sqrt())?;
        let mut best = Place {
            at: near.at,
            normal: near.normal,
        };
        if let Some((solid, faces)) = &self.solid {
            let slack = 1e-3 + 0.01 * near.distance;
            let mut least = f64::INFINITY;
            let mut on_face = usize::MAX;
            for (k, (face, tree)) in solid.faces.iter().zip(faces).enumerate() {
                let Some(on) = tree.nearest(p, near.distance + slack) else {
                    continue;
                };
                let uv = face.surface.project(p);
                let q = face.surface.eval(uv);
                let beside = q.distance(on.at) > 0.05 * (1.0 + near.distance) + slack;
                let found = if beside {
                    Place {
                        at: on.at,
                        normal: on.normal,
                    }
                } else {
                    let n = face.surface.normal(uv);
                    let turned = if n.dot(on.normal) < 0.0 { -1.0 } else { 1.0 };
                    Place {
                        at: q,
                        normal: turned * n,
                    }
                };
                let d = found.at.distance(p);
                if d < least {
                    (least, best, on_face) = (d, found, k);
                }
            }
            if !only.is_empty() && !only.contains(&on_face) {
                return None;
            }
        }
        let away = p - best.at;
        let is_beside = away.dot(best.normal).abs() < 0.7 * away.length();
        let is_border = !self.closed && away.length() > 1e-6 && is_beside;
        (!is_border && best.normal != DVec3::ZERO).then_some(best)
    }

    /// The triangles the nearest places are looked for on, those of the faces
    /// `only` (empty: all).
    pub(crate) fn triangles(&self, only: &[usize]) -> Vec<Triangle> {
        match &self.solid {
            Some((_, faces)) if !only.is_empty() => {
                let own = only.iter().filter_map(|k| faces.get(*k));
                own.flat_map(|t| t.triangles().iter().copied()).collect()
            }
            _ => self.whole.triangles().to_vec(),
        }
    }
}

/// The distances of the points of a mesh.
#[derive(Clone, Debug, Default)]
pub struct Deviation {
    pub points: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// Of each point.
    pub distances: Vec<f64>,
    /// The area around each point.
    areas: Vec<f64>,
}

/// The numbers over the points that count.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Numbers {
    /// Of the distances without their sign, by area.
    pub mean: f64,
    /// With its sign: positive where the mesh stands out.
    pub largest: f64,
    pub at: DVec3,
    /// The part of the area within the tolerance.
    pub within: f64,
    /// The part of the area that is left out.
    pub left_out: f64,
}

pub fn measure(mesh: &MeshInput, from: &Reference) -> Option<Deviation> {
    let (points, triangles) = mesh.parts();
    let mut areas = vec![0.0; points.len()];
    for t in triangles {
        let [a, b, c] = t.map(|i| points[i as usize]);
        let area = (b - a).cross(c - a).length() / 6.0;
        for i in t {
            areas[*i as usize] += area;
        }
    }
    const SHARE: usize = 1024;
    let share = |k: usize| {
        let end = (points.len()).min((k + 1) * SHARE);
        (k * SHARE..end)
            .map(|i| {
                if areas[i] > 0.0 {
                    from.at(points[i])
                } else {
                    Some(0.0)
                }
            })
            .collect::<Option<Vec<f64>>>()
    };
    let distances = threads::map(points.len().div_ceil(SHARE), share)
        .into_iter()
        .collect::<Option<Vec<_>>>()?
        .concat();
    Some(Deviation {
        triangles: triangles.to_vec(),
        points,
        distances,
        areas,
    })
}

impl Deviation {
    /// The numbers with `tolerance`; what is farther than `most` is left out
    /// (0: nothing is).
    pub fn numbers(&self, tolerance: f64, most: f64) -> Numbers {
        let mut n = Numbers::default();
        let (mut area, mut within, mut out) = (0.0, 0.0, 0.0);
        for ((p, d), a) in self.points.iter().zip(&self.distances).zip(&self.areas) {
            if *a <= 0.0 {
                continue;
            }
            if most > 0.0 && d.abs() > most {
                out += a;
                continue;
            }
            area += a;
            n.mean += a * d.abs();
            if d.abs() <= tolerance {
                within += a;
            }
            if d.abs() > n.largest.abs() {
                (n.largest, n.at) = (*d, *p);
            }
        }
        if area > 0.0 {
            n.mean /= area;
            n.within = within / area;
        }
        if area + out > 0.0 {
            n.left_out = out / (area + out);
        }
        n
    }
}
