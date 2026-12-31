// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shape functions and integration points of a triangle with six nodes in a
//! plane, and of its sides.

use super::P2;
use crate::tet::TRIANGLE;

/// The corners and the middle node of each side, in the direction in which the
/// triangle lies on the left.
pub const SIDE_NODES: [[usize; 3]; 3] = [[0, 1, 3], [1, 2, 4], [2, 0, 5]];

/// A triangle with the places of its nodes: corners anticlockwise, then the
/// middles of the sides 01, 12 and 20.
#[derive(Clone, Copy, Debug)]
pub struct Triangle {
    pub x: [P2; 6],
}

/// The values at a place in a triangle.
#[derive(Clone, Copy, Debug)]
pub struct TrianglePoint {
    pub place: P2,
    pub n: [f64; 6],
    /// The gradients of the shape functions.
    pub gradient: [P2; 6],
    /// The area that belongs to a unit of weight.
    pub area: f64,
}

/// The values at a place on a side.
#[derive(Clone, Copy, Debug)]
pub struct SidePoint {
    pub place: P2,
    /// Of the nodes of the side as in [`SIDE_NODES`].
    pub n: [f64; 3],
    /// The length that belongs to the point, along the outward normal.
    pub normal: P2,
}

impl Triangle {
    pub fn new(x: [P2; 6]) -> Triangle {
        Triangle { x }
    }

    /// The shape functions at the barycentric coordinates `l`, which add up to
    /// one.
    pub fn functions(l: [f64; 3]) -> [f64; 6] {
        let [a, b, c] = l;
        [
            a * (2.0 * a - 1.0),
            b * (2.0 * b - 1.0),
            c * (2.0 * c - 1.0),
            4.0 * a * b,
            4.0 * b * c,
            4.0 * c * a,
        ]
    }

    /// Their slopes along the second and the third coordinate, the first being
    /// what these leave.
    fn slopes([a, b, c]: [f64; 3]) -> [P2; 6] {
        let own = 1.0 - 4.0 * a;
        [
            [own, own],
            [4.0 * b - 1.0, 0.0],
            [0.0, 4.0 * c - 1.0],
            [4.0 * (a - b), -4.0 * b],
            [4.0 * c, 4.0 * b],
            [-4.0 * c, 4.0 * (a - c)],
        ]
    }

    /// The coordinates of node `node`.
    pub fn node(node: usize) -> [f64; 3] {
        [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.5, 0.5, 0.0],
            [0.0, 0.5, 0.5],
            [0.5, 0.0, 0.5],
        ][node]
    }

    /// `None` where the triangle is flat or folded over.
    pub fn at(&self, l: [f64; 3]) -> Option<TrianglePoint> {
        let (n, d) = (Triangle::functions(l), Triangle::slopes(l));
        let sum = |of: &dyn Fn(usize) -> f64, k: usize| -> f64 {
            (0..6).map(|a| of(a) * self.x[a][k]).sum()
        };
        // How the place changes along the two coordinates.
        let along = [0, 1].map(|i| [0, 1].map(|k| sum(&|a| d[a][i], k)));
        let det = along[0][0] * along[1][1] - along[0][1] * along[1][0];
        if !(det > 0.0 && det.is_finite()) {
            return None;
        }
        let gradient = d.map(|[p, q]| {
            [
                (p * along[1][1] - q * along[0][1]) / det,
                (q * along[0][0] - p * along[1][0]) / det,
            ]
        });
        Some(TrianglePoint {
            place: [0, 1].map(|k| sum(&|a| n[a], k)),
            n,
            gradient,
            area: 0.5 * det,
        })
    }

    /// The integration points with the weights in their `area`; `None` as for
    /// [`Triangle::at`]. They balance a constant stress exactly, bent sides
    /// and the distance from the axis included.
    pub fn points(&self) -> Option<Vec<TrianglePoint>> {
        let one = |(l, w): &([f64; 3], f64)| {
            let mut p = self.at(*l)?;
            p.area *= w;
            Some(p)
        };
        TRIANGLE.iter().map(one).collect()
    }

    /// The integration points of side `side`.
    pub fn side(&self, side: usize) -> [SidePoint; 3] {
        const X: f64 = 0.774_596_669_241_483_4;
        let nodes = SIDE_NODES[side].map(|a| self.x[a]);
        [(-X, 5.0 / 18.0), (0.0, 8.0 / 18.0), (X, 5.0 / 18.0)]
            .map(|(s, w)| side_place(&nodes, 0.5 * (1.0 + s), w))
    }
}

/// The place at the part `s` (0 to 1) of a side through its two ends and its
/// middle node, with the weight `w`.
pub fn side_place(nodes: &[P2; 3], s: f64, w: f64) -> SidePoint {
    let n = [
        (1.0 - s) * (1.0 - 2.0 * s),
        s * (2.0 * s - 1.0),
        4.0 * s * (1.0 - s),
    ];
    let d = [4.0 * s - 3.0, 4.0 * s - 1.0, 4.0 - 8.0 * s];
    let sum = |of: &[f64; 3], k: usize| -> f64 { (0..3).map(|a| of[a] * nodes[a][k]).sum() };
    SidePoint {
        place: [sum(&n, 0), sum(&n, 1)],
        n,
        // The body lies on the left, so outside is on the right.
        normal: [w * sum(&d, 1), -w * sum(&d, 0)],
    }
}
