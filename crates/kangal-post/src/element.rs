// SPDX-License-Identifier: AGPL-3.0-or-later
//! Elements of every shape: shape functions, and the smaller tetrahedra and
//! triangles they are cut into. Natural coordinates of a tetrahedron are the
//! barycentric weights of its corners 1, 2 and 3; the others have the local
//! coordinates of `kangal_field::solid`. Node numbering is that of
//! `kangal_field`. The number of nodes tells the type.

use std::sync::OnceLock;

use glam::DVec3;
use kangal_field::solid::{self, corners, functions, node_place, MOST_NODES};
use kangal_field::{ElementType, TET_EDGES};

use crate::spots;

const WEIGHT_GRADIENTS: [DVec3; 4] = [DVec3::NEG_ONE, DVec3::X, DVec3::Y, DVec3::Z];

/// The type of an element with `nodes` nodes.
pub(crate) fn kind(nodes: usize) -> ElementType {
    match nodes {
        4 => ElementType::Tet4,
        5 => ElementType::Pyramid5,
        6 => ElementType::Wedge6,
        8 => ElementType::Hex8,
        13 => ElementType::Pyramid13,
        15 => ElementType::Wedge15,
        20 => ElementType::Hex20,
        _ => ElementType::Tet10,
    }
}

/// Natural coordinates of the centre.
pub(crate) fn centre(nodes: usize) -> DVec3 {
    solid::centre(kind(nodes)).into()
}

/// How deep natural coordinates lie in the element; below 0 outside.
pub(crate) fn depth(nodes: usize, p: DVec3) -> f64 {
    solid::depth(kind(nodes), p.to_array())
}

/// Weights of the four corners of a tetrahedron at natural coordinates `p`.
fn weights(p: DVec3) -> [f64; 4] {
    [1.0 - p.x - p.y - p.z, p.x, p.y, p.z]
}

/// Values of the shape functions of an element with `nodes` nodes; the unused
/// ones are zero.
pub(crate) fn shape(nodes: usize, p: DVec3) -> [f64; MOST_NODES] {
    if !kind(nodes).is_tet() {
        return functions(kind(nodes), p.to_array()).n;
    }
    let w = weights(p);
    let mut n = [0.0; MOST_NODES];
    if nodes == 4 {
        n[..4].copy_from_slice(&w);
        return n;
    }
    for (value, w) in n.iter_mut().zip(w) {
        *value = w * (2.0 * w - 1.0);
    }
    for (value, (a, b)) in n[4..].iter_mut().zip(TET_EDGES) {
        *value = 4.0 * w[a] * w[b];
    }
    n
}

/// Derivatives of [`shape`] by the natural coordinates.
pub(crate) fn shape_gradients(nodes: usize, p: DVec3) -> [DVec3; MOST_NODES] {
    if !kind(nodes).is_tet() {
        return functions(kind(nodes), p.to_array()).slopes.map(DVec3::from);
    }
    let mut g = [DVec3::ZERO; MOST_NODES];
    if nodes == 4 {
        g[..4].copy_from_slice(&WEIGHT_GRADIENTS);
        return g;
    }
    let w = weights(p);
    for (value, (w, dw)) in g.iter_mut().zip(w.into_iter().zip(WEIGHT_GRADIENTS)) {
        *value = dw * (4.0 * w - 1.0);
    }
    for (value, (a, b)) in g[4..].iter_mut().zip(TET_EDGES) {
        *value = 4.0 * (WEIGHT_GRADIENTS[a] * w[b] + WEIGHT_GRADIENTS[b] * w[a]);
    }
    g
}

/// Natural coordinates of local node `i`.
pub(crate) fn node_natural(ty: ElementType, i: usize) -> DVec3 {
    node_place(ty, i).into()
}

/// Natural coordinates of the point `(u, v)` of a local face, measured from
/// its first corner to the second and the last. A face with four sides has
/// both from 0 to 1.
pub(crate) fn face_natural(nodes: usize, face: usize, u: f64, v: f64) -> DVec3 {
    let ty = kind(nodes);
    let own = ty.faces()[face];
    let [a, b, c] = [0, 1, own.len() - 1].map(|k| DVec3::from(corners(ty)[own[k]]));
    a + u * (b - a) + v * (c - a)
}

/// Has the face four sides?
pub(crate) fn is_square(nodes: usize, face: usize) -> bool {
    kind(nodes).faces()[face].len() == 4
}

/// The element cut into tetrahedra whose corners are spots (`spots.rs`), each
/// of positive volume. Neighbours cut their common face alike.
pub(crate) fn sub_tets(nodes: usize) -> &'static [[usize; 4]] {
    static OTHERS: [OnceLock<Vec<[usize; 4]>>; ElementType::ALL.len()] =
        [const { OnceLock::new() }; ElementType::ALL.len()];
    match nodes {
        4 => &[[0, 1, 2, 3]],
        10 => &[
            [0, 4, 6, 7],
            [4, 1, 5, 8],
            [6, 5, 2, 9],
            [7, 8, 9, 3],
            [4, 9, 5, 6],
            [4, 9, 6, 7],
            [4, 9, 7, 8],
            [4, 9, 8, 5],
        ],
        _ => {
            let ty = kind(nodes);
            let at = ElementType::ALL.iter().position(|t| *t == ty);
            OTHERS[at.unwrap_or(0)].get_or_init(|| {
                let middle = spots::middle(ty);
                let faces = (0..ty.faces().len()).flat_map(|f| spots::triangles(ty, f));
                faces.map(|[a, b, c]| [middle, a, b, c]).collect()
            })
        }
    }
}

/// A local face cut into triangles whose corners are spots, turned outward,
/// matching [`sub_tets`].
pub(crate) fn sub_triangles(nodes: usize, face: usize) -> Vec<[usize; 3]> {
    spots::triangles(kind(nodes), face)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spots::natural;

    const ALL: [usize; 8] = [4, 5, 6, 8, 10, 13, 15, 20];

    #[test]
    fn shape_functions_are_one_at_their_node_and_sum_to_one() {
        for nodes in ALL {
            for i in 0..nodes {
                let n = shape(nodes, natural(nodes, i));
                for (j, value) in n.iter().enumerate() {
                    assert!((value - f64::from(i == j)).abs() < 1e-14);
                }
            }
            let p = DVec3::new(0.11, 0.23, 0.31);
            assert!((shape(nodes, p).iter().sum::<f64>() - 1.0).abs() < 1e-14);
        }
    }

    #[test]
    fn gradients_match_differences() {
        let p = DVec3::new(0.2, 0.3, 0.1);
        let h = 1e-6;
        for nodes in ALL {
            let g = shape_gradients(nodes, p);
            for (axis, direction) in DVec3::AXES.into_iter().enumerate() {
                let step = h * direction;
                let (up, down) = (shape(nodes, p + step), shape(nodes, p - step));
                for (g, (up, down)) in g.iter().zip(up.into_iter().zip(down)) {
                    let numeric = (up - down) / (2.0 * h);
                    assert!((g[axis] - numeric).abs() < 1e-8);
                }
            }
        }
    }

    #[test]
    fn sub_tets_fill_the_element() {
        for nodes in ALL {
            let mut volume = 0.0;
            for tet in sub_tets(nodes) {
                let [a, b, c, d] = tet.map(|i| natural(nodes, i));
                let v = (b - a).dot((c - a).cross(d - a)) / 6.0;
                assert!(v > 1e-3, "{nodes} {tet:?}");
                volume += v;
            }
            let rule = solid::stiffness_rule(kind(nodes));
            let whole: f64 = rule.iter().map(|p| p.1).sum();
            assert!((volume - whole).abs() < 1e-14, "{nodes}");
        }
    }

    #[test]
    fn sub_triangles_look_outward() {
        for nodes in ALL {
            for face in 0..kind(nodes).faces().len() {
                for t in sub_triangles(nodes, face) {
                    let [a, b, c] = t.map(|i| natural(nodes, i));
                    assert!((b - a).cross(c - a).dot(a - centre(nodes)) > 0.0);
                }
            }
        }
    }
}
