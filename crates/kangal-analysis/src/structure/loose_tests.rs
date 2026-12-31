// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the free motions.

use super::*;
use crate::structure::{Body, Restraint};
use crate::{Material, MeshSpec};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame as Axes;
use kangal_geom::primitive::{make_box, make_cylinder};

fn cuboid(z: f64) -> Solid {
    let frame = Axes::new(DVec3::Z * z, DVec3::Z, DVec3::X).unwrap();
    make_box(&frame, 30.0, 20.0, 10.0).unwrap()
}

fn structure<'a>(
    solids: &[&'a Solid],
    joints: Vec<(BodyFace, BodyFace, FaceJoint)>,
) -> Structure<'a> {
    let body = |(i, solid): (usize, &&'a Solid)| Body {
        name: format!("Body {i}"),
        solid,
        material: Material {
            young: 1.0,
            poisson: 0.3,
        },
        by_place: None,
        density: None,
        expansion: None,
        mesh: MeshSpec::of_size(1.0),
    };
    let joint = |(a, b, behaviour)| Joint {
        name: "Joint".into(),
        kind: JointKind::Faces {
            first: vec![a],
            second: vec![b],
            behaviour,
            start: Default::default(),
            reach: None,
        },
    };
    Structure {
        bodies: solids.iter().enumerate().map(body).collect(),
        joints: joints.into_iter().map(joint).collect(),
        ..Structure::default()
    }
}

/// The face of a solid that looks along `n`.
fn facing(solid: &Solid, body: usize, n: DVec3) -> BodyFace {
    let along = |f: &usize| {
        let face = &solid.faces[*f];
        let middle = face.surface.project(solid.vertices[0]);
        face.normal(middle).dot(n) > 0.99
    };
    let face = (0..solid.faces.len()).find(along).unwrap();
    BodyFace { body, face }
}

#[test]
fn joints_take_the_motions_they_block() {
    let (low, high) = (cuboid(0.0), cuboid(10.0));
    let (top, bottom) = (facing(&low, 0, DVec3::Z), facing(&high, 1, DVec3::NEG_Z));
    for (how, always, floats) in [
        (FaceJoint::Bonded, 0, false),
        (FaceJoint::Sliding, 3, true),
        (FaceJoint::Touching, 3, true),
        (FaceJoint::Rough, 0, true),
        (FaceJoint::Friction(0.2), 0, true),
        (FaceJoint::Friction(0.0), 3, true),
    ] {
        let mut s = structure(&[&low, &high], vec![(top, bottom, how)]);
        // Without restraints the pair moves as one too.
        assert_eq!(
            freedom_unheld(&s).unwrap().always.len(),
            6 + always,
            "{how:?}"
        );
        s.restraints.push(Restraint {
            hold: Hold::Clamp,
            faces: vec![facing(&low, 0, DVec3::NEG_Z)],
            narrow: Vec::new(),
        });
        let f = freedom(&s).unwrap();
        assert_eq!(f.always.len(), always, "{how:?}");
        assert_eq!(f.floating, [false, floats], "{how:?}");
        for m in &f.always {
            assert!(m.amount(0) < 1e-9 && m.amount(1) > 0.1);
            assert_eq!(m.in_words(&s, &f.frames).0, "Body 1");
        }
    }
}

/// A pin in a hole can turn and slide along it, whatever its triangles are.
#[test]
fn a_pin_turns_in_its_hole() {
    let pin = make_cylinder(&Axes::WORLD, 5.0, 40.0).unwrap();
    let plate = {
        let block = make_box(
            &Axes::new(DVec3::new(-20.0, -20.0, 10.0), DVec3::Z, DVec3::X).unwrap(),
            40.0,
            40.0,
            12.0,
        )
        .unwrap();
        let tool = make_cylinder(&Axes::WORLD, 5.0, 40.0).unwrap();
        let cut = kangal_geom::boolean::subtract(&block, &tool).unwrap();
        cut.solid().unwrap().clone()
    };
    let round = |s: &Solid, body: usize| {
        let is = |f: &usize| {
            matches!(
                s.faces[*f].surface,
                kangal_geom::surface::Surface::Cylinder(_)
            )
        };
        let face = (0..s.faces.len()).find(is).unwrap();
        BodyFace { body, face }
    };
    let mut s = structure(
        &[&plate, &pin],
        vec![(round(&pin, 1), round(&plate, 0), FaceJoint::Touching)],
    );
    s.restraints.push(Restraint {
        hold: Hold::Clamp,
        faces: vec![facing(&plate, 0, DVec3::X)],
        narrow: Vec::new(),
    });
    let f = freedom(&s).unwrap();
    assert_eq!(f.always.len(), 2);
    let mut words: Vec<String> = f
        .always
        .iter()
        .map(|m| m.in_words(&s, &f.frames).1)
        .collect();
    words.sort();
    assert_eq!(words, ["slide along Z", "turn about Z"]);
}
