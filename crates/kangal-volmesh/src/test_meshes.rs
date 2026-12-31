// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hand-made meshes for the tests of the measures, the report and the
//! picture. Design: `docs/design/mesh-quality.md`.

use glam::DVec3;
use kangal_field::{generate::box_tet4, Mesh, TET_EDGES, TET_FACES};

/// The corner tet of the unit cube.
pub(crate) const CORNER: [DVec3; 4] = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z];

/// Two edges of length √2 crossing at right angles, `h` apart: flat as `h`
/// goes to zero, though its edges stay as long as they are.
pub(crate) fn sliver(h: f64) -> [DVec3; 4] {
    let s = 0.5f64.sqrt();
    [
        DVec3::new(-s, 0.0, 0.0),
        DVec3::new(s, 0.0, 0.0),
        DVec3::new(0.0, s, h),
        DVec3::new(0.0, -s, h),
    ]
}

/// A parabolic tet on `p` with its middle nodes moved off the edge centres.
pub(crate) fn curved(p: [DVec3; 4], moved: [DVec3; 6]) -> [DVec3; 10] {
    std::array::from_fn(|i| {
        if i < 4 {
            p[i]
        } else {
            let (a, b) = TET_EDGES[i - 4];
            (p[a] + p[b]) * 0.5 + moved[i - 4]
        }
    })
}

/// A cube of `n`³ unit cells, six tets each, elements `6 c .. 6 c + 6` in
/// cell `c = i + n (j + n k)`, with the side sets `x0 x1 y0 y1 z0 z1`.
pub(crate) fn cube(n: usize) -> Mesh {
    let grid: Vec<f64> = (0..=n).map(|i| i as f64).collect();
    let mut mesh = box_tet4(&grid, &grid, &grid);
    for (e, k) in mesh.boundary_faces(0) {
        let c = mesh.blocks[0].element(e);
        let p = TET_FACES[k].map(|i| mesh.nodes[c[i] as usize]);
        for (axis, names) in [["x0", "x1"], ["y0", "y1"], ["z0", "z1"]]
            .iter()
            .enumerate()
        {
            for (name, at) in names.iter().zip([0.0, n as f64]) {
                if p.iter().all(|q| q[axis] == at) {
                    mesh.side_sets
                        .entry(name.to_string())
                        .or_default()
                        .push((e as u32, k as u8));
                }
            }
        }
    }
    mesh
}

/// Add a Tet4 of its own nodes to block 0 and give its number.
pub(crate) fn add_tet(mesh: &mut Mesh, p: [DVec3; 4]) -> usize {
    let first = mesh.nodes.len() as u32;
    mesh.nodes.extend(p.map(|q| q.to_array()));
    mesh.blocks[0].conn.extend(first..first + 4);
    mesh.blocks[0].len() - 1
}

/// Move the middle node of the space diagonal of cell `[i, j, k]` along the
/// diagonal by `d` times its length. The diagonal belongs to the six
/// elements of the cell alone, and each then has a scaled Jacobian of
/// exactly `1 - 4 d`. Gives the number of the first of the six.
pub(crate) fn shift_diagonal(mesh: &mut Mesh, n: usize, cell: [usize; 3], d: f64) -> usize {
    let first = 6 * (cell[0] + n * (cell[1] + n * cell[2]));
    let centre = cell.map(|c| c as f64 + 0.5);
    let node = *mesh.blocks[0]
        .element(first)
        .iter()
        .find(|&&i| mesh.nodes[i as usize] == centre)
        .expect("the middle node of the diagonal");
    mesh.nodes[node as usize] = centre.map(|c| c + d);
    first
}
