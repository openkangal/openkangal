// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the functions of an element are on one of its faces: the parts along
//! the face, which are the same from both sides.

use super::{EdgeOrder, MOST_ON_FACE};
use crate::vec3::{add, cross, dot, norm, sub, V3};

/// The corners of the edges of a triangle, in the order of its functions.
pub const TRIANGLE_EDGES: [(usize, usize); 3] = [(0, 1), (1, 2), (2, 0)];

/// A triangle in space: its area, unit normal (its corners go round it
/// anticlockwise), and the gradients of its three coordinates in its plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatTriangle {
    pub area: f64,
    pub normal: V3,
    pub gradient: [V3; 3],
}

impl FlatTriangle {
    /// `None` when it has no area.
    pub fn of(p: [V3; 3]) -> Option<FlatTriangle> {
        let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let twice = norm(n);
        if !(twice > 0.0 && twice.is_finite()) {
            return None;
        }
        let normal = n.map(|v| v / twice);
        let gradient = [0, 1, 2].map(|i| {
            let opposite = sub(p[(i + 2) % 3], p[(i + 1) % 3]);
            cross(normal, opposite).map(|v| v / twice)
        });
        Some(FlatTriangle {
            area: 0.5 * twice,
            normal,
            gradient,
        })
    }
}

/// Values along the triangle and curls about its normal at a point: the
/// three edges, the two of the face, the three gradients. The first
/// [`EdgeOrder::on_face`] count.
#[derive(Clone, Copy, Debug)]
pub struct TriangleFunctions {
    pub value: [V3; MOST_ON_FACE],
    pub curl: [f64; MOST_ON_FACE],
}

/// The functions of a triangle with the nodes `nodes` at `l`.
pub fn triangle_functions(
    order: EdgeOrder,
    nodes: [u32; 3],
    of: &FlatTriangle,
    l: &V3,
) -> TriangleFunctions {
    let g = &of.gradient;
    let mut out = TriangleFunctions {
        value: [[0.0; 3]; MOST_ON_FACE],
        curl: [0.0; MOST_ON_FACE],
    };
    let turning = |a: usize, b: usize| {
        let mut v = [0.0; 3];
        add(&mut v, l[a], g[b]);
        add(&mut v, -l[b], g[a]);
        (v, 2.0 * dot(cross(g[a], g[b]), of.normal))
    };
    for (k, &(a, b)) in TRIANGLE_EDGES.iter().enumerate() {
        let sign = if nodes[a] < nodes[b] { 1.0 } else { -1.0 };
        let (v, c) = turning(a, b);
        out.value[k] = v.map(|v| sign * v);
        out.curl[k] = sign * c;
    }
    if order.has_faces() {
        let mut f = [0, 1, 2];
        f.sort_unstable_by_key(|i| nodes[*i]);
        let [a, b, c] = f;
        for (i, (left, [from, to])) in [(c, [a, b]), (a, [b, c])].into_iter().enumerate() {
            let (v, turned) = turning(from, to);
            out.value[3 + i] = v.map(|v| l[left] * v);
            out.curl[3 + i] = dot(cross(g[left], v), of.normal) + l[left] * turned;
        }
    }
    if order.has_gradients() {
        for (k, &(a, b)) in TRIANGLE_EDGES.iter().enumerate() {
            let own = &mut out.value[5 + k];
            add(own, l[a], g[b]);
            add(own, l[b], g[a]);
        }
    }
    out
}
