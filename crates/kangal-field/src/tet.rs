// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shape functions, gradients and integration points of a tetrahedron and
//! of its faces, all in barycentric coordinates of the element.
//! Shared by the engines of heat and sound; design: `docs/design/heat.md`.

use crate::vec3::{add, cross, dot, norm, sub, V3};
use crate::{edge_node, shape_slopes, shape_values, Bary, ElementType, Mesh, TET_EDGES, TET_FACES};

/// A middle node this far (part of the edge) off the middle bends it.
const STRAIGHT: f64 = 1e-9;

/// One element with the places of its nodes.
#[derive(Clone, Copy, Debug)]
pub struct Tet {
    pub ty: ElementType,
    pub x: [V3; 10],
}

/// The values at a point of an element.
#[derive(Clone, Copy, Debug)]
pub struct ElementPoint {
    pub n: [f64; 10],
    pub gradient: [V3; 10],
    /// The volume belonging to a unit of weight.
    pub volume: f64,
}

impl Tet {
    pub fn of(mesh: &Mesh, element: usize) -> Tet {
        let block = &mesh.blocks[0];
        let mut x = [[0.0; 3]; 10];
        for (x, n) in x.iter_mut().zip(block.element(element)) {
            *x = mesh.nodes[*n as usize];
        }
        Tet { ty: block.ty, x }
    }

    pub fn count(&self) -> usize {
        self.ty.node_count()
    }

    /// Are all edges straight, with their middle nodes in the middle?
    pub fn is_straight(&self) -> bool {
        self.ty != ElementType::Tet10
            || (0..6).all(|k| {
                let (a, b) = TET_EDGES[k];
                self.is_middle(4 + k, a, b)
            })
    }

    fn is_middle(&self, m: usize, a: usize, b: usize) -> bool {
        let middle = [0, 1, 2].map(|k| 0.5 * (self.x[a][k] + self.x[b][k]));
        norm(sub(self.x[m], middle)) <= STRAIGHT * norm(sub(self.x[a], self.x[b]))
    }

    /// `None` where the element is turned inside out or flat.
    pub fn at(&self, l: &Bary) -> Option<ElementPoint> {
        let slopes = shape_slopes(self.ty, l);
        let (corner, volume) = self.corners(&slopes)?;
        let mut gradient = [[0.0; 3]; 10];
        for (g, d) in gradient.iter_mut().zip(&slopes).take(self.count()) {
            for (d, c) in d.iter().zip(corner) {
                add(g, *d, c);
            }
        }
        Some(ElementPoint {
            n: shape_values(self.ty, l),
            gradient,
            volume,
        })
    }

    /// The gradients of the four barycentric coordinates at `l`, and the
    /// volume belonging to a unit of weight; `None` as for [`Tet::at`].
    pub fn corner_gradients(&self, l: &Bary) -> Option<([V3; 4], f64)> {
        self.corners(&shape_slopes(self.ty, l))
    }

    fn corners(&self, slopes: &[[f64; 4]; 10]) -> Option<([V3; 4], f64)> {
        let along = self.along(slopes);
        let j = [1, 2, 3].map(|i| sub(along[i], along[0]));
        let c = [cross(j[1], j[2]), cross(j[2], j[0]), cross(j[0], j[1])];
        let det = dot(j[0], c[0]);
        if !(det > 0.0 && det.is_finite()) {
            return None;
        }
        let mut out = [[0.0; 3]; 4];
        for (i, c) in c.into_iter().enumerate() {
            add(&mut out[i + 1], 1.0 / det, c);
            add(&mut out[0], -1.0 / det, c);
        }
        Some((out, det / 6.0))
    }

    /// The change of the place along each of the four coordinates.
    fn along(&self, slopes: &[[f64; 4]; 10]) -> [V3; 4] {
        let mut out = [[0.0; 3]; 4];
        for (d, x) in slopes.iter().zip(&self.x).take(self.count()) {
            for (o, d) in out.iter_mut().zip(d) {
                add(o, *d, *x);
            }
        }
        out
    }

    pub fn place(&self, l: &Bary) -> V3 {
        let mut p = [0.0; 3];
        for (n, x) in shape_values(self.ty, l).iter().zip(&self.x) {
            add(&mut p, *n, *x);
        }
        p
    }

    /// Integration points of the heat conducted (a product of gradients).
    pub fn conduction_rule(&self) -> &'static [(Bary, f64)] {
        match self.ty {
            ElementType::Tet10 if self.is_straight() => &DEGREE_2,
            ElementType::Tet10 => &DEGREE_5,
            _ => &DEGREE_1,
        }
    }

    /// Integration points of a product of two shape functions.
    pub fn product_rule(&self) -> &'static [(Bary, f64)] {
        match self.ty {
            ElementType::Tet10 => &DEGREE_5,
            _ => &DEGREE_2,
        }
    }

    pub fn volume(&self) -> Option<f64> {
        let mut sum = 0.0;
        for (l, w) in self.product_rule() {
            sum += w * self.at(l)?.volume;
        }
        Some(sum)
    }

    /// The nodes of face `face` as places in the element: corners, then the
    /// middles of their edges.
    pub fn face_nodes(&self, face: usize) -> ([usize; 6], usize) {
        let [a, b, c] = TET_FACES[face];
        if self.ty == ElementType::Tet10 {
            let mids = [edge_node(a, b), edge_node(b, c), edge_node(c, a)];
            ([a, b, c, mids[0], mids[1], mids[2]], 6)
        } else {
            ([a, b, c, 0, 0, 0], 3)
        }
    }

    /// The outward area vector of `face` at `l`, for a unit of weight.
    pub fn area(&self, face: usize, l: &Bary) -> V3 {
        let [a, b, c] = TET_FACES[face];
        let along = self.along(&shape_slopes(self.ty, l));
        let n = cross(sub(along[b], along[a]), sub(along[c], along[a]));
        n.map(|v| 0.5 * v)
    }

    /// `face` as flat triangles, each corner in coordinates of the element:
    /// one when it is flat with straight edges, else four.
    pub fn flat_pieces(&self, face: usize) -> Vec<[Bary; 3]> {
        let [a, b, c] = TET_FACES[face];
        let corner = |i: usize| std::array::from_fn(|k| if k == i { 1.0 } else { 0.0 });
        let half =
            |i: usize, j: usize| std::array::from_fn(|k| if k == i || k == j { 0.5 } else { 0.0 });
        let whole: [Bary; 3] = [corner(a), corner(b), corner(c)];
        let straight = self.ty != ElementType::Tet10
            || [(a, b), (b, c), (c, a)]
                .into_iter()
                .all(|(p, q)| self.is_middle(edge_node(p, q), p, q));
        if straight {
            return vec![whole];
        }
        let mid: [Bary; 3] = [half(a, b), half(b, c), half(c, a)];
        vec![
            [whole[0], mid[0], mid[2]],
            [mid[0], whole[1], mid[1]],
            [mid[2], mid[1], whole[2]],
            mid,
        ]
    }
}

/// A place on a face, from its coordinates on it.
pub fn on_face(face: usize, at: V3) -> Bary {
    let mut l = [0.0; 4];
    for (corner, v) in TET_FACES[face].into_iter().zip(at) {
        l[corner] = v;
    }
    l
}

pub(crate) const DEGREE_1: [(Bary, f64); 1] = [([0.25; 4], 1.0)];

/// `[a, a, a, b]` in its four orders.
const fn corners(a: f64, w: f64) -> [(Bary, f64); 4] {
    let b = 1.0 - 3.0 * a;
    [
        ([b, a, a, a], w),
        ([a, b, a, a], w),
        ([a, a, b, a], w),
        ([a, a, a, b], w),
    ]
}

pub(crate) const DEGREE_2: [(Bary, f64); 4] = corners(0.138_196_601_125_010_5, 0.25);

/// Fourteen points with positive weights, exact to degree 5 (Walkington).
pub(crate) const DEGREE_5: [(Bary, f64); 14] = {
    let p = corners(0.310_885_919_263_300_6, 0.112_687_925_718_015_85);
    let q = corners(0.092_735_250_310_891_23, 0.073_493_043_116_361_95);
    const A: f64 = 0.045_503_704_125_649_65;
    const B: f64 = 0.5 - A;
    const W: f64 = 0.042_546_020_777_081_466;
    [
        p[0],
        p[1],
        p[2],
        p[3],
        q[0],
        q[1],
        q[2],
        q[3],
        ([A, A, B, B], W),
        ([A, B, A, B], W),
        ([A, B, B, A], W),
        ([B, A, A, B], W),
        ([B, A, B, A], W),
        ([B, B, A, A], W),
    ]
};

/// Six points on a triangle, exact to degree 4 (Dunavant 1985).
pub const TRIANGLE: [(V3, f64); 6] = {
    const A: f64 = 0.445_948_490_915_965;
    const B: f64 = 0.091_576_213_509_771;
    const WA: f64 = 0.223_381_589_678_011;
    const WB: f64 = 1.0 / 3.0 - WA;
    const A1: f64 = 1.0 - 2.0 * A;
    const B1: f64 = 1.0 - 2.0 * B;
    [
        ([A1, A, A], WA),
        ([A, A1, A], WA),
        ([A, A, A1], WA),
        ([B1, B, B], WB),
        ([B, B1, B], WB),
        ([B, B, B1], WB),
    ]
};

#[cfg(test)]
#[path = "tet_tests.rs"]
mod tests;
