// SPDX-License-Identifier: AGPL-3.0-or-later
//! The integration points of a slice: of triangles with six nodes, or for steps
//! in time of the four triangles with three nodes each is cut into. On these a
//! sudden change stays between its neighbours; on the large ones it would swing
//! beyond them.

use super::{Extent, FlatMesh, P2};
use kangal_field::flat::{side_place, FlatFault, Triangle};
use kangal_field::tet::TRIANGLE;

/// How the triangles are taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cut {
    Whole,
    Pieces,
}

/// A place inside. The entries from `count` on are 0.
#[derive(Clone, Copy, Debug)]
pub(super) struct Inner {
    pub body: u32,
    pub count: usize,
    pub nodes: [u32; 6],
    pub n: [f64; 6],
    pub gradient: [P2; 6],
    pub place: P2,
    pub volume: f64,
}

/// A place on a line.
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    pub count: usize,
    pub nodes: [u32; 3],
    pub n: [f64; 3],
    pub area: f64,
}

/// The four pieces by the numbers of the nodes.
const PIECES: [[usize; 3]; 4] = [[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]];

pub(super) fn inner(mesh: &FlatMesh, extent: &Extent, cut: Cut) -> Result<Vec<Inner>, FlatFault> {
    let mut out = Vec::with_capacity(6 * mesh.triangles.len());
    for (t, own) in mesh.triangles.iter().enumerate() {
        let (body, bad) = (mesh.bodies[t], FlatFault::NotPositive { triangle: t });
        let depth = |x: f64| extent.depth(body as usize, x);
        if cut == Cut::Whole {
            for p in mesh.triangle(t).points().ok_or(bad)? {
                out.push(Inner {
                    body,
                    count: 6,
                    nodes: *own,
                    n: p.n,
                    gradient: p.gradient,
                    place: p.place,
                    volume: p.area * depth(p.place[0]),
                });
            }
            continue;
        }
        for piece in PIECES {
            let mut nodes = [0; 6];
            for (to, from) in nodes.iter_mut().zip(piece) {
                *to = own[from];
            }
            let [a, b, c] = piece.map(|k| mesh.nodes[own[k] as usize]);
            let along = [[b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]];
            let det = along[0][0] * along[1][1] - along[0][1] * along[1][0];
            if !(det > 0.0) {
                return Err(bad);
            }
            let second = [along[1][1] / det, -along[1][0] / det];
            let third = [-along[0][1] / det, along[0][0] / det];
            let first = [-second[0] - third[0], -second[1] - third[1]];
            for (l, w) in TRIANGLE {
                let place = [0, 1].map(|k| l[0] * a[k] + l[1] * b[k] + l[2] * c[k]);
                out.push(Inner {
                    body,
                    count: 3,
                    nodes,
                    n: [l[0], l[1], l[2], 0.0, 0.0, 0.0],
                    gradient: [first, second, third, [0.0; 2], [0.0; 2], [0.0; 2]],
                    place,
                    volume: 0.5 * det * w * depth(place[0]),
                });
            }
        }
    }
    Ok(out)
}

/// The points of a named line.
pub(super) fn edges(mesh: &FlatMesh, extent: &Extent, cut: Cut, line: &str) -> Vec<Edge> {
    let mut out = Vec::new();
    for &(t, side) in mesh.sides.get(line).into_iter().flatten() {
        let body = mesh.bodies[t as usize] as usize;
        let shape: Triangle = mesh.triangle(t as usize);
        let nodes = mesh.side_nodes((t, side));
        let mut add = |count: usize, nodes: [u32; 3], p: kangal_field::flat::SidePoint| {
            out.push(Edge {
                count,
                nodes,
                n: p.n,
                area: p.normal[0].hypot(p.normal[1]) * extent.depth(body, p.place[0]),
            });
        };
        if cut == Cut::Whole {
            let points = shape.side(side as usize).into_iter();
            points.for_each(|p| add(3, nodes, p));
            continue;
        }
        let [a, b, m] = nodes;
        for [from, to] in [[a, m], [m, b]] {
            let [p, q] = [from, to].map(|n| mesh.nodes[n as usize]);
            let middle = [0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])];
            // Two points are enough for two straight functions and the radius.
            const X: f64 = 0.577_350_269_189_625_8;
            for s in [0.5 * (1.0 - X), 0.5 * (1.0 + X)] {
                let mut point = side_place(&[p, q, middle], s, 0.5);
                point.n = [1.0 - s, s, 0.0];
                add(2, [from, to, 0], point);
            }
        }
    }
    out
}
