// SPDX-License-Identifier: AGPL-3.0-or-later
//! How good the shape of an element is: at each of its corners the volume its
//! three edges span over the product of their lengths, against that of the
//! ideal shape. 1 is best, 0 flat, below 0 turned over. Design:
//! `docs/design/nonlinear.md`, "Elements put right".

use kangal_field::solid::node_place;
use kangal_field::ElementType;

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn span([a, b, c]: [V3; 3]) -> f64 {
    a[0] * (b[1] * c[2] - b[2] * c[1])
        + a[1] * (b[2] * c[0] - b[0] * c[2])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
}

fn length(v: V3) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// A corner with the three its edges lead to, right-handed.
struct Corner {
    at: usize,
    to: [usize; 3],
}

/// The corners of a type that have three edges, and what the ideal shape has
/// there. The tip of a pyramid has four and is held by the others.
pub(super) struct Corners {
    pub ty: ElementType,
    corners: Vec<Corner>,
    ideal: f64,
}

impl Corners {
    pub fn of(ty: ElementType) -> Corners {
        let place = |n: usize| node_place(ty, n);
        let mut corners = Vec::new();
        for at in 0..ty.corner_count() {
            let to = ty.edges().iter().filter_map(|&(a, b)| match at {
                _ if a == at => Some(b),
                _ if b == at => Some(a),
                _ => None,
            });
            let to: Vec<usize> = to.collect();
            let [a, b, c] = to[..] else { continue };
            let edges = [a, b, c].map(|n| sub(place(n), place(at)));
            // Local coordinates are right-handed in every type.
            let to = if span(edges) > 0.0 {
                [a, b, c]
            } else {
                [a, c, b]
            };
            corners.push(Corner { at, to });
        }
        // Of even edges: a cube; a triangle with a square side; a corner of
        // a tetrahedron, and of the base of a pyramid.
        let ideal = match ty.linear() {
            ElementType::Hex8 => 1.0,
            ElementType::Wedge6 => 0.75f64.sqrt(),
            _ => 0.5f64.sqrt(),
        };
        Corners { ty, corners, ideal }
    }

    /// The least of the corners of the element with the nodes `conn`.
    pub fn least(&self, conn: &[u32], places: &[V3]) -> f64 {
        let place = |n: usize| places[conn[n] as usize];
        let mut least = f64::INFINITY;
        for c in &self.corners {
            let edges = c.to.map(|n| sub(place(n), place(c.at)));
            let size = edges.iter().map(|e| length(*e)).product::<f64>();
            let own = span(edges) / size / self.ideal;
            if !(own >= least) {
                least = own;
            }
        }
        if least.is_nan() {
            f64::NEG_INFINITY
        } else {
            least
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_shapes_are_best_and_flat_ones_nothing() {
        let half = 0.5f64.sqrt();
        let root = 0.75f64.sqrt();
        let square = [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
        let up = |p: V3| [p[0], p[1], p[2] + 1.0];
        let cube: Vec<V3> = square.into_iter().chain(square.map(up)).collect();
        let triangle = [[0.0; 3], [1.0, 0.0, 0.0], [0.5, root, 0.0]];
        let wedge = triangle.into_iter().chain(triangle.map(up)).collect();
        let tip = [0.5, root / 3.0, (2.0f64 / 3.0).sqrt()];
        let tet = triangle.into_iter().chain([tip]).collect();
        let pyramid = square.into_iter().chain([[0.5, 0.5, half]]).collect();
        let all: [(ElementType, Vec<V3>); 4] = [
            (ElementType::Hex8, cube),
            (ElementType::Wedge6, wedge),
            (ElementType::Tet4, tet),
            (ElementType::Pyramid5, pyramid),
        ];
        for (ty, mut places) in all {
            let conn: Vec<u32> = (0..places.len() as u32).collect();
            let corners = Corners::of(ty);
            let least = corners.least(&conn, &places);
            assert!((least - 1.0).abs() < 1e-12, "{ty:?}: {least}");
            places.iter_mut().for_each(|p| p[2] = 0.0);
            assert!(corners.least(&conn, &places) < 1e-12, "{ty:?}");
        }
    }
}
