// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of edges, faces and unknowns of a mesh, and which of them the
//! gradient of a potential has.

use super::{EdgeOrder, MOST, MOST_ON_FACE};
use crate::{TET_EDGES, TET_FACES};
use std::collections::HashMap;

/// The unknowns of a mesh of tetrahedra.
#[derive(Clone, Debug)]
pub struct EdgeSpace {
    pub order: EdgeOrder,
    /// The ends of each edge, the lower node first.
    pub edges: Vec<[u32; 2]>,
    /// The nodes of each face, rising; empty of first order.
    pub faces: Vec<[u32; 3]>,
    /// The edges of each element, in the order of [`TET_EDGES`].
    pub edges_of: Vec<[u32; 6]>,
    /// The faces of each element, in the order of [`TET_FACES`]; empty of
    /// first order.
    pub faces_of: Vec<[u32; 4]>,
    edge_number: HashMap<[u32; 2], u32>,
    face_number: HashMap<[u32; 3], u32>,
}

/// An unknown of a potential whose gradient is a field of the space: its
/// value at a node, or the part `λa λb` of an edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Potential {
    Node(u32),
    Edge(u32),
}

fn rising(mut f: [u32; 3]) -> [u32; 3] {
    f.sort_unstable();
    f
}

impl EdgeSpace {
    pub fn new(tets: &[[u32; 4]], order: EdgeOrder) -> EdgeSpace {
        let mut out = EdgeSpace {
            order,
            edges: Vec::new(),
            faces: Vec::new(),
            edges_of: Vec::with_capacity(tets.len()),
            faces_of: Vec::new(),
            edge_number: HashMap::new(),
            face_number: HashMap::new(),
        };
        for t in tets {
            let own = TET_EDGES.map(|(a, b)| {
                let ends = [t[a].min(t[b]), t[a].max(t[b])];
                *out.edge_number.entry(ends).or_insert_with(|| {
                    out.edges.push(ends);
                    out.edges.len() as u32 - 1
                })
            });
            out.edges_of.push(own);
            if order.has_faces() {
                let own = TET_FACES.map(|f| {
                    let nodes = rising(f.map(|k| t[k]));
                    *out.face_number.entry(nodes).or_insert_with(|| {
                        out.faces.push(nodes);
                        out.faces.len() as u32 - 1
                    })
                });
                out.faces_of.push(own);
            }
        }
        out
    }

    /// How many unknowns there are.
    pub fn size(&self) -> usize {
        self.first_gradient()
            + if self.order.has_gradients() {
                self.edges.len()
            } else {
                0
            }
    }

    /// The first of the gradients.
    fn first_gradient(&self) -> usize {
        self.edges.len() + 2 * self.faces.len()
    }

    /// The edge between two nodes.
    pub fn edge(&self, a: u32, b: u32) -> Option<u32> {
        self.edge_number.get(&[a.min(b), a.max(b)]).copied()
    }

    /// The face with these nodes, in any order; `None` also of first order.
    pub fn face(&self, nodes: [u32; 3]) -> Option<u32> {
        self.face_number.get(&rising(nodes)).copied()
    }

    /// The unknowns of element `t`, in the order of its functions.
    pub fn of_tet(&self, t: usize) -> [usize; MOST] {
        let mut out = [0; MOST];
        let first = self.first_gradient();
        for (k, e) in self.edges_of[t].iter().enumerate() {
            out[k] = *e as usize;
            out[14 + k] = first + *e as usize;
        }
        if let Some(faces) = self.faces_of.get(t) {
            for (k, f) in faces.iter().enumerate() {
                let own = self.edges.len() + 2 * *f as usize;
                (out[6 + 2 * k], out[7 + 2 * k]) = (own, own + 1);
            }
        }
        out
    }

    /// The unknowns of a triangle of the mesh, in the order of the functions
    /// of [`super::triangle_functions`]: the first
    /// [`EdgeOrder::on_face`] count. `None` when it is no face of the mesh.
    pub fn of_face(&self, f: [u32; 3]) -> Option<[usize; MOST_ON_FACE]> {
        let mut out = [0; MOST_ON_FACE];
        let first = self.first_gradient();
        for k in 0..3 {
            let e = self.edge(f[k], f[(k + 1) % 3])? as usize;
            out[k] = e;
            out[5 + k] = first + e;
        }
        if self.order.has_faces() {
            let own = self.edges.len() + 2 * self.face(f)? as usize;
            (out[3], out[4]) = (own, own + 1);
        }
        Some(out)
    }

    /// The unknowns that belong to an edge: its value and its gradient.
    pub fn of_edge(&self, e: u32) -> impl Iterator<Item = usize> {
        let gradient = self.order.has_gradients();
        let second = self.first_gradient() + e as usize;
        std::iter::once(e as usize).chain(gradient.then_some(second))
    }

    /// What unknown `i` is of the gradient of a potential: the unknowns of
    /// the potential with their factors. Those of faces have none.
    pub fn of_gradient(&self, i: usize) -> [Option<(Potential, f64)>; 2] {
        let first = self.first_gradient();
        if let Some([a, b]) = self.edges.get(i) {
            [
                Some((Potential::Node(*a), -1.0)),
                Some((Potential::Node(*b), 1.0)),
            ]
        } else if i >= first {
            [Some((Potential::Edge((i - first) as u32), 1.0)), None]
        } else {
            [None, None]
        }
    }
}
