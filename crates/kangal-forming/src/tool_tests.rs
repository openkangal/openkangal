// SPDX-License-Identifier: AGPL-3.0-or-later
//! The nearest place on a tool.

use crate::limits;
use crate::shapes::{cup_tools, near};
use crate::tool::Surface;
use glam::DVec3;

#[test]
fn a_die_is_met_on_its_flat_its_edge_and_its_wall() {
    let tools = cup_tools([16.5, 5.0], [17.65, 5.0], [16.8, 40.0]);
    let die = Surface::new(&tools[1], 2.0).unwrap();
    let from = |radius: f64, z: f64| {
        let at = DVec3::new(radius * 0.8, radius * 0.6, z);
        die.near(at)
    };
    // Below the flat ring.
    let flat = from(30.0, -0.5).unwrap();
    near(flat.distance, 0.5, 1e-9);
    assert!(flat.away.z < -0.999);
    // Half a millimetre inside the material.
    near(from(30.0, 0.4).unwrap().distance, -0.4, 1e-9);
    // Half way around the edge, from the middle of the edge outwards.
    let out = 5.6 / 2f64.sqrt();
    let edge = from(22.65 - out, 5.0 - out).unwrap();
    near(edge.distance, 0.6, 0.05);
    // At the wall, inside the hole.
    let wall = from(17.0, 20.0).unwrap();
    near(wall.distance, 0.65, 0.02);
    assert!(wall.away.x < -0.7);
    // Out of reach, and past the rim.
    assert!(from(30.0, -3.0).is_none());
    assert!(from(40.8, 0.0).is_none());
    assert_eq!(die.heights(1.0), [0.0, 60.0]);
}

/// The limit of a straight pull, of a stretch across nothing and of one both
/// ways.
#[test]
fn the_limit_is_that_of_hill_and_swift() {
    near(limits::limit(0.2, -0.5), 0.4, 1e-12);
    near(limits::limit(0.2, 0.0), 0.2, 1e-12);
    near(limits::limit(0.2, 1.0), 0.2, 1e-12);
    near(limits::used(0.2, 0.1, 0.0), 0.5, 1e-12);
    let curve = limits::curve(0.2);
    assert!(curve.windows(2).all(|w| w[1][0] > w[0][0]));
    // A strip that is only pulled is not pressed.
    assert_eq!(limits::pressed(1.0, 0.2, -0.1), 0.0);
    near(limits::pressed(1.0, 0.2, -0.15), 0.05, 1e-9);
}
