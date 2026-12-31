// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports, springs and free motions, by hand calculation.

use super::test_parts::*;
use super::*;
use std::f64::consts::FRAC_PI_2;

const Z: [f64; 3] = [0.0, 0.0, 1.0];

fn elastic(nu: f64) -> PerElement<'static, [[f64; 6]; 6]> {
    PerElement::One(crate::Material { nu, ..STEEL }.d_matrix())
}

#[test]
fn free_motions_are_counted() {
    let mesh = ring(&[10.0, 14.0], [0.0, 2.0], 6, 5.0);
    let axis = Axis::new([0.0; 3], Z).unwrap();
    let count = |s: &Supports, k: &Springs| free_motions(&mesh, s, k).unwrap();
    let none = Springs::default();
    assert_eq!(count(&Supports::default(), &none), 6);
    let hole = &mesh.node_sets["x0"];
    for (axial, tangential, free) in [
        (false, false, 2),
        (true, false, 1),
        (false, true, 1),
        (true, true, 0),
    ] {
        let mut pin = Supports::default();
        pin.pin(&mesh, hole, &axis, axial, tangential).unwrap();
        assert_eq!(count(&pin, &none), free, "{axial} {tangential}");
    }
    let mut plane = Supports::default();
    plane
        .symmetry_plane(&mesh, &mesh.node_sets["z0"], [0.0; 3], Z)
        .unwrap();
    assert_eq!(count(&plane, &none), 3);
    // A foundation without stiffness along the face holds as much.
    let mut bed = Springs::default();
    bed.foundation(&mesh, &faces(&mesh, "z0"), 5.0, 0.0)
        .unwrap();
    assert_eq!(count(&Supports::default(), &bed), 3);
    bed.foundation(&mesh, &faces(&mesh, "z0"), 0.0, 1e-3)
        .unwrap();
    assert_eq!(count(&Supports::default(), &bed), 0);
    assert_eq!(
        solve_conditions(
            &mesh,
            elastic(0.3),
            &Conditions {
                supports: plane,
                ..Conditions::new(&mesh)
            }
        )
        .unwrap_err(),
        ConditionError::FreeMotions(3)
    );
}

#[test]
fn separate_pieces_are_held_one_by_one() {
    let mut mesh = block([10.0; 3], [1, 1, 1], false);
    let n = mesh.nodes.len() as u32;
    let moved: Vec<[f64; 3]> = mesh
        .nodes
        .iter()
        .map(|p| [p[0] + 50.0, p[1], p[2]])
        .collect();
    mesh.nodes.extend(moved);
    let conn = mesh.blocks[0].conn.clone();
    mesh.blocks[0].conn.extend(conn.iter().map(|c| c + n));
    assert_eq!(
        isostatic(&mesh).unwrap_err(),
        ConditionError::SeparatePieces(2)
    );
    let mut first = Supports::default();
    first.clamp(&mesh, &mesh.node_sets["x0"]).unwrap();
    let mut springs = Springs::default();
    assert_eq!(free_motions(&mesh, &first, &springs).unwrap(), 6);
    // One spring between the pieces stops one motion.
    let (a, b) = (
        node_near(&mesh, [10.0, 0.0, 0.0]),
        node_near(&mesh, [50.0, 0.0, 0.0]),
    );
    springs.between(&mesh, a, b, 7.0).unwrap();
    assert_eq!(free_motions(&mesh, &first, &springs).unwrap(), 5);
    mesh.nodes.push([0.0; 3]);
    assert_eq!(
        free_motions(&mesh, &first, &springs).unwrap_err(),
        ConditionError::LooseNode(2 * n)
    );
}

#[test]
fn a_rigid_movement_strains_nothing() {
    let mesh = block([40.0, 10.0, 10.0], [3, 2, 2], true);
    let mut c = Conditions::new(&mesh);
    let (shift, angle, centre) = ([0.1, -0.2, 0.3], [1e-3, 2e-3, -3e-3], [5.0, 5.0, 5.0]);
    c.supports
        .move_rigidly(&mesh, &mesh.node_sets["x0"], shift, angle, centre)
        .unwrap();
    let s = solve_conditions(&mesh, elastic(0.3), &c).unwrap();
    for (p, u) in mesh.nodes.iter().zip(s.displacement.chunks(3)) {
        let [x, y, z] = [p[0] - 5.0, p[1] - 5.0, p[2] - 5.0];
        let want = [
            0.1 + 2e-3 * z + 3e-3 * y,
            -0.2 - 3e-3 * x - 1e-3 * z,
            0.3 + 1e-3 * y - 2e-3 * x,
        ];
        near3([u[0], u[1], u[2]], want, 1e-9);
    }
}

/// A tilted system: the end of a bar pulled along its own direction 1.
#[test]
fn an_enforced_displacement_in_a_turned_system() {
    let (l, w, pull) = (50.0, 10.0, 0.02);
    let mut mesh = block([l, w, w], [4, 2, 2], true);
    let (s, c) = f64::sin_cos(0.6);
    let turn = |p: [f64; 3]| [c * p[0] - s * p[1], s * p[0] + c * p[1], p[2]];
    mesh.map_nodes(turn);
    let axes = AxisSystem::cartesian([c, s, 0.0], [0.0, 1.0, 0.0]).unwrap();
    let mut cond = Conditions::new(&mesh);
    let sets = &mesh.node_sets;
    for (set, values) in [
        ("x0", [Some(0.0), None, None]),
        ("y0", [None, Some(0.0), None]),
        ("z0", [None, None, Some(0.0)]),
        ("x1", [Some(pull), None, None]),
    ] {
        cond.supports
            .enforce(&mesh, &sets[set], &axes, values)
            .unwrap();
    }
    let out = solve_conditions(&mesh, elastic(0.3), &cond).unwrap();
    let force = STEEL.e * pull / l * w * w;
    let mut at_end = [0.0; 3];
    for &n in &sets["x1"] {
        for k in 0..3 {
            at_end[k] += out.reaction.values()[3 * n as usize + k];
        }
    }
    near3(at_end, [c * force, s * force, 0.0], 1e-7 * force);
    // The free corner moves along the bar and by Poisson's ratio across.
    let corner = 3 * node_near(&mesh, turn([l, w, w])) as usize;
    let thin = -0.3 * pull / l * w;
    let want = turn([pull, thin, thin]);
    let u = &out.displacement[corner..corner + 3];
    near3([u[0], u[1], u[2]], want, 1e-9);
    let b = out.balance(&mesh, &cond.load, [3.0, 4.0, 5.0]).unwrap();
    assert!(b.error < 1e-9, "{b:?}");
}

/// A sleeve pressed on a pin: plane stress ring with an enforced radial
/// displacement inside and a free outside.
#[test]
fn an_enforced_radial_displacement_widens_a_ring() {
    let (a, b, nu, widen) = (40.0f64, 100.0f64, 0.3, 0.05);
    let radii: Vec<f64> = (0..=8).map(|i| a * (b / a).powf(i as f64 / 8.0)).collect();
    let mesh = ring(&radii, [0.0, FRAC_PI_2], 6, 8.0);
    let mut c = Conditions::new(&mesh);
    let sets = &mesh.node_sets;
    let axes = AxisSystem::Cylindrical(Axis::new([0.0; 3], Z).unwrap());
    c.supports
        .enforce(&mesh, &sets["x0"], &axes, [Some(widen), None, None])
        .unwrap();
    for (set, normal) in [("y0", [0.0, 1.0, 0.0]), ("y1", [1.0, 0.0, 0.0]), ("z0", Z)] {
        c.supports
            .symmetry_plane(&mesh, &sets[set], [0.0; 3], normal)
            .unwrap();
    }
    let out = solve_conditions(&mesh, elastic(nu), &c).unwrap();
    // u = A r + B / r with σr(b) = 0: A (1 + ν) = B (1 - ν) / b².
    let q = b * b * (1.0 + nu) / (1.0 - nu);
    let u_b = widen * (b + q / b) / (a + q / a);
    let n = 3 * node_near(&mesh, [b, 0.0, 0.0]) as usize;
    near(out.displacement[n], u_b, 2e-3 * u_b);
}

#[test]
fn doubtful_supports_are_refused() {
    let mesh = block([10.0; 3], [2, 2, 2], false);
    let (bottom, top) = (&mesh.node_sets["z0"], &mesh.node_sets["z1"]);
    let mut s = Supports::default();
    assert!(matches!(
        s.symmetry_plane(&mesh, top, [0.0; 3], Z),
        Err(ConditionError::NodeOffPlane(_))
    ));
    let mut s = Supports::default();
    let up = |v| [None, None, Some(v)];
    s.enforce(&mesh, bottom, &AxisSystem::GLOBAL, up(0.1))
        .unwrap();
    s.enforce(&mesh, bottom, &AxisSystem::GLOBAL, up(0.1))
        .unwrap();
    assert!(free_motions(&mesh, &s, &Springs::default()).is_ok());
    s.clamp(&mesh, &bottom[..1]).unwrap();
    assert_eq!(
        free_motions(&mesh, &s, &Springs::default()).unwrap_err(),
        ConditionError::Conflict(bottom[0])
    );
    // The axis goes through a corner of the block.
    let axes = AxisSystem::Cylindrical(Axis::new([0.0; 3], Z).unwrap());
    let corner = node_near(&mesh, [0.0; 3]);
    let mut s = Supports::default();
    assert_eq!(
        s.enforce(&mesh, &[corner], &axes, [Some(0.1), None, None]),
        Err(ConditionError::NodeOnAxis(corner))
    );
    s.enforce(&mesh, &[corner], &axes, [Some(0.0), Some(0.0), None])
        .unwrap();
    assert!(s.hold(corner, [0.0; 3], 0.0).is_err());
    assert!(AxisSystem::cartesian(Z, Z).is_err());
}

/// Pressed on an elastic bed: p / k below, p L / E in the block (ν = 0).
#[test]
fn a_block_sinks_into_its_foundation() {
    let (p, k, h) = (2.0, 50.0, 30.0);
    let mesh = block([10.0, 10.0, h], [2, 2, 3], true);
    let mut c = Conditions::new(&mesh);
    c.load = pressure(&mesh, &faces(&mesh, "z1"), |_| p).unwrap();
    c.springs
        .foundation(&mesh, &faces(&mesh, "z0"), k, 0.0)
        .unwrap();
    for (set, normal) in [("x0", [1.0, 0.0, 0.0]), ("y0", [0.0, 1.0, 0.0])] {
        c.supports
            .symmetry_plane(&mesh, &mesh.node_sets[set], [0.0; 3], normal)
            .unwrap();
    }
    let out = solve_conditions(&mesh, elastic(0.0), &c).unwrap();
    for (q, u) in mesh.nodes.iter().zip(out.displacement.chunks(3)) {
        near(u[2], -p / k - p * q[2] / STEEL.e, 1e-9);
    }
    let b = out.balance(&mesh, &c.load, [0.0; 3]).unwrap();
    near(b.spring.force[2], 200.0, 1e-6);
    near3(b.reaction.force, [0.0; 3], 1e-6);
    assert!(b.error < 1e-8, "{b:?}");
}

/// Three springs under three corners share a force like a three-legged
/// table, whatever the block does in between.
#[test]
fn three_point_springs_share_a_force() {
    let mesh = block([10.0; 3], [2, 2, 2], true);
    let mut c = Conditions::new(&mesh);
    c.load = force_at_point(&mesh, [2.0, 5.0, 10.0], [0.0, 0.0, -100.0]).unwrap();
    let legs = [[0.0; 3], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]].map(|p| node_near(&mesh, p));
    for leg in legs {
        c.springs
            .at_node(&mesh, leg, &AxisSystem::GLOBAL, [0.0, 0.0, 400.0])
            .unwrap();
    }
    c.supports.hold(legs[0], [1.0, 0.0, 0.0], 0.0).unwrap();
    c.supports.hold(legs[0], [0.0, 1.0, 0.0], 0.0).unwrap();
    c.supports.hold(legs[1], [0.0, 1.0, 0.0], 0.0).unwrap();
    let out = solve_conditions(&mesh, elastic(0.3), &c).unwrap();
    for (leg, share) in legs.into_iter().zip([30.0, 20.0, 50.0]) {
        near(out.spring.values()[3 * leg as usize + 2], share, 1e-6);
        near(out.displacement[3 * leg as usize + 2], -share / 400.0, 1e-8);
    }
}

#[test]
fn springs_have_their_total_stiffness() {
    let mesh = block([30.0, 10.0, 20.0], [3, 1, 2], true);
    let moved = |u: [f64; 3]| -> Vec<f64> { mesh.nodes.iter().flat_map(|_| u).collect() };
    let edge: Vec<u32> = mesh.node_sets["y0"]
        .iter()
        .copied()
        .filter(|n| mesh.node_sets["z0"].contains(n))
        .collect();
    let edge = edge_segments(&mesh, &edge).unwrap();
    let mut line = Springs::default();
    line.along_edge(&mesh, &edge, &AxisSystem::GLOBAL, [1.0, 2.0, 3.0])
        .unwrap();
    let f = line.force(&moved([1.0; 3])).unwrap();
    let r = f.resultant(&mesh, [15.0, 0.0, 0.0]).unwrap();
    near3(r.force, [-30.0, -60.0, -90.0], 1e-9);
    near3(r.moment, [0.0; 3], 1e-8);
    let mut bed = Springs::default();
    bed.foundation(&mesh, &faces(&mesh, "x1"), 5.0, 0.5)
        .unwrap();
    let f = bed.force(&moved([1.0, 0.0, 2.0])).unwrap();
    let r = f.resultant(&mesh, [30.0, 5.0, 10.0]).unwrap();
    near3(r.force, [-1000.0, 0.0, -200.0], 1e-8);
    near3(r.moment, [0.0; 3], 1e-7);
    // Only the stretch of a spring between two nodes counts.
    let (a, b) = (
        node_near(&mesh, [0.0; 3]),
        node_near(&mesh, [30.0, 0.0, 0.0]),
    );
    let mut one = Springs::default();
    one.between(&mesh, a, b, 7.0).unwrap();
    let mut u = moved([0.0; 3]);
    u[3 * b as usize] = 1.0;
    u[3 * b as usize + 1] = 5.0;
    let f = one.force(&u).unwrap();
    near(f.values()[3 * a as usize], 7.0, 1e-12);
    near(f.values()[3 * b as usize], -7.0, 1e-12);
    near(f.values()[3 * b as usize + 1], 0.0, 1e-12);
    assert!(one.between(&mesh, a, a, 1.0).is_err());
    assert!(one.between(&mesh, a, b, -1.0).is_err());
}
