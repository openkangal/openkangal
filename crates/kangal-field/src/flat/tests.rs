// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh of a slice: numbering, bent sides, faults.

use super::generate::rectangle;
use super::*;
use crate::generate::linspace;
use std::f64::consts::PI;

fn even(_: [usize; 2]) -> u32 {
    0
}

/// A quarter of a ring from the radius 1 to 2: `x` of the grid is the radius
/// and `y` the angle.
fn quarter(n: usize) -> FlatMesh {
    let mut mesh = rectangle(
        &linspace(1.0, 2.0, n),
        &linspace(0.0, 0.5 * PI, 2 * n),
        even,
    );
    mesh.map_nodes(|[r, a]| [r * a.cos(), r * a.sin()]);
    mesh
}

fn area(mesh: &FlatMesh, of: impl Fn(P2) -> f64) -> f64 {
    let points = (0..mesh.triangles.len()).flat_map(|t| mesh.triangle(t).points().unwrap());
    points.map(|p| p.area * of(p.place)).sum()
}

#[test]
fn slopes_are_those_of_the_values() {
    let mut x = [0, 1, 2, 3, 4, 5].map(|n| {
        let [_, b, c] = Triangle::node(n);
        [2.0 * b + 0.3 * c, 1.5 * c]
    });
    x[4] = [1.3, 0.9];
    let shape = Triangle::new(x);
    let p = shape.at([0.2, 0.5, 0.3]).unwrap();
    // The gradient of the place itself is one, that of a constant none.
    for k in 0..2 {
        for i in 0..2 {
            let sum: f64 = (0..6).map(|a| x[a][k] * p.gradient[a][i]).sum();
            assert!((sum - f64::from(u8::from(i == k))).abs() < 1e-14);
        }
        let none: f64 = p.gradient.iter().map(|g| g[k]).sum();
        assert!(none.abs() < 1e-14);
    }
    for node in 0..6 {
        let n = Triangle::functions(Triangle::node(node));
        assert!((0..6).all(|a| n[a] == f64::from(u8::from(a == node))));
    }
}

/// The area by the triangles and by the line round them (Green's theorem).
#[test]
fn bent_sides_close_round_the_area() {
    let mesh = quarter(2);
    let mut round = 0.0;
    let mut sum = [0.0; 2];
    for own in mesh.sides.values() {
        for &(t, side) in own {
            for p in mesh.triangle(t as usize).side(side as usize) {
                round += 0.5 * (p.place[0] * p.normal[0] + p.place[1] * p.normal[1]);
                (0..2).for_each(|k| sum[k] += p.normal[k]);
            }
        }
    }
    assert!((area(&mesh, |_| 1.0) - round).abs() < 1e-14);
    assert!(sum.iter().all(|s| s.abs() < 1e-14), "{sum:?}");
    // The arcs are parabolas: the area nears 3 pi / 4 with the fourth power.
    let off = |n: usize| (area(&quarter(n), |_| 1.0) - 0.75 * PI).abs();
    assert!(off(4) < off(2) / 14.0, "{} {}", off(2), off(4));
}

#[test]
fn the_volume_of_a_round_body() {
    let mesh = rectangle(&linspace(0.0, 3.0, 3), &[0.0, 2.0], even);
    let round = Extent::Round;
    let volume = area(&mesh, |p| round.depth(0, p[0]));
    assert!((volume - 18.0 * PI).abs() < 1e-12);
    let on_axis = mesh.on_axis().iter().filter(|on| **on).count();
    assert_eq!(on_axis, 3);
    assert_eq!(mesh.check_round(), Ok(()));
}

#[test]
fn a_mesh_from_corners() {
    // Two triangles, one of them clockwise, and a point of no use.
    let points = [[0.0, 0.0], [9.0, 9.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let corners = [[0, 2, 3], [0, 4, 3]];
    let line = |name: &str, chain: &[u32]| (name.to_string(), chain.to_vec());
    let lines = [line("low", &[0, 2]), line("cut", &[3, 0])];
    let mesh = FlatMesh::new(&points, &corners, &[0, 1], &lines).unwrap();
    assert_eq!(mesh.nodes.len(), 9);
    assert_eq!(mesh.body_count(), 2);
    assert_eq!(mesh.sides["cut"], [(0, 2)]);
    assert_eq!(mesh.line_nodes("low").unwrap().len(), 3);
    assert_eq!(mesh.pieces().1, 1);
    assert!((area(&mesh, |_| 1.0) - 1.0).abs() < 1e-15);

    let bad = |lines: &[_]| FlatMesh::new(&points, &corners, &[0, 1], lines).unwrap_err();
    let name = "far".to_string();
    assert_eq!(
        bad(&[line("far", &[2, 4])]),
        FlatFault::BadSide { name: name.clone() }
    );
    assert_eq!(bad(&[line("far", &[0, 1])]), FlatFault::BadSide { name });
}

#[test]
fn faults_are_named() {
    let good = rectangle(&[0.0, 1.0], &[0.0, 1.0], even);
    let mut mesh = good.clone();
    mesh.map_nodes(|[x, y]| [x - 0.5, y]);
    assert_eq!(mesh.check(), Ok(()));
    assert!(matches!(
        mesh.check_round(),
        Err(FlatFault::OverAxis { .. })
    ));
    let mut mesh = good.clone();
    mesh.triangles[1].swap(0, 1);
    assert_eq!(mesh.check(), Err(FlatFault::NotPositive { triangle: 1 }));
    let mut mesh = good.clone();
    mesh.nodes.push([5.0, 5.0]);
    assert_eq!(mesh.check(), Err(FlatFault::Alone { node: 9 }));
    let mut mesh = good;
    mesh.bodies.pop();
    assert_eq!(mesh.check(), Err(FlatFault::Bodies));
    assert_eq!(FlatMesh::default().check(), Err(FlatFault::NoTriangles));
}
