// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steps found from their error, held against a flow whose course is known.

use crate::{
    blocks, solve_march, ByError, Case, Fluid, March, Marched, Mesh, Options, Start, Time, Watch,
    Watched,
};
use glam::DVec3;
use std::f64::consts::TAU;

const N: usize = 32;

fn room() -> Mesh {
    blocks([N, N, 1], [true, true, true], |p| {
        DVec3::new(TAU * p.x, TAU * p.y, 0.1 * p.z)
    })
}

/// Taylor and Green's eddies for 2 s, viscosity 0.1.
fn ran(mesh: &Mesh, march: &March, moments: &mut Vec<f64>) -> Marched {
    let fluid = Fluid {
        density: 1.0,
        viscosity: 0.1,
        conductivity: 1.0,
        heat_capacity: 1.0,
        expansion: 0.0,
    };
    let start = Start {
        velocity: (mesh.centre.iter())
            .map(|c| DVec3::new(c.x.sin() * c.y.cos(), -c.x.cos() * c.y.sin(), 0.0))
            .collect(),
        pressure: (mesh.centre.iter())
            .map(|c| 0.25 * ((2.0 * c.x).cos() + (2.0 * c.y).cos()))
            .collect(),
        ..Start::default()
    };
    let options = Options {
        rounds: 30,
        tolerance: 1e-7,
        time: Some(Time {
            step: 0.05,
            steps: 40,
        }),
        watched: vec![Watched::Speed(DVec3::new(0.5 * TAU, 0.25 * TAU, 0.05))],
        start: Some(start),
        ..Options::default()
    };
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let mut keep = |at, _| moments.push(at);
    solve_march(
        mesh,
        &Case::new(fluid),
        &options,
        &mut watch,
        march,
        &mut keep,
    )
    .unwrap()
}

/// They die away as `exp(-2 nu t)`, however long the steps are; the finer the error, the more
/// steps. The moments are met to the digit.
#[test]
fn eddies_die_away_with_steps_that_are_found() {
    let mesh = room();
    let size = |u: &[DVec3]| u.iter().map(|u| u.length_squared()).sum::<f64>().sqrt();
    let first = (mesh.centre.iter())
        .map(|c| DVec3::new(c.x.sin() * c.y.cos(), -c.x.cos() * c.y.sin(), 0.0))
        .collect::<Vec<_>>();
    let mut steps = Vec::new();
    for tolerance in [1e-3, 1e-4] {
        let march = March {
            by_error: Some(ByError {
                tolerance,
                crossed: 5.0,
            }),
            keep: vec![0.7, 1.3, 2.0],
            means_from: Some(1.0),
            ..March::default()
        };
        let mut moments = Vec::new();
        let out = ran(&mesh, &march, &mut moments);
        println!("{tolerance}: {} steps, {} thrown", out.steps, out.thrown);
        assert_eq!(moments, [0.7, 1.3, 2.0]);
        assert!(out.flow.converged && out.forced == 0);
        let left = size(&out.flow.velocity) / size(&first);
        assert!((left / (-0.4f64).exp() - 1.0).abs() < 0.01, "{left}");
        // The mean over the last second: (exp(-0.2) - exp(-0.4)) / 0.2.
        let mean = size(&out.means.unwrap().flow.velocity) / size(&first);
        let exact = ((-0.2f64).exp() - (-0.4f64).exp()) / 0.2;
        assert!((mean / exact - 1.0).abs() < 0.02, "{mean} {exact}");
        steps.push(out.steps);
    }
    assert!(steps[1] > steps[0], "{steps:?}");
}

/// Even steps go as ever, with the moments asked for.
#[test]
fn even_steps_hand_on_their_moments() {
    let march = March {
        keep: vec![0.5, 1.0, 1.5, 2.0],
        ..March::default()
    };
    let mut moments = Vec::new();
    let out = ran(&room(), &march, &mut moments);
    assert_eq!((out.steps, moments.len()), (40, 4));
    assert!(out.means.is_none() && (out.longest - 0.05).abs() < 1e-15);
    assert!((moments[1] - 1.0).abs() < 1e-12);
    // The place lies where the eddies are fastest along x.
    let speeds: Vec<f64> = out.flow.rounds.iter().map(|r| r.watched[0]).collect();
    assert!(speeds.windows(2).all(|v| v[1] < v[0]), "{speeds:?}");
}
