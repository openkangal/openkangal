// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solids told apart by their skins ([`super::regions`]).

use super::regions::Region;
use crate::brep::Solid;
use crate::geom::Frame;
use crate::primitive::{make_box, make_cylinder, make_sphere, make_torus};
use crate::transform::Transform;
use glam::DVec3;

fn frame(at: DVec3, z: DVec3) -> Frame {
    let x = if z == DVec3::X { DVec3::Y } else { DVec3::X };
    Frame::new(at, z, x).unwrap()
}

fn apart(a: &Solid, b: &Solid) -> bool {
    let (ra, rb) = (Region::new(a).unwrap(), Region::new(b).unwrap());
    let ab = ra.apart(&rb);
    assert_eq!(ab, rb.apart(&ra), "both ways alike");
    ab
}

/// Boxes that meet say nothing: a ball in the hole of a ring, rings side by
/// side at an angle, a rod through the ring.
#[test]
fn solids_apart_inside_each_others_boxes() {
    let ring = make_torus(&frame(DVec3::ZERO, DVec3::Z), 10.0, 1.0).unwrap();
    let ball = make_sphere(&frame(DVec3::ZERO, DVec3::Z), 6.0).unwrap();
    assert!(apart(&ring, &ball));
    let rod = make_cylinder(&frame(DVec3::new(2.0, 1.0, -20.0), DVec3::Z), 3.0, 40.0).unwrap();
    assert!(apart(&ring, &rod));
    // Linked like a chain, not touching.
    let link = make_torus(&frame(DVec3::new(10.0, 0.0, 0.0), DVec3::Y), 10.0, 1.0).unwrap();
    assert!(apart(&ring, &link));
    // Two slanted rods one above the other.
    let slanted = DVec3::new(1.0, 1.0, 1.0).normalize();
    let a = make_cylinder(&frame(DVec3::ZERO, slanted), 1.0, 50.0).unwrap();
    let b = make_cylinder(&frame(DVec3::new(4.0, 0.0, 0.0), slanted), 1.0, 50.0).unwrap();
    assert!(apart(&a, &b));
}

/// Touching, crossing, and one inside the other are not apart, however deep
/// the inner one lies.
#[test]
fn solids_that_may_meet_are_not_apart() {
    let ring = make_torus(&frame(DVec3::ZERO, DVec3::Z), 10.0, 1.0).unwrap();
    for r in [9.0, 9.0 - 1e-4, 9.5] {
        let ball = make_sphere(&frame(DVec3::ZERO, DVec3::Z), r).unwrap();
        assert!(!apart(&ring, &ball), "radius {r}");
    }
    let block = make_box(&frame(DVec3::splat(-20.0), DVec3::Z), 40.0, 40.0, 40.0).unwrap();
    let ball = make_sphere(&frame(DVec3::ZERO, DVec3::Z), 2.0).unwrap();
    assert!(!apart(&block, &ball));
    // A lump of several is enough.
    let far = ball.transformed(&Transform::translation(DVec3::new(300.0, 0.0, 0.0)));
    let two = Solid::side_by_side(&[&far, &ball]);
    assert!(!apart(&block, &two));
    // The curve of an arc between the samples counts: a lid touched by the
    // rim of a cylinder at its highest point.
    let rim = make_cylinder(&frame(DVec3::ZERO, DVec3::X), 5.0, 10.0).unwrap();
    let lid = make_box(&frame(DVec3::new(2.0, -3.0, 5.0), DVec3::Z), 4.0, 6.0, 1.0).unwrap();
    assert!(!apart(&rim, &lid));
}
