// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two flanges with four bolts under pressure: statics of the whole.

use crate::common::subtract;
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{
    compute_nonlinear, Behaviour, Ending, Nonlinear, Stage,
};
use kangal_analysis::structure::*;
use kangal_analysis::{Action, Hold};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_cylinder;
use std::f64::consts::PI;

const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
const UP: [f64; 3] = [0.0, 0.0, 1.0];
const PRELOAD: f64 = 15_000.0;
const PULL: f64 = 20_000.0;
/// The radii of the holes and of the heads.
pub const HOLE: f64 = 4.5;
pub const BEARING: f64 = 8.0;
/// The distance of the bolts from the middle.
const CIRCLE: f64 = 45.0;

/// A disc with a bore and four holes of 9 mm.
pub fn flange(from: f64, to: f64) -> Solid {
    let mut out = ring(20.0, 60.0, from, to);
    for at in places() {
        let foot = Frame::new(at + DVec3::Z * (from - 1.0), DVec3::Z, DVec3::X).unwrap();
        out = subtract(&out, &make_cylinder(&foot, HOLE, to - from + 2.0).unwrap());
    }
    out
}

pub fn places() -> [DVec3; 4] {
    [DVec3::X, DVec3::Y, -DVec3::X, -DVec3::Y].map(|d| d * CIRCLE)
}

pub fn bolted(solids: &[Solid; 2], how: FaceJoint, size: f64) -> Structure<'_> {
    let mut s = Structure {
        bodies: vec![
            body("Lower flange", &solids[0], STEEL, size),
            body("Upper flange", &solids[1], STEEL, 0.9 * size),
        ],
        ..Structure::default()
    };
    let (a, b) = (
        flat(&s, 0, [30.0, 0.0, 15.0], UP),
        flat(&s, 1, [30.0, 0.0, 15.0], DOWN),
    );
    s.joints.push(joint("Seal", vec![a], vec![b], how));
    let (nut, head) = (
        flat(&s, 0, [30.0, 0.0, 0.0], DOWN),
        flat(&s, 1, [30.0, 0.0, 27.0], UP),
    );
    for (i, at) in places().into_iter().enumerate() {
        s.joints.push(Joint {
            name: format!("Bolt {}", i + 1),
            kind: JointKind::Bolt(Bolt {
                ends: [vec![head], vec![nut]],
                axis: [at + DVec3::Z * 27.0, at],
                diameter: 8.0,
                bearing: [BEARING; 2],
                material: STEEL,
                preload: Some(PRELOAD),
            }),
        });
    }
    let bore = round(&s, 0, 20.0);
    s.restraints = vec![hold(Hold::Clamp, bore)];
    s
}

/// Pulls the upper flange at its bore.
fn pull(s: &Structure) -> Load {
    Load::Faces {
        action: Action::Force(DVec3::Z * PULL),
        faces: round(s, 1, 20.0),
    }
}

/// The parts of a cut between the flanges: the bolts pull, the seal presses.
fn check_the_cut(how: FaceJoint) {
    let solids = [flange(0.0, 15.0), flange(15.0, 27.0)];
    let s = bolted(&solids, how, 13.0);
    let r = run(&s, &[pull(&s)]).unwrap();
    println!("on {how:?}: {} steps, {:?}", r.steps, r.joints[0].state);
    let bolts: Vec<f64> = r.joints[1..].iter().map(|j| j.tension.unwrap()).collect();
    println!("on tensions {bolts:.0?}, seal {:.0?}", r.joints[0].force);
    for t in &bolts {
        // Four places alike, on meshes that are not.
        near("a bolt", *t, bolts.iter().sum::<f64>() / 4.0, 0.02);
        assert!(
            *t > PRELOAD && *t < PRELOAD + PULL / 2.0,
            "error: a bolt carries {t}"
        );
    }
    let through = bolts.iter().sum::<f64>() + r.joints[0].force.z;
    near("the load through the cut", through, PULL, 1e-3);
    same("the reaction", r.field.reaction, DVec3::Z * -PULL, 1.0);
    let whole = PI * (3600.0 - 400.0 - 4.0 * 20.25);
    assert!(
        r.joints[0].area < 0.9 * whole,
        "error: a thin flange touches only around its bolts"
    );
}

#[test]
fn a_bolted_flange_is_in_balance() {
    check_the_cut(FaceJoint::Touching);
}

#[test]
#[ignore = "six minutes"]
fn a_bolted_flange_with_friction_is_in_balance() {
    check_the_cut(FaceJoint::Friction(0.15));
}

/// The bolts first, then the pull, by the nonlinear engine: elastic bodies
/// must come to where the static case takes them.
#[test]
fn bolts_first_then_the_load_as_in_the_static_case() {
    let solids = [flange(0.0, 15.0), flange(15.0, 27.0)];
    let s = bolted(&solids, FaceJoint::Touching, 13.0);
    let loads = [pull(&s)];
    let still = run(&s, &loads).unwrap();
    let how = Nonlinear {
        behaviours: vec![Behaviour::Elastic; 2],
        stages: vec![Stage::tighten("Bolts", 1, 0.0), Stage::all("Pull", 1, 1.0)],
        ..Nonlinear::default()
    };
    let r = watched(|w| compute_nonlinear(&s, &loads, &how, w, &mut |_| true)).unwrap();
    assert_eq!(r.ending, Ending::Complete);
    let tensions = |k: usize| &r.history[r.steps[k].history].tensions;
    for t in tensions(0) {
        near("a bolt tightened", *t, PRELOAD, 1e-6);
    }
    let seal = r.steps[1].contacts[0].force[2].abs();
    let bolts: f64 = tensions(1).iter().sum();
    println!("on tensions {:.0?}, seal {seal:.0}", tensions(1));
    near("the load through the cut", bolts - seal, PULL, 1e-3);
    for (t, j) in tensions(1).iter().zip(&still.joints[1..]) {
        near("a bolt as in the static case", *t, j.tension.unwrap(), 5e-3);
    }
}
