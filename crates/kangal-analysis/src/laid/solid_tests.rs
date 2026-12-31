// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies in solid elements: which are in one, and a thick strip against its exact
//! solution.

use super::{shares, LaidSolid, OnCell};
use glam::DVec3;
use kangal_composite::failure::Criterion;
use kangal_composite::{typical::typical, Kind, Lamina, PlyMaterial, Stack, Surroundings};
use kangal_fe::directions::Placed;
use kangal_fe::{solve, Problem};
use kangal_field::generate::{box_mixed, linspace, Cell};
use kangal_field::{ElementType, Mesh};
use std::f64::consts::PI;
use std::sync::Arc;

fn near(a: f64, b: f64, part: f64) {
    assert!((a - b).abs() <= part * b.abs(), "{a}, not {b}");
}

/// The part of a brick by its height, of a tetrahedron on its base by the cube.
#[test]
fn elements_know_how_much_of_each_ply_they_hold() {
    let brick = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let own = shares(ElementType::Hex8, &brick, &[0.0, 0.25, 0.5, 1.0]);
    for (a, b) in own.iter().zip([0.25, 0.25, 0.5]) {
        assert!((a - b).abs() < 0.01, "{own:?}");
    }
    let tet = shares(ElementType::Tet4, &[0.0, 0.0, 0.0, 1.0], &[0.0, 0.5, 1.0]);
    assert!((tet[1] - 0.125).abs() < 0.01, "{tet:?}");
    let wedge = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let own = shares(ElementType::Wedge6, &wedge, &[0.0, 0.3, 1.0]);
    assert!((own[0] - 0.3).abs() < 0.01, "{own:?}");
    let pyramid = shares(
        ElementType::Pyramid5,
        &[0.0, 0.0, 0.0, 0.0, 1.0],
        &[0.0, 0.5, 1.0],
    );
    assert!((pyramid[1] - 0.125).abs() < 0.01, "{pyramid:?}");
    // Between two sides, all of it is one ply.
    let own = shares(
        ElementType::Tet10,
        &[0.3, 0.3, 0.6, 0.5],
        &[0.0, 0.3, 0.6, 1.0],
    );
    assert!((own[1] - 1.0).abs() < 1e-9 && own[0] == 0.0 && own[2] == 0.0);
}

/// A strip of 4 by 1, plies at 0, 90 and 0 degrees, each a third.
fn strip(up: usize) -> (Mesh, LaidSolid) {
    let e2 = 6894.76;
    let lamina = Lamina {
        g13: 0.5 * e2,
        g23: 0.2 * e2,
        ..Lamina::new(25.0 * e2, e2, 0.25, 0.5 * e2)
    };
    let ply = PlyMaterial::new("Ply", Kind::OneDirection, 1.0 / 3.0, lamina);
    let mesh = box_mixed(
        &linspace(0.0, 4.0, 12),
        &[0.0, 0.3],
        &linspace(0.0, 1.0, up),
        |_| Cell::Brick,
    )
    .to_parabolic();
    let on = OnCell {
        stack: Stack::of(0, &[0.0, 90.0, 0.0]),
        plies: vec![0, 1, 2],
        up: DVec3::Z,
        zero: DVec3::X,
    };
    let heights = mesh.nodes.iter().map(|p| p[2]).collect();
    let cells = vec![on; mesh.element_count()];
    let laid = LaidSolid::new(&mesh, cells, heights, &[ply], &Surroundings::default()).unwrap();
    (mesh, laid)
}

/// `100 E2 h³ w / (q l⁴)` in the middle of the strip under a load like half a wave,
/// not free to get wider (N. J. Pagano 1969): 2.8875 by the exact states through the
/// thickness, for the contraction 0.5 between 2 and 3 that these shears mean.
fn sag() -> f64 {
    // An element through each ply.
    let (mesh, laid) = strip(3);
    let mut problem = Problem::new(kangal_fe::Material {
        e: 100_000.0,
        nu: 0.25,
    });
    problem.placed = Some(Arc::new(
        Placed::new(&mesh, &laid.stiffness(), None).unwrap(),
    ));
    let hold = |problem: &mut Problem, at: &dyn Fn(&[f64; 3]) -> bool, dof: u8| {
        for (n, _) in mesh.nodes.iter().enumerate().filter(|p| at(p.1)) {
            problem.restraints.push(kangal_fe::Restraint {
                node: n as u32,
                dof,
                value: 0.0,
            });
        }
    };
    hold(&mut problem, &|_| true, 1);
    let ends = |p: &[f64; 3]| p[0] < 1e-9 || p[0] > 4.0 - 1e-9;
    hold(&mut problem, &ends, 2);
    hold(&mut problem, &|p| (p[0] - 2.0).abs() < 1e-9, 0);
    for k in 0..12 {
        let (a, b) = (f64::from(k) / 3.0, f64::from(k + 1) / 3.0);
        // The mean of the wave over the element.
        let wave = |x: f64| (PI * x / 4.0).cos();
        let mean = (wave(a) - wave(b)) * 4.0 / (PI * (b - a));
        problem.traction_on_faces(&mesh, [0.0, 0.0, mean], |p| {
            let inside = |p: &[f64; 3]| p[0] > a - 1e-9 && p[0] < b + 1e-9;
            p.iter().all(|p| p[2] > 1.0 - 1e-9 && inside(p))
        });
    }
    let u = solve(&mesh, &problem).unwrap().displacement;
    let near_middle =
        |p: &[f64; 3]| (p[0] - 2.0).abs() < 1e-9 && p[1].abs() < 1e-9 && (p[2] - 0.5).abs() < 1e-9;
    let n = mesh.nodes.iter().position(near_middle).unwrap();
    100.0 * 6894.76 * u[3 * n + 2] / 4f64.powi(4)
}

#[test]
fn a_thick_strip_bends_as_the_exact_solution() {
    near(sag(), 2.8875, 0.015);
}

/// Pulled alike along the fibres of its first ply, which holds its strength over
/// its stress; a ply across it gives way first.
#[test]
fn each_ply_has_its_own_reserve() {
    let materials = typical();
    let t = materials[0].thickness;
    let mesh = box_mixed(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 2.0 * t], |_| Cell::Brick);
    let on = |angles: &[f64]| OnCell {
        stack: Stack::of(0, angles),
        plies: (7..7 + angles.len()).collect(),
        up: DVec3::Z,
        zero: DVec3::X,
    };
    let laid = |angles: &[f64]| {
        let heights = mesh.nodes.iter().map(|p| p[2]).collect();
        let around = Surroundings::default();
        LaidSolid::new(&mesh, vec![on(angles)], heights, &materials, &around).unwrap()
    };
    // Free to get narrower and thinner, so there is the pull along it alone.
    let l = materials[0].lamina;
    let u: Vec<f64> = (mesh.nodes.iter())
        .flat_map(|p| [1e-3 * p[0], -1e-3 * l.nu12 * p[1], -1e-3 * l.nu12 * p[2]])
        .collect();
    let first = |angles: &[f64]| {
        let all = laid(angles).reserves(&mesh, &u, Criterion::LargestStress);
        all.unwrap()[0].unwrap()
    };
    let along = first(&[0.0, 0.0]);
    let strength = materials[0].strength.unwrap();
    near(along.reserve.factor, strength.pull1 / (1e-3 * l.e1), 1e-6);
    assert_eq!(first(&[0.0, 90.0]).ply, Some(8));
    assert_eq!(laid(&[0.0, 0.0]).mixed(), 0.0);
    assert_eq!(laid(&[0.0, 90.0]).mixed(), 1.0);
}

/// Plies that shrink across their fibres hold each other: the pile takes the strain
/// of a laminate, and that alone leaves no force.
#[test]
fn a_cure_leaves_no_force_in_the_whole() {
    let materials = typical();
    let t = materials[0].thickness;
    let mesh = box_mixed(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 2.0 * t], |_| Cell::Brick);
    let cell = OnCell {
        stack: Stack::of(0, &[0.0, 90.0]),
        plies: vec![0, 1],
        up: DVec3::Z,
        zero: DVec3::X,
    };
    let around = Surroundings {
        warmer: -100.0,
        ..Surroundings::default()
    };
    let heights = mesh.nodes.iter().map(|p| p[2]).collect();
    let laid = LaidSolid::new(&mesh, vec![cell], heights, &materials, &around).unwrap();
    let free = laid.free()[0];
    let own = materials[0].lamina.heat.map(|a| -100.0 * a);
    // Alike both ways, between that along and that across.
    assert!((free[0] - free[1]).abs() < 1e-12);
    assert!(free[0] < own[0].max(own[1]) && free[0] > own[0].min(own[1]));
}
