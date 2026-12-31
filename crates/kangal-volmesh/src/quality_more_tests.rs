// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `quality_more`.

use crate::quality::{element_quality, tet10_quality, tet4_quality};
use crate::test_meshes::{add_tet, cube, curved, CORNER};
use glam::DVec3;

fn close(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-5, "{got} instead of {want}");
}

#[test]
fn single_elements_by_hand() {
    let q = tet4_quality(CORNER);
    close(q.edge_to_volume, 1.299_038);
    close(q.condition, 1.224_745);
    close(q.corner_jacobian, 0.707_107);
    // An even triangle of side 1 with the top 0.1 above its middle.
    let r3 = 3f64.sqrt();
    let base = |top: f64| {
        [
            DVec3::ZERO,
            DVec3::X,
            DVec3::new(0.5, r3 / 2.0, 0.0),
            DVec3::new(0.5, r3 / 6.0, top),
        ]
    };
    let q = tet4_quality(base(0.1));
    close(q.aspect_ratio, 4.201_488);
    close(q.edge_to_volume, 4.494_538);
    close(q.condition, 3.920_931);
    close(q.corner_jacobian, 0.209_020);
    // The regular one.
    let q = tet4_quality(base((2.0f64 / 3.0).sqrt()));
    for v in [q.edge_to_volume, q.condition, q.corner_jacobian] {
        close(v, 1.0);
    }
}

#[test]
fn flat_and_inverted_elements_are_the_worst() {
    let [a, b, c, d] = CORNER;
    let inverted = tet4_quality([a, c, b, d]);
    assert_eq!(inverted.condition, f64::INFINITY);
    assert_eq!(inverted.edge_to_volume, f64::INFINITY);
    close(inverted.corner_jacobian, -0.707_107);
    let flat = tet4_quality([a, b, c, (b + c) * 0.3]);
    assert_eq!(flat.condition, f64::INFINITY);
    assert_eq!(flat.corner_jacobian, 0.0);
}

#[test]
fn a_middle_node_is_measured_from_its_chord() {
    let mut moved = [DVec3::ZERO; 6];
    assert_eq!(
        tet10_quality(&curved(CORNER, moved)).middle_offset,
        Some(0.0)
    );
    // The first edge is 1 long.
    moved[0] = DVec3::Y * 0.1;
    close(
        tet10_quality(&curved(CORNER, moved)).middle_offset.unwrap(),
        0.1,
    );
    assert_eq!(tet4_quality(CORNER).middle_offset, None);
}

#[test]
fn neighbours_of_another_size_are_found() {
    let mut mesh = cube(1);
    let even = element_quality(&mesh).unwrap();
    assert!(even.iter().all(|q| (q.size_jump - 1.0).abs() < 1e-9));
    // One that touches nothing, then one over a side of it, three times as
    // high.
    let first = add_tet(&mut mesh, CORNER.map(|p| p + DVec3::splat(9.0)));
    let conn = &mut mesh.blocks[0].conn;
    let [a, b, c]: [u32; 3] = std::array::from_fn(|i| conn[4 * first + i]);
    let below = mesh.nodes.len() as u32;
    conn.extend([a, c, b, below]);
    mesh.nodes.push([9.0, 9.0, 6.0]);
    let q = element_quality(&mesh).unwrap();
    close(q[first].size_jump, 3.0);
    close(q[first + 1].size_jump, 3.0);
    close(q[0].size_jump, 1.0);
}
