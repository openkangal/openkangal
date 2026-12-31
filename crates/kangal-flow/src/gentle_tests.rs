// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the ways to carry a flow eat of a wave, against the closed formula.

use crate::{blocks, solve_march, Case, Fluid, March, Mesh, Options, Start, Time, Watch};
use glam::DVec3;
use std::f64::consts::TAU;

/// Cells in the wave, and steps while it goes on by its length.
const CELLS: usize = 8;
const STEPS: usize = 160;

/// The part of its energy a wave loses over one of its lengths, once the first step is
/// forgotten.
fn lost(upstream: Option<f64>) -> f64 {
    let mesh: Mesh = blocks([CELLS, 1, 1], [true; 3], |p| p);
    let fluid = Fluid {
        density: 1.0,
        viscosity: 1e-12,
        conductivity: 1.0,
        heat_capacity: 1.0,
        expansion: 0.0,
    };
    let velocity = (mesh.centre.iter()).map(|c| DVec3::new(1.0, 0.01 * (TAU * c.x).sin(), 0.0));
    let options = Options {
        rounds: 60,
        tolerance: 1e-11,
        time: Some(Time {
            step: 1.0 / STEPS as f64,
            steps: 2 * STEPS,
        }),
        upstream,
        start: Some(Start {
            velocity: velocity.collect(),
            ..Start::default()
        }),
        ..Options::default()
    };
    let march = March {
        keep: vec![1.0, 2.0],
        ..March::default()
    };
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let mut left = Vec::new();
    let mut keep = |_, flow: crate::Flow| {
        left.push(flow.velocity.iter().map(|u| u.y * u.y).sum::<f64>());
    };
    let case = Case::new(fluid);
    solve_march(&mesh, &case, &options, &mut watch, &march, &mut keep).unwrap();
    1.0 - left[1] / left[0]
}

/// `1 - exp(-b n (1 - cos(2 pi / n))^2)`, with 0.0002 more from steps of the second order.
#[test]
fn a_wave_loses_what_the_formula_says() {
    let n = CELLS as f64;
    let own = |b: f64| 1.0 - (-b * n * (1.0 - (TAU / n).cos()).powi(2)).exp();
    assert!((own(1.0) - 0.4966).abs() < 1e-4 && (own(0.05) - 0.0337).abs() < 1e-4);
    // As ever a laminar flow takes two thirds from upstream.
    for (upstream, b) in [(None, 2.0 / 3.0), (Some(1.0), 1.0), (Some(0.05), 0.05)] {
        let found = lost(upstream);
        println!("{upstream:?}: {found:.5}, by hand {:.5}", own(b));
        assert!((found - own(b)).abs() < 0.01 * own(b) + 4e-4, "{found}");
    }
}

/// Without a part from upstream only the steps take energy.
#[test]
fn the_plain_half_keeps_a_wave() {
    assert!(lost(Some(0.0)).abs() < 5e-4);
}

#[test]
fn a_steady_flow_has_no_eddies_to_keep() {
    let mesh = blocks([4, 1, 1], [true; 3], |p| p);
    let options = Options {
        upstream: Some(0.05),
        ..Options::default()
    };
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let case = Case::new(Fluid::AIR);
    let steady = crate::solve(&mesh, &case, &options, &mut watch);
    assert!(matches!(steady, Err(crate::FlowError::BadInput(_))));
}
