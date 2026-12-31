// SPDX-License-Identifier: AGPL-3.0-or-later
//! A checked mesh with a search tree: positions in elements, the element at a
//! point, the outer faces.

use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

use glam::{DMat3, DVec3};
use kangal_field::solid::Solid;
use kangal_field::Mesh;
use serde::{Deserialize, Serialize};

use crate::element::{centre, depth, face_natural, is_square, kind, shape, shape_gradients};
use crate::error::PostError;
use crate::faces::nearest_on_face;
use crate::spots::Spots;
use crate::tree::{Bounds, Tree};

/// How far a corner weight may fall below zero for a point still inside.
const INSIDE: f64 = 1e-9;

/// A place in the solid: an element and natural coordinates in it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// Element number, counted over all blocks in order.
    pub element: u32,
    /// Of a tetrahedron the weights of its corners 1, 2 and 3; of the other
    /// shapes the local coordinates of `kangal_field::solid`.
    pub natural: DVec3,
    /// The point itself.
    pub point: DVec3,
    /// How far the asked point was from it; zero inside the solid.
    pub distance: f64,
}

/// A mesh of elements of any shape, checked once. Keep it as long as
/// the result is shown: its search trees are built on first use.
#[derive(Debug)]
pub struct Model {
    mesh: Arc<Mesh>,
    /// Per block, the number of its first element.
    block_start: Vec<u32>,
    /// Per element, its first entry in a field with values per element node.
    node_start: Vec<u32>,
    size: f64,
    elements: OnceLock<Tree>,
    outer: OnceLock<Vec<(u32, u8)>>,
    skin: OnceLock<Tree>,
    spots: OnceLock<Spots>,
}

impl Model {
    /// Checks the mesh: whole elements, valid node numbers, finite nodes.
    pub fn new(mesh: Arc<Mesh>) -> Result<Model, PostError> {
        let mut block_start = vec![0];
        let mut node_start = vec![0u32];
        for block in &mesh.blocks {
            let nodes = block.ty.node_count();
            if block.conn.len() % nodes != 0 {
                return Err(PostError::Mesh("the last element is not complete".into()));
            }
            if let Some(bad) = block.conn.iter().find(|&&n| n as usize >= mesh.nodes.len()) {
                return Err(PostError::Mesh(format!("node {bad} does not exist")));
            }
            // Elements and their nodes are counted in 32 bits.
            let first = node_start[node_start.len() - 1];
            let more = u32::try_from(block.conn.len()).ok();
            if more.and_then(|m| first.checked_add(m)).is_none() {
                return Err(PostError::Mesh("it has too many elements".into()));
            }
            block_start.push(block_start[block_start.len() - 1] + block.len() as u32);
            for _ in 0..block.len() {
                node_start.push(node_start[node_start.len() - 1] + nodes as u32);
            }
        }
        if node_start.len() == 1 {
            return Err(PostError::Mesh("it has no elements".into()));
        }
        if mesh.nodes.iter().flatten().any(|x| !x.is_finite()) {
            return Err(PostError::Mesh("a node has no finite place".into()));
        }
        let size = Bounds::of(mesh.nodes.iter().map(|&p| p.into())).size();
        Ok(Model {
            mesh,
            block_start,
            node_start,
            size,
            elements: OnceLock::new(),
            outer: OnceLock::new(),
            skin: OnceLock::new(),
            spots: OnceLock::new(),
        })
    }

    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    pub fn node_count(&self) -> usize {
        self.mesh.nodes.len()
    }

    /// Elements of all blocks.
    pub fn element_count(&self) -> usize {
        self.node_start.len() - 1
    }

    /// Refuses a place, cut or sheet of another mesh: its elements must be
    /// here.
    pub(crate) fn check_elements(
        &self,
        mut elements: impl Iterator<Item = u32>,
    ) -> Result<(), PostError> {
        if elements.all(|e| (e as usize) < self.element_count()) {
            Ok(())
        } else {
            Err(PostError::Input("The place belongs to another mesh"))
        }
    }

    /// Length of the diagonal of the box around the mesh.
    pub fn size(&self) -> f64 {
        self.size
    }

    pub fn node(&self, node: u32) -> DVec3 {
        self.mesh.nodes[node as usize].into()
    }

    /// Nodes of an element.
    pub fn element(&self, element: u32) -> &[u32] {
        let block = self.block_start.partition_point(|&s| s <= element) - 1;
        self.mesh.blocks[block].element((element - self.block_start[block]) as usize)
    }

    /// The corners of the pieces the elements are cut into.
    pub(crate) fn spots(&self) -> &Spots {
        self.spots.get_or_init(|| Spots::of(self))
    }

    /// The nodes of an element, then its other spots.
    pub(crate) fn spots_of(&self, element: u32) -> Cow<'_, [u32]> {
        self.spots().of_element(element, self.element(element))
    }

    /// First entry of an element in a field with values per element node; for
    /// the number of elements, the count of all entries.
    pub(crate) fn node_start(&self, element: usize) -> usize {
        self.node_start[element] as usize
    }

    /// The point at natural coordinates of an element.
    pub fn position(&self, element: u32, natural: DVec3) -> DVec3 {
        let nodes = self.element(element);
        let n = shape(nodes.len(), natural);
        nodes.iter().zip(n).map(|(&i, n)| n * self.node(i)).sum()
    }

    /// How much each node of the element of `place` counts there, in their
    /// order.
    pub fn weights(&self, place: &Place) -> Vec<f64> {
        let count = self.element(place.element).len();
        shape(count, place.natural)[..count].to_vec()
    }

    /// The centre of an element.
    pub fn centre(&self, element: u32) -> DVec3 {
        self.position(element, centre(self.element(element).len()))
    }

    /// Derivatives of the position by the natural coordinates, as columns.
    pub(crate) fn jacobian(&self, element: u32, natural: DVec3) -> DMat3 {
        let nodes = self.element(element);
        let mut j = DMat3::ZERO;
        for (&i, g) in nodes.iter().zip(shape_gradients(nodes.len(), natural)) {
            let p = self.node(i);
            j.x_axis += g.x * p;
            j.y_axis += g.y * p;
            j.z_axis += g.z * p;
        }
        j
    }

    /// Natural coordinates of `p` in an element, inside or outside it, from a
    /// first guess. None when the iteration does not settle.
    pub(crate) fn natural_at(&self, element: u32, p: DVec3, guess: DVec3) -> Option<DVec3> {
        let close = 1e-13 * self.size;
        let mut natural = guess;
        let mut last = f64::INFINITY;
        for _ in 0..30 {
            let gap = p - self.position(element, natural);
            let error = gap.length();
            // Settled, or as close as rounding allows.
            if error <= close || (error >= last && error <= 1e3 * close) {
                return Some(natural);
            }
            last = error;
            let jacobian = self.jacobian(element, natural);
            if jacobian.determinant() == 0.0 {
                return None;
            }
            natural += jacobian.inverse() * gap;
            if !natural.is_finite() || natural.abs().max_element() > 1e3 {
                return None;
            }
        }
        None
    }

    /// Natural coordinates of `p` when it lies in the element.
    fn natural_inside(&self, element: u32, p: DVec3) -> Option<DVec3> {
        let nodes = self.element(element);
        let ty = kind(nodes.len());
        if !ty.is_tet() {
            let at = Solid::of(&self.mesh, ty, nodes).find(p.to_array())?;
            return Some(DVec3::from(at)).filter(|n| depth(nodes.len(), *n) >= -INSIDE);
        }
        let guesses = [
            centre(nodes.len()),
            DVec3::splat(0.1),
            DVec3::new(0.7, 0.1, 0.1),
            DVec3::new(0.1, 0.7, 0.1),
            DVec3::new(0.1, 0.1, 0.7),
        ];
        // A linear element has one answer; a curved one may need a nearer start.
        let count = if nodes.len() == 4 { 1 } else { guesses.len() };
        guesses[..count]
            .iter()
            .filter_map(|&guess| self.natural_at(element, p, guess))
            .find(|&n| depth(nodes.len(), n) >= -INSIDE)
    }

    /// The element at `p`. A point outside the solid is taken to the nearest
    /// point of the skin when that is within `reach`: a picked point of a
    /// curved face lies a little off the mesh. Between elements the lowest
    /// number wins.
    pub fn locate(&self, p: DVec3, reach: f64) -> Option<Place> {
        if !p.is_finite() {
            return None;
        }
        let tree = self.elements.get_or_init(|| {
            let all = 0..self.element_count() as u32;
            Tree::new(all.map(|e| self.bounds(e, None)).collect())
        });
        for element in tree.around(p, 1e-12 * self.size) {
            if let Some(natural) = self.natural_inside(element, p) {
                return Some(Place {
                    element,
                    natural,
                    point: p,
                    distance: 0.0,
                });
            }
        }
        if reach.is_nan() || reach <= 0.0 {
            return None;
        }
        let outer = self.outer_faces();
        let skin = self.skin.get_or_init(|| {
            Tree::new(
                outer
                    .iter()
                    .map(|&(e, f)| self.bounds(e, Some(f as usize)))
                    .collect(),
            )
        });
        let (item, distance, (natural, point)) = skin.nearest(p, reach, |i| {
            let (element, face) = outer[i as usize];
            let (natural, point) = nearest_on_face(self, element, face as usize, p);
            (point.distance(p), (natural, point))
        })?;
        Some(Place {
            element: outer[item as usize].0,
            natural,
            point,
            distance,
        })
    }

    /// A box around an element, or one of its faces. The middle nodes are moved
    /// to the control points of the curved edges, and a bent face with four
    /// sides has one more in its middle: the hull of these holds the curved
    /// shape.
    fn bounds(&self, element: u32, face: Option<usize>) -> Bounds {
        let nodes = self.element(element);
        let ty = kind(nodes.len());
        let at = |i: usize| self.node(nodes[i]);
        let control = |a: usize, b: usize| {
            let middle = ty.middle(a, b);
            middle.map(|m| 2.0 * at(m) - 0.5 * (at(a) + at(b)))
        };
        let mut points: Vec<DVec3> = Vec::with_capacity(32);
        let faces = match face {
            Some(face) => &ty.faces()[face..=face],
            None => ty.faces(),
        };
        for own in faces {
            let ring = (0..own.len()).filter_map(|k| control(own[k], own[(k + 1) % own.len()]));
            let edges: Vec<DVec3> = ring.collect();
            let corners = own.iter().map(|c| at(*c));
            if edges.len() == 4 {
                // The face is the biquadratic one whose middle is that of the
                // shape functions: a quarter off the corners for the middles.
                let corner: DVec3 = corners.clone().sum();
                let edge: DVec3 = edges.iter().sum();
                points.push(0.5 * edge - 0.25 * corner);
            }
            points.extend(corners);
            points.extend(edges);
        }
        Bounds::of(points.into_iter())
    }

    /// Faces that belong to one element only, in rising order.
    pub fn outer_faces(&self) -> &[(u32, u8)] {
        self.outer
            .get_or_init(|| self.outer_faces_of(0..self.element_count() as u32))
    }

    /// Faces that belong to exactly one of the given elements.
    pub(crate) fn outer_faces_of(&self, elements: impl Iterator<Item = u32>) -> Vec<(u32, u8)> {
        let mut faces: Vec<([u32; 4], (u32, u8))> = Vec::new();
        for e in elements {
            let nodes = self.element(e);
            for (f, corners) in kind(nodes.len()).faces().iter().enumerate() {
                // The last place of a triangle is empty.
                let mut key = [u32::MAX; 4];
                (key.iter_mut().zip(*corners)).for_each(|(k, c)| *k = nodes[*c]);
                key.sort_unstable();
                faces.push((key, (e, f as u8)));
            }
        }
        faces.sort_unstable();
        let mut single: Vec<(u32, u8)> = faces
            .chunk_by(|a, b| a.0 == b.0)
            .filter(|same| same.len() == 1)
            .map(|same| same[0].1)
            .collect();
        single.sort_unstable();
        single
    }

    /// Refuses faces that are not on the mesh, and an empty list; each face
    /// counts once.
    pub(crate) fn check_faces(&self, faces: &[(u32, u8)]) -> Result<Vec<(u32, u8)>, PostError> {
        if faces.is_empty() {
            return Err(PostError::Input("No faces are given"));
        }
        let mut faces = faces.to_vec();
        faces.sort_unstable();
        faces.dedup();
        for &(e, f) in &faces {
            let there = (e as usize) < self.element_count()
                && (f as usize) < kind(self.element(e).len()).faces().len();
            if !there {
                return Err(PostError::Mesh(format!(
                    "element face {e}/{f} does not exist"
                )));
            }
        }
        Ok(faces)
    }

    /// Has the face four sides?
    pub(crate) fn is_square(&self, (element, face): (u32, u8)) -> bool {
        is_square(self.element(element).len(), face as usize)
    }

    /// The point `(u, v)` of an element face: natural coordinates, position
    /// and the outward area vector per unit of `u` and `v`.
    pub(crate) fn face_point(
        &self,
        (element, face): (u32, u8),
        u: f64,
        v: f64,
    ) -> (DVec3, DVec3, DVec3) {
        let nodes = self.element(element).len();
        let at = |u: f64, v: f64| face_natural(nodes, face as usize, u, v);
        let natural = at(u, v);
        let origin = at(0.0, 0.0);
        let jacobian = self.jacobian(element, natural);
        let along_u = jacobian * (at(1.0, 0.0) - origin);
        let along_v = jacobian * (at(0.0, 1.0) - origin);
        (
            natural,
            self.position(element, natural),
            along_u.cross(along_v),
        )
    }
}
