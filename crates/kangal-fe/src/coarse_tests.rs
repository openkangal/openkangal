// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the middle nodes of unusable elements take from their corners.

use super::*;
use kangal_field::generate::box_tet4;

/// A node that is nowhere takes the mean of the ends, never NaN.
#[test]
fn a_node_that_is_no_number_puts_none_into_the_coarse_space() {
    let mut mesh = box_tet4(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 1.0]).to_tet10();
    let conn = mesh.blocks[0].element(0).to_vec();
    mesh.nodes[conn[4] as usize] = [f64::NAN; 3];
    let w = weights(&mesh, ElementType::Tet10, &conn, 0);
    assert_eq!(w.parts.iter().sum::<f64>(), 1.0);
    assert_eq!(w.off, f64::MAX);
}
