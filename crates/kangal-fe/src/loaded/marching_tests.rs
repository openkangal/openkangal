// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar bent by a load and let go swings at its natural frequency.

use super::{Marching, Weights};
use crate::loaded::Subject;
use crate::{modes, Material, Problem, Restraint, SolveOptions};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use std::f64::consts::TAU;

fn bar() -> (Mesh, Problem) {
    let mesh = box_tet4(
        &linspace(0.0, 100.0, 13),
        &linspace(0.0, 10.0, 3),
        &linspace(0.0, 5.0, 2),
    )
    .to_tet10();
    let mut problem = Problem::new(Material {
        e: 210_000.0,
        nu: 0.3,
    });
    let held = (0u32..).zip(&mesh.nodes).filter(|(_, p)| p[0] == 0.0);
    for (node, _) in held {
        problem.restraints.extend((0..3).map(|dof| Restraint {
            node,
            dof,
            value: 0.0,
        }));
    }
    (mesh, problem)
}

fn weights(known: usize, step: f64) -> Weights {
    match known {
        1 => (1.0 / step, [1.0 / step, 0.0]),
        _ => (1.5 / step, [2.0 / step, -0.5 / step]),
    }
}

#[test]
fn a_bar_let_go_swings_at_its_own_frequency() {
    let (mesh, problem) = bar();
    let density = 7.85e-9;
    let found = modes(&mesh, &problem, density, 1, &SolveOptions::default()).unwrap();
    let period = TAU / found.modes[0].omega2.sqrt();
    let tip = (mesh.nodes.iter())
        .position(|p| *p == [100.0, 5.0, 5.0])
        .unwrap();
    let mut load = vec![0.0; 3 * mesh.nodes.len()];
    load[3 * tip + 2] = -10.0;
    let subject = Subject::One {
        mesh: &mesh,
        problem: &problem,
    };
    let options = SolveOptions::default();
    let mut m = Marching::new(subject, &[density], &load, options).unwrap();
    let away = m.now()[3 * tip + 2];
    assert!(away < 0.0);
    let step = period / 60.0;
    let none = vec![0.0; load.len()];
    let mut course = vec![away];
    for n in 1..=150 {
        let w = weights(n.min(2), step);
        let expected = m.expected(step)[3 * tip + 2];
        // Asked twice, it says the same.
        let first = m.attempt(w, &load).unwrap();
        let u = m.attempt(w, &none).unwrap();
        assert_ne!(first, u);
        m.accept();
        assert_eq!(m.now(), u);
        let own = u[3 * tip + 2];
        assert!(n < 3 || (expected - own).abs() < 0.03 * away.abs());
        course.push(own);
    }
    let through: Vec<f64> = (course.windows(2).enumerate())
        .filter(|(_, p)| p[0] * p[1] < 0.0)
        .map(|(i, p)| (i as f64 + p[0] / (p[0] - p[1])) * step)
        .collect();
    let own = 2.0 * (through[through.len() - 1] - through[0]) / (through.len() - 1) as f64;
    let late = course[110..].iter().fold(0.0f64, |a, u| a.max(u.abs()));
    println!("{own} of {period}, {late} of {away} left");
    assert!((own / period - 1.0).abs() < 0.01, "{own} {period}");
    // Hardly any of it is lost, and nothing is won.
    assert!(late < 1.02 * away.abs() && late > 0.95 * away.abs());
}
