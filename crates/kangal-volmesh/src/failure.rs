// SPDX-License-Identifier: AGPL-3.0-or-later
//! What went wrong and where: a mesh that fails names the faces and edges
//! of the part and a point, so that the window can show them.
//!
//! Design: `docs/design/mesher-robustness.md`.

use crate::delaunay::NONE;
use crate::mesher::{Mesher, On};
use crate::skin::ekey;
use crate::MeshError;
use glam::DVec3;
use kangal_geom::brep::{EdgeId, FaceId};
use std::fmt;

/// The part of the meshing that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailedIn {
    /// Triangles on the faces.
    Surface,
    /// Bringing the faces and edges into the tetrahedra.
    Recovery,
    /// The shape of the elements.
    Quality,
    /// Thin layers along faces.
    Layers,
    /// The mesh for any case, after all others.
    AnyCase,
}

/// A failure at a place of the part.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub stage: FailedIn,
    pub reason: String,
    /// Faces and edges at the place, each once.
    pub faces: Vec<FaceId>,
    pub edges: Vec<EdgeId>,
    /// Their names (`MeshOptions::face_names`, `edge_names`), faces first.
    pub names: Vec<String>,
    pub point: [f64; 3],
    /// The element size there.
    pub size: f64,
    /// What was tried after it, for the end of the message; may be empty.
    pub tried: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let stage = match self.stage {
            FailedIn::Surface => "surface mesh",
            FailedIn::Recovery => "boundary recovery",
            FailedIn::Quality => "element shape",
            FailedIn::Layers => "thin layers",
            FailedIn::AnyCase => "mesh in any case",
        };
        write!(f, "{stage}: {}", self.reason)?;
        if !self.names.is_empty() {
            write!(f, " on {}", self.names.join(", "))?;
        }
        let [x, y, z] = self.point;
        write!(f, " near ({x:.3}, {y:.3}, {z:.3}){}", self.tried)
    }
}

impl Mesher<'_> {
    pub(crate) fn failure(
        &self,
        stage: FailedIn,
        reason: impl Into<String>,
        mut faces: Vec<FaceId>,
        mut edges: Vec<EdgeId>,
        point: DVec3,
    ) -> MeshError {
        for list in [&mut faces, &mut edges] {
            list.sort_unstable();
            list.dedup();
        }
        let names = faces
            .iter()
            .map(|&f| self.opts.face_name(f))
            .chain(edges.iter().map(|&e| self.opts.edge_name(e)))
            .collect();
        MeshError::At(Box::new(Failure {
            stage,
            reason: reason.into(),
            faces,
            edges,
            names,
            point: point.to_array(),
            size: self.size.at(point),
            tried: String::new(),
        }))
    }

    /// A failure at a skin triangle.
    pub(crate) fn fail_sub(&self, s: u32, reason: impl Into<String>) -> MeshError {
        let sub = self.subs[s as usize];
        let p = sub.v.map(|v| self.pt(v));
        let c = (p[0] + p[1] + p[2]) / 3.0;
        let faces = vec![sub.face as usize];
        self.failure(FailedIn::Recovery, reason, faces, vec![], c)
    }

    /// A failure at a segment.
    pub(crate) fn fail_seg(&self, s: u32, reason: impl Into<String>) -> MeshError {
        let seg = self.segs[s as usize];
        let c = (self.pt(seg.v[0]) + self.pt(seg.v[1])) * 0.5;
        let edges = vec![seg.edge as usize];
        self.failure(FailedIn::Recovery, reason, vec![], edges, c)
    }

    /// The faces and edges some vertices lie on; a corner of the part counts
    /// as its edges.
    fn lying_on(&self, vertices: &[u32]) -> (Vec<FaceId>, Vec<EdgeId>) {
        let (mut faces, mut edges) = (Vec::new(), Vec::new());
        for &v in vertices {
            match self.on[v as usize] {
                On::Face(f) => faces.push(f as usize),
                On::Edge(e) => edges.push(e as usize),
                On::Vertex(c) => {
                    let c = c as usize;
                    let ends = self.solid.edges.iter().enumerate();
                    edges.extend(
                        ends.filter(|(_, e)| e.start == c || e.end == c)
                            .map(|(i, _)| i),
                    );
                }
                On::Interior | On::Super => {}
            }
        }
        (faces, edges)
    }

    /// A failure in the middle of some vertices.
    pub(crate) fn fail_between(
        &self,
        stage: FailedIn,
        vertices: &[u32],
        reason: impl Into<String>,
    ) -> MeshError {
        let (faces, edges) = self.lying_on(vertices);
        let sum: DVec3 = vertices.iter().map(|&v| self.pt(v)).sum();
        let c = sum / vertices.len().max(1) as f64;
        self.failure(stage, reason, faces, edges, c)
    }

    /// The place of a failure of the skin, found from what is there of it:
    /// faces are done in order, so the first without a triangle is the one
    /// that failed; else the first open edge; else the first segment no
    /// face has.
    pub(crate) fn fail_skin(&self, reason: String) -> MeshError {
        let mut done = vec![false; self.solid.faces.len()];
        for s in &self.subs {
            done[s.face as usize] |= s.alive;
        }
        let stage = FailedIn::Surface;
        if let Some(f) = done.iter().position(|d| !d) {
            let edges = self.solid.faces[f].loops.iter().flatten();
            let ends = edges.map(|c| self.solid.vertices[self.solid.edges[c.edge].start]);
            let (n, sum) = ends.fold((0.0, DVec3::ZERO), |(n, s), p| (n + 1.0, s + p));
            return self.failure(stage, reason, vec![f], vec![], sum / f64::max(n, 1.0));
        }
        let open = self.edges.iter().filter(|(_, s)| s[1] == NONE);
        if let Some((&(a, b), s)) = open.min_by_key(|(k, _)| **k) {
            let faces = vec![self.subs[s[0] as usize].face as usize];
            let c = (self.pt(a) + self.pt(b)) * 0.5;
            return self.failure(stage, reason, faces, vec![], c);
        }
        let lost = self
            .segs
            .iter()
            .find(|s| s.alive && !self.edges.contains_key(&ekey(s.v[0], s.v[1])));
        match lost {
            Some(s) => {
                let c = (self.pt(s.v[0]) + self.pt(s.v[1])) * 0.5;
                self.failure(stage, reason, vec![], vec![s.edge as usize], c)
            }
            None => MeshError::Surface(reason),
        }
    }
}
