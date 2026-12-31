// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places where the part itself has an acute angle: two faces meeting in a
//! wedge, two edges meeting in a point. Vertices on the two sides come close
//! to each other near the tip whatever the mesher does, so splitting tets
//! there because of their shape only makes smaller ones of the same shape,
//! down to the smallest size (Shewchuk 1998 gives 90° as the bound of the
//! proof; in practice it runs away below about 50°).
//!
//! Design: `docs/design/mesher-robustness.md`.

use crate::mesher::On;
use glam::DVec3;
use kangal_geom::brep::{Edge, Solid};
use std::collections::BTreeSet;

/// An angle below this is acute, in degrees.
const ACUTE: f64 = 50.0;

pub(crate) struct Sharp {
    /// Pairs of faces with an acute wedge of material, and of edges with an
    /// acute angle, each as (smaller, larger).
    faces: BTreeSet<(u32, u32)>,
    edges: BTreeSet<(u32, u32)>,
    edge_faces: Vec<Vec<u32>>,
    vertex_faces: Vec<Vec<u32>>,
    vertex_edges: Vec<Vec<u32>>,
}

fn pair(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// Unit tangent of `e` at `t`, in the direction of its parameter.
fn tangent(e: &Edge, t: f64) -> Option<DVec3> {
    e.curve.d1(t).try_normalize()
}

impl Sharp {
    pub(crate) fn new(solid: &Solid) -> Sharp {
        let mut s = Sharp {
            faces: BTreeSet::new(),
            edges: BTreeSet::new(),
            edge_faces: vec![Vec::new(); solid.edges.len()],
            vertex_faces: vec![Vec::new(); solid.vertices.len()],
            vertex_edges: vec![Vec::new(); solid.vertices.len()],
        };
        // The uses of every edge: face and direction.
        let mut uses: Vec<Vec<(u32, bool)>> = vec![Vec::new(); solid.edges.len()];
        for (f, face) in solid.faces.iter().enumerate() {
            for c in face.loops.iter().flatten() {
                uses[c.edge].push((f as u32, c.reversed));
            }
        }
        for (e, edge) in solid.edges.iter().enumerate() {
            let mut faces: Vec<u32> = uses[e].iter().map(|u| u.0).collect();
            faces.sort_unstable();
            faces.dedup();
            for v in [edge.start, edge.end] {
                s.vertex_faces[v].extend(&faces);
                s.vertex_edges[v].push(e as u32);
            }
            s.edge_faces[e] = faces;
            if let [a, b] = uses[e][..] {
                let acute = [0.1, 0.3, 0.5, 0.7, 0.9]
                    .iter()
                    .any(|f| wedge(solid, edge, a, b, edge.t0 + f * (edge.t1 - edge.t0)));
                if a.0 != b.0 && acute {
                    s.faces.insert(pair(a.0, b.0));
                }
            }
        }
        for list in s.vertex_faces.iter_mut().chain(&mut s.vertex_edges) {
            list.sort_unstable();
            list.dedup();
        }
        for (v, list) in s.vertex_edges.iter().enumerate() {
            // Directions away from the corner; a closed edge has two.
            let mut out = Vec::new();
            for &e in list {
                let edge = &solid.edges[e as usize];
                if edge.start == v {
                    out.extend(tangent(edge, edge.t0).map(|d| (e, d)));
                }
                if edge.end == v {
                    out.extend(tangent(edge, edge.t1).map(|d| (e, -d)));
                }
            }
            for (i, (e, d)) in out.iter().enumerate() {
                for (o, u) in &out[..i] {
                    if e != o && d.dot(*u) > ACUTE.to_radians().cos() {
                        s.edges.insert(pair(*e, *o));
                    }
                }
            }
        }
        s
    }

    /// Whether vertices at `a` and `b` lie on the two sides of an acute
    /// angle of the part (and not together on one side).
    pub(crate) fn across(&self, a: On, b: On) -> bool {
        if self.faces.is_empty() && self.edges.is_empty() {
            return false;
        }
        if let (On::Edge(e), On::Edge(o)) = (a, b) {
            if e == o {
                return false;
            }
            if self.edges.contains(&pair(e, o)) {
                return true;
            }
        }
        let (fa, fb) = (self.faces_of(a), self.faces_of(b));
        !fa.iter().any(|f| fb.contains(f))
            && fa
                .iter()
                .any(|&f| fb.iter().any(|&g| self.faces.contains(&pair(f, g))))
    }

    fn faces_of(&self, on: On) -> Vec<u32> {
        match on {
            On::Face(f) => vec![f],
            On::Edge(e) => self.edge_faces[e as usize].clone(),
            On::Vertex(v) => self.vertex_faces[v as usize].clone(),
            On::Interior | On::Super => Vec::new(),
        }
    }
}

/// Whether the material between the faces of uses `a` and `b` of `edge` is an
/// acute wedge at parameter `t`.
fn wedge(solid: &Solid, edge: &Edge, a: (u32, bool), b: (u32, bool), t: f64) -> bool {
    let p = edge.eval(t);
    let Some(d) = tangent(edge, t) else {
        return false;
    };
    let side = |(f, reversed): (u32, bool)| {
        let face = &solid.faces[f as usize];
        let n = face.normal(face.surface.project(p));
        // The face lies left of its coedge, seen from outside.
        (n, n.cross(if reversed { -d } else { d }))
    };
    let ((n, into_a), (_, into_b)) = (side(a), side(b));
    let convex = n.dot(into_b) < 0.0;
    convex && into_a.dot(into_b) > ACUTE.to_radians().cos()
}

#[cfg(test)]
#[path = "sharp_tests.rs"]
mod tests;
