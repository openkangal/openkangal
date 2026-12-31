// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tet4 and Tet10 in barycentric coordinates: shape functions, positions,
//! gradients, the points where the raw flux is sampled and a quadrature with
//! positive weights for the squared error.
//!
//! Design: `docs/design/error-estimate.md`.

use super::{cross, dot};
use kangal_field::{local_slopes, shape_values, ElementType, TET_EDGES};

/// A point of an element in barycentric coordinates.
pub(super) type Bary = [f64; 4];

/// Near and far coordinate of the four Gauss points of a tetrahedron.
const NEAR: f64 = 0.138_196_601_125_010_5;
const FAR: f64 = 0.585_410_196_624_968_5;

/// Where the raw flux is sampled: the points at which the derivatives of the
/// element are most accurate. One for Tet4, four for Tet10.
pub(super) fn sample_points(ty: ElementType) -> &'static [Bary] {
    const ONE: [Bary; 1] = [[0.25; 4]];
    const FOUR: [Bary; 4] = [
        [FAR, NEAR, NEAR, NEAR],
        [NEAR, FAR, NEAR, NEAR],
        [NEAR, NEAR, FAR, NEAR],
        [NEAR, NEAR, NEAR, FAR],
    ];
    match ty {
        ElementType::Tet4 => &ONE,
        _ => &FOUR,
    }
}

/// The place of local node `a`.
pub(super) fn node_place(a: usize) -> Bary {
    let mut l = [0.0; 4];
    if a < 4 {
        l[a] = 1.0;
    } else {
        let (p, q) = TET_EDGES[a - 4];
        l[p] = 0.5;
        l[q] = 0.5;
    }
    l
}

/// Weights that carry the samples of an element to the point `l`: constant
/// for one sample, linear through four.
pub(super) fn sample_weights(points: usize, l: Bary) -> [f64; 4] {
    if points == 1 {
        return [1.0, 0.0, 0.0, 0.0];
    }
    l.map(|x| (x - NEAR) / (FAR - NEAR))
}

/// Fourteen-point rule, exact to degree 5, all weights positive (so a
/// squared error can never come out negative). Weights sum to one.
pub(super) fn rule() -> [(Bary, f64); 14] {
    const A: (f64, f64) = (0.310_885_919_263_300_6, 0.112_687_925_718_015_85);
    const B: (f64, f64) = (0.092_735_250_310_891_23, 0.073_493_043_116_361_95);
    const C: (f64, f64) = (0.045_503_704_125_649_65, 0.042_546_020_777_081_47);
    let mut out = [([0.0; 4], 0.0); 14];
    for k in 0..4 {
        for (row, (a, w)) in [A, B].into_iter().enumerate() {
            let mut l = [a; 4];
            l[k] = 1.0 - 3.0 * a;
            out[4 * row + k] = (l, w);
        }
    }
    for (k, &(p, q)) in TET_EDGES.iter().enumerate() {
        let mut l = [C.0; 4];
        l[p] = 0.5 - C.0;
        l[q] = 0.5 - C.0;
        out[8 + k] = (l, C.1);
    }
    out
}

/// Shape-function values; entries past the element's nodes are zero.
pub(super) fn shape(ty: ElementType, l: Bary) -> [f64; 10] {
    shape_values(ty, &l)
}

/// The position of a point of an element.
pub(super) fn position(nodes: &[[f64; 3]], conn: &[u32], n: &[f64; 10]) -> [f64; 3] {
    let mut x = [0.0; 3];
    for (&id, w) in conn.iter().zip(n) {
        for (x, p) in x.iter_mut().zip(nodes[id as usize]) {
            *x += w * p;
        }
    }
    x
}

/// Shape gradients in space and the Jacobian determinant (six times the
/// volume for a straight element); `None` when the element is inverted.
pub(super) fn gradients(
    ty: ElementType,
    nodes: &[[f64; 3]],
    conn: &[u32],
    l: Bary,
) -> Option<([[f64; 3]; 10], f64)> {
    let dn = local_slopes(ty, &l);
    // Columns of the Jacobian: tangents along the three coordinates.
    let mut t = [[0.0; 3]; 3];
    for (&id, d) in conn.iter().zip(&dn) {
        let x = nodes[id as usize];
        for (t, d) in t.iter_mut().zip(d) {
            for (t, x) in t.iter_mut().zip(x) {
                *t += d * x;
            }
        }
    }
    let dual = [cross(t[1], t[2]), cross(t[2], t[0]), cross(t[0], t[1])];
    let det = dot(t[0], dual[0]);
    if det <= 0.0 || !det.is_finite() {
        return None;
    }
    let mut g = [[0.0; 3]; 10];
    for (g, d) in g.iter_mut().zip(&dn).take(conn.len()) {
        for (i, g) in g.iter_mut().enumerate() {
            *g = (0..3).map(|k| d[k] * dual[k][i]).sum::<f64>() / det;
        }
    }
    Some((g, det))
}
