// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triangles with six nodes and sides that may be bent.

use crate::plane::P;

/// Points in each triangle where the material is asked.
pub(super) const POINTS: usize = 6;

/// Their places as shares of the corners, and their weights (D. A. Dunavant,
/// Int. J. Numer. Methods Eng. 21 (1985) 1129, degree 4).
fn rule() -> [([f64; 3], f64); POINTS] {
    const A: f64 = 0.445_948_490_915_965;
    const B: f64 = 0.091_576_213_509_771;
    const WA: f64 = 0.223_381_589_678_011;
    const WB: f64 = 0.109_951_743_655_322;
    let (a, b) = (1.0 - 2.0 * A, 1.0 - 2.0 * B);
    [
        ([a, A, A], WA),
        ([A, a, A], WA),
        ([A, A, a], WA),
        ([b, B, B], WB),
        ([B, b, B], WB),
        ([B, B, b], WB),
    ]
}

fn values([a, b, c]: [f64; 3]) -> [f64; 6] {
    [
        a * (2.0 * a - 1.0),
        b * (2.0 * b - 1.0),
        c * (2.0 * c - 1.0),
        4.0 * a * b,
        4.0 * b * c,
        4.0 * c * a,
    ]
}

/// Along `b` and along `c`, with `a = 1 - b - c`.
fn slopes([a, b, c]: [f64; 3]) -> [P; 6] {
    [
        [1.0 - 4.0 * a, 1.0 - 4.0 * a],
        [4.0 * b - 1.0, 0.0],
        [0.0, 4.0 * c - 1.0],
        [4.0 * (a - b), -4.0 * b],
        [4.0 * c, 4.0 * b],
        [-4.0 * c, 4.0 * (a - c)],
    ]
}

/// A place in a triangle with the functions there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    pub at: P,
    /// mm².
    pub weight: f64,
    pub values: [f64; 6],
    /// 1/mm.
    pub slopes: [P; 6],
}

fn place(nodes: &[P; 6], share: [f64; 3], weight: f64) -> Place {
    let (n, d) = (values(share), slopes(share));
    let mut at = [0.0; 2];
    let mut j = [[0.0; 2]; 2];
    for (i, p) in nodes.iter().enumerate() {
        for k in 0..2 {
            at[k] += n[i] * p[k];
            j[0][k] += d[i][0] * p[k];
            j[1][k] += d[i][1] * p[k];
        }
    }
    let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
    Place {
        at,
        weight: 0.5 * weight * det,
        values: n,
        slopes: d.map(|[b, c]| {
            [
                (j[1][1] * b - j[0][1] * c) / det,
                (j[0][0] * c - j[1][0] * b) / det,
            ]
        }),
    }
}

pub(super) fn places(nodes: &[P; 6]) -> [Place; POINTS] {
    rule().map(|(share, weight)| place(nodes, share, weight))
}

/// At the three corners and in the middle.
pub(super) fn shown(nodes: &[P; 6]) -> [Place; 4] {
    [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0 / 3.0; 3],
    ]
    .map(|share| place(nodes, share, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parabola_is_met_exactly() {
        let c = [[0.0, 0.0], [2.0, 0.3], [0.4, 1.5]];
        let m = |a: P, b: P| [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
        let nodes = [
            c[0],
            c[1],
            c[2],
            m(c[0], c[1]),
            m(c[1], c[2]),
            m(c[2], c[0]),
        ];
        let f = |p: P| 1.0 + p[0] * p[0] - 2.0 * p[0] * p[1] + 3.0 * p[1];
        let mut area = 0.0;
        for q in places(&nodes) {
            area += q.weight;
            let own: f64 = nodes.iter().zip(q.values).map(|(p, n)| f(*p) * n).sum();
            assert!((own - f(q.at)).abs() < 1e-12);
            let mut g = [0.0; 2];
            for (p, s) in nodes.iter().zip(q.slopes) {
                g[0] += f(*p) * s[0];
                g[1] += f(*p) * s[1];
            }
            let known = [2.0 * q.at[0] - 2.0 * q.at[1], 3.0 - 2.0 * q.at[0]];
            assert!((g[0] - known[0]).abs() < 1e-12 && (g[1] - known[1]).abs() < 1e-12);
        }
        assert!((area - 0.5 * (2.0 * 1.5 - 0.3 * 0.4)).abs() < 1e-12);
    }
}
