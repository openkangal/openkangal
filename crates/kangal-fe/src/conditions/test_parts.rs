// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes and helpers of the tests of loads and supports.

use super::Side;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::{Mesh, TET_FACES};

pub(crate) const STEEL: crate::Material = crate::Material { e: 210e3, nu: 0.3 };
/// kg/mm³.
pub(crate) const DENSITY: f64 = 7.85e-6;

/// A box from the origin, its inner nodes moved so that no two elements are
/// alike.
pub(crate) fn block(size: [f64; 3], cells: [usize; 3], parabolic: bool) -> Mesh {
    let [x, y, z] = [0, 1, 2].map(|k| linspace(0.0, size[k], cells[k]));
    let mut mesh = box_tet4(&x, &y, &z);
    let step = [0, 1, 2].map(|k| size[k] / cells[k] as f64);
    for (i, p) in mesh.nodes.iter_mut().enumerate() {
        if (0..3).all(|k| p[k] > 0.01 * step[k] && p[k] < size[k] - 0.01 * step[k]) {
            for k in 0..3 {
                p[k] += 0.2 * step[k] * ((i * (7 + 4 * k)) as f64).sin();
            }
        }
    }
    if parabolic {
        mesh.to_tet10()
    } else {
        mesh
    }
}

/// A sector of a ring around z, from `angles[0]` to `angles[1]` and from
/// z = 0 to `height`, with curved parabolic elements. The node sets are
/// `x0`, `x1` for the inner and outer cylinder, `y0`, `y1` for the ends of
/// the sector, `z0`, `z1` for bottom and top.
pub(crate) fn ring(radii: &[f64], angles: [f64; 2], around: usize, height: f64) -> Mesh {
    let mut mesh = box_tet4(
        radii,
        &linspace(angles[0], angles[1], around),
        &[0.0, height],
    )
    .to_tet10();
    mesh.map_nodes(|[r, t, z]| [r * t.cos(), r * t.sin(), z]);
    mesh
}

/// The boundary faces with all corners in the node set `name`.
pub(crate) fn faces(mesh: &Mesh, name: &str) -> Vec<Side> {
    let set = &mesh.node_sets[name];
    mesh.boundary_faces(0)
        .into_iter()
        .filter(|&(e, f)| {
            let conn = mesh.blocks[0].element(e);
            TET_FACES[f].iter().all(|&k| set.contains(&conn[k]))
        })
        .map(|(e, f)| (e as u32, f as u8))
        .collect()
}

pub(crate) fn node_near(mesh: &Mesh, p: [f64; 3]) -> u32 {
    let far = |q: &[f64; 3]| (0..3).map(|k| (q[k] - p[k]).powi(2)).sum::<f64>();
    let (n, q) = mesh
        .nodes
        .iter()
        .enumerate()
        .min_by(|a, b| far(a.1).total_cmp(&far(b.1)))
        .unwrap();
    assert!(far(q) < 1e-12, "no node at {p:?}");
    n as u32
}

/// Asserts that `got` is `want` to within `tolerance`, absolute.
#[track_caller]
pub(crate) fn near(got: f64, want: f64, tolerance: f64) {
    assert!(
        (got - want).abs() <= tolerance,
        "got {got}, want {want} within {tolerance}"
    );
}

#[track_caller]
pub(crate) fn near3(got: [f64; 3], want: [f64; 3], tolerance: f64) {
    for k in 0..3 {
        assert!(
            (got[k] - want[k]).abs() <= tolerance,
            "got {got:?}, want {want:?} within {tolerance}"
        );
    }
}
