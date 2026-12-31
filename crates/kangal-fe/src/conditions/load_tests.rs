// SPDX-License-Identifier: AGPL-3.0-or-later
//! Resultants of the loads against hand calculation.

use super::test_parts::*;
use super::*;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

const O: [f64; 3] = [0.0; 3];

#[test]
fn weight_acts_at_the_centre_and_acceleration_against_it() {
    for parabolic in [false, true] {
        let mesh = block([40.0, 20.0, 60.0], [2, 2, 3], parabolic);
        let mass = 40.0 * 20.0 * 60.0 * DENSITY;
        let g = [0.0, 0.0, -9810.0];
        let weight = gravity(&mesh, PerElement::One(DENSITY), g).unwrap();
        let r = weight.resultant(&mesh, O).unwrap();
        let w = mass * 9.81;
        near3(r.force, [0.0, 0.0, -w], 1e-10 * w);
        // (20, 10, 30) x (0, 0, -w)
        near3(r.moment, [-10.0 * w, 20.0 * w, 0.0], 1e-8 * w);
        near3(r.at([20.0, 10.0, 5.0]).moment, O, 1e-8 * w);
        near3(r.line_of_action().unwrap(), [20.0, 10.0, 0.0], 1e-8);
        let push = acceleration(&mesh, PerElement::One(DENSITY), [0.0, 0.0, 9810.0]).unwrap();
        let r = push.resultant(&mesh, O).unwrap();
        near3(r.force, [0.0, 0.0, -w], 1e-10 * w);
    }
}

#[test]
fn each_element_has_its_density() {
    let mesh = block([10.0, 10.0, 10.0], [2, 1, 1], false);
    let each: Vec<f64> = (0..mesh.element_count())
        .map(|e| {
            let conn = mesh.blocks[0].element(e);
            let x = conn.iter().map(|&n| mesh.nodes[n as usize][0]).sum::<f64>() / 4.0;
            if x < 5.0 {
                DENSITY
            } else {
                0.0
            }
        })
        .collect();
    let load = gravity(&mesh, PerElement::Each(&each), [1000.0, 0.0, 0.0]).unwrap();
    let r = load.resultant(&mesh, O).unwrap();
    near3(r.force, [500.0 * DENSITY, 0.0, 0.0], 1e-12);
    assert_eq!(
        gravity(&mesh, PerElement::Each(&each[1..]), [1.0; 3]).unwrap_err(),
        ConditionError::WrongLength {
            expected: 12,
            got: 11
        }
    );
    assert!(gravity(&mesh, PerElement::One(-1.0), [1.0; 3]).is_err());
}

#[test]
fn rotation_gives_the_centrifugal_force_and_the_spin_up_torque() {
    let mesh = block([40.0, 20.0, 60.0], [2, 2, 2], true);
    let axis = Axis::new([0.0, 0.0, 7.0], [0.0, 0.0, 2.0]).unwrap();
    let mass = 40.0 * 20.0 * 60.0 * DENSITY;
    let spin = rotation(&mesh, PerElement::One(DENSITY), &axis, 100.0, 0.0).unwrap();
    let r = spin.resultant(&mesh, [0.0, 0.0, 30.0]).unwrap();
    // m ω² r of the centre (20, 10), in N.
    let f = mass * 1e4 * 1e-3;
    near3(r.force, [20.0 * f, 10.0 * f, 0.0], 1e-9 * f * 20.0);
    near3(r.moment, O, 1e-7 * f);
    let up = rotation(&mesh, PerElement::One(DENSITY), &axis, 0.0, 50.0).unwrap();
    // J = m (a² + b²) / 3 about the edge.
    let torque = 50.0 * mass * (1600.0 + 400.0) / 3.0 * 1e-3;
    let r = up.resultant(&mesh, O).unwrap();
    near(r.moment[2], -torque, 1e-9 * torque);
}

/// Water stands to 40 mm on a wall 60 mm high; the elements end at 45, so
/// the surface cuts them.
#[test]
fn hydrostatic_pressure_on_a_wall() {
    for parabolic in [false, true] {
        let mesh = block([10.0, 100.0, 60.0], [1, 3, 4], parabolic);
        let gamma = 9.81e-6;
        let load = hydrostatic(
            &mesh,
            &faces(&mesh, "x0"),
            [0.0, 0.0, 40.0],
            [0.0, 0.0, -3.0],
            gamma,
        )
        .unwrap();
        let f = gamma * 40.0 * 40.0 / 2.0 * 100.0;
        let r = load.resultant(&mesh, O).unwrap();
        near3(r.force, [f, 0.0, 0.0], 1e-10 * f);
        // At a third of the depth above the bottom, in the middle.
        near3(r.moment, [0.0, f * 40.0 / 3.0, -f * 50.0], 1e-8 * f);
        // The same without the cut also pulls above the surface.
        let linear = linear_pressure(
            &mesh,
            &faces(&mesh, "x0"),
            [0.0, 0.0, 40.0],
            0.0,
            [0.0, 0.0, -gamma],
        )
        .unwrap();
        let r = linear.resultant(&mesh, O).unwrap();
        near(r.force[0], f - gamma * 20.0 * 20.0 / 2.0 * 100.0, 1e-10 * f);
    }
}

#[test]
fn a_traction_may_depend_on_the_place() {
    let mesh = block([10.0, 30.0, 20.0], [1, 2, 2], true);
    let load = traction(&mesh, &faces(&mesh, "x1"), |p| {
        assert!((p.normal[0] - 1.0).abs() < 1e-12);
        [0.0, 0.0, p.position[1] * p.position[2]]
    })
    .unwrap();
    // ∫ y z = 30²/2 · 20²/2, ∫ y² z = 30³/3 · 20²/2
    let r = load.resultant(&mesh, O).unwrap();
    near(r.force[2], 90_000.0, 1e-6);
    near(r.moment[0], 1_800_000.0, 1e-4);
    near(r.moment[1], -900_000.0, 1e-4);
}

#[test]
fn a_spread_force_and_moment_have_exactly_their_resultant() {
    let (force, moment, at) = (
        [120.0, -45.0, 300.0],
        [5000.0, 800.0, -2500.0],
        [-30.0, 70.0, 11.0],
    );
    let flat = block([10.0, 30.0, 20.0], [1, 2, 2], false);
    let curved = ring(&[20.0, 25.0, 32.0], [0.3, 1.9], 5, 14.0);
    for (mesh, set) in [(&flat, "x1"), (&curved, "x0")] {
        let load = force_and_moment(mesh, &faces(mesh, set), force, moment, at).unwrap();
        let r = load.resultant(mesh, at).unwrap();
        near3(r.force, force, 1e-8);
        near3(r.moment, moment, 1e-6);
    }
    assert_eq!(
        force_and_moment(&flat, &[], force, moment, at).unwrap_err(),
        ConditionError::Empty("faces")
    );
}

/// Pressure `p cos θ` over half a circle: F = p π r L / 2.
#[test]
fn a_bearing_load_presses_on_one_side() {
    let (a, b, length) = (10.0, 18.0, 12.0);
    let mesh = ring(&[a, 14.0, b], [-0.75 * PI, 0.75 * PI], 18, length);
    let axis = Axis::new([0.0, 0.0, -5.0], [0.0, 0.0, 1.0]).unwrap();
    for angle in [0.0, 0.3, FRAC_PI_4] {
        let force = [1000.0 * f64::cos(angle), 1000.0 * f64::sin(angle), 0.0];
        for (set, radius, side) in [("x0", a, 1.0), ("x1", b, -1.0)] {
            // In the hole the material is on the side the force points to,
            // on the outside on the other one.
            let force = force.map(|f| f * side);
            let sides = faces(&mesh, set);
            let out = bearing(&mesh, &sides, &axis, force).unwrap();
            let r = out.load.resultant(&mesh, [0.0, 0.0, length / 2.0]).unwrap();
            near3(r.force, force, 1e-6);
            near(r.moment[2], 0.0, 1e-6);
            near3(r.moment, O, 1.0);
            let peak = 2.0 * 1000.0 / (PI * radius * length);
            near(out.peak_pressure, peak, 2e-3 * peak);
            // Nothing behind the pin, and no pull anywhere on the face.
            for (p, f) in mesh.nodes.iter().zip(out.load.values().chunks(3)) {
                let ahead = p[0] * angle.cos() + p[1] * angle.sin();
                if ahead < -0.4 * radius {
                    assert_eq!(f, [0.0; 3], "at {p:?}");
                }
            }
        }
    }
}

/// A narrow bore with a handful of elements round it, pressed any way.
#[test]
fn a_bearing_load_finds_its_side_on_coarse_elements() {
    let axis = Axis::new(O, [0.0, 0.0, 1.0]).unwrap();
    for count in 4..10 {
        for from in [0.0, 0.17, 0.41] {
            let mesh = ring(&[6.5, 10.0], [from - PI, from + PI], count, 4.0);
            let hole = faces(&mesh, "x0");
            for k in 0..90 {
                let angle = f64::from(k) * PI / 45.0;
                let force = [700.0 * angle.cos(), 700.0 * angle.sin(), 0.0];
                let out = bearing(&mesh, &hole, &axis, force);
                let out = out.unwrap_or_else(|e| panic!("{count} {from} {angle}: {e}"));
                let r = out.load.resultant(&mesh, O).unwrap();
                near3(r.force, force, 1e-6);
                assert!(out.peak_pressure < 2.0 * 2.0 * 700.0 / (PI * 6.5 * 4.0));
            }
        }
    }
}

#[test]
fn a_bearing_load_is_refused_where_nothing_can_be_pressed() {
    let mesh = ring(&[10.0, 14.0], [-FRAC_PI_4, FRAC_PI_4], 4, 12.0);
    let axis = Axis::new(O, [0.0, 0.0, 1.0]).unwrap();
    let hole = faces(&mesh, "x0");
    let refuse = |sides: &[Side], axis: &Axis, force| bearing(&mesh, sides, axis, force).err();
    assert_eq!(
        refuse(&hole, &axis, [-1.0, 0.0, 0.0]),
        Some(ConditionError::NoBearing)
    );
    assert_eq!(
        refuse(&hole, &axis, [1.0, 0.0, 0.5]),
        Some(ConditionError::AxialBearing)
    );
    assert_eq!(
        refuse(&faces(&mesh, "z0"), &axis, [1.0, 0.0, 0.0]),
        Some(ConditionError::NotACylinder)
    );
    let beside = Axis::new([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]).unwrap();
    assert_eq!(
        refuse(&hole, &beside, [1.0, 0.0, 0.0]),
        Some(ConditionError::NotACylinder)
    );
}

#[test]
fn a_force_on_a_curved_edge_acts_at_its_centre() {
    let mesh = ring(&[10.0, 14.0], [0.0, FRAC_PI_2], 6, 5.0);
    let on_edge: Vec<u32> = mesh.node_sets["x0"]
        .iter()
        .copied()
        .filter(|n| mesh.node_sets["z0"].contains(n))
        .collect();
    let edge = edge_segments(&mesh, &on_edge).unwrap();
    assert_eq!(edge.len(), 6);
    let load = force_on_edge(&mesh, &edge, [0.0, 0.0, 90.0]).unwrap();
    let r = load.resultant(&mesh, O).unwrap();
    near3(r.force, [0.0, 0.0, 90.0], 1e-10);
    // The centre of a quarter arc is at 2 r / π in x and y.
    let c = 20.0 / PI;
    near3(r.moment, [90.0 * c, -90.0 * c, 0.0], 1e-3 * 90.0 * c);
    assert_eq!(
        edge_segments(&mesh, &mesh.node_sets["x0"]).unwrap_err(),
        ConditionError::NotACurve
    );
}

#[test]
fn a_line_load_grows_along_a_straight_edge() {
    let mesh = block([30.0, 10.0, 10.0], [3, 1, 1], false);
    let edge: Vec<u32> = mesh.node_sets["y0"]
        .iter()
        .copied()
        .filter(|n| mesh.node_sets["z0"].contains(n))
        .collect();
    let edge = edge_segments(&mesh, &edge).unwrap();
    let load = line_load(&mesh, &edge, |p| [0.0, 0.0, 2.0 * p[0]]).unwrap();
    let r = load.resultant(&mesh, O).unwrap();
    near(r.force[2], 900.0, 1e-9);
    near(r.moment[1], -2.0 * 9000.0, 1e-7);
}

#[test]
fn a_point_force_keeps_force_and_moment() {
    let force = [3.0, -4.0, 5.0];
    let straight = block([40.0, 20.0, 60.0], [2, 2, 3], false);
    let curved = ring(&[10.0, 14.0, 20.0], [0.0, 2.0], 6, 5.0);
    for (mesh, point) in [
        (&straight, [13.0, 7.0, 31.0]),
        (&curved, [9.0, 9.5, 2.2]),
        (&curved, [10.0 * f64::cos(1.05), 10.0 * f64::sin(1.05), 5.0]),
    ] {
        let load = force_at_point(mesh, point, force).unwrap();
        let r = load.resultant(mesh, point).unwrap();
        near3(r.force, force, 1e-9);
        near3(r.moment, O, 1e-7);
    }
    assert_eq!(
        force_at_point(&curved, O, force).unwrap_err(),
        ConditionError::PointOutside
    );
    let node = node_near(&straight, [40.0, 20.0, 60.0]);
    let load = force_at_node(&straight, node, force).unwrap();
    assert_eq!(load.to_loads().len(), 1);
    assert!(force_at_node(&straight, 1_000_000, force).is_err());
}
