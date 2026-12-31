// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finding the element that holds a point, or the nearest point of the mesh.
//! See docs/design/field-exchange.md.

use crate::box_tree::BoxTree;
use crate::check::{check_shapes, MeshFault};
use crate::nearest::{on_triangle, CurvedTriangle};
use crate::shape::{control_point, length, shape_values, Aabb, Tet};
use crate::solid::{face_place, functions, holds, QuadFace, Solid, MOST_NODES};
use crate::{sub, ElementType, Mesh};

/// A point may lie this far outside an element in its own coordinates and still
/// count as inside: rounding only.
const INSIDE: f64 = 1e-9;

/// Where a point was found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Element, counted over all blocks.
    pub element: usize,
    /// Where in it: the barycentric coordinates of a tetrahedron; in any other
    /// shape its local coordinates `r, s, t` (see [`crate::solid`]) and a 0.
    pub at: [f64; 4],
    /// Zero inside the mesh, else the distance to the nearest point of the
    /// skin, which is what `element` and `at` then name.
    pub distance: f64,
}

/// Search structure over the elements of a mesh, whatever their shapes.
pub struct ElementSearch<'m> {
    mesh: &'m Mesh,
    /// First element of each block.
    starts: Vec<usize>,
    elements: BoxTree,
    /// Faces owned by one element, `(element, local face)`.
    skin: Vec<(u32, u8)>,
    skin_tree: BoxTree,
    /// Lengths below this are rounding.
    rounding: f64,
}

impl<'m> ElementSearch<'m> {
    pub fn new(mesh: &'m Mesh) -> Result<ElementSearch<'m>, MeshFault> {
        check_shapes(mesh)?;
        let mut starts = Vec::new();
        let mut boxes = Vec::with_capacity(mesh.element_count());
        for b in &mesh.blocks {
            starts.push(boxes.len());
            for e in 0..b.len() {
                let conn = b.element(e);
                boxes.push(if b.ty.is_tet() {
                    Tet::new(mesh, b.ty, conn).bounds()
                } else {
                    Solid::of(mesh, b.ty, conn).bounds()
                });
            }
        }
        let skin = mesh.outer_faces();
        let elements = BoxTree::new(boxes);
        Ok(ElementSearch {
            mesh,
            starts,
            rounding: 1e-9 * elements.bounds().diagonal(),
            elements,
            skin: Vec::new(),
            skin_tree: BoxTree::new(Vec::new()),
        }
        .with_skin(skin))
    }

    /// The same, where only `faces` `(element, local face)` count as skin:
    /// the nearest point is on one of them.
    pub fn on_faces(mesh: &'m Mesh, faces: &[(u32, u8)]) -> Result<ElementSearch<'m>, MeshFault> {
        Ok(ElementSearch::new(mesh)?.with_skin(faces.to_vec()))
    }

    fn with_skin(mut self, skin: Vec<(u32, u8)>) -> ElementSearch<'m> {
        self.skin_tree = BoxTree::new(skin.iter().map(|&f| self.face(f).bounds()).collect());
        self.skin = skin;
        self
    }

    /// Type and node ids of an element counted over all blocks.
    pub fn element(&self, element: usize) -> (ElementType, &'m [u32]) {
        let b = self.starts.partition_point(|&s| s <= element) - 1;
        let block = &self.mesh.blocks[b];
        (block.ty, block.element(element - self.starts[b]))
    }

    /// The coordinates of `p` in an element that holds it.
    fn inside(&self, element: usize, p: [f64; 3]) -> Option<[f64; 4]> {
        let (ty, conn) = self.element(element);
        if ty.is_tet() {
            let bary = Tet::new(self.mesh, ty, conn).invert(p)?;
            return bary.iter().all(|&l| l >= -INSIDE).then_some(bary);
        }
        let [r, s, t] = Solid::of(self.mesh, ty, conn).find(p)?;
        holds(ty, [r, s, t], INSIDE).then_some([r, s, t, 0.0])
    }

    /// Every element that holds `p`, lowest number first: several on a shared
    /// face, edge or node, none outside the mesh.
    pub fn containing(&self, p: [f64; 3]) -> Vec<Place> {
        let mut out = Vec::new();
        self.elements.at_point(p, self.rounding, |e| {
            let element = e as usize;
            if let Some(at) = self.inside(element, p) {
                out.push(Place {
                    element,
                    at,
                    distance: 0.0,
                });
            }
        });
        out.sort_unstable_by_key(|a| a.element);
        out
    }

    /// The point of the skin nearest to `p`.
    pub fn nearest_on_skin(&self, p: [f64; 3]) -> Option<Place> {
        let (i, distance) = self
            .skin_tree
            .nearest(p, |i| self.face(self.skin[i as usize]).nearest(p).1)?;
        let (element, f) = self.skin[i as usize];
        let (l, _) = self.face((element, f)).nearest(p);
        let ty = self.element(element as usize).0;
        let mut at = [0.0; 4];
        if ty.is_tet() {
            for (v, corner) in l.iter().zip(ty.faces()[f as usize]) {
                at[*corner] = *v;
            }
        } else {
            // On a triangle the first coordinate is what the others leave.
            let on = match ty.faces()[f as usize].len() {
                3 => [l[1], l[2]],
                _ => [l[0], l[1]],
            };
            let (local, _) = face_place(ty, f as usize, on);
            at[..3].copy_from_slice(&local);
        }
        Some(Place {
            element: element as usize,
            at,
            distance,
        })
    }

    /// The lowest-numbered element that holds `p`, else the nearest point of
    /// the skin with its distance.
    pub fn locate(&self, p: [f64; 3]) -> Option<Place> {
        self.places(p).into_iter().next()
    }

    /// [`Self::containing`], or the one nearest point of the skin when no
    /// element holds `p`. Empty only for a point that is not a number.
    pub(crate) fn places(&self, p: [f64; 3]) -> Vec<Place> {
        if p.iter().any(|v| !v.is_finite()) {
            return Vec::new();
        }
        let found = self.containing(p);
        if !found.is_empty() {
            return found;
        }
        self.nearest_on_skin(p)
            .map(|mut place| {
                if place.distance <= self.rounding {
                    place.distance = 0.0;
                }
                place
            })
            .into_iter()
            .collect()
    }

    /// Nodes of the element at `place` with their shape functions there.
    pub fn weights(&self, place: &Place) -> impl Iterator<Item = (u32, f64)> + 'm {
        let (ty, conn) = self.element(place.element);
        let mut n = [0.0; MOST_NODES];
        if ty.is_tet() {
            n[..10].copy_from_slice(&shape_values(ty, &place.at));
        } else {
            let [r, s, t, _] = place.at;
            n = functions(ty, [r, s, t]).n;
        }
        conn.iter().copied().zip(n)
    }

    fn face(&self, (element, f): (u32, u8)) -> Face {
        let (ty, conn) = self.element(element as usize);
        if let Some(quad) = Solid::face_of(self.mesh, ty, conn, f as usize) {
            return Face::Quad(quad);
        }
        let at = |i: usize| self.mesh.nodes[conn[i] as usize];
        let own = ty.faces()[f as usize];
        let c = [0, 1, 2].map(|i| at(own[i]));
        let middle = |i: usize| ty.middle(own[i], own[(i + 1) % 3]).map(at);
        match (middle(0), middle(1), middle(2)) {
            (Some(p), Some(q), Some(r)) => Face::Curved(CurvedTriangle { c, m: [p, q, r] }),
            _ => Face::Flat(c),
        }
    }
}

enum Face {
    Flat([[f64; 3]; 3]),
    Curved(CurvedTriangle),
    Quad(QuadFace),
}

impl Face {
    fn bounds(&self) -> Aabb {
        let mut b = Aabb::EMPTY;
        match self {
            Face::Flat(t) => t.iter().for_each(|p| b.add(*p)),
            Face::Curved(t) => {
                for i in 0..3 {
                    b.add(t.c[i]);
                    b.add(control_point(t.c[i], t.c[(i + 1) % 3], t.m[i]));
                }
            }
            Face::Quad(q) => b = q.bounds(),
        }
        b
    }

    /// The nearest point to `p` and its distance: its barycentric coordinates,
    /// or on a four-sided face its two coordinates and a 0.
    fn nearest(&self, p: [f64; 3]) -> ([f64; 3], f64) {
        let (l, q) = match self {
            Face::Flat(t) => {
                let l = on_triangle(p, t);
                let q = std::array::from_fn(|k| (0..3).map(|i| l[i] * t[i][k]).sum());
                (l, q)
            }
            Face::Curved(t) => {
                let l = t.nearest(p);
                (l, t.position(&l))
            }
            Face::Quad(q) => {
                let ([u, v], distance) = q.nearest(p);
                return ([u, v, 0.0], distance);
            }
        };
        (l, length(sub(p, q)))
    }
}
