// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints that hold as they are: bonded, sliding, bolts and springs.

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{compute, Action, Hold, MeshSpec, StaticCase};
use std::f64::consts::PI;

const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// Three blocks on each other with meshes of their own, pulled along: the
/// even stress of one bar.
#[test]
fn a_bonded_stack_is_one_bar() {
    let heights = [0.0, 12.0, 30.0, 40.0];
    let blocks: Vec<_> = heights
        .windows(2)
        .map(|z| cuboid([0.0, 0.0, z[0]], [20.0, 16.0, z[1]]))
        .collect();
    let mut s = Structure {
        bodies: vec![
            body("Low", &blocks[0], STEEL, 6.0),
            body("Middle", &blocks[1], STEEL, 4.5),
            body("High", &blocks[2], STEEL, 5.5),
        ],
        ..Structure::default()
    };
    for (i, z) in [12.0, 30.0].into_iter().enumerate() {
        let (a, b) = (
            flat(&s, i, [5.0, 5.0, z], UP),
            flat(&s, i + 1, [5.0, 5.0, z], DOWN),
        );
        s.joints
            .push(joint("Glue", vec![a], vec![b], FaceJoint::Bonded));
    }
    let sides = |s: &Structure, p: [f64; 3], n: [f64; 3]| -> Vec<BodyFace> {
        (0..3)
            .map(|b| flat(s, b, [p[0], p[1], [5.0, 20.0, 35.0][b]], n))
            .collect()
    };
    s.restraints = vec![
        hold(Hold::Slide, vec![flat(&s, 0, [5.0, 5.0, 0.0], DOWN)]),
        hold(Hold::Slide, sides(&s, [0.0, 5.0, 0.0], [-1.0, 0.0, 0.0])),
        hold(Hold::Slide, sides(&s, [5.0, 0.0, 0.0], [0.0, -1.0, 0.0])),
    ];
    let pull = Load::Faces {
        action: Action::Force(DVec3::Z * 32_000.0),
        faces: vec![flat(&s, 2, [5.0, 5.0, 40.0], UP)],
    };
    let r = run(&s, &[pull]).unwrap();
    let top = r.field.nodes.iter().zip(&r.field.displacement);
    let top = top
        .filter(|n| n.0.z > 39.999)
        .map(|n| n.1.z)
        .fold(0.0, f64::max);
    near("the lengthening", top, 100.0 * 40.0 / STEEL.young, 1e-6);
    near(
        "the largest stress",
        r.field.max_von_mises.value,
        100.0,
        1e-5,
    );
    near("the energy", r.field.energy, 0.5 * 32_000.0 * top, 1e-6);
    for j in &r.joints {
        same(
            "the force on the lower side",
            j.force,
            DVec3::Z * 32_000.0,
            0.1,
        );
        near("the glued area", j.area, 320.0, 1e-6);
        assert!(j.pressure < 1e-3, "error: pulled faces press");
    }
    same(
        "the reaction",
        r.field.reactions[0].force,
        DVec3::Z * -32_000.0,
        0.1,
    );
    assert_eq!(r.steps, 1);
    assert_eq!(r.bodies.len(), 3);
    assert_eq!(r.bodies[2].nodes.end, r.field.nodes.len());
    assert_eq!(r.bodies[2].skin.end, r.field.skin.len());
}

/// A cantilever glued from two halves along its length against the one in
/// one piece, and against beam theory.
#[test]
fn a_glued_cantilever_bends_like_a_whole_one() {
    let halves = [
        cuboid([0.0, 0.0, 0.0], [80.0, 8.0, 5.0]),
        cuboid([0.0, 0.0, 5.0], [80.0, 8.0, 10.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Lower half", &halves[0], STEEL, 4.0),
            body("Upper half", &halves[1], STEEL, 3.0),
        ],
        ..Structure::default()
    };
    let (a, b) = (
        flat(&s, 0, [9.0, 5.0, 5.0], UP),
        flat(&s, 1, [9.0, 5.0, 5.0], DOWN),
    );
    s.joints
        .push(joint("Glue", vec![a], vec![b], FaceJoint::Bonded));
    let ends = |x: f64, n: f64| -> Vec<BodyFace> {
        (0..2)
            .map(|b| flat(&s, b, [x, 4.0, 2.0 + 5.0 * b as f64], [n, 0.0, 0.0]))
            .collect()
    };
    let (root, tip) = (ends(0.0, -1.0), ends(80.0, 1.0));
    s.restraints = vec![hold(Hold::Clamp, root)];
    // One force over the ends of both bodies.
    let push = Load::Faces {
        action: Action::Force(DVec3::Z * -500.0),
        faces: tip,
    };
    let r = run(&s, &[push]).unwrap();
    let area_moment = 8.0 * 1000.0 / 12.0;
    let shear = 6.0 / 5.0 * 500.0 * 80.0 * 2.6 / (STEEL.young * 80.0);
    let want = 500.0 * 80f64.powi(3) / (3.0 * STEEL.young * area_moment) + shear;
    near(
        "the deflection",
        r.field.max_displacement.value,
        want,
        0.015,
    );
    same(
        "the applied force",
        r.field.applied,
        DVec3::Z * -500.0,
        1e-6,
    );
    same("the reaction", r.field.reaction, DVec3::Z * 500.0, 1e-3);
    // The glue carries the shear flow of the neutral plane: 3 F / 2 h per
    // length.
    near(
        "the shear in the glue",
        r.joints[0].force.x.abs(),
        1.5 * 500.0 * 80.0 / 10.0,
        0.05,
    );
}

/// Without glue the halves bend for themselves: four times as far.
#[test]
fn halves_that_slide_bend_four_times_as_far() {
    let halves = [
        cuboid([0.0, 0.0, 0.0], [80.0, 8.0, 5.0]),
        cuboid([0.0, 0.0, 5.0], [80.0, 8.0, 10.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Lower half", &halves[0], STEEL, 3.0),
            body("Upper half", &halves[1], STEEL, 4.0),
        ],
        ..Structure::default()
    };
    let (a, b) = (
        flat(&s, 0, [9.0, 5.0, 5.0], UP),
        flat(&s, 1, [9.0, 5.0, 5.0], DOWN),
    );
    s.joints
        .push(joint("Oil", vec![a], vec![b], FaceJoint::Sliding));
    let root: Vec<BodyFace> = (0..2)
        .map(|b| flat(&s, b, [0.0, 4.0, 2.0 + 5.0 * b as f64], [-1.0, 0.0, 0.0]))
        .collect();
    s.restraints = vec![hold(Hold::Clamp, root)];
    let push = Load::Faces {
        action: Action::Force(DVec3::Z * -200.0),
        faces: vec![flat(&s, 1, [9.0, 5.0, 10.0], UP)],
    };
    let r = run(&s, &[push]).unwrap();
    // An even load of 200 N over the length, shared by two thin beams.
    let bending = 200.0 * 80f64.powi(3) / (8.0 * STEEL.young * 2.0 * 8.0 * 125.0 / 12.0);
    let shear = 6.0 / 5.0 * 100.0 * 80.0 * 2.6 / (STEEL.young * 80.0);
    near(
        "the deflection",
        r.field.max_displacement.value,
        bending + shear,
        0.02,
    );
    // Half the load goes through the joint. Beside the clamp, which also stops
    // the blocks from getting thinner, a force of about the load on one
    // thickness is missing; it has no arm about the root, so the moment there
    // is that of the beams.
    let j = &r.joints[0];
    let about_root = -(j.at.x * j.force.z - j.moment.y);
    near("the moment of the joint", about_root, 100.0 * 40.0, 0.03);
}

/// Timoshenko (1925), layers of equal thickness: a curvature of
/// `24 e / (h (14 + n + 1 / n))` for a difference `e` of the free strains.
#[test]
fn a_heated_bimetal_strip_bends() {
    let layers = [
        cuboid([0.0, 0.0, 0.0], [60.0, 4.0, 2.0]),
        cuboid([0.0, 0.0, 2.0], [60.0, 4.0, 4.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Steel", &layers[0], STEEL, 2.0),
            body("Alloy", &layers[1], ALLOY, 1.8),
        ],
        ..Structure::default()
    };
    s.bodies[1].expansion = Some(24e-6);
    let (a, b) = (
        flat(&s, 0, [9.0, 2.0, 2.0], UP),
        flat(&s, 1, [9.0, 2.0, 2.0], DOWN),
    );
    s.joints
        .push(joint("Weld", vec![a], vec![b], FaceJoint::Bonded));
    let root: Vec<BodyFace> = (0..2)
        .map(|b| flat(&s, b, [0.0, 2.0, 1.0 + 2.0 * b as f64], [-1.0, 0.0, 0.0]))
        .collect();
    s.restraints = vec![hold(Hold::Clamp, root)];
    let warm = Load::Heat {
        rise: 100.0,
        bodies: Vec::new(),
    };
    let r = run(&s, &[warm]).unwrap();
    // The curvature away from the clamp: from the mean slope of two spans.
    let mean = |from: f64, to: f64| {
        let all = r.field.nodes.iter().zip(&r.field.displacement);
        let near = all.filter(|n| n.0.x > from && n.0.x < to && n.0.z < 1e-9);
        let (sum, x, count) = near.fold((0.0, 0.0, 0.0), |(s, x, c), n| {
            (s + n.1.z, x + n.0.x, c + 1.0)
        });
        (x / count, sum / count)
    };
    let (a, b, c) = (mean(14.0, 20.0), mean(32.0, 38.0), mean(50.0, 56.0));
    let slope = |p: (f64, f64), q: (f64, f64)| (q.1 - p.1) / (q.0 - p.0);
    let curvature = (slope(b, c) - slope(a, b)) / (0.5 * (c.0 - a.0));
    let n = STEEL.young / ALLOY.young;
    let want = 24.0 * 100.0 * 12e-6 / (4.0 * (14.0 + n + 1.0 / n));
    near("the curvature", curvature.abs(), want, 0.02);
    // Hot strips do not bend without the difference: the steel side is hollow.
    assert!(curvature < 0.0, "error: bent the wrong way: {curvature}");
}

/// Two sleeves under a preloaded bolt; a load at the head goes into the bolt
/// by the stiffness of both.
#[test]
fn a_bolted_joint_shares_the_load_by_stiffness() {
    let sleeves = [ring(5.0, 11.0, 0.0, 14.0), ring(5.0, 11.0, 14.0, 24.0)];
    let mut s = Structure {
        bodies: vec![
            body("Flange", &sleeves[0], STEEL, 3.5),
            body("Cover", &sleeves[1], ALLOY, 3.0),
        ],
        ..Structure::default()
    };
    let (a, b) = (
        flat(&s, 0, [8.0, 0.0, 14.0], UP),
        flat(&s, 1, [8.0, 0.0, 14.0], DOWN),
    );
    s.joints
        .push(joint("Gasket", vec![a], vec![b], FaceJoint::Sliding));
    let (head, nut) = (
        flat(&s, 1, [8.0, 0.0, 24.0], UP),
        flat(&s, 0, [8.0, 0.0, 0.0], DOWN),
    );
    let bolt = Bolt {
        ends: [vec![head], vec![nut]],
        axis: [DVec3::Z * 24.0, DVec3::ZERO],
        // The whole ring is near the axis, so the pressure is even.
        diameter: 11.5,
        bearing: [11.5; 2],
        material: STEEL,
        preload: Some(20_000.0),
    };
    let stiff = STEEL.young * PI * 11.5f64.powi(2) / 4.0 / 24.0;
    s.joints.push(Joint {
        name: "Bolt".into(),
        kind: JointKind::Bolt(bolt),
    });
    let mut round_faces = round(&s, 0, 5.0);
    round_faces.extend(round(&s, 1, 5.0));
    s.restraints = vec![
        hold(Hold::Slide, vec![nut]),
        hold(no_turning(), round_faces),
    ];
    let lift = Load::Faces {
        action: Action::Force(DVec3::Z * 9000.0),
        faces: vec![head],
    };
    let tight = run(&s, &[]).unwrap();
    near(
        "the preload",
        tight.joints[1].tension.unwrap(),
        20_000.0,
        1e-6,
    );
    near(
        "the pressure of the gasket",
        tight.joints[0].force.z,
        -20_000.0,
        1e-4,
    );
    let area = PI * (121.0 - 25.0);
    let pressed = &tight.joints[0];
    let mean = -pressed.force.z / pressed.area;
    near("the mean pressure", mean, 20_000.0 / area, 5e-3);
    // The largest at a node: at the round rim the two meshes differ.
    near(
        "the largest pressure",
        pressed.pressure,
        20_000.0 / area,
        0.05,
    );

    let r = run(&s, &[lift]).unwrap();
    let parts = 1.0 / (14.0 / (STEEL.young * area) + 10.0 / (ALLOY.young * area));
    let want = 20_000.0 + 9000.0 * stiff / (stiff + parts);
    near(
        "the bolt under load",
        r.joints[1].tension.unwrap(),
        want,
        2e-3,
    );
    near(
        "what is left on the gasket",
        r.joints[0].force.z,
        9000.0 - want,
        5e-3,
    );
}

/// A block on a spring to the ground moves by force over stiffness.
#[test]
fn a_spring_holds_by_its_stiffness() {
    let solid = cuboid([0.0; 3], [20.0, 20.0, 10.0]);
    let mut s = Structure {
        bodies: vec![body("Table", &solid, STEEL, 5.0)],
        ..Structure::default()
    };
    let foot = flat(&s, 0, [5.0, 5.0, 0.0], DOWN);
    s.joints.push(Joint {
        name: "Leg".into(),
        kind: JointKind::Spring(Spring {
            ends: [vec![foot], Vec::new()],
            stiffness: DVec3::new(100.0, 200.0, 50.0),
            turning: DVec3::splat(1e6),
        }),
    });
    let push = Load::Faces {
        action: Action::Force(DVec3::new(10.0, 20.0, -30.0)),
        faces: vec![foot],
    };
    let r = run(&s, &[push]).unwrap();
    let mean = r.field.displacement.iter().sum::<DVec3>() / r.field.nodes.len() as f64;
    same("the motion", mean, DVec3::new(0.1, 0.1, -0.6), 2e-3);
    same(
        "the force of the spring",
        r.joints[0].force,
        DVec3::new(-10.0, -20.0, 30.0),
        1e-4,
    );
}

/// One body without joints is the case of a single part, to the last digit.
#[test]
fn one_body_gives_the_numbers_of_a_part() {
    let solid = crate::common::bracket();
    let mut s = Structure {
        bodies: vec![body("Bracket", &solid, STEEL, 6.0)],
        ..Structure::default()
    };
    let holes = round(&s, 0, 4.0);
    let wall = flat(&s, 0, [0.0, -20.0, 40.0], [-1.0, 0.0, 0.0]);
    s.restraints = vec![hold(Hold::Clamp, holes.clone())];
    let action = Action::Pressure(1.0);
    let faces = vec![wall];
    let gravity = Load::Gravity {
        pull: DVec3::Z * -9810.0,
    };
    let r = run(&s, &[Load::Faces { action, faces }, gravity]).unwrap();
    let load = |action, faces| kangal_analysis::Load { action, faces };
    let weight = Action::Gravity {
        pull: DVec3::Z * -9810.0,
        density: 7850.0,
    };
    let case = StaticCase {
        solid: &solid,
        material: STEEL,
        mesh: MeshSpec::of_size(6.0),
        restraints: vec![kangal_analysis::Restraint {
            hold: Hold::Clamp,
            faces: holes.iter().map(|f| f.face).collect(),
            narrow: Vec::new(),
        }],
        loads: vec![load(action, vec![wall.face]), load(weight, Vec::new())],
    };
    let one = watched(|w| compute(&case, w)).unwrap();
    near("the energy", r.field.energy, one.energy, 1e-12);
    near(
        "the stress",
        r.field.max_von_mises.value,
        one.max_von_mises.value,
        1e-12,
    );
    assert_eq!(r.field.displacement.len(), one.displacement.len());
}
