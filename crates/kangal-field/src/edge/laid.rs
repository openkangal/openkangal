// SPDX-License-Identifier: AGPL-3.0-or-later
//! The unknowns of a field that is known everywhere: those of an edge from
//! what goes along it, those of a face from what is then left on it. Both
//! elements at a face find the same ones.

use super::{triangle_functions, EdgeSpace, FlatTriangle};
use crate::tet::TRIANGLE;
use crate::vec3::{dot, sub, V3};

/// Points and weights on 0 to 1, right up to the seventh power.
const LINE: [(f64, f64); 4] = [
    (0.069_431_844_202_973_71, 0.173_927_422_568_726_93),
    (0.330_009_478_207_571_87, 0.326_072_577_431_273_07),
    (0.669_990_521_792_428_1, 0.326_072_577_431_273_07),
    (0.930_568_155_797_026_3, 0.173_927_422_568_726_93),
];

/// A field with two parts, such as a real and an imaginary one.
pub type TwoFields = [V3; 2];

impl EdgeSpace {
    /// Of unknown `i` its value for `field`; `nodes`: the places of the mesh.
    pub fn laid(&self, i: usize, nodes: &[V3], field: &dyn Fn(V3) -> TwoFields) -> [f64; 2] {
        let edges = self.edges.len();
        let faces = 2 * self.faces.len();
        if i < edges {
            self.along(i, nodes, field)[0]
        } else if i < edges + faces {
            self.across((i - edges) / 2, nodes, field)[(i - edges) % 2]
        } else {
            self.along(i - edges - faces, nodes, field)[1]
        }
    }

    /// The value of edge `e`, and of its gradient.
    fn along(&self, e: usize, nodes: &[V3], field: &dyn Fn(V3) -> TwoFields) -> [[f64; 2]; 2] {
        let [a, b] = self.edges[e].map(|v| nodes[v as usize]);
        let way = sub(b, a);
        let mut out = [[0.0; 2]; 2];
        for (s, w) in LINE {
            let found = field([0, 1, 2].map(|k| a[k] + s * way[k]));
            for (part, f) in found.into_iter().enumerate() {
                let own = w * dot(f, way);
                out[0][part] += own;
                // `λa - λb` along the edge; the mean of its square is 1/3.
                out[1][part] += 3.0 * (1.0 - 2.0 * s) * own;
            }
        }
        if !self.order.has_gradients() {
            out[1] = [0.0; 2];
        }
        out
    }

    /// The two values of face `f`: those with the least square of what is
    /// left along it.
    fn across(&self, f: usize, nodes: &[V3], field: &dyn Fn(V3) -> TwoFields) -> [[f64; 2]; 2] {
        let own = self.faces[f];
        let corners = own.map(|v| nodes[v as usize]);
        let Some(flat) = FlatTriangle::of(corners) else {
            return [[0.0; 2]; 2];
        };
        let edges = [0, 1, 2].map(|k| {
            let e = self.edge(own[k], own[(k + 1) % 3]);
            e.map_or([[0.0; 2]; 2], |e| self.along(e as usize, nodes, field))
        });
        let mut m = [[0.0; 2]; 2];
        let mut side = [[0.0; 2]; 2];
        for (l, w) in &TRIANGLE {
            let g = triangle_functions(self.order, own, &flat, l);
            let place = [0, 1, 2].map(|k| (0..3).map(|c| l[c] * corners[c][k]).sum());
            let mut left = field(place);
            for (k, e) in edges.iter().enumerate() {
                for (part, left) in left.iter_mut().enumerate() {
                    for (axis, left) in left.iter_mut().enumerate() {
                        *left -= e[0][part] * g.value[k][axis] + e[1][part] * g.value[5 + k][axis];
                    }
                }
            }
            for i in 0..2 {
                for j in 0..2 {
                    m[i][j] += w * dot(g.value[3 + i], g.value[3 + j]);
                }
                for (part, left) in left.iter().enumerate() {
                    side[i][part] += w * dot(g.value[3 + i], *left);
                }
            }
        }
        let whole = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        let solved = |i: usize, part: usize| {
            let j = 1 - i;
            (m[j][j] * side[i][part] - m[i][j] * side[j][part]) / whole
        };
        [0, 1].map(|i| [0, 1].map(|part| solved(i, part)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edge::{edge_functions, EdgeOrder};
    use crate::tet::Tet;
    use crate::ElementType;

    /// A field that changes linearly is one of the space: it comes back
    /// exactly, inside of the element too.
    #[test]
    fn a_linear_field_is_found_again() {
        let nodes: [V3; 4] = [
            [0.0, 0.0, 0.0],
            [1.1, 0.1, 0.0],
            [0.2, 0.9, 0.1],
            [0.1, 0.3, 1.2],
        ];
        // The numbers of the nodes do not rise in the element.
        let tet = [2u32, 0, 3, 1];
        let placed: Vec<V3> = (0..4)
            .map(|v| nodes[tet.iter().position(|t| *t == v).unwrap()])
            .collect();
        let space = EdgeSpace::new(&[tet], EdgeOrder::SecondWithGradients);
        let field = |p: V3| {
            [
                [1.0 + p[1], 2.0 * p[2] - p[0], 0.5 - 3.0 * p[0] + p[1]],
                [p[0], 0.0, -1.0],
            ]
        };
        let mut x = [[0.0; 3]; 10];
        x[..4].copy_from_slice(&nodes);
        let shape = Tet {
            ty: ElementType::Tet4,
            x,
        };
        let (g, _) = shape.corner_gradients(&[0.25; 4]).unwrap();
        let l = [0.1, 0.2, 0.3, 0.4];
        let f = edge_functions(space.order, &tet, &g, &l);
        let mut found = [[0.0; 3]; 2];
        for (i, value) in space.of_tet(0).into_iter().zip(f.value) {
            let own = space.laid(i, &placed, &field);
            for part in 0..2 {
                for axis in 0..3 {
                    found[part][axis] += own[part] * value[axis];
                }
            }
        }
        let wanted = field([0, 1, 2].map(|k| (0..4).map(|c| l[c] * nodes[c][k]).sum()));
        for part in 0..2 {
            for axis in 0..3 {
                let off = found[part][axis] - wanted[part][axis];
                assert!(off.abs() < 1e-12, "{found:?} is not {wanted:?}");
            }
        }
    }
}
