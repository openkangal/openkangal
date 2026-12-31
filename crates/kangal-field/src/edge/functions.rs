// SPDX-License-Identifier: AGPL-3.0-or-later
//! The functions of a tetrahedron and their curls at a point.

use super::{EdgeOrder, MOST};
use crate::vec3::{add, cross, V3};
use crate::{Bary, TET_EDGES, TET_FACES};

/// Values and curls at a point; the first [`EdgeOrder::count`] count.
#[derive(Clone, Copy, Debug)]
pub struct EdgeFunctions {
    pub value: [V3; MOST],
    pub curl: [V3; MOST],
}

/// `λa ∇λb - λb ∇λa` and its curl.
fn turning(l: &Bary, g: &[V3; 4], a: usize, b: usize) -> (V3, V3) {
    let mut v = [0.0; 3];
    add(&mut v, l[a], g[b]);
    add(&mut v, -l[b], g[a]);
    (v, cross(g[a], g[b]).map(|c| 2.0 * c))
}

/// The functions of the element with the nodes `nodes` at `l`; `g`: the
/// gradients of its four coordinates.
pub fn edge_functions(order: EdgeOrder, nodes: &[u32; 4], g: &[V3; 4], l: &Bary) -> EdgeFunctions {
    let mut out = EdgeFunctions {
        value: [[0.0; 3]; MOST],
        curl: [[0.0; 3]; MOST],
    };
    for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
        let sign = if nodes[a] < nodes[b] { 1.0 } else { -1.0 };
        let (v, c) = turning(l, g, a, b);
        out.value[k] = v.map(|v| sign * v);
        out.curl[k] = c.map(|c| sign * c);
    }
    if order.has_faces() {
        for (k, mut f) in TET_FACES.into_iter().enumerate() {
            f.sort_unstable_by_key(|i| nodes[*i]);
            let [a, b, c] = f;
            for (i, (left, [from, to])) in [(c, [a, b]), (a, [b, c])].into_iter().enumerate() {
                let (v, turned) = turning(l, g, from, to);
                let place = 6 + 2 * k + i;
                out.value[place] = v.map(|v| l[left] * v);
                let mut curl = cross(g[left], v);
                add(&mut curl, l[left], turned);
                out.curl[place] = curl;
            }
        }
    }
    if order.has_gradients() {
        for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
            let own = &mut out.value[14 + k];
            add(own, l[a], g[b]);
            add(own, l[b], g[a]);
        }
    }
    out
}
