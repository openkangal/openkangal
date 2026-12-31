// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the mesh checks: orientation, node ids and middle node order.

use kangal_field::{
    check_elements, check_node_order,
    generate::{box_tet4, thin_ball},
    tet::Tet,
    ElementBlock, ElementType, Mesh, MeshFault,
};

fn one_tet10() -> Mesh {
    let mut m = Mesh {
        nodes: vec![
            [0.0, 0.0, 0.0],
            [3.0, 0.2, 0.0],
            [0.5, 2.0, 0.1],
            [0.3, 0.4, 1.0],
        ],
        ..Mesh::default()
    };
    m.blocks.push(ElementBlock {
        ty: ElementType::Tet4,
        conn: vec![0, 1, 2, 3],
    });
    m.to_tet10()
}

/// Every order of `ids`.
fn orders(ids: &[u32]) -> Vec<Vec<u32>> {
    if ids.is_empty() {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for i in 0..ids.len() {
        let mut rest = ids.to_vec();
        let first = rest.remove(i);
        for mut o in orders(&rest) {
            o.insert(0, first);
            out.push(o);
        }
    }
    out
}

#[test]
fn only_the_right_order_of_middle_nodes_passes() {
    let good = one_tet10();
    let mut passed = Vec::new();
    for order in orders(&[4, 5, 6, 7, 8, 9]) {
        let mut m = good.clone();
        m.blocks[0].conn[4..].copy_from_slice(&order);
        match check_node_order(&m) {
            Ok(()) => passed.push(order),
            Err(e) => assert_eq!(e, MeshFault::MiddleNodes { element: 0 }),
        }
    }
    assert_eq!(passed, vec![vec![4, 5, 6, 7, 8, 9]]);
}

#[test]
fn a_quarter_circle_edge_is_no_fault() {
    let mut m = one_tet10();
    // Move the middle of edge 01 out by the rise of a quarter circle.
    m.nodes[4][1] -= 0.207 * 3.0;
    assert_eq!(check_node_order(&m), Ok(()));
}

#[test]
fn faults_are_named() {
    let good = box_tet4(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 1.0]);
    assert_eq!(check_elements(&good), Ok(()));
    assert_eq!(check_elements(&Mesh::default()), Err(MeshFault::NoElements));

    let mut m = good.clone();
    m.blocks[0].conn.swap(4, 5);
    assert_eq!(
        check_elements(&m),
        Err(MeshFault::NotPositive { element: 1 })
    );
    let mut m = good.clone();
    m.blocks[0].conn[9] = 8;
    assert_eq!(
        check_elements(&m),
        Err(MeshFault::UnknownNode { element: 2 })
    );
    let mut m = good.clone();
    m.nodes[3][1] = f64::NAN;
    assert_eq!(
        check_elements(&m),
        Err(MeshFault::BadCoordinate { node: 3 })
    );
    let mut m = good.clone();
    m.blocks[0].conn.pop();
    assert_eq!(check_elements(&m), Err(MeshFault::BrokenBlock { block: 0 }));
    let mut m = good;
    m.blocks[0].ty = ElementType::Hex8;
    assert_eq!(
        check_elements(&m),
        Err(MeshFault::UnsupportedElement {
            ty: ElementType::Hex8
        })
    );
}

/// However coarse, its elements stand the right way out at all their points, and
/// the finer, the better they fill the eighth of the ball: `pi / 6 (r2³ - r1³)`.
#[test]
fn a_thin_ball_is_sound_at_every_fineness() {
    for (cells, off) in [(1, 0.01), (2, 1e-3), (4, 1e-4), (6, 1e-5)] {
        let mesh = thin_ball(100.0, 1.0, cells);
        let volume = |e| Tet::of(&mesh, e).volume().expect("an element that stands");
        let whole: f64 = (0..mesh.element_count()).map(volume).sum();
        let want = std::f64::consts::PI / 6.0 * (100.5f64.powi(3) - 99.5f64.powi(3));
        println!("{cells} cells: {:.5}", whole / want);
        assert!((whole / want - 1.0).abs() < off, "{cells}: {whole}, {want}");
    }
}
