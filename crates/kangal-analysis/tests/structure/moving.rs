// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blows, drops, motions over time and responses by modes of solids
//! (docs/design/impact.md, nonlinear.md, response-by-modes.md).

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::impact::*;
use kangal_analysis::structure::nonlinear::motion::{compute_motion_on, Course};
use kangal_analysis::structure::nonlinear::{Behaviour, Nonlinear};
use kangal_analysis::structure::shaken::{respond, Case, Driven, Losses, Place};
use kangal_analysis::structure::*;
use kangal_analysis::{Action, Hold, Material, Meshed};
use kangal_response::{
    Curve, Damping, DesignSpectrum, FrequencyRange, Interpolation, Quantity, SpectrumCase, Start,
};

const DENSITY: f64 = 7.85e-9;

fn meshes(s: &Structure) -> Vec<Meshed> {
    watched(|w| mesh_structure(s, w)).unwrap()
}

/// A block of two welded halves falls flat on the floor and jumps back.
#[test]
fn a_welded_block_falls() {
    let solids = [
        cuboid([0.0; 3], [10.0, 10.0, 10.0]),
        cuboid([0.0, 0.0, 10.0], [10.0, 10.0, 25.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Foot", &solids[0], STEEL, 4.0),
            body("Head", &solids[1], STEEL, 5.0),
        ],
        ..Structure::default()
    };
    let seam = [
        flat(&s, 0, [5.0, 5.0, 10.0], [0.0, 0.0, 1.0]),
        flat(&s, 1, [5.0, 5.0, 10.0], [0.0, 0.0, -1.0]),
    ];
    s.joints.push(joint(
        "Weld",
        vec![seam[0]],
        vec![seam[1]],
        FaceJoint::Bonded,
    ));
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let impact = Impact::new(vec![Moving::default(); 2], End::Time(1.0));
    let drop = Drop::from(1000.0, [0.0, 0.0, -1.0]);
    let (result, report) =
        watched(|w| compute_drop_on(&s, &own, &drop, &impact, w, &mut |_| true)).unwrap();
    assert_eq!(result.ending, Ending::Left);
    assert!(result.notes.is_empty(), "{:?}", result.notes);
    assert!(
        report.rebound > 0.8 && report.rebound <= 1.0,
        "error: {report:?}"
    );
    // The front of the wave feels rho c v.
    let stress = hand::wave_stress(STEEL.young, DENSITY, drop.speed());
    near("the force of the floor", report.force, 100.0 * stress, 0.25);
    assert_eq!(result.bodies.len(), 2);
    assert_eq!(result.most.von_mises.len(), result.most.nodes.len());
    assert!(result.most.max_von_mises.value > 0.5 * stress);
    // What is held cannot fall.
    s.restraints = vec![hold(
        Hold::Clamp,
        vec![flat(&s, 0, [5.0, 5.0, 0.0], [0.0, 0.0, -1.0])],
    )];
    assert!(watched(|w| compute_drop_on(&s, &own, &drop, &impact, w, &mut |_| true)).is_err());
    // Glue that is strong enough holds, weak glue lets go.
    s.restraints.clear();
    for (strength, holds) in [(2_000.0, 100.0), (0.1, 0.0)] {
        if let JointKind::Faces { behaviour, .. } = &mut s.joints[0].kind {
            *behaviour = FaceJoint::Glued(Glue::layer(2_000.0, 0.4, 0.2, [strength; 2]));
        }
        let glued = watched(|w| compute_drop_on(&s, &own, &drop, &impact, w, &mut |_| true));
        let (result, _) = glued.unwrap();
        let glue = result.fastened.glue[0];
        assert_eq!((glue.joint, result.joints[0].0), (0, 0));
        near("glued in all", glue.holds + glue.gone, 100.0, 1e-9);
        near("what holds", glue.holds + 1.0, holds + 1.0, 1e-9);
        let told = result.notes.iter().any(|n| n.contains("gives way"));
        assert_eq!(told, holds == 0.0, "{:?}", result.notes);
    }
}

/// Two blocks one on the other with a spot weld between them, the upper one
/// thrown off: they go on together with half of its speed.
#[test]
fn a_spot_weld_takes_a_block_along() {
    let solids = [
        cuboid([0.0; 3], [10.0, 10.0, 10.0]),
        cuboid([0.0, 0.0, 10.0], [10.0, 10.0, 20.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Low", &solids[0], STEEL, 4.0),
            body("High", &solids[1], STEEL, 4.0),
        ],
        ..Structure::default()
    };
    let ends = [
        vec![flat(&s, 0, [5.0, 5.0, 10.0], [0.0, 0.0, 1.0])],
        vec![flat(&s, 1, [5.0, 5.0, 10.0], [0.0, 0.0, -1.0])],
    ];
    s.joints = vec![Joint {
        name: "Spot".into(),
        kind: JointKind::Weld(Weld {
            ends,
            shape: WeldShape::Spots {
                places: vec![DVec3::new(5.0, 5.0, 10.0)],
                diameter: 6.0,
            },
            material: STEEL,
        }),
    }];
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let speed = 1000.0;
    let up = Moving {
        velocity: DVec3::Z * speed,
        ..Moving::default()
    };
    let impact = Impact::new(vec![Moving::default(), up], End::Time(2e-4));
    let r = watched(|w| compute_impact_on(&s, &own, &impact, w, &mut |_| true)).unwrap();
    println!("on {:?}", r.notes);
    let late = &r.history[r.history.len() / 2..];
    for body in 0..2 {
        let sum: f64 = late.iter().map(|h| h.speed[body][2]).sum();
        near("its mean speed", sum / late.len() as f64, 0.5 * speed, 0.1);
    }
    let weld = &r.fastened.welds[0];
    // It pulls the lower block up.
    assert!(weld.pieces[0].force.z > 0.0, "{weld:?}");
    assert_eq!(r.joints[0].0, 0);
}

/// Two blocks with a bolt or a strut between them, thrown apart: a bolt is the
/// spring of a beam that is pulled, `E A / L`. Its tightening is named as left
/// out.
#[test]
fn a_bolt_holds_two_blocks_that_fly_apart() {
    let solids = [
        cuboid([0.0; 3], [10.0, 10.0, 10.0]),
        cuboid([0.0, 0.0, 30.0], [10.0, 10.0, 40.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Low", &solids[0], STEEL, 4.0),
            body("High", &solids[1], STEEL, 4.0),
        ],
        ..Structure::default()
    };
    let ends = [
        vec![flat(&s, 0, [5.0, 5.0, 10.0], [0.0, 0.0, 1.0])],
        vec![flat(&s, 1, [5.0, 5.0, 30.0], [0.0, 0.0, -1.0])],
    ];
    let soft = Material {
        young: 200.0,
        ..STEEL
    };
    s.joints = vec![Joint {
        name: "Bolt".into(),
        kind: JointKind::Bolt(Bolt {
            ends,
            axis: [DVec3::new(5.0, 5.0, 10.0), DVec3::new(5.0, 5.0, 30.0)],
            diameter: 4.0,
            bearing: [20.0; 2],
            material: soft,
            preload: Some(100.0),
        }),
    }];
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let mass = 0.5 * DENSITY * 1000.0;
    let stiffness = 200.0 * std::f64::consts::PI * 4.0 / 20.0;
    let swing = (mass / stiffness).sqrt();
    let speed = 1000.0;
    let up = Moving {
        velocity: DVec3::Z * speed,
        ..Moving::default()
    };
    let impact = Impact::new(vec![Moving::default(), up], End::Time(2.0 * swing));
    let r = watched(|w| compute_impact_on(&s, &own, &impact, w, &mut |_| true)).unwrap();
    println!("on {:?}", r.notes);
    assert!(r.notes.iter().any(|n| n.contains("tightening")));
    let carried = r.notes.iter().find(|n| n.contains("carries")).unwrap();
    let words: Vec<&str> = carried.split(' ').collect();
    let along: f64 = words[2].parse().unwrap();
    near("the pull", along, speed * (mass * stiffness).sqrt(), 0.05);
    near("the same", r.joints[0].1.tension.unwrap(), along, 0.01);
}

/// A bar clamped at x = 0, 100 long.
fn cantilever(solid: &kangal_geom::brep::Solid) -> Structure<'_> {
    let mut s = Structure {
        bodies: vec![body("Bar", solid, STEEL, 5.0)],
        ..Structure::default()
    };
    let end = flat(&s, 0, [0.0, 5.0, 3.0], [-1.0, 0.0, 0.0]);
    s.restraints = vec![hold(Hold::Clamp, vec![end])];
    s
}

fn tip(s: &Structure, force: DVec3) -> Load {
    Load::Faces {
        action: Action::Force(force),
        faces: vec![flat(s, 0, [100.0, 5.0, 3.0], [1.0, 0.0, 0.0])],
    }
}

/// A bent bar let go swings to the other side in half its natural time. The
/// end follows the sum of its bending modes: the second one, 2.5 % of the
/// way, moves the turning point by several percent.
#[test]
fn a_bent_bar_is_let_go() {
    let solid = cuboid([0.0; 3], [100.0, 10.0, 6.0]);
    let s = cantilever(&solid);
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let load = tip(&s, DVec3::Z * 20.0);
    let modes = watched(|w| compute_structure_modes_on(&s, &own, 4, w)).unwrap();
    let frequency = |i: usize| modes.field.modes[i].frequency;
    let first = frequency(0);
    let period = 1.0 / first;
    // The second mode of a slender bar in the same plane is near 6.27 times
    // the first; sideways and twisting ones are far from it.
    let off = |i: &usize| (frequency(*i) / first - 6.27).abs();
    let second = (1..4).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap();
    assert!(off(&second) < 0.5, "error: {}", frequency(second) / first);
    let how = Nonlinear {
        behaviours: vec![Behaviour::Elastic],
        watched: vec![(0, DVec3::new(100.0, 5.0, 3.0))],
        ..Nonlinear::default()
    };
    let mut course = Course::until(0.75 * period);
    course.loads = vec![vec![[0.0, 1.0], [0.0, 0.0]]];
    course.longest = Some(period / 120.0);
    course.frames = 4;
    let run =
        watched(|w| compute_motion_on(&s, &own, &[load], &how, &course, w, &mut |_| true)).unwrap();
    let at = |i: usize| run.result.history[run.points[i].history].watched[0][2];
    // The part of a mode in the shape under a force at the end: 12 / k⁴, k its
    // number of waves (4.694 for the second); the first has the rest.
    let part = 12.0 / 4.694f64.powi(4);
    let turn = |f: f64, t: f64| (std::f64::consts::TAU * f * t).cos();
    let wanted = |t: f64| (1.0 - part) * turn(first, t) + part * turn(frequency(second), t);
    let worst = (0..run.points.len())
        .map(|i| (at(i) / at(0) - wanted(run.points[i].time)).abs())
        .fold(0.0, f64::max);
    println!("off the sum of the modes by {worst:.4} of the start");
    assert!(worst < 0.02, "error: {worst}");
    assert!(run.doubt().is_none(), "error: {}", run.balance);
    assert_eq!(run.moving.len(), run.result.steps.len());
    let last = run.moving[run.moving.len() - 1].0;
    near("the end", last.unwrap(), course.end, 1e-9);
}

/// Two welded blocks that nothing holds fly on as they were thrown.
#[test]
fn free_bodies_may_move() {
    let solids = [
        cuboid([0.0; 3], [10.0, 10.0, 10.0]),
        cuboid([10.0, 0.0, 0.0], [20.0, 10.0, 10.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Left", &solids[0], STEEL, 6.0),
            body("Right", &solids[1], STEEL, 6.0),
        ],
        ..Structure::default()
    };
    let (a, b) = (
        flat(&s, 0, [10.0, 5.0, 5.0], [1.0, 0.0, 0.0]),
        flat(&s, 1, [10.0, 5.0, 5.0], [-1.0, 0.0, 0.0]),
    );
    s.joints
        .push(joint("Weld", vec![a], vec![b], FaceJoint::Bonded));
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let how = Nonlinear {
        behaviours: vec![Behaviour::Elastic; 2],
        ..Nonlinear::default()
    };
    let mut course = Course::until(1e-3);
    course.loaded_start = false;
    course.velocities = vec![DVec3::X * 100.0; 2];
    let run = watched(|w| compute_motion_on(&s, &own, &[], &how, &course, w, &mut |_| true));
    let run = run.unwrap();
    let last = &run.points[run.points.len() - 1];
    near(
        "the momentum",
        last.momentum[0],
        100.0 * DENSITY * 2000.0,
        1e-4,
    );
    // A joint that can part is for an impact.
    if let JointKind::Faces { behaviour, .. } = &mut s.joints[0].kind {
        *behaviour = FaceJoint::Touching;
    }
    let refused = watched(|w| compute_motion_on(&s, &own, &[], &how, &course, w, &mut |_| true));
    let why = refused.unwrap_err().to_string();
    assert!(why.contains("part"), "error: {why}");
}

/// All four kinds of response give what one mass on a spring does.
#[test]
fn responses_come_as_fields() {
    let solid = cuboid([0.0; 3], [100.0, 10.0, 6.0]);
    let s = cantilever(&solid);
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let load = tip(&s, DVec3::Z * 20.0);
    let still =
        watched(|w| compute_structure_on(&s, &own, std::slice::from_ref(&load), w)).unwrap();
    let shakes = [Shake::Loads(vec![load]), Shake::Base(DVec3::Z)];
    let basis = watched(|w| modal_basis_on(&s, &own, &shakes, 4, None, w)).unwrap();
    let losses = Losses {
        damping: Damping::default(),
        // One body: its ratio counts for every mode.
        of_bodies: vec![0.02],
    };
    let end = Place {
        at: DVec3::new(100.0, 5.0, 3.0),
        along: DVec3::Z,
    };
    let ask = |case: &Case| watched(|w| respond(&basis, &losses, case, &[end], w)).unwrap();
    let first = basis.frequencies[0];
    let (rest, stress) = (
        still.field.max_displacement.value,
        still.field.max_von_mises.value,
    );

    let harmonic = ask(&Case::Harmonic {
        driven: vec![Driven::new(0, Curve::constant(1.0), Quantity::Displacement)],
        range: FrequencyRange::new(0.0, 1.5 * first, 30),
    });
    assert!(harmonic.ratios.iter().all(|z| (z - 0.02).abs() < 1e-12));
    let place = &harmonic.places[0];
    near("the slow end", place.values[0], rest, 0.01);
    near(
        "the peak",
        place.peaks[0].amplitude,
        25.0 * 0.971 * rest,
        0.01,
    );
    near(
        "the field at the peak",
        harmonic.fields[0].field.max_displacement.value,
        place.peaks[0].amplitude,
        0.01,
    );
    assert!(harmonic.fields[0].field.max_von_mises.value > 15.0 * stress);

    // Pushed at once: nearly twice as far.
    let time = ask(&Case::Time {
        driven: vec![Driven::new(0, Curve::constant(1.0), Quantity::Displacement)],
        start: Start::Rest,
        end: 1.0 / first,
        step: None,
    });
    let twice = 1.0 + (-std::f64::consts::PI * 0.02f64).exp();
    near(
        "pushed at once",
        time.fields[0].field.max_displacement.value,
        twice * rest,
        0.04,
    );

    // An even spectrum of the base, and white noise about the first mode.
    let even = DesignSpectrum::new(Curve::constant(1000.0)).unwrap();
    let spectrum = ask(&Case::Spectrum {
        shaken: vec![(1, even, 1.0)],
        rules: SpectrumCase::default(),
    });
    let w = std::f64::consts::TAU * first;
    let size = spectrum.places[0].size.unwrap();
    // The end of a cantilever moves 1.566 times as far as the mass that goes
    // with its first mode.
    near("by a spectrum", size, 1.566 * 1000.0 / (w * w), 0.02);

    let density = 100.0;
    let table = vec![[0.05 * first, density], [2.0 * first, density]];
    let noise = Curve::new(table, Interpolation::Linear).unwrap();
    let random = ask(&Case::Random {
        driven: vec![Driven::new(1, noise, Quantity::Acceleration)],
    });
    let miles = kangal_response::hand::miles(first, 0.02, density) / (w * w);
    near(
        "by noise",
        random.places[0].size.unwrap(),
        1.566 * miles,
        0.03,
    );
    let field = &random.fields[0].field;
    near(
        "the field",
        field.max_displacement.value,
        random.places[0].size.unwrap(),
        0.02,
    );
    assert_eq!(random.crossings.len(), field.nodes.len());
    let most = (0..field.nodes.len())
        .max_by(|a, b| field.von_mises[*a].total_cmp(&field.von_mises[*b]))
        .unwrap();
    near("cycles per second", random.crossings[most], first, 0.03);
}
