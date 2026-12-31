// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shape functions of a face with three or four sides, with or without
//! middle nodes, as loads, contacts and ties take them. Design:
//! `docs/design/element-shapes.md`, "Faces".
//!
//! Coordinates begin at the first corner. On a triangle they reach 1 at the
//! second and the last one and add up to 1 at most; on a face with four sides
//! both go from 0 to 1.

/// The most nodes a face has: corners first, then the middles of its sides, the
/// first after the first corner.
pub(crate) const FACE_NODES: usize = 8;

/// The functions and their slopes along both coordinates.
pub(crate) type FaceFunctions = ([f64; FACE_NODES], [[f64; 2]; FACE_NODES]);

/// How many corners a face with `count` nodes has.
pub(crate) fn face_corners(count: usize) -> usize {
    match count {
        3 | 6 => 3,
        _ => 4,
    }
}

/// The flat pieces a face with so many corners is cut into, in its
/// coordinates.
pub(crate) fn face_halves(corners: usize) -> &'static [[[f64; 2]; 3]] {
    const TRIANGLE: [[[f64; 2]; 3]; 1] = [[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]];
    const SQUARE: [[[f64; 2]; 3]; 2] = [
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        [[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    ];
    match corners {
        3 => &TRIANGLE,
        _ => &SQUARE,
    }
}

/// Of a face with `count` nodes (3, 6, 4 or 8); 0 after the last one.
pub(crate) fn face_functions(count: usize, [u, v]: [f64; 2]) -> FaceFunctions {
    let mut n = [0.0; FACE_NODES];
    let mut dn = [[0.0; 2]; FACE_NODES];
    let corners = face_corners(count);
    if corners == 3 {
        let l = [1.0 - u - v, u, v];
        let dl = [[-1.0, -1.0], [1.0, 0.0], [0.0, 1.0]];
        for i in 0..3 {
            if count == 3 {
                (n[i], dn[i]) = (l[i], dl[i]);
                continue;
            }
            n[i] = l[i] * (2.0 * l[i] - 1.0);
            dn[i] = dl[i].map(|d| (4.0 * l[i] - 1.0) * d);
            let j = (i + 1) % 3;
            n[3 + i] = 4.0 * l[i] * l[j];
            dn[3 + i] = [0, 1].map(|k| 4.0 * (l[i] * dl[j][k] + l[j] * dl[i][k]));
        }
        return (n, dn);
    }
    // The two functions along each coordinate: 1 at its beginning, at its end.
    let (a, b) = ([1.0 - u, u], [1.0 - v, v]);
    let slope = [-1.0, 1.0];
    for (i, (p, q)) in [(0, 0), (1, 0), (1, 1), (0, 1)].into_iter().enumerate() {
        n[i] = a[p] * b[q];
        dn[i] = [slope[p] * b[q], a[p] * slope[q]];
    }
    if count == 4 {
        return (n, dn);
    }
    let (bow_u, bow_v) = (4.0 * u * (1.0 - u), 4.0 * v * (1.0 - v));
    let (by_u, by_v) = (4.0 - 8.0 * u, 4.0 - 8.0 * v);
    n[4] = bow_u * b[0];
    dn[4] = [by_u * b[0], -bow_u];
    n[5] = a[1] * bow_v;
    dn[5] = [bow_v, a[1] * by_v];
    n[6] = bow_u * b[1];
    dn[6] = [by_u * b[1], bow_u];
    n[7] = a[0] * bow_v;
    dn[7] = [-bow_v, a[0] * by_v];
    for side in 0..4 {
        for corner in [side, (side + 1) % 4] {
            n[corner] -= 0.5 * n[4 + side];
            (0..2).for_each(|k| dn[corner][k] -= 0.5 * dn[4 + side][k]);
        }
    }
    (n, dn)
}

/// The coordinates of node `node` of a face with `count` nodes.
pub(crate) fn face_node_place(count: usize, node: usize) -> [f64; 2] {
    const SQUARE: [[f64; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    const TRIANGLE: [[f64; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
    let corners: &[[f64; 2]] = match face_corners(count) {
        3 => &TRIANGLE,
        _ => &SQUARE,
    };
    match node.checked_sub(corners.len()) {
        None => corners[node],
        Some(k) => {
            let (a, b) = (corners[k], corners[(k + 1) % corners.len()]);
            [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_are_one_at_their_node_and_have_their_slopes() {
        for count in [3, 4, 6, 8] {
            for node in 0..count {
                let n = face_functions(count, face_node_place(count, node)).0;
                for (i, n) in n.iter().enumerate() {
                    let want = if i == node { 1.0 } else { 0.0 };
                    assert!((n - want).abs() < 1e-14, "{count} {node} {i}");
                }
            }
            let (p, h) = ([0.3, 0.2], 1e-6);
            let (n, dn) = face_functions(count, p);
            assert!((n.iter().sum::<f64>() - 1.0).abs() < 1e-14);
            for k in 0..2 {
                let (mut low, mut high) = (p, p);
                low[k] -= h;
                high[k] += h;
                let ends = [low, high].map(|p| face_functions(count, p).0);
                for i in 0..FACE_NODES {
                    let slope = (ends[1][i] - ends[0][i]) / (2.0 * h);
                    assert!((slope - dn[i][k]).abs() < 1e-8, "{count} {i} {k}");
                }
            }
        }
    }
}
