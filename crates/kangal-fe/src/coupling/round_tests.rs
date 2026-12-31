// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sliding tie on a round face. Design:
//! `docs/design/mesh-connections.md`, "Tied faces".

use super::test_parts::{block, SOFT};
use super::vec3::{cross, norm, sub, V3};
use super::*;
use crate::Problem;
use std::f64::consts::FRAC_PI_2;

const RADII: [f64; 3] = [10.0, 20.0, 30.0];

/// A quarter of a ring from `lo` to `hi`: a block along r, angle and z that
/// is bent round. Its sets are `x0`, `x1` inside and outside, `y0`, `y1` on
/// the planes of symmetry.
fn quarter(lo: f64, hi: f64, n: [usize; 3]) -> kangal_field::Mesh {
    let mut mesh = block([lo, 0.0, 0.0], [hi, FRAC_PI_2, 4.0], n, true);
    for p in &mut mesh.nodes {
        *p = [p[0] * p[1].cos(), p[0] * p[1].sin(), p[2]];
    }
    mesh
}

/// Two rings of one material, the inner one under pressure, whose meshes do
/// not match, with elements `times` smaller.
fn rings(pressure: f64, times: usize) -> Model {
    let mut model = Model::default();
    for (name, i, n) in [("Inner", 0, [3, 7, 2]), ("Outer", 1, [3, 5, 1])] {
        let mesh = quarter(RADII[i], RADII[i + 1], n.map(|n| n * times));
        let mut problem = Problem::new(SOFT);
        problem
            .restrain_set(&mesh, "y0", [false, true, false], 0.0)
            .unwrap();
        problem
            .restrain_set(&mesh, "y1", [true, false, false], 0.0)
            .unwrap();
        problem
            .restrain_set(&mesh, "z0", [false, false, true], 0.0)
            .unwrap();
        if i == 0 && pressure != 0.0 {
            problem.pressure_on_side_set(&mesh, "x0", pressure).unwrap();
        }
        model.body(name, mesh, problem);
    }
    let radial = |mesh: &kangal_field::Mesh, sign: f64| -> NodeNormals {
        let at = |p: &V3| (p[0].hypot(p[1]) - RADII[1]).abs() < 1e-6;
        (0u32..)
            .zip(&mesh.nodes)
            .filter(|(_, p)| at(p))
            .map(|(n, p)| (n, [sign * p[0] / RADII[1], sign * p[1] / RADII[1], 0.0]))
            .collect()
    };
    let mut tie = Tie::new(
        "Fit",
        FaceRef::new(0, "x1"),
        FaceRef::new(1, "x0"),
        TieKind::Sliding,
    );
    tie.normals = [
        radial(&model.bodies[0].mesh, 1.0),
        radial(&model.bodies[1].mesh, -1.0),
    ];
    model.ties.push(tie);
    model
}

/// Lamé: the pressure between the rings is that of one thick ring. The worst
/// node comes to it as the elements get smaller; it does not stay behind.
#[test]
fn an_even_widening_presses_evenly() {
    let [a, b, c] = RADII.map(|r| r * r);
    let want = 10.0 * a / (c - a) * (c / b - 1.0);
    let [coarse, fine] = [1, 2].map(|times| {
        let r = rings(10.0, times).solve().unwrap();
        let of = |body: &BodySolution| -> Vec<f64> {
            let pressed = body.pressure.iter().filter(|p| **p > 0.0);
            pressed.map(|p| (p / want - 1.0).abs()).collect()
        };
        let off: Vec<f64> = r.bodies.iter().flat_map(of).collect();
        assert!(off.len() > 100 * times, "{}", off.len());
        let worst = off.iter().copied().fold(0.0, f64::max);
        let mean = off.iter().sum::<f64>() / off.len() as f64;
        println!("on pressure {times}: worst {worst:.5}, mean {mean:.5}");
        worst
    });
    assert!(fine < 0.01 && fine < 0.5 * coarse, "{coarse} {fine}");
}

/// Turning the outer ring about the axis takes no force: its supports on the
/// planes of symmetry are taken away and it is turned at one node.
#[test]
fn rings_turn_in_each_other_freely() {
    let mut model = rings(0.0, 1);
    let turn = [0.0, 0.0, 1e-3];
    let mesh = model.bodies[1].mesh.clone();
    let problem = &mut model.bodies[1].problem;
    problem.restraints.retain(|r| r.dof == 2);
    let find = |at: V3| {
        let near = |p: &V3| sub(*p, at).iter().all(|d| d.abs() < 1e-9);
        mesh.nodes.iter().position(near).unwrap() as u32
    };
    let corner = find([RADII[2], 0.0, 0.0]);
    let value = cross(turn, [RADII[2], 0.0, 0.0])[1];
    (problem.restraints).push(crate::Restraint {
        node: corner,
        dof: 1,
        value,
    });
    model.bodies[1].floats = false;
    let r = model.solve();
    // The tie alone holds the ring in its plane.
    let r = r.unwrap();
    // About the places the nodes have once the gaps are closed.
    let ring = &r.bodies[1];
    let mut worst = (0.0, [0.0; 3], [0.0; 3]);
    for (p, u) in (ring.mesh.nodes.iter()).zip(ring.solution.displacement.chunks(3)) {
        let off = norm(sub([u[0], u[1], u[2]], cross(turn, *p)));
        assert!(off.is_finite(), "{p:?}: {u:?}");
        if off > worst.0 {
            worst = (off, *p, [u[0], u[1], u[2]]);
        }
    }
    let (off, p, u) = worst;
    println!("on turning: at most {off:.3e} mm off, at {p:?}, which moves {u:?}");
    assert!(off < 2e-6, "{off:e} at {p:?}: {u:?}");
}
