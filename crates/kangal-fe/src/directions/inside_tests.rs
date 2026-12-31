// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars inside a body and coats on it against sums by hand.

use super::{Coat, Inside, InsideError, Rod};
use crate::directions::Placed;
use crate::{solve, Material, Problem};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use std::sync::Arc;

fn near(a: f64, b: f64, part: f64) {
    assert!((a - b).abs() <= part * b.abs(), "{a}, not {b}");
}

const STONE: Material = Material {
    e: 30_000.0,
    nu: 0.2,
};

fn placed(mesh: &Mesh, m: Material, rods: &[Rod], coats: &[Coat]) -> Placed {
    let d = m.d_matrix();
    let all = vec![d; mesh.element_count()];
    let inside = Inside::new(mesh, &|_| d, rods, coats).unwrap();
    let own = Placed::new(mesh, &all, None).unwrap();
    own.with_inside(Arc::new(inside))
}

/// One tetrahedron with a bar from (1,1,1) to (4,3,2): a strain alike everywhere
/// stretches it by 0.0010714286, and the energy and the force on a node follow.
#[test]
fn a_bar_in_a_tetrahedron_follows_its_strain() {
    let mut mesh = box_tet4(&[0.0, 10.0], &[0.0, 10.0], &[0.0, 10.0]);
    mesh.nodes = vec![
        [0.0; 3],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
    ];
    mesh.side_sets.clear();
    mesh.node_sets.clear();
    mesh.blocks.truncate(1);
    mesh.blocks[0].conn = vec![0, 1, 2, 3];
    let rod = Rod {
        line: vec![[1.0, 1.0, 1.0], [4.0, 3.0, 2.0]],
        area: 2.0,
        young: 200_000.0,
    };
    // Without a contraction the body has the modulus 30000 every way.
    let body = Material {
        e: 30_000.0,
        nu: 0.0,
    };
    let own = placed(&mesh, body, std::slice::from_ref(&rod), &[]);
    let e = [[1.0, 0.5, 0.0], [0.5, -0.3, 0.2], [0.0, 0.2, 0.4]].map(|r| r.map(|v| v * 1e-3));
    let u: Vec<f64> = (mesh.nodes.iter())
        .flat_map(|p| e.map(|row| row[0] * p[0] + row[1] * p[1] + row[2] * p[2]))
        .collect();
    let inside = own.inside().unwrap();
    let strains = inside.strains(0, &u);
    assert_eq!(strains.len(), 1);
    near(strains[0].2, 0.001_071_428_6, 1e-7);
    near(inside.energy(&mesh, &u), 0.730_195_893_1, 1e-8);
    let mut ke = vec![0.0; 144];
    inside.add_to(0, &mut ke);
    let force = |r: usize| (0..12).map(|c| ke[12 * r + c] * u[c]).sum::<f64>();
    for (r, want) in [-175.247014, -116.831343, -58.415671]
        .into_iter()
        .enumerate()
    {
        near(force(r), want, 1e-7);
        let all: f64 = (0..4).map(|n| force(3 * n + r)).sum();
        assert!(all.abs() < 1e-9);
    }
    let out = Rod {
        line: vec![[1.0, 1.0, 1.0], [1.0, 1.0, 30.0]],
        ..rod
    };
    let d = body.d_matrix();
    let refused = Inside::new(&mesh, &|_| d, &[out], &[]);
    assert!(matches!(refused, Err(InsideError::Outside { rod: 0, .. })));
}

/// The pull on the end `x1` of a block of 200 x 400 for a strain of 0.001.
fn pulled(rods: &[Rod], coats: &dyn Fn(&Mesh) -> Vec<Coat>) -> f64 {
    let line = |l: f64, n: usize| linspace(0.0, l, n);
    let mesh = box_tet4(&line(400.0, 3), &line(200.0, 2), &line(400.0, 3));
    let mut problem = Problem::new(STONE);
    problem
        .restrain_set(&mesh, "x0", [true, false, false], 0.0)
        .unwrap();
    problem
        .restrain_set(&mesh, "x1", [true, false, false], 0.4)
        .unwrap();
    // Free to get thinner.
    problem
        .restrain_set(&mesh, "y0", [false, true, false], 0.0)
        .unwrap();
    problem
        .restrain_set(&mesh, "z0", [false, false, true], 0.0)
        .unwrap();
    problem.placed = Some(Arc::new(placed(&mesh, STONE, rods, &coats(&mesh))));
    let found = solve(&mesh, &problem).unwrap();
    let end = mesh.node_sets["x1"].iter();
    end.map(|n| found.reaction[3 * *n as usize]).sum()
}

/// 1000 mm² of bars in 80000 mm²: the modulus is 32125.
#[test]
fn a_column_with_bars_is_as_stiff_as_its_section() {
    let rod = |y: f64, z: f64| Rod {
        line: vec![[0.0, y, z], [400.0, y, z]],
        area: 500.0,
        young: 200_000.0,
    };
    let none = |_: &Mesh| Vec::new();
    near(pulled(&[], &none), 30_000.0 * 80.0, 1e-9);
    let both = [rod(61.0, 90.0), rod(140.0, 311.0)];
    // Where a bar leaves an element, a piece of it counts for the one its middle is in.
    near(pulled(&both, &none), 32_125.0 * 80.0, 2e-4);
}

/// A coat that contracts as the body does carries its section too.
#[test]
fn a_coat_pulls_with_the_body() {
    let coat = |mesh: &Mesh| {
        vec![Coat {
            faces: (mesh.outer_faces().into_iter())
                .filter(|(e, f)| {
                    let conn = mesh.element(*e as usize);
                    let own = mesh.element_type(*e as usize).faces()[usize::from(*f)];
                    let high = |k: &usize| mesh.nodes[conn[*k] as usize][2] > 399.9;
                    own.iter().all(high)
                })
                .collect(),
            thickness: 2.0,
            young: 70_000.0,
            poisson: STONE.nu,
        }]
    };
    let want = 30_000.0 * 80.0 + 70_000.0 * 2.0 * 200.0 * 1e-3;
    near(pulled(&[], &coat), want, 1e-9);
}
