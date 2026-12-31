// SPDX-License-Identifier: AGPL-3.0-or-later
//! The coarse space of parabolic elements for the iterative solution: the
//! functions of the same elements without middle nodes and with straight
//! sides, as values at all the nodes. Design:
//! `docs/design/simulation-core.md`, "Iterative solution".

use crate::conditions::fitted::CORNERS;
use crate::element::{solid_of, straight};
use crate::system::Held;
use kangal_field::solid::functions;
use kangal_field::{ElementType, Mesh};
use kangal_linsolve::{Block, Prolongation};

/// The corners a mid-side node takes its value from, and how much of each.
#[derive(Clone, Copy)]
struct Weights {
    corners: [u32; CORNERS],
    parts: [f64; CORNERS],
    /// How far the node lies from the middle of its edge, in parts.
    off: f64,
}

/// The corner nodes of a mesh and what the other nodes take from them.
///
/// A mid-side node off the middle of its edge (on a curved face) gets the
/// linear function of one element beside it at the place where the node
/// really is, not the mean of the two ends: only so does a rotation of the
/// part, which strains nothing, stay one in the coarse space.
pub(crate) struct Corners {
    /// The number of each corner node among them.
    number: Vec<Option<u32>>,
    mid: Vec<Option<Weights>>,
    pub count: usize,
}

impl Corners {
    pub fn of(mesh: &Mesh) -> Corners {
        let n = mesh.nodes.len();
        let mut out = Corners {
            number: vec![None; n],
            mid: vec![None; n],
            count: 0,
        };
        for (_, ty, conn) in mesh.elements() {
            let corners = ty.corner_count();
            for &c in &conn[..corners] {
                out.number[c as usize].get_or_insert_with(|| {
                    out.count += 1;
                    out.count as u32 - 1
                });
            }
            for (k, &node) in conn[corners..].iter().enumerate() {
                let found = weights(mesh, ty, conn, k);
                let best = &mut out.mid[node as usize];
                if best.is_none_or(|b| found.off < b.off) {
                    *best = Some(found);
                }
            }
        }
        out
    }

    /// The number of a corner node; `None` for a mid-side one.
    pub fn number(&self, node: usize) -> Option<u32> {
        self.number[node]
    }

    /// The corner nodes that move `node`, each with its part.
    pub fn parents(&self, node: usize) -> impl Iterator<Item = (usize, f64)> {
        let own = match (self.number[node], self.mid[node]) {
            (Some(_), _) => Weights {
                corners: [node as u32; CORNERS],
                parts: std::array::from_fn(|i| if i == 0 { 1.0 } else { 0.0 }),
                off: 0.0,
            },
            (None, Some(w)) => w,
            (None, None) => Weights {
                corners: [0; CORNERS],
                parts: [0.0; CORNERS],
                off: 0.0,
            },
        };
        (own.corners.into_iter().zip(own.parts))
            .filter(|(_, part)| *part != 0.0)
            .map(|(c, part)| (c as usize, part))
    }
}

/// How the corner nodes move all the nodes, in the axes of each and without
/// the held directions.
pub(crate) fn prolongation(mesh: &Mesh, held: &Held) -> Prolongation {
    let corners = Corners::of(mesh);
    let mut out = Prolongation::new(corners.count);
    for i in 0..mesh.nodes.len() {
        let number = |c: usize| corners.number(c).expect("a corner node");
        out.push((corners.parents(i)).map(|(c, part)| (number(c), turned(held, i, c, part))));
    }
    out
}

/// The parts of the corners of element `conn` in its middle node `k`.
fn weights(mesh: &Mesh, ty: ElementType, conn: &[u32], k: usize) -> Weights {
    let count = ty.corner_count();
    let mut corners = [conn[0]; CORNERS];
    corners[..count].copy_from_slice(&conn[..count]);
    let (a, b) = ty.edges()[k];
    let mut middle = Weights {
        corners,
        parts: [0.0; CORNERS],
        off: 0.0,
    };
    middle.parts[a] = 0.5;
    middle.parts[b] = 0.5;
    if straight(ty, &mesh.nodes, conn, k) {
        return middle;
    }
    let node = conn[count + k];
    let parts = linear_parts(mesh, ty, conn, node);
    let off = (parts.iter().zip(middle.parts))
        .map(|(p, m)| (p - m).abs())
        .fold(0.0, f64::max);
    // The largest of numbers of which one is none is still a number.
    if off < 1.0 && parts.iter().all(|p| p.is_finite()) {
        Weights {
            corners,
            parts,
            off,
        }
    } else {
        // A flat tetrahedron (or NaN): the mean is the better guess.
        middle.off = f64::MAX;
        middle
    }
}

/// The linear functions of the corners at the place of `node`; no number where
/// there is none.
fn linear_parts(mesh: &Mesh, ty: ElementType, conn: &[u32], node: u32) -> [f64; CORNERS] {
    let mut parts = [0.0; CORNERS];
    if ty.is_tet() {
        // Each part is the volume with the node in the place of that corner.
        let own = [0, 1, 2, 3].map(|i| conn[i]);
        let whole = mesh.tet_volume(own);
        for (i, part) in parts.iter_mut().enumerate().take(4) {
            let mut c = own;
            c[i] = node;
            *part = mesh.tet_volume(c) / whole;
        }
        return parts;
    }
    let linear = solid_of(ty, &mesh.nodes, conn).linear();
    match linear.find(mesh.nodes[node as usize]) {
        Some(p) => parts.copy_from_slice(&functions(linear.ty, p).n[..CORNERS]),
        None => parts = [f64::NAN; CORNERS],
    }
    parts
}

/// `part` of the motion of corner `c` in the axes of node `i`, both without
/// their held directions.
fn turned(held: &Held, i: usize, c: usize, part: f64) -> Block {
    let axes = |node: usize| {
        held.axes
            .get(&(node as u32))
            .map_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], |a| {
                a.rows
            })
    };
    let (to, from) = (axes(i), axes(c));
    std::array::from_fn(|e| {
        let (r, s) = (e / 3, e % 3);
        if held.fixed[3 * i + r] || held.fixed[3 * c + s] {
            return 0.0;
        }
        let along: f64 = (0..3).map(|x| to[r][x] * from[s][x]).sum();
        part * along
    })
}

#[cfg(test)]
#[path = "coarse_tests.rs"]
mod tests;
