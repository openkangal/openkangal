// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints that can part: pressure, gaps, press fits, friction.

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{Action, AnalysisError, Hold, Stage, Watch};
use kangal_geom::brep::Solid;
use std::f64::consts::PI;

const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// Two blocks of the same outline on each other, `gap` apart, each kept in
/// place by sliders on two sides and the lower one from below.
fn stack(gap: f64) -> [Solid; 2] {
    [
        cuboid([0.0, 0.0, 0.0], [20.0, 20.0, 15.0]),
        cuboid([0.0, 0.0, 15.0 + gap], [20.0, 20.0, 25.0 + gap]),
    ]
}

fn guided<'a>(solids: &'a [Solid; 2], gap: f64, how: FaceJoint, start: StartGap) -> Structure<'a> {
    let mut s = Structure {
        bodies: vec![
            body("Base", &solids[0], STEEL, 6.0),
            body("Block", &solids[1], ALLOY, 4.5),
        ],
        ..Structure::default()
    };
    let a = flat(&s, 0, [5.0, 5.0, 15.0], UP);
    let b = flat(&s, 1, [5.0, 5.0, 15.0 + gap], DOWN);
    s.joints.push(started("Seat", vec![a], vec![b], how, start));
    let mut sides = Vec::new();
    for (b, z) in [(0, 5.0), (1, 20.0 + gap)] {
        sides.push(flat(&s, b, [0.0, 5.0, z], [-1.0, 0.0, 0.0]));
        sides.push(flat(&s, b, [5.0, 0.0, z], [0.0, -1.0, 0.0]));
    }
    let bottom = flat(&s, 0, [5.0, 5.0, 0.0], DOWN);
    s.restraints = vec![hold(Hold::Slide, vec![bottom]), hold(Hold::Slide, sides)];
    s
}

fn on_top(s: &Structure, force: DVec3) -> Load {
    let top = s.bodies[1]
        .solid
        .vertices
        .iter()
        .map(|v| v.z)
        .fold(f64::MIN, f64::max);
    Load::Faces {
        action: Action::Force(force),
        faces: vec![flat(s, 1, [5.0, 5.0, top], UP)],
    }
}

/// An even load goes through two meshes that do not match as an even
/// pressure, and nothing is known beforehand of what touches.
#[test]
fn an_even_load_presses_evenly() {
    let both = stack(0.0);
    for how in [FaceJoint::Touching, FaceJoint::Sliding] {
        let s = guided(&both, 0.0, how, StartGap::Closed);
        let r = run(&s, &[on_top(&s, DVec3::Z * -8000.0)]).unwrap();
        let j = &r.joints[0];
        println!("on {how:?}: {} steps", r.steps);
        near("the force", j.force.z, -8000.0, 1e-5);
        near("the area", j.area, 400.0, 1e-6);
        near("the largest pressure", j.pressure, 20.0, 1e-3);
        assert_eq!(j.state, JointState::Holding);
        assert!(j.gap < 1e-9, "error: a gap of {}", j.gap);
        for (b, z) in [(0, 15.0), (1, 15.0)] {
            for n in r.bodies[b].nodes.clone() {
                let on = (r.field.nodes[n].z - z).abs() < 1e-9;
                let want = if on { 20.0 } else { 0.0 };
                let p = r.pressure[n];
                assert!(
                    (p - want).abs() < 0.05,
                    "error in the pressure: {p} is not {want}"
                );
            }
        }
    }
}

/// A block that is only laid on another one comes off when it is pulled.
#[test]
fn a_pulled_block_comes_off() {
    let both = stack(0.0);
    let s = guided(&both, 0.0, FaceJoint::Touching, StartGap::Closed);
    let e = run(&s, &[on_top(&s, DVec3::Z * 100.0)]).unwrap_err();
    let text = e.to_string();
    println!("on {text}");
    assert!(text.contains("Block"), "error: {text}");
}

/// A gap closes first; then both blocks share the load like two springs.
#[test]
fn a_gap_closes_before_it_carries() {
    for as_drawn in [false, true] {
        let drawn = if as_drawn { 0.002 } else { 0.0 };
        let both = stack(drawn);
        let start = if as_drawn {
            StartGap::AsDrawn
        } else {
            StartGap::Set(0.002)
        };
        let mut s = guided(&both, drawn, FaceJoint::Touching, start);
        // The upper block hangs on a bed of springs.
        let top = flat(&s, 1, [5.0, 5.0, 25.0 + drawn], UP);
        let bed = Hold::Elastic {
            across: 2000.0,
            along: 0.0,
        };
        s.restraints.push(hold(bed, vec![top]));
        let below = 15.0 / (STEEL.young * 400.0) + 10.0 / (ALLOY.young * 400.0);
        let hanging = 1.0 / (2000.0 * 400.0);
        // Too little to close it: the bed carries all.
        let light = run(&s, &[on_top(&s, DVec3::Z * -1000.0)]).unwrap();
        assert_eq!(light.joints[0].state, JointState::Open);
        assert_eq!(light.joints[0].force, DVec3::ZERO);
        // The rest divides by the stiffness of both ways.
        let r = run(&s, &[on_top(&s, DVec3::Z * -6000.0)]).unwrap();
        let through = (6000.0 * hanging - 0.002) / (hanging + below);
        near(
            "the force through the gap",
            -r.joints[0].force.z,
            through,
            1e-4,
        );
        assert_eq!(r.joints[0].state, JointState::Holding);
    }
}

/// Lamé: a ring pressed on another one of the same length, `d` too large in
/// radius. `p = d / (b (Ai + Ao))` with the compliances of both rings.
#[test]
fn a_press_fit_has_the_pressure_of_lame() {
    let (a, b, c, d) = (6.0, 10.0, 16.0, 0.008);
    for as_drawn in [false, true] {
        let over = if as_drawn { d } else { 0.0 };
        let rings = [ring(a, b + over, 0.0, 6.0), ring(b, c, 0.0, 6.0)];
        let mut s = Structure {
            bodies: vec![
                body("Shaft", &rings[0], STEEL, 2.0),
                body("Hub", &rings[1], ALLOY, 2.5),
            ],
            ..Structure::default()
        };
        let (shaft, hub) = (round(&s, 0, b + over), round(&s, 1, b));
        let start = if as_drawn {
            StartGap::AsDrawn
        } else {
            StartGap::Set(-d)
        };
        s.joints.push(started(
            "Fit",
            shaft.clone(),
            hub.clone(),
            FaceJoint::Touching,
            start,
        ));
        let bottoms = vec![
            flat(&s, 0, [8.0, 0.0, 0.0], DOWN),
            flat(&s, 1, [13.0, 0.0, 0.0], DOWN),
        ];
        let mut turning = round(&s, 0, a);
        turning.extend(round(&s, 1, c));
        s.restraints = vec![hold(Hold::Slide, bottoms), hold(no_turning(), turning)];
        let r = run(&s, &[]).unwrap();
        let inner = ((b * b + a * a) / (b * b - a * a) - STEEL.poisson) / STEEL.young;
        let outer = ((c * c + b * b) / (c * c - b * b) + ALLOY.poisson) / ALLOY.young;
        let p = d / (b * (inner + outer));
        println!("on {} steps", r.steps);
        let on_fit = r.bodies[0].nodes.clone().filter(|n| r.pressure[*n] > 0.0);
        let all: Vec<f64> = on_fit.map(|n| r.pressure[n]).collect();
        let mean = all.iter().sum::<f64>() / all.len() as f64;
        near("the mean pressure", mean, p, 0.02);
        near("the largest pressure", r.joints[0].pressure, p, 0.12);
        near("the area", r.joints[0].area, 2.0 * PI * b * 6.0, 0.01);
        // No force: the pressures of a ring cancel.
        same(
            "the force",
            r.joints[0].force,
            DVec3::ZERO,
            0.02 * p * r.joints[0].area,
        );
        assert_eq!(r.joints[0].state, JointState::Holding);
    }
}

/// A block on a plate, pulled down and along as on a slope of `angle`.
fn on_a_slope(friction: f64, tangent: f64) -> Result<StructureResult, AnalysisError> {
    let both = [
        cuboid([0.0, 0.0, 0.0], [40.0, 30.0, 8.0]),
        cuboid([10.0, 8.0, 8.0], [28.0, 22.0, 16.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Slope", &both[0], STEEL, 6.0),
            body("Block", &both[1], STEEL, 4.0),
        ],
        ..Structure::default()
    };
    let (a, b) = (
        flat(&s, 0, [5.0, 5.0, 8.0], UP),
        flat(&s, 1, [15.0, 15.0, 8.0], DOWN),
    );
    s.joints.push(joint(
        "Grip",
        vec![a],
        vec![b],
        FaceJoint::Friction(friction),
    ));
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [5.0, 5.0, 0.0], DOWN)])];
    let pull = DVec3::new(tangent, 0.0, -1.0).normalize() * 9810.0;
    run(&s, &[Load::Gravity { pull }])
}

/// A block stays on a slope whose tangent is below the friction and slides
/// off a steeper one.
#[test]
fn a_block_on_a_slope_sticks_up_to_the_friction() {
    let r = on_a_slope(0.3, 0.27).unwrap();
    let f = r.joints[0].force;
    println!("on {} steps, {:?}", r.steps, r.joints[0].state);
    near("friction against pressure", (f.x / f.z).abs(), 0.27, 1e-4);
    let e = on_a_slope(0.3, 0.33).unwrap_err().to_string();
    println!("on {e}");
    assert!(
        e.contains("Block") && e.contains("stay in place"),
        "error: {e}"
    );
    // A rough face holds on any slope that does not turn the block over.
    assert!(on_a_slope(0.9, 0.33).is_ok());
}

/// A block pulled along harder than the friction allows, held by a spring:
/// the spring takes what the friction does not.
#[test]
fn sliding_friction_is_the_pressure_times_its_number() {
    let both = [
        cuboid([0.0, 0.0, 0.0], [40.0, 30.0, 8.0]),
        cuboid([10.0, 8.0, 8.0], [28.0, 22.0, 14.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Table", &both[0], STEEL, 6.0),
            body("Block", &both[1], STEEL, 4.0),
        ],
        ..Structure::default()
    };
    let (a, b) = (
        flat(&s, 0, [5.0, 5.0, 8.0], UP),
        flat(&s, 1, [15.0, 15.0, 8.0], DOWN),
    );
    s.joints
        .push(joint("Grip", vec![a], vec![b], FaceJoint::Friction(0.2)));
    let top = flat(&s, 1, [15.0, 15.0, 14.0], UP);
    s.joints.push(Joint {
        name: "Spring".into(),
        kind: JointKind::Spring(Spring {
            ends: [vec![top], Vec::new()],
            stiffness: DVec3::new(1000.0, 1000.0, 0.0),
            turning: DVec3::ZERO,
        }),
    });
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [5.0, 5.0, 0.0], DOWN)])];
    let r = run(&s, &[on_top(&s, DVec3::new(300.0, 0.0, -1000.0))]).unwrap();
    println!("on {} steps", r.steps);
    assert_eq!(r.joints[0].state, JointState::Sliding);
    near("the pressing force", r.joints[0].force.z, -1000.0, 1e-4);
    near("the friction", r.joints[0].force.x, 200.0, 2e-3);
    near("the spring", r.joints[1].force.x, -100.0, 4e-3);
}

/// A block loaded near its edge tips on its seat: part of it opens, and the
/// pressure acts under the load.
#[test]
fn an_eccentric_load_opens_the_seat() {
    let both = [
        cuboid([0.0, 0.0, 0.0], [40.0, 20.0, 10.0]),
        cuboid([8.0, 3.0, 10.0], [32.0, 17.0, 20.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Table", &both[0], STEEL, 5.0),
            body("Block", &both[1], STEEL, 3.0),
        ],
        ..Structure::default()
    };
    let (a, b) = (
        flat(&s, 0, [5.0, 5.0, 10.0], UP),
        flat(&s, 1, [15.0, 10.0, 10.0], DOWN),
    );
    s.joints
        .push(joint("Seat", vec![a], vec![b], FaceJoint::Rough));
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [5.0, 5.0, 0.0], DOWN)])];
    let push = Load::Faces {
        action: Action::Remote {
            force: DVec3::Z * -5000.0,
            moment: DVec3::ZERO,
            at: Some(DVec3::new(29.0, 10.0, 20.0)),
            follows: false,
        },
        faces: vec![flat(&s, 1, [15.0, 10.0, 20.0], UP)],
    };
    let r = run(&s, &[push]).unwrap();
    let j = &r.joints[0];
    println!(
        "on {} steps, {:.1} of 336 mm² touch, gap {:.2e}",
        r.steps, j.area, j.gap
    );
    assert_eq!(j.state, JointState::PartlyOpen);
    assert!(
        j.area > 40.0 && j.area < 250.0 && j.gap > 0.0,
        "error: {j:?}"
    );
    near("the pressing force", j.force.z, -5000.0, 1e-4);
    // Where the resultant goes through the seat.
    let x = j.at.x - j.moment.y / j.force.z;
    near("the place of the force", x, 29.0, 1e-3);
}

/// Bolts are tightened before the load: the flange stays closed until the
/// load has used up the preload.
#[test]
fn a_flange_opens_when_the_preload_is_used_up() {
    let sleeves = [ring(5.0, 11.0, 0.0, 12.0), ring(5.0, 11.0, 12.0, 22.0)];
    let mut s = Structure {
        bodies: vec![
            body("Flange", &sleeves[0], STEEL, 4.0),
            body("Cover", &sleeves[1], STEEL, 3.5),
        ],
        ..Structure::default()
    };
    let (a, b) = (
        flat(&s, 0, [8.0, 0.0, 12.0], UP),
        flat(&s, 1, [8.0, 0.0, 12.0], DOWN),
    );
    s.joints
        .push(joint("Gasket", vec![a], vec![b], FaceJoint::Touching));
    let (head, nut) = (
        flat(&s, 1, [8.0, 0.0, 22.0], UP),
        flat(&s, 0, [8.0, 0.0, 0.0], DOWN),
    );
    s.joints.push(Joint {
        name: "Bolt".into(),
        kind: JointKind::Bolt(Bolt {
            ends: [vec![head], vec![nut]],
            axis: [DVec3::Z * 22.0, DVec3::ZERO],
            diameter: 11.0,
            bearing: [11.5; 2],
            material: STEEL,
            preload: Some(10_000.0),
        }),
    });
    let mut round_faces = round(&s, 0, 5.0);
    round_faces.extend(round(&s, 1, 5.0));
    s.restraints = vec![
        hold(Hold::Slide, vec![nut]),
        hold(no_turning(), round_faces),
    ];
    let lift = |f: f64| Load::Faces {
        action: Action::Force(DVec3::Z * f),
        faces: vec![head],
    };
    let (kb, kp) = (PI * 121.0 / 4.0, PI * 96.0);
    for load in [0.0, 6000.0] {
        let r = run(&s, &[lift(load)]).unwrap();
        println!("on {} steps", r.steps);
        let want = 10_000.0 + load * kb / (kb + kp);
        near("the bolt", r.joints[1].tension.unwrap(), want, 2e-3);
        assert_eq!(r.joints[0].state, JointState::Holding);
    }
    // More than it can hold: the bolt alone carries.
    let r = run(&s, &[lift(20_000.0)]).unwrap();
    near(
        "the bolt alone",
        r.joints[1].tension.unwrap(),
        20_000.0,
        1e-5,
    );
    assert_eq!(r.joints[0].state, JointState::Open);
    assert!(
        r.notes.iter().any(|n| n.contains("Gasket")),
        "error: {:?}",
        r.notes
    );
}

/// Each step is told, and an answer of no ends the computation.
#[test]
fn the_steps_can_be_watched_and_stopped() {
    let both = stack(0.0);
    let s = guided(&both, 0.0, FaceJoint::Touching, StartGap::Closed);
    let load = [on_top(&s, DVec3::Z * -8000.0)];
    let mut solving = 0;
    let mut watch = Watch {
        stage: &mut |s| {
            solving += usize::from(s == Stage::Solve);
            true
        },
        stopped: || false,
    };
    let r = compute_structure(&s, &load, &mut watch).unwrap();
    assert_eq!(solving, r.steps, "error in the number of steps");
    let mut left = 2;
    let mut watch = Watch {
        stage: &mut |s| {
            left -= usize::from(s == Stage::Solve);
            left > 0
        },
        stopped: || false,
    };
    let e = compute_structure(&s, &load, &mut watch).unwrap_err();
    assert_eq!(e, AnalysisError::Stopped);
}
