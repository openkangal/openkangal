// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cracks put into a mesh: the mesh stays whole, the front is read as it was
//! made, and it grows as the law says (docs/design/cracks.md, "Checked
//! against"). Whole parts are the reference problems of kangal-verify.

mod growing;
mod known_front;
mod putting_in;

use glam::DVec3;
use kangal_crack::{put_in, Asked, Contour, CrackError, Cracked};
use kangal_field::generate::{box_mixed, linspace, Cell};
use kangal_field::Mesh;

/// The box from `lo` to `hi` in cells of about `size`; its face at the lowest
/// z is the side set "bottom".
fn block(lo: DVec3, hi: DVec3, size: f64) -> Mesh {
    block_of(Cell::Tets, lo, hi, size)
}

/// The same with cells of one kind.
fn block_of(cell: Cell, lo: DVec3, hi: DVec3, size: f64) -> Mesh {
    let steps = |a: f64, b: f64| linspace(a, b, ((b - a) / size).round().max(1.0) as usize);
    let (x, y, z) = (steps(lo.x, hi.x), steps(lo.y, hi.y), steps(lo.z, hi.z));
    let mut mesh = box_mixed(&x, &y, &z, |_| cell);
    let sides = mesh.outer_faces().into_iter().filter(|(e, side)| {
        let nodes = mesh.face_nodes(*e as usize, *side as usize);
        let mut nodes = nodes.into_iter().flatten();
        nodes.all(|n| (mesh.nodes[n as usize][2] - lo.z).abs() < 1e-9)
    });
    let sides = sides.collect();
    mesh.side_sets.insert("bottom".into(), sides);
    mesh
}

fn cracked(mesh: &Mesh, contour: &Contour, size: f64) -> Result<Cracked, CrackError> {
    let asked = Asked {
        size,
        most_nodes: 60_000,
        stopped: &|| false,
    };
    put_in(mesh, contour, &asked)
}
