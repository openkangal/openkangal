// SPDX-License-Identifier: AGPL-3.0-or-later
//! What all elements of one shape share: their integration points, how values
//! of the points go on to the nodes, and how those of the corners are read at
//! the points. Design: `docs/design/nonlinear.md`, "Elements".

use super::tensor::{det, inverse};
use crate::conditions::fitted::{linear_at, AtCorners};
use crate::element::balance_rule;
use kangal_field::solid::{node_place, MOST_NODES};
use kangal_field::ElementType;

/// The most points an element has: a brick with 20 nodes and no neighbour.
pub const MOST_POINTS: usize = 27;

/// The local coordinates of the points of a tetrahedron with ten nodes are
/// `NEAR` and once `FAR`: exact for the square of a linear strain.
const NEAR: f64 = 0.138_196_601_125_010_5;
const FAR: f64 = 1.0 - 3.0 * NEAR;

pub(super) struct Kind {
    pub ty: ElementType,
    /// The brick with 20 nodes has all its 27 points instead of 8.
    pub whole: bool,
    pub rule: Vec<([f64; 3], f64)>,
    /// For each node the weights of the points.
    to_nodes: Vec<f64>,
    /// For each point the weights of the corners.
    corners: Vec<AtCorners>,
}

fn points(ty: ElementType, whole: bool) -> Vec<([f64; 3], f64)> {
    match ty {
        ElementType::Tet10 => [
            [NEAR; 3],
            [FAR, NEAR, NEAR],
            [NEAR, FAR, NEAR],
            [NEAR, NEAR, FAR],
        ]
        .map(|p| (p, 1.0 / 24.0))
        .to_vec(),
        _ => balance_rule(ty, whole),
    }
}

/// The weights of `points` in the value at `at` of the linear function that
/// fits them best.
fn linear(points: &[([f64; 3], f64)], at: [f64; 3]) -> Vec<f64> {
    let even = 1.0 / points.len() as f64;
    if points.len() == 1 {
        return vec![1.0];
    }
    let middle: [f64; 3] = std::array::from_fn(|k| points.iter().map(|p| even * p.0[k]).sum());
    let off = |p: &[f64; 3]| -> [f64; 3] { std::array::from_fn(|k| p[k] - middle[k]) };
    let mut square = [[0.0; 3]; 3];
    for (p, _) in points {
        let d = off(p);
        for (row, a) in square.iter_mut().zip(d) {
            row.iter_mut().zip(d).for_each(|(v, b)| *v += a * b);
        }
    }
    let back = inverse(&square, det(&square));
    let arm = off(&at);
    let along = back.map(|row| row[0] * arm[0] + row[1] * arm[1] + row[2] * arm[2]);
    let weight = |(p, _): &([f64; 3], f64)| {
        let d = off(p);
        even + along[0] * d[0] + along[1] * d[1] + along[2] * d[2]
    };
    points.iter().map(weight).collect()
}

impl Kind {
    pub fn new(ty: ElementType, whole: bool) -> Kind {
        let rule = points(ty, whole);
        let nodes = 0..ty.node_count();
        let to_nodes = nodes.flat_map(|n| linear(&rule, node_place(ty, n)));
        Kind {
            ty,
            whole,
            to_nodes: to_nodes.collect(),
            corners: rule.iter().map(|(p, _)| linear_at(ty, *p)).collect(),
            rule,
        }
    }

    /// Values of the points of an element carried on to its nodes, as a linear
    /// function; 0 after the last node.
    pub fn to_nodes<const N: usize>(&self, points: &[[f64; N]]) -> [[f64; N]; MOST_NODES] {
        let mut out = [[0.0; N]; MOST_NODES];
        for (o, weights) in out
            .iter_mut()
            .zip(self.to_nodes.chunks_exact(self.rule.len()))
        {
            for (v, w) in points.iter().zip(weights) {
                (0..N).for_each(|k| o[k] += w * v[k]);
            }
        }
        out
    }

    /// The weights of the corners at point `p`.
    pub fn at_point(&self, p: usize) -> &[f64] {
        &self.corners[p][..self.ty.corner_count()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A linear function comes back from the points at every node, and from
    /// the corners at every point, in every shape.
    #[test]
    fn a_linear_function_goes_there_and_back() {
        let of = |p: [f64; 3]| 2.0 + p[0] - 3.0 * p[1] + 0.5 * p[2];
        for ty in ElementType::ALL {
            for whole in [false, true] {
                let kind = Kind::new(ty, whole);
                assert!(kind.rule.len() <= MOST_POINTS);
                let points: Vec<[f64; 1]> = kind.rule.iter().map(|(p, _)| [of(*p)]).collect();
                let nodes = kind.to_nodes(&points);
                let linear = points.len() > 1;
                for (n, got) in nodes.iter().enumerate().take(ty.node_count()) {
                    let want = if linear {
                        of(node_place(ty, n))
                    } else {
                        points[0][0]
                    };
                    assert!((got[0] - want).abs() < 1e-12, "{ty:?} {n}: {}", got[0]);
                }
                for (p, want) in points.iter().enumerate() {
                    let each = kind.at_point(p).iter().enumerate();
                    let got: f64 = each.map(|(c, w)| w * of(node_place(ty, c))).sum();
                    assert!((got - want[0]).abs() < 1e-12, "{ty:?} {p}: {got}");
                }
            }
        }
    }

    /// The volume in local coordinates.
    #[test]
    fn the_weights_are_the_volume() {
        for ty in ElementType::ALL {
            let want = match ty.linear() {
                ElementType::Hex8 => 8.0,
                ElementType::Wedge6 => 1.0,
                ElementType::Pyramid5 => 4.0 / 3.0,
                _ => 1.0 / 6.0,
            };
            let got: f64 = Kind::new(ty, false).rule.iter().map(|p| p.1).sum();
            assert!((got - want).abs() < 1e-13, "{ty:?}: {got}");
        }
    }
}
