// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies with material axes, straight and round a line, against central
//! differences on moved nodes, every solution made anew
//! (docs/design/adjoint.md, "Proof").

use super::*;
use crate::conditions::test_parts::{block, faces, node_near};
use crate::conditions::vector::dot;
use crate::directions::{turned_stiffness, Placed};
use crate::{solve_and, FeError, Material, Problem, SolveOptions};
use kangal_linsolve::never;
use std::sync::Arc;

/// Layers of glass fibres: stiff along 1, less along 2 and 3, MPa.
const OWN: [[f64; 6]; 6] = [
    [40_000.0, 4_000.0, 4_000.0, 0.0, 0.0, 0.0],
    [4_000.0, 11_000.0, 5_000.0, 0.0, 0.0, 0.0],
    [4_000.0, 5_000.0, 11_000.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 3_000.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 4_500.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 4_500.0],
];
/// The strain it takes without stress along x, y and z.
const FREE: [f64; 6] = [2e-4, 9e-4, 7e-4, 0.0, 0.0, 3e-4];
/// The line the round axes go about.
const POINT: [f64; 3] = [2.0, -3.0, 0.0];
const STEPS: [f64; 3] = [1e-3, 3e-4, 1e-4];

fn straight() -> [[f64; 6]; 6] {
    let (s, c) = 0.5f64.sin_cos();
    turned_stiffness(&OWN, [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]])
}

/// Axis 1 round the line along z, 2 along it, 3 away from it.
fn round(mesh: &Mesh) -> Round {
    let block = &mesh.blocks[0];
    let of = |e: usize| {
        let mut p = [0.0; 3];
        for n in &block.element(e)[..4] {
            (0..3).for_each(|k| p[k] += 0.25 * mesh.nodes[*n as usize][k]);
        }
        let (x, y) = (p[0] - POINT[0], p[1] - POINT[1]);
        let far = x.hypot(y);
        let (x, y) = (x / far, y / far);
        turned_stiffness(&OWN, [[-y, x, 0.0], [0.0, 0.0, 1.0], [x, y, 0.0]])
    };
    Round {
        stiffness: (0..block.len()).map(of).collect(),
        point: POINT,
        direction: [0.0, 0.0, 1.0],
    }
}

fn problem(mesh: &Mesh, is_round: bool) -> Problem {
    let count = mesh.blocks[0].len();
    let placed = match is_round {
        true => Placed::new(mesh, &round(mesh).stiffness, None),
        false => {
            let free = vec![FREE; mesh.nodes.len()];
            Placed::new(mesh, &vec![straight(); count], Some(&free))
        }
    };
    let placed = placed.unwrap();
    let mut out = Problem::new(Material {
        e: 10_000.0,
        nu: 0.3,
    });
    let pull = traction(mesh);
    let mut forces = pull;
    if placed.is_strained() {
        let own = placed.free_load(mesh).unwrap();
        forces.iter_mut().zip(own).for_each(|(a, b)| *a += b);
    }
    out.loads = crate::conditions::LoadVector::of(mesh, forces)
        .unwrap()
        .to_loads();
    out.placed = Some(Arc::new(placed));
    out.restrain_set(mesh, "x0", [true; 3], 0.0).unwrap();
    out
}

fn acting(mesh: &Mesh, is_round: bool) -> Acting {
    let mut out = Acting::default();
    out.faces.push(FaceLoad {
        sides: faces(mesh, "x1"),
        push: Push::Force([200.0, -30.0, -80.0]),
    });
    if !is_round {
        let d = straight();
        out.warming.by_axes = d.map(|row| row.iter().zip(FREE).map(|(d, e)| d * e).sum());
    }
    out
}

fn traction(mesh: &Mesh) -> Vec<f64> {
    let sides = faces(mesh, "x1");
    // Even over an end that may be bent by the movement of its nodes.
    let unit = crate::conditions::traction(mesh, &sides, |_| [1.0, 0.0, 0.0]).unwrap();
    let area: f64 = unit.values().iter().sum();
    let force = [200.0, -30.0, -80.0].map(|f| f / area);
    let own = crate::conditions::traction(mesh, &sides, |_| force).unwrap();
    own.values().to_vec()
}

#[test]
fn results_of_a_body_with_axes_follow_its_nodes() {
    for parabolic in [true, false] {
        for is_round in [false, true] {
            let mesh = block([6.0, 2.0, 2.0], [3, 2, 2], parabolic);
            for stressed in [false, true] {
                follows(&mesh, is_round, stressed);
            }
        }
    }
}

#[track_caller]
fn follows(mesh: &Mesh, is_round: bool, stressed: bool) {
    let tip = 3 * node_near(mesh, [6.0, 2.0, 2.0]) as usize;
    let elastic = straight();
    const LARGEST: f64 = 100.0;
    let smooth = |mesh: &Mesh, u: &[f64]| {
        let (acting, round) = (acting(mesh, is_round), round(mesh));
        let state = State {
            mesh,
            elastic: &elastic,
            round: is_round.then_some(&round),
            acting: &acting,
            displacement: u,
        };
        smooth_stress(&state, LARGEST, None, &never).unwrap()
    };
    let value = |mesh: &Mesh| {
        let u = crate::solve(mesh, &problem(mesh, is_round)).unwrap();
        match stressed {
            true => smooth(mesh, &u.displacement).mean,
            false => u.displacement[tip + 1],
        }
    };
    let mut own = None;
    let mut then = |u: &[f64]| {
        let mut way = vec![0.0; u.len()];
        way[tip + 1] = 1.0;
        if stressed {
            way = own.insert(smooth(mesh, u)).by_motion.clone();
        }
        Ok::<_, FeError>(way)
    };
    let asked = problem(mesh, is_round);
    let options = SolveOptions::default();
    let (solution, w) = solve_and(mesh, &asked, &options, &mut then).unwrap();
    let (acting, round) = (acting(mesh, is_round), round(mesh));
    let state = State {
        mesh,
        elastic: &elastic,
        round: is_round.then_some(&round),
        acting: &acting,
        displacement: &solution.displacement,
    };
    let mut slopes = by_place(&state, &w, Terms::Balance, &never).unwrap();
    let mut scale = 1.0;
    if let Some(own) = &own {
        for (a, b) in slopes.iter_mut().zip(&own.by_place) {
            (0..3).for_each(|k| a[k] += b[k]);
        }
        // The slopes are those of the largest stress, not of the mean.
        scale = own.mean / LARGEST;
    }
    let way: Vec<[f64; 3]> = (0..mesh.nodes.len())
        .map(|i| [7.0, 11.0, 13.0].map(|k| (k * i as f64).sin()))
        .collect();
    let told: f64 = slopes.iter().zip(&way).map(|(s, w)| dot(*s, *w)).sum();
    let told = scale * told;
    for h in STEPS {
        let at = |h: f64| {
            let mut mesh = mesh.clone();
            for (p, w) in mesh.nodes.iter_mut().zip(&way) {
                (0..3).for_each(|k| p[k] += h * w[k]);
            }
            value(&mesh)
        };
        let seen = (at(h) - at(-h)) / (2.0 * h);
        let room = (2e-4 + 4000.0 * h * h) * seen.abs();
        assert!(
            (told - seen).abs() <= room,
            "round {is_round}, stress {stressed}: {told} for {seen} at {h}"
        );
    }
}
