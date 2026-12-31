// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stress components in turned directions, by hand.

use super::*;

#[test]
fn stresses_turn_with_the_direction() {
    // 100 along x only: at 90 degrees the hoop direction is x, at 0 it is y,
    // between them half of it.
    let s = [100.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let hoop_at = |x, y| hoop(&s, DVec3::new(x, y, 3.0));
    assert!((hoop_at(0.0, 5.0) - 100.0).abs() < 1e-12);
    assert!(hoop_at(5.0, 0.0).abs() < 1e-12);
    assert!((hoop_at(5.0, 5.0) - 50.0).abs() < 1e-12);
    // Shear xy gives its full value, negative, at 45 degrees.
    let shear = [0.0, 0.0, 0.0, 0.0, 0.0, 7.0];
    assert!((hoop(&shear, DVec3::new(2.0, 2.0, 0.0)) + 7.0).abs() < 1e-12);
}

#[test]
fn a_ball_stress_leaves_out_the_radial_part() {
    // -3 along the radius z, 8 and 10 across it.
    let s = [8.0, 10.0, -3.0, 0.0, 0.0, 0.0];
    assert!((hoop_of_ball(&s, DVec3::Z * 4.0) - 9.0).abs() < 1e-12);
}

#[test]
fn a_mean_over_no_node_is_an_error() {
    let f = Fields {
        nodes: vec![DVec3::ZERO, DVec3::X],
        displacement: vec![DVec3::ZERO; 2],
        stress: vec![[0.0; 6]; 2],
        elements: 1,
    };
    let at = |p: DVec3| near(p.x, 1.0);
    assert_eq!(mean(&f, "x = 1", at, |i| i as f64).unwrap(), 1.0);
    let e = mean(&f, "x = 2", |p| near(p.x, 2.0), |_| 0.0);
    assert!(matches!(e, Err(VerifyError::NothingToMeasure("x = 2"))));
}

#[test]
fn a_pair_of_forces_has_a_moment() {
    let nodes = [DVec3::X * 2.0, -DVec3::X * 2.0];
    let forces = [DVec3::Y * 5.0, -DVec3::Y * 5.0];
    assert_eq!(moment(&nodes, &forces), DVec3::Z * 20.0);
}
