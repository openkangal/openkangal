// SPDX-License-Identifier: AGPL-3.0-or-later
//! One element of any shape as the studies of heat read it. Tetrahedra keep
//! their own routines, the faster ones; bricks, wedges and pyramids go through
//! [`Solid`]. Design: `docs/design/element-shapes.md`, "In the studies".
//!
//! A place in an element is four numbers that add up to 1: in a tetrahedron
//! its barycentric coordinates, in the other shapes the last three are the
//! local coordinates. Either way a mean of places is the place of the mean.
//! A place on a face is three such numbers: from the first corner towards the
//! next one and towards the last.

use crate::vec3::{norm, sub, V3};
use kangal_field::solid::{
    centre, face_place, functions, node_place, product_rule, stiffness_rule, Solid,
};
use kangal_field::tet::{on_face, Tet};
use kangal_field::{shape_values, Bary, ElementType, Mesh};
use std::sync::OnceLock;

pub(crate) use kangal_field::solid::MOST_NODES;
pub(crate) use kangal_field::tet::TRIANGLE;

/// The most nodes of a face.
pub(crate) const FACE_NODES: usize = 8;
/// A middle node this far (part of the edge) off the middle bends it, and
/// opposite sides this unequal make a face no parallelogram.
const STRAIGHT: f64 = 1e-9;

pub(crate) enum Element {
    Tet(Tet),
    Other(Solid),
}

/// The values at a place; 0 after the last node.
pub(crate) struct ElementPoint {
    pub n: [f64; MOST_NODES],
    pub gradient: [V3; MOST_NODES],
    /// The volume that belongs to a unit of weight.
    pub volume: f64,
}

type Rule = Vec<(Bary, f64)>;

/// The volume of an element in its local coordinates.
fn local_volume(ty: ElementType) -> f64 {
    match ty.linear() {
        ElementType::Hex8 => 8.0,
        ElementType::Pyramid5 => 4.0 / 3.0,
        ElementType::Wedge6 => 1.0,
        _ => 1.0 / 6.0,
    }
}

fn bary([r, s, t]: V3) -> Bary {
    [1.0 - r - s - t, r, s, t]
}

fn local(l: &Bary) -> V3 {
    [l[1], l[2], l[3]]
}

/// The points of an element that is no tetrahedron, with weights that add up
/// to 1: for heat conducted and for a product of two shape functions.
fn rules(ty: ElementType) -> &'static [Rule; 2] {
    static ALL: [OnceLock<[Rule; 2]>; ElementType::ALL.len()] =
        [const { OnceLock::new() }; ElementType::ALL.len()];
    let at = ElementType::ALL.iter().position(|t| *t == ty);
    ALL[at.expect("a type of element")].get_or_init(|| {
        [stiffness_rule(ty), product_rule(ty)].map(|rule| {
            let whole = local_volume(ty);
            rule.into_iter()
                .map(|(p, w)| (bary(p), w / whole))
                .collect()
        })
    })
}

impl Element {
    /// Element `e`, counted over all blocks of `mesh`.
    pub fn of(mesh: &Mesh, e: usize) -> Element {
        let (ty, conn) = (mesh.element_type(e), mesh.element(e));
        if !ty.is_tet() {
            return Element::Other(Solid::of(mesh, ty, conn));
        }
        let mut x = [[0.0; 3]; 10];
        for (x, n) in x.iter_mut().zip(conn) {
            *x = mesh.nodes[*n as usize];
        }
        Element::Tet(Tet { ty, x })
    }

    pub fn ty(&self) -> ElementType {
        match self {
            Element::Tet(t) => t.ty,
            Element::Other(s) => s.ty,
        }
    }

    pub fn count(&self) -> usize {
        self.ty().node_count()
    }

    fn node(&self, a: usize) -> V3 {
        match self {
            Element::Tet(t) => t.x[a],
            Element::Other(s) => s.x[a],
        }
    }

    /// `None` where the element is turned inside out or flat.
    pub fn at(&self, l: &Bary) -> Option<ElementPoint> {
        match self {
            Element::Tet(t) => {
                let p = t.at(l)?;
                let mut out = ElementPoint {
                    n: [0.0; MOST_NODES],
                    gradient: [[0.0; 3]; MOST_NODES],
                    volume: p.volume,
                };
                out.n[..10].copy_from_slice(&p.n);
                out.gradient[..10].copy_from_slice(&p.gradient);
                Some(out)
            }
            Element::Other(s) => {
                let p = s.at(local(l))?;
                Some(ElementPoint {
                    n: p.n,
                    gradient: p.gradient,
                    volume: p.det * local_volume(s.ty),
                })
            }
        }
    }

    /// The shape functions at a place; 0 after the last node.
    pub fn shapes(&self, l: &Bary) -> [f64; MOST_NODES] {
        match self {
            Element::Tet(t) => {
                let mut out = [0.0; MOST_NODES];
                out[..10].copy_from_slice(&shape_values(t.ty, l));
                out
            }
            Element::Other(s) => functions(s.ty, local(l)).n,
        }
    }

    pub fn place(&self, l: &Bary) -> V3 {
        match self {
            Element::Tet(t) => t.place(l),
            Element::Other(s) => s.place(local(l)),
        }
    }

    /// The place about in its middle.
    pub fn middle(&self) -> V3 {
        match self {
            Element::Tet(t) => t.place(&[0.25; 4]),
            Element::Other(s) => s.place(centre(s.ty)),
        }
    }

    /// Where its node `a` is, as a place in it.
    pub fn node_at(&self, a: usize) -> Bary {
        bary(node_place(self.ty(), a))
    }

    /// Integration points of the heat conducted (a product of gradients).
    pub fn conduction_rule(&self) -> &'static [(Bary, f64)] {
        match self {
            Element::Tet(t) => t.conduction_rule(),
            Element::Other(s) => &rules(s.ty)[0],
        }
    }

    /// Integration points of a product of two shape functions.
    pub fn product_rule(&self) -> &'static [(Bary, f64)] {
        match self {
            Element::Tet(t) => t.product_rule(),
            Element::Other(s) => &rules(s.ty)[1],
        }
    }

    pub fn volume(&self) -> Option<f64> {
        let rule = self.product_rule().iter();
        rule.map(|(l, w)| Some(w * self.at(l)?.volume)).sum()
    }

    /// The nodes of face `face` as places in the element: corners, then the
    /// middles of their edges.
    pub fn face_nodes(&self, face: usize) -> Vec<usize> {
        match self {
            // In the order the studies have always read them.
            Element::Tet(t) => {
                let (nodes, count) = t.face_nodes(face);
                nodes[..count].to_vec()
            }
            Element::Other(s) => s.ty.face_nodes(face),
        }
    }

    /// The place in the element of the place `at` on face `face`.
    pub fn on_face(&self, face: usize, at: V3) -> Bary {
        match self {
            Element::Tet(_) => on_face(face, at),
            Element::Other(s) => bary(face_place(s.ty, face, on(s.ty, face, at)).0),
        }
    }

    /// The outward area vector of `face` at `at`, for a unit of weight on one
    /// of its [`Element::halves`].
    pub fn area(&self, face: usize, at: V3) -> V3 {
        match self {
            Element::Tet(t) => t.area(face, &on_face(face, at)),
            Element::Other(s) => {
                // Along a face with four sides the coordinates run twice as far.
                let part = if is_square(s.ty, face) { 2.0 } else { 0.5 };
                s.face_area(face, on(s.ty, face, at)).map(|v| part * v)
            }
        }
    }

    /// Integration points of `face`: places on it with their areas.
    pub fn face_points(&self, face: usize) -> impl Iterator<Item = (V3, f64)> + '_ {
        let halves = self.halves(face).iter();
        halves.flat_map(move |t| {
            TRIANGLE.map(|(l, w)| {
                let at: V3 = [0, 1, 2].map(|k| (0..3).map(|c| l[c] * t[c][k]).sum());
                (at, w * norm(self.area(face, at)))
            })
        })
    }

    /// The triangles `face` is made of, in places on it: one or two.
    pub fn halves(&self, face: usize) -> &'static [[V3; 3]] {
        const FIRST: V3 = [1.0, 0.0, 0.0];
        const NEXT: V3 = [0.0, 1.0, 0.0];
        const ACROSS: V3 = [-1.0, 1.0, 1.0];
        const LAST: V3 = [0.0, 0.0, 1.0];
        if is_square(self.ty(), face) {
            &[[FIRST, NEXT, ACROSS], [FIRST, ACROSS, LAST]]
        } else {
            &[[FIRST, NEXT, LAST]]
        }
    }

    /// `face` as flat triangles, each corner a place in the element. A flat
    /// triangle is one and a parallelogram two; else each side is cut in
    /// half first, for the places on the pieces are then not even over it.
    pub fn flat_pieces(&self, face: usize) -> Vec<[Bary; 3]> {
        let s = match self {
            Element::Tet(t) => return t.flat_pieces(face),
            Element::Other(s) => s,
        };
        let at = |t: &[V3; 3]| t.map(|p| self.on_face(face, p));
        if self.is_even(face) {
            return self.halves(face).iter().map(at).collect();
        }
        let place = |u: f64, v: f64| [1.0 - u - v, u, v];
        if !is_square(s.ty, face) {
            let [a, b, c] = [place(0.0, 0.0), place(1.0, 0.0), place(0.0, 1.0)];
            let [ab, bc, ca] = [place(0.5, 0.0), place(0.5, 0.5), place(0.0, 0.5)];
            let pieces = [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]];
            return pieces.iter().map(at).collect();
        }
        let half = [0.0, 0.5];
        let mut out = Vec::with_capacity(8);
        for (u, v) in half.into_iter().flat_map(|u| half.map(|v| (u, v))) {
            let [a, b] = [place(u, v), place(u + 0.5, v)];
            let [c, d] = [place(u + 0.5, v + 0.5), place(u, v + 0.5)];
            out.extend([at(&[a, b, c]), at(&[a, c, d])]);
        }
        out
    }

    /// Are its edges straight, and opposite ones equal where it has four?
    fn is_even(&self, face: usize) -> bool {
        let ty = self.ty();
        let corners = ty.faces()[face];
        let straight = (0..corners.len()).all(|k| {
            let (a, b) = (corners[k], corners[(k + 1) % corners.len()]);
            ty.middle(a, b).is_none_or(|m| {
                let (p, q) = (self.node(a), self.node(b));
                let middle = [0, 1, 2].map(|k| 0.5 * (p[k] + q[k]));
                norm(sub(self.node(m), middle)) <= STRAIGHT * norm(sub(p, q))
            })
        });
        let [a, b, c] = [0, 1, 2].map(|k| self.node(corners[k]));
        straight
            && corners.get(3).is_none_or(|d| {
                let off = sub(sub(b, a), sub(c, self.node(*d)));
                norm(off) <= STRAIGHT * norm(sub(c, a))
            })
    }

    /// The most the flux on a face can be against that inside, for each area of
    /// the face over the volume: (p (p + 2) / 3) for tetrahedra of degree p
    /// (Warburton and Hesthaven 2003); in the other shapes the flux may run
    /// with the degree p along each axis, which gives (p + 1)².
    pub fn steepness(&self) -> f64 {
        match (self.ty().is_tet(), self.ty().is_parabolic()) {
            (true, false) => 1.0,
            (true, true) => 8.0 / 3.0,
            (false, false) => 4.0,
            (false, true) => 9.0,
        }
    }
}

fn is_square(ty: ElementType, face: usize) -> bool {
    ty.faces()[face].len() == 4
}

/// The coordinates of [`face_place`] for the place `at` on a face.
fn on(ty: ElementType, face: usize, [_, u, v]: V3) -> [f64; 2] {
    match is_square(ty, face) {
        true => [2.0 * u - 1.0, 2.0 * v - 1.0],
        false => [u, v],
    }
}

#[cfg(test)]
#[path = "element_tests.rs"]
mod tests;
