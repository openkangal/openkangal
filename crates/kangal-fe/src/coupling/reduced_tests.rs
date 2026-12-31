// SPDX-License-Identifier: AGPL-3.0-or-later
//! The iterative solution of joined meshes against the factor. Design:
//! `docs/design/mesh-connections.md`, "Large models".

use crate::coupling::test_parts::{block, SOFT};
use crate::coupling::{FaceRef, ModeRequest, Model, ModelOptions, Section, Tie, TieKind};
use crate::{Material, Problem};

const STEEL: Material = Material {
    e: 210_000.0,
    nu: 0.3,
};

/// Two plates whose meshes do not match, joined by a tie and a bolt; the
/// lower one is held at a side, the upper one loaded on top.
fn plates(kind: TieKind) -> Model {
    let mut model = Model::default();
    let lower = block([0.0; 3], [12.0, 8.0, 2.0], [6, 4, 2], true);
    let mut problem = Problem::new(STEEL);
    problem.restrain_set(&lower, "x0", [true; 3], 0.0).unwrap();
    model.body("Lower", lower, problem);
    let upper = block([2.0, 1.0, 2.0], [11.0, 7.0, 5.0], [5, 3, 2], true);
    let mut problem = Problem::new(SOFT);
    problem
        .force_on_side_set(&upper, "z1", [30.0, 10.0, -50.0])
        .unwrap();
    model.body("Upper", upper, problem);
    let faces = [FaceRef::new(0, "z1"), FaceRef::new(1, "z0")];
    let [first, second] = faces;
    model.ties.push(Tie::new("Seat", first, second, kind));
    let ends = [FaceRef::new(1, "z1"), FaceRef::new(0, "z0")];
    model
        .bolt_between("Bolt", ends, Section::round(2.0), STEEL, Some(100.0))
        .unwrap();
    model
}

fn options(direct_nodes: usize) -> ModelOptions<'static> {
    ModelOptions {
        direct_nodes,
        ..ModelOptions::default()
    }
}

#[test]
fn both_ways_give_the_same_displacements() {
    for kind in [TieKind::Bonded, TieKind::Sliding] {
        let model = plates(kind);
        let solve = |direct| model.solve_with(&options(direct), &mut |_| true).unwrap();
        let (factor, iterated) = (solve(usize::MAX), solve(0));
        assert!((iterated.bolts[0].tension / factor.bolts[0].tension - 1.0).abs() < 1e-7);
        for (a, b) in factor.bodies.iter().zip(&iterated.bodies) {
            let (a, b) = (&a.solution.displacement, &b.solution.displacement);
            let largest = a.iter().fold(0.0f64, |m, x| m.max(x.abs()));
            for (a, b) in a.iter().zip(b) {
                assert!((a - b).abs() < 1e-7 * largest, "{kind:?}: {a} {b}");
            }
        }
    }
}

#[test]
fn both_ways_give_the_same_modes() {
    let model = plates(TieKind::Bonded);
    let request = ModeRequest {
        densities: &[7.85e-9, 2.7e-9],
        count: 4,
        free: &[],
        stress: None,
    };
    let modes = |direct| model.modes(&request, &options(direct)).unwrap().modes;
    for (a, b) in modes(usize::MAX).iter().zip(modes(0)) {
        assert!((a.omega2 / b.omega2 - 1.0).abs() < 1e-7);
    }
}
