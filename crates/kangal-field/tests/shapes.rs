// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes of bricks, wedges, pyramids and tetrahedra together.

use kangal_field::generate::{box_mixed, box_tet4, linspace, Cell};
use kangal_field::solid::Solid;
use kangal_field::vec3::norm;
use kangal_field::{
    check_elements, check_node_order, check_shapes, element_volumes, node_volumes, ElementSearch,
    ElementType, FieldKind, FieldLocation, FieldMap, MapOptions, Mesh, MeshFault,
};

/// A bar of 4 x 1 x 1 in which all shapes meet.
fn bar() -> Mesh {
    let half = linspace(0.0, 1.0, 2);
    box_mixed(&linspace(0.0, 4.0, 4), &half, &half, |[i, _, _]| {
        [Cell::Brick, Cell::Wedges, Cell::Joint, Cell::Tets][i]
    })
}

#[test]
fn shapes_fit_each_other() {
    for mesh in [bar(), bar().to_parabolic()] {
        assert_eq!(check_node_order(&mesh), Ok(()));
        let types: Vec<_> = mesh.blocks.iter().map(|b| b.ty.linear()).collect();
        let all = [
            ElementType::Hex8,
            ElementType::Wedge6,
            ElementType::Pyramid5,
            ElementType::Tet4,
        ];
        assert_eq!(types, all);
        // Four cells across. A joint has five pyramids and, towards the
        // tetrahedra, two of these.
        let counts: Vec<_> = mesh.blocks.iter().map(|b| b.len()).collect();
        assert_eq!(counts, [4, 8, 20, 32]);

        let volume: f64 = element_volumes(&mesh).iter().sum();
        assert!((volume - 4.0).abs() < 1e-13, "{volume}");
        let by_node: f64 = node_volumes(&mesh).iter().sum();
        assert!((by_node - 4.0).abs() < 1e-13, "{by_node}");

        // A face that finds no partner would add to the skin.
        let elements: Vec<_> = mesh.elements().collect();
        let area = |&(e, f): &(u32, u8)| -> f64 {
            let (_, ty, conn) = elements[e as usize];
            let points = Solid::of(&mesh, ty, conn).face_points(f as usize);
            points.iter().map(|p| norm(p.area)).sum()
        };
        let skin: f64 = mesh.outer_faces().iter().map(area).sum();
        assert!((skin - 18.0).abs() < 1e-12, "{skin}");
    }
}

#[test]
#[should_panic(expected = "do not fit")]
fn a_brick_does_not_go_on_tetrahedra() {
    let one = [0.0, 1.0];
    box_mixed(&[0.0, 1.0, 2.0], &one, &one, |[i, _, _]| {
        [Cell::Brick, Cell::Tets][i]
    });
}

#[test]
fn faults_of_other_shapes_are_named() {
    let mesh = bar();
    let ty = ElementType::Hex8;
    assert_eq!(
        check_elements(&mesh),
        Err(MeshFault::UnsupportedElement { ty })
    );
    let told = MeshFault::UnsupportedElement { ty }.to_string();
    assert!(told.contains("bricks with 8 nodes"), "{told}");
    for block in 0..4 {
        let first: usize = mesh.blocks[..block].iter().map(|b| b.len()).sum();
        let mut turned = mesh.clone();
        turned.blocks[block].conn.swap(1, 2);
        let fault = MeshFault::NotPositive { element: first };
        assert_eq!(check_shapes(&turned), Err(fault), "{block}");

        let mut mixed = mesh.to_parabolic();
        let corners = mixed.blocks[block].ty.corner_count();
        mixed.blocks[block].conn.swap(corners, corners + 1);
        assert_eq!(check_shapes(&mixed), Ok(()));
        let fault = MeshFault::MiddleNodes { element: first };
        assert_eq!(check_node_order(&mixed), Err(fault), "{block}");
    }
}

#[test]
fn a_field_goes_over_to_other_shapes_and_back() {
    let mut mixed = bar();
    mixed.map_nodes(|[x, y, z]| [x, y + 0.1 * x, z - 0.05 * x]);
    let mut tets = box_tet4(
        &linspace(0.0, 4.0, 5),
        &linspace(0.0, 1.0, 3),
        &linspace(0.0, 1.0, 2),
    );
    tets.map_nodes(|[x, y, z]| [x, y + 0.1 * x, z - 0.05 * x]);
    let f = |[x, y, z]: [f64; 3]| 3.0 + x - 2.0 * y + 0.5 * z;
    for (from, to) in [(&mixed, &tets), (&tets, &mixed)] {
        let values: Vec<f64> = from.nodes.iter().map(|p| f(*p)).collect();
        let node = FieldLocation::Node;
        let map = FieldMap::new(from, node, to, node, &MapOptions::new(1e-9)).unwrap();
        let got = map.apply(FieldKind::Scalar, &values).unwrap();
        for (v, p) in got.complete().unwrap().iter().zip(&to.nodes) {
            assert!((v - f(*p)).abs() < 1e-11, "{p:?}: {v}");
        }
    }
}

#[test]
fn a_point_outside_goes_to_the_nearest_face_of_any_shape() {
    for mesh in [bar(), bar().to_parabolic()] {
        let search = ElementSearch::new(&mesh).unwrap();
        // One above each kind of cell, off the lines of the mesh.
        for x in [0.4, 1.3, 2.2, 3.4] {
            let place = search.locate([x, 0.3, 1.5]).unwrap();
            assert!((place.distance - 0.5).abs() < 1e-12, "{x}");
            let mut at = [0.0; 3];
            for (node, w) in search.weights(&place) {
                (0..3).for_each(|k| at[k] += w * mesh.nodes[node as usize][k]);
            }
            let want = [x, 0.3, 1.0];
            assert!((0..3).all(|k| (at[k] - want[k]).abs() < 1e-9), "{at:?}");
        }
    }
}
