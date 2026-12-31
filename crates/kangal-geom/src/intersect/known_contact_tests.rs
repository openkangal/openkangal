// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tube round a curve along which two surfaces touch.

use super::*;
use crate::curve::Line;
use crate::geom::{Frame, Plane};
use crate::surface::Cylinder;

fn ground() -> Surface {
    Surface::Plane(Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    })
}

/// A cylinder of radius 5 along `x`, its axis at height `h`.
fn roller(h: f64) -> Surface {
    Surface::Cylinder(Cylinder {
        frame: Frame {
            origin: DVec3::Z * h,
            x: DVec3::Y,
            y: DVec3::Z,
            z: DVec3::X,
        },
        radius: 5.0,
    })
}

fn region() -> Aabb {
    Aabb {
        min: DVec3::new(0.0, -5.0, -1.0),
        max: DVec3::new(20.0, 5.0, 10.0),
    }
}

fn ruling(y: f64) -> Curve {
    Curve::Line(Line {
        origin: DVec3::Y * y,
        dir: DVec3::X,
    })
}

#[test]
fn a_roller_on_the_ground_touches_it_in_a_tube_of_its_ruling() {
    let (g, r) = (ground(), roller(5.0));
    let found = KnownContact::along([&g, &r], &ruling(0.0), [2.0, 12.0], &region())
        .expect("a contact along the ruling");
    // The whole ruling, past the ends of the edge.
    for x in [0.0, 2.0, 7.0, 20.0] {
        assert!(found.holds(DVec3::X * x, 0.0), "{x}");
    }
    assert!(found.radius > 0.1, "{}", found.radius);
    let beside = DVec3::new(7.0, 1.01 * found.radius, 0.0);
    assert!(!found.holds(beside, 0.0));
    // Asked again, the same answer.
    let again = KnownContact::along([&g, &r], &ruling(0.0), [2.0, 12.0], &region()).unwrap();
    assert_eq!(again.radius, found.radius);
}

#[test]
fn a_roller_sunk_into_the_ground_crosses_it() {
    let (g, r) = (ground(), roller(4.0));
    assert!(KnownContact::along([&g, &r], &ruling(3.0), [2.0, 12.0], &region()).is_none());
}
