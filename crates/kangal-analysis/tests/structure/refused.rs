// SPDX-License-Identifier: AGPL-3.0-or-later
//! What cannot be computed is refused with the name of its body or joint.

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{Action, AnalysisError, Hold};
use kangal_geom::brep::Solid;

const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// A plate held below with a lid `gap` above it, joined by `how`.
fn lid(solids: &[Solid; 2], how: FaceJoint) -> Structure<'_> {
    let mut s = Structure {
        bodies: vec![
            body("Plate", &solids[0], STEEL, 5.0),
            body("Lid", &solids[1], STEEL, 5.0),
        ],
        ..Structure::default()
    };
    let bottom = solids[1]
        .vertices
        .iter()
        .map(|v| v.z)
        .fold(f64::MAX, f64::min);
    let a = flat(&s, 0, [5.0, 5.0, 10.0], UP);
    let b = flat(&s, 1, [5.0, 5.0, bottom], DOWN);
    s.joints.push(joint("Seat", vec![a], vec![b], how));
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [5.0, 5.0, 0.0], DOWN)])];
    s
}

fn solids(gap: f64) -> [Solid; 2] {
    [
        cuboid([0.0, 0.0, 0.0], [20.0, 20.0, 10.0]),
        cuboid([2.0, 2.0, 10.0 + gap], [18.0, 18.0, 16.0 + gap]),
    ]
}

fn push(s: &Structure, force: DVec3) -> Load {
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

#[track_caller]
fn says(e: AnalysisError, words: &[&str]) {
    let text = e.to_string();
    println!("on {text}");
    for w in words {
        assert!(text.contains(w), "error: \"{text}\" lacks \"{w}\"");
    }
}

#[test]
fn a_body_joined_to_nothing_is_named() {
    let both = solids(0.0);
    let mut s = lid(&both, FaceJoint::Bonded);
    s.joints.clear();
    let e = run(&s, &[push(&s, DVec3::Z)]).unwrap_err();
    says(e, &["Lid", "joined to nothing"]);
}

#[test]
fn a_load_along_a_free_motion_is_named() {
    let both = solids(0.0);
    let s = lid(&both, FaceJoint::Sliding);
    let e = run(&s, &[push(&s, DVec3::X * 10.0)]).unwrap_err();
    says(e, &["Lid", "along X", "nothing holds it"]);
    // Pressed straight down it may stay where it is.
    let r = run(&s, &[push(&s, DVec3::Z * -1000.0)]).unwrap();
    assert!(
        r.notes.iter().any(|n| n.contains("Lid")),
        "error: {:?}",
        r.notes
    );
    near("the force on the plate", r.joints[0].force.z, -1000.0, 1e-5);
}

#[test]
fn faces_that_do_not_meet_are_named_with_their_distance() {
    let both = solids(3.0);
    let s = lid(&both, FaceJoint::Bonded);
    let e = run(&s, &[push(&s, DVec3::Z)]).unwrap_err();
    says(e, &["Seat", "do not meet", "3.0"]);
}

#[test]
fn missing_values_are_named_with_their_body() {
    let both = solids(0.0);
    let mut s = lid(&both, FaceJoint::Bonded);
    s.bodies[1].density = None;
    s.bodies[0].expansion = None;
    let gravity = Load::Gravity {
        pull: DVec3::Z * -9810.0,
    };
    says(run(&s, &[gravity]).unwrap_err(), &["Lid", "no density"]);
    let heat = |bodies| Load::Heat { rise: 10.0, bodies };
    says(
        run(&s, &[heat(vec![])]).unwrap_err(),
        &["Plate", "expansion"],
    );
    // Only the lid gets warm: the plate needs no value.
    assert!(run(&s, &[heat(vec![1])]).is_ok());
}

#[test]
fn a_structure_without_restraints_is_free() {
    let both = solids(0.0);
    let mut s = lid(&both, FaceJoint::Bonded);
    s.restraints.clear();
    let e = run(&s, &[push(&s, DVec3::Z)]).unwrap_err();
    assert_eq!(e, AnalysisError::FreeToMove(6));
}

#[test]
fn more_bodies_than_can_be_held_against_each_other_are_refused() {
    let one = cuboid([0.0; 3], [1.0; 3]);
    let s = Structure {
        bodies: (0..1001).map(|_| body("Ball", &one, STEEL, 1.0)).collect(),
        ..Structure::default()
    };
    says(run(&s, &[]).unwrap_err(), &["1001 bodies"]);
}
