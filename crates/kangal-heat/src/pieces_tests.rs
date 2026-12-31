// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cut of elements with middle nodes keeps volume, faces and nodes.

use super::*;
use crate::HeatMaterial;
use kangal_field::element_volumes;
use kangal_field::generate::{box_mixed, box_tet4, linspace, Cell};

#[test]
fn the_pieces_fill_the_element_and_its_faces() {
    let mut mesh = box_tet4(&[0.0, 2.0, 5.0], &[0.0, 1.0], &[0.0, 3.0]);
    let sides: Vec<(u32, u8)> = (mesh.boundary_faces(0).iter())
        .map(|(e, f)| (*e as u32, *f as u8))
        .collect();
    mesh.side_sets.insert("skin".into(), sides.clone());
    let body = HeatBody {
        name: "Box".into(),
        mesh: Cow::Owned(mesh.to_tet10()),
        material: HeatMaterial::new(1.0),
    };
    let LinearPieces { mesh: small, added } = linear_pieces(&body.mesh).expect("pieces");
    assert!(added.is_empty());
    assert_eq!(small.nodes, body.mesh.nodes);
    let volumes = element_volumes(&small);
    assert_eq!(volumes.len(), 8 * mesh.element_count());
    assert!((volumes.iter().sum::<f64>() - 15.0).abs() < 1e-12);
    // Four small faces for each, and they are the whole skin.
    let mut skin = small.side_sets["skin"].clone();
    assert_eq!(skin.len(), 4 * sides.len());
    let mut outer: Vec<(u32, u8)> = (small.boundary_faces(0).iter())
        .map(|(e, f)| (*e as u32, *f as u8))
        .collect();
    skin.sort_unstable();
    outer.sort_unstable();
    assert_eq!(skin, outer);
}

/// Every shape at once, pushed out of shape: the pieces fill the same room,
/// fit together, make up the whole skin, and an even slope goes on into the
/// new nodes.
#[test]
fn the_pieces_of_all_shapes_fit_together() {
    let half = linspace(0.0, 2.0, 2);
    let kinds = [Cell::Brick, Cell::Wedges, Cell::Joint, Cell::Tets];
    let mut mesh = box_mixed(&linspace(0.0, 4.0, 4), &half, &half, |[i, _, _]| kinds[i]);
    mesh.map_nodes(|[x, y, z]| {
        let bow = x * (4.0 - x) * y * (2.0 - y) * z * (2.0 - z) / 4.0;
        [x + 0.1 * bow, y - 0.08 * bow, z + 0.06 * bow]
    });
    let skin = mesh.outer_faces();
    mesh.side_sets.insert("skin".into(), skin.clone());
    let body = HeatBody {
        name: "Box".into(),
        mesh: Cow::Owned(mesh.to_parabolic()),
        material: HeatMaterial::new(1.0),
    };
    let LinearPieces { mesh: small, added } = linear_pieces(&body.mesh).expect("pieces");
    assert!(small.blocks.iter().all(|b| !b.ty.is_parabolic()));
    assert!((element_volumes(&small).iter().sum::<f64>() - 16.0).abs() < 1e-10);
    // Faces that did not fit would count as skin.
    let mut own = small.side_sets["skin"].clone();
    own.sort_unstable();
    assert_eq!(own.len(), 4 * skin.len());
    assert_eq!(own, small.outer_faces());
    let even = |p: &V3| 3.0 + 2.0 * p[0] - p[1] + 0.5 * p[2];
    let first = body.mesh.nodes.len();
    assert_eq!(small.nodes.len(), first + added.len());
    for (mix, place) in added.iter().zip(&small.nodes[first..]) {
        let value = mix
            .iter()
            .map(|(n, w)| w * even(&body.mesh.nodes[*n as usize]));
        assert!((value.sum::<f64>() - even(place)).abs() < 1e-12);
    }
}
