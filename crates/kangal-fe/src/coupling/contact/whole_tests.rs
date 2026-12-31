// SPDX-License-Identifier: AGPL-3.0-or-later
//! Both ways to the state of a contact lead to the same one. Design:
//! `docs/design/mesh-connections.md`, "Contact".

use super::timing_tests::seat;
use super::touching::Touching;
use super::*;
use crate::coupling::{ModelOptions, ModelSolution};
use kangal_linsolve::{Coo, SolveError};

fn close(what: &str, a: f64, b: f64, size: f64) {
    assert!((a - b).abs() <= 1e-6 * size, "{what}: {a} {b}");
}

fn same(a: &ModelSolution, b: &ModelSolution) {
    let all = |r: &ModelSolution| -> Vec<f64> {
        let u = r.bodies.iter().flat_map(|b| &b.solution.displacement);
        u.copied().collect()
    };
    let (u, v) = (all(a), all(b));
    let largest = u.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    for (x, y) in u.iter().zip(&v) {
        close("motion", *x, *y, largest);
    }
    let (c, d) = (&a.contacts[0], &b.contacts[0]);
    close("force", c.carried.force[2], d.carried.force[2], 48_000.0);
    close("pressure", c.pressure, d.pressure, c.pressure);
    assert_eq!(c.standing, d.standing);
    for (x, y) in a.bolts.iter().zip(&b.bolts) {
        close("tension", x.tension, y.tension, x.tension);
    }
}

/// A preloaded seat under a load that opens one side of it.
#[test]
fn a_seat_is_the_same_with_and_without_a_full_matrix() {
    let options = ModelOptions::default();
    for law in [
        ContactLaw::Smooth,
        ContactLaw::Friction(0.15),
        ContactLaw::Rough,
    ] {
        let model = seat(3, Some(law));
        let by = |lines| model.solve_by(&options, lines, &mut |_| true).unwrap();
        same(&by(usize::MAX), &by(0));
    }
}

#[test]
fn without_a_full_matrix_a_solution_can_be_stopped_and_refused() {
    let model = seat(2, Some(ContactLaw::Friction(0.15)));
    let small = ModelOptions {
        memory: 1000,
        ..ModelOptions::default()
    };
    let refused = model.solve_by(&small, 0, &mut |_| true);
    assert!(matches!(
        refused,
        Err(crate::coupling::CouplingError::Solve(SolveError::TooLarge(
            _
        )))
    ));
    let stopped = model.solve_by(&ModelOptions::default(), 0, &mut |step| step < 3);
    assert!(matches!(
        stopped,
        Err(crate::coupling::CouplingError::Solve(SolveError::Stopped))
    ));
}

/// The matrix of the nodes that touch is the sum of its parts, and has one
/// structure whatever touches.
#[test]
fn the_added_stiffness_is_that_of_the_lines() {
    let line = |terms: &[(u32, f64)]| Line {
        terms: terms.to_vec(),
        constant: 0.0,
    };
    let across = line(&[(0, 1.0), (4, -0.5)]);
    let along = [line(&[(1, 1.0), (4, 0.25)]), line(&[(2, 2.0)])];
    let nodes = [lines::Lines {
        across: across.clone(),
        along: Some(along.clone()),
        area: 2.0,
    }];
    let bolt = Loosened {
        line: line(&[(3, 1.0), (4, 1.0)]),
        stiffness: 0.5,
    };
    let mut own = Coo::new(5, 5);
    (0..5).for_each(|i| own.push(i, i, 3.0));
    let own = own.to_csr();
    let touching = Touching::new(&nodes, std::slice::from_ref(&bolt), 5);
    let k = [7.0, 5.0, -1.0, 4.0];
    let with = touching.added_to(&own, &[k], true);
    let without = touching.added_to(&own, &[[0.0; 4]], false);
    assert_eq!(with.indices, without.indices);
    let x = [0.3, -1.0, 0.7, 2.0, 1.5];
    let mut got = vec![0.0; 5];
    with.matvec(&x, &mut got);
    let mut want: Vec<f64> = x.iter().map(|x| 3.0 * x).collect();
    across.add_to(2.0 * k[0] * across.of(&x), &mut want);
    let (a, b) = (along[0].of(&x), along[1].of(&x));
    along[0].add_to(2.0 * (k[1] * a + k[2] * b), &mut want);
    along[1].add_to(2.0 * (k[2] * a + k[3] * b), &mut want);
    bolt.line.add_to(-0.5 * bolt.line.of(&x), &mut want);
    for (g, w) in got.iter().zip(&want) {
        assert!((g - w).abs() < 1e-12, "{got:?} {want:?}");
    }
}
