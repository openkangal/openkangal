// SPDX-License-Identifier: AGPL-3.0-or-later
//! Inner corners, support borders and material borders read off a mesh.

use super::*;
use kangal_field::generate::{box_tet4, linspace};

/// An L: the square from -1 to 1 without its quarter x > 0, y < 0, one
/// layer of `1 / n` thick, `n` cells per unit.
pub(super) fn l_plate(n: usize) -> Mesh {
    let g = linspace(-1.0, 1.0, 2 * n);
    let mut mesh = box_tet4(&g, &g, &[0.0, 1.0 / n as f64]);
    let nodes = std::mem::take(&mut mesh.nodes);
    let conn = std::mem::take(&mut mesh.blocks[0].conn);
    mesh.node_sets.clear();
    let mut new = vec![u32::MAX; nodes.len()];
    for tet in conn.chunks(4) {
        let sum = |k: usize| tet.iter().map(|&i| nodes[i as usize][k]).sum::<f64>();
        if sum(0) > 0.0 && sum(1) < 0.0 {
            continue;
        }
        for &i in tet {
            let id = &mut new[i as usize];
            if *id == u32::MAX {
                *id = mesh.nodes.len() as u32;
                mesh.nodes.push(nodes[i as usize]);
            }
            mesh.blocks[0].conn.push(*id);
        }
    }
    mesh
}

#[test]
fn the_inner_corner_of_an_l_is_found() {
    for mesh in [l_plate(2), l_plate(2).to_tet10()] {
        let found = inner_corners(&mesh, 40.0).unwrap();
        // One edge through the single layer.
        assert_eq!(found.len(), 1);
        assert!((found[0].degrees - 270.0).abs() < 1e-9);
        for n in found[0].nodes {
            let [x, y, _] = mesh.nodes[n as usize];
            assert!(x.abs() < 1e-12 && y.abs() < 1e-12);
        }
    }
    let g = linspace(0.0, 1.0, 2);
    assert!(inner_corners(&box_tet4(&g, &g, &g), 1.0)
        .unwrap()
        .is_empty());
}

/// A quarter ring in two segments: a corner of 45 degrees when the elements
/// are straight, a smooth hole when they are curved.
#[test]
fn a_round_hole_is_no_corner_in_parabolic_elements() {
    let quarter = linspace(0.0, std::f64::consts::FRAC_PI_2, 2);
    let round = |p: [f64; 3]| [p[0] * p[1].cos(), p[0] * p[1].sin(), p[2]];
    let mut straight = box_tet4(&[1.0, 2.0], &quarter, &[0.0, 1.0]);
    let mut curved = straight.to_tet10();
    straight.map_nodes(round);
    curved.map_nodes(round);
    let found = inner_corners(&straight, 40.0).unwrap();
    assert_eq!(found.len(), 1);
    assert!((found[0].degrees - 225.0).abs() < 1e-9);
    assert!(inner_corners(&curved, 40.0).unwrap().is_empty());
}

#[test]
fn causes_name_what_is_at_the_place() {
    let mesh = l_plate(4);
    let held: Vec<u32> = (0..mesh.nodes.len() as u32)
        .filter(|&n| mesh.nodes[n as usize][1] < -1.0 + 1e-9)
        .collect();
    let at = |p: [f64; 3]| causes_at(&mesh, p, 0.1, &held, &[]).unwrap();
    assert_eq!(at([0.0, 0.0, 0.1]), [Cause::InnerCorner { degrees: 270.0 }]);
    assert_eq!(at([-1.0, -1.0, 0.0]), [Cause::SupportBorder]);
    assert!(at([0.5, 1.0, 0.0]).is_empty());

    let block = &mesh.blocks[0];
    let regions: Vec<u32> = (0..block.len())
        .map(|e| {
            let c = block.element(e);
            u32::from(c.iter().map(|&n| mesh.nodes[n as usize][0]).sum::<f64>() > 2.0)
        })
        .collect();
    let found = causes_at(&mesh, [0.5, 1.0, 0.0], 0.1, &held, &regions).unwrap();
    assert_eq!(found, [Cause::MaterialBorder]);
}
