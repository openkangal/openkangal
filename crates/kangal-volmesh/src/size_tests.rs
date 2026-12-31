// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `size`.

use super::*;

#[test]
fn sizes_grow_from_a_source() {
    let mut f = SizeField::new(10.0, 0.1, 1.5);
    f.add([DVec3::ZERO, DVec3::X, DVec3::Y], 1.0);
    f.finish();
    assert!((f.at(DVec3::new(0.2, 0.2, 0.0)) - 1.0).abs() < 1e-12);
    assert!((f.at(DVec3::new(0.2, 0.2, 4.0)) - 3.0).abs() < 1e-12);
    assert_eq!(f.at(DVec3::new(0.0, 0.0, 100.0)), 10.0);
    let h = curvature_size(5.0, 0.1, 1.0);
    assert!((h - 2.0 * (1.0f64 - 0.01).sqrt()).abs() < 1e-12);
}

fn ball(x: f64) -> Shape {
    Shape::Ball {
        center: DVec3::new(x, 0.0, 0.0),
        radius: 1.0,
    }
}

#[test]
fn a_control_grows_at_the_growth_rate_but_not_too_steeply() {
    let at = |growth: f64, x: f64| {
        let mut f = SizeField::new(10.0, 0.1, growth);
        f.control(ball(0.0), 0.5);
        f.finish();
        f.at(DVec3::new(x, 0.0, 0.0))
    };
    assert_eq!(at(1.2, 0.9), 0.5);
    assert!((at(1.2, 5.0) - (0.5 + 0.2 * 4.0)).abs() < 1e-12);
    assert!((at(3.0, 5.0) - (0.5 + 0.75 * 4.0)).abs() < 1e-12);
    assert_eq!(at(1.5, 90.0), 10.0);
}

/// A box of 20 x 10 x 4 about (50, 20, 0), turned by 30 degrees about Z.
#[test]
fn a_turned_box_is_measured_along_its_own_sides() {
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let x = DVec3::new(cos, sin, 0.0);
    let y = DVec3::new(-sin, cos, 0.0);
    let frame = kangal_geom::geom::Frame {
        origin: DVec3::new(50.0, 20.0, 0.0) - x * 10.0 - y * 5.0 - DVec3::Z * 2.0,
        x,
        y,
        z: DVec3::Z,
    };
    let size = DVec3::new(20.0, 10.0, 4.0);
    let mut f = SizeField::new(5.0, 0.1, 1.5);
    f.control(Shape::Box { frame, size }, 1.0);
    f.finish();
    let at = |x, y, z| f.at(DVec3::new(x, y, z));
    assert!((at(50.0, 20.0, 0.0) - 1.0).abs() < 1e-12);
    assert!((at(60.0, 30.0, 0.0) - 2.830_127).abs() < 1e-6);
    assert_eq!(at(50.0, 20.0, 12.0), 5.0);
}

#[test]
fn a_lift_beats_automatic_sizes_and_a_control_beats_the_lift() {
    let mut f = SizeField::new(4.0, 0.1, 1.5);
    let l = DVec3::new(20.0, 0.0, 0.0);
    // Curvature asks for 1 all along the lifted segment.
    f.add([DVec3::ZERO, l, l], 1.0);
    f.lift(DVec3::ZERO, l, 10.0);
    f.control(ball(0.0), 2.0);
    f.finish();
    // Midway: the control gives 2 + 0.5 * 9 = 6.5; at the end 11.5.
    assert!((f.at(l * 0.5) - 6.5).abs() < 1e-12);
    assert!((f.at(l) - 10.0).abs() < 1e-12);
    assert_eq!(f.at(DVec3::ZERO), 2.0);
    // Beside the segment the lift falls by 1 per unit, 10 - 7 = 3, below
    // the automatic 1 + 0.5 * 7 = 4.5, held at the global 4.
    assert!((f.at(l + DVec3::Y * 7.0) - 4.0).abs() < 1e-12);
    assert!(f.lifted(l) && !f.lifted(l + DVec3::Y * 7.0));
}
