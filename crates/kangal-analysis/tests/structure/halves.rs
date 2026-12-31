// SPDX-License-Identifier: AGPL-3.0-or-later
//! Half of a part with its plane held as the other half would hold it
//! (docs/design/analysis-options.md, "Half and quarter models").

use crate::parts::{body, cuboid, flat, hold, near, run, STEEL};
use glam::DVec3;
use kangal_analysis::structure::{Load, Structure};
use kangal_analysis::{Axes, Hold};
use kangal_geom::brep::Solid;

const HIGH: f64 = 10.0;

/// The energy of a bar from `from` to 40 under its own weight along `pull`,
/// clamped at its right end and held by `left` at the other.
fn energy(bar: &Solid, from: f64, left: Hold, pull: DVec3) -> f64 {
    let mut own = body("Bar", bar, STEEL, 3.0);
    own.density = Some(7850.0);
    let mut s = Structure {
        bodies: vec![own],
        ..Structure::default()
    };
    let (y, z) = (8.0, HIGH / 2.0);
    let ends = [
        flat(&s, 0, [from, y, z], [-1.0, 0.0, 0.0]),
        flat(&s, 0, [40.0, y, z], [1.0, 0.0, 0.0]),
    ];
    s.restraints = vec![hold(left, vec![ends[0]]), hold(Hold::Clamp, vec![ends[1]])];
    run(&s, &[Load::Gravity { pull }]).unwrap().field.energy
}

/// A weight across the bar is its own mirror image; one along it is its own
/// turned round. Each half has half of the energy.
#[test]
fn two_halves_are_the_whole() {
    let whole = cuboid([-40.0, 0.0, 0.0], [40.0, 16.0, HIGH]);
    let half = cuboid([0.0; 3], [40.0, 16.0, HIGH]);
    let across = Hold::Directions {
        axes: Axes::Turned([DVec3::Y, DVec3::Z, DVec3::X]),
        values: [Some(0.0), Some(0.0), None],
    };
    for (held, pull) in [(Hold::Slide, DVec3::Z), (across, DVec3::X)] {
        let pull = -9_806.65 * pull;
        let all = energy(&whole, -40.0, Hold::Clamp, pull);
        near(
            "two halves",
            2.0 * energy(&half, 0.0, held, pull),
            all,
            5e-3,
        );
    }
}
