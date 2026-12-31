// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bridge of the additive manufacturing benchmark AMB2018-01 of the
//! National Institute of Standards and Technology in nickel alloy 625: 75 mm
//! long, 12 mm high, on twelve legs and a solid end; cut from its plate at
//! the legs, its free end rose by 1.276 mm (Phan et al., Integrating
//! Materials and Manufacturing Innovation 8, 2019).
//!
//! Held against that and against a separate program for the same equations
//! (docs/design/additive.md, "Checks").

use super::never;
use crate::{build, Grid, Material, Plan, Stays};
use glam::DVec3;
use kangal_voxel::Frame;

/// mm, measured.
const ROSE: f64 = 1.276;
/// Where the solid end begins. The pictures of the benchmark show the legs;
/// their distances are not written there, 2 mm between them fit the length.
const END: f64 = 56.0;

fn bridge() -> Grid {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims: [75, 5, 12],
    };
    Grid::of(frame, |p| {
        let wider = (p.z - 5.0).max(0.0);
        let on_leg = (0..4).any(|n| {
            let from = 14.0 * n as f64;
            [[0.0, 5.0], [7.0, 7.5], [9.5, 12.0]]
                .iter()
                .any(|[a, b]| (from + a - wider..=from + b + wider).contains(&p.x))
        });
        // The far end leans out by 45°.
        let end = p.x <= 63.0 + p.z;
        let there = end && (p.x >= END || p.z > 7.0 || on_leg);
        f32::from(u8::from(there))
    })
}

/// How far the free end rises when the legs are cut.
fn rises(strain: f64, yields: Option<f64>) -> f64 {
    let grid = bridge();
    let plan = Plan {
        material: Material {
            young: 207_000.0,
            poisson: 0.278,
            yields,
        },
        strain: [-strain, -strain, 0.0],
        keep: Vec::new(),
    };
    let built = build(&grid, &plan, &mut |_| {}, &never).unwrap();
    let nodes = |i: usize, j: usize, k: usize| i + 76 * (j + 6 * k);
    let kept = (56..=64).flat_map(|i| (0..=5).map(move |j| nodes(i, j, 0)));
    let stays = Stays::At(kept.collect());
    let free = built.release(&grid, &stays, &never).unwrap();
    free.sprung[nodes(0, 2, 12)].z
}

#[test]
fn the_bridge_rises_as_in_the_other_program() {
    for (strain, yields, other) in [
        (0.00371, None, 1.4386),
        (0.01, Some(630.0), 1.0846),
        (0.01, Some(700.0), 1.2710),
    ] {
        let up = rises(strain, yields);
        assert!((up / other - 1.0).abs() < 0.03, "{up} for {other}");
        // Nothing here is fitted to the measurement.
        assert!((up / ROSE - 1.0).abs() < 0.2, "{up} for {ROSE}");
    }
}
