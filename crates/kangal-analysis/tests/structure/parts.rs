// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies, joints and runs for the tests of structures.

use crate::common::{cylinder_faces, plane_face, subtract};
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{AnalysisError, Axes, Hold, Material, MeshSpec, Watch};
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder};

pub const STEEL: Material = Material {
    young: 210_000.0,
    poisson: 0.3,
};
pub const ALLOY: Material = Material {
    young: 70_000.0,
    poisson: 0.3,
};

/// A box between two corners.
pub fn cuboid(lo: [f64; 3], hi: [f64; 3]) -> Solid {
    let (lo, d) = (DVec3::from(lo), DVec3::from(hi) - DVec3::from(lo));
    let frame = Frame::new(lo, DVec3::Z, DVec3::X).unwrap();
    make_box(&frame, d.x, d.y, d.z).unwrap()
}

/// A full round bar about z between two heights.
pub fn round_bar(radius: f64, from: f64, to: f64) -> Solid {
    let frame = Frame::new(DVec3::Z * from, DVec3::Z, DVec3::X).unwrap();
    make_cylinder(&frame, radius, to - from).unwrap()
}

/// A ring about z between two radii and two heights.
pub fn ring(inner: f64, outer: f64, from: f64, to: f64) -> Solid {
    let at = |z: f64| Frame::new(DVec3::Z * z, DVec3::Z, DVec3::X).unwrap();
    let disc = make_cylinder(&at(from), outer, to - from).unwrap();
    let bore = make_cylinder(&at(from - 1.0), inner, to - from + 2.0).unwrap();
    subtract(&disc, &bore)
}

pub fn body<'a>(name: &str, solid: &'a Solid, material: Material, size: f64) -> Body<'a> {
    Body {
        name: name.into(),
        solid,
        material,
        by_place: None,
        density: Some(7850.0),
        expansion: Some(12e-6),
        mesh: MeshSpec::of_size(size),
    }
}

/// The flat face of a body through `p` that looks along `n`.
pub fn flat(s: &Structure, body: usize, p: [f64; 3], n: [f64; 3]) -> BodyFace {
    let face = plane_face(s.bodies[body].solid, p, n);
    BodyFace { body, face }
}

/// The round faces of radius `r` of a body.
pub fn round(s: &Structure, body: usize, r: f64) -> Vec<BodyFace> {
    let faces: Vec<FaceId> = cylinder_faces(s.bodies[body].solid, r);
    assert!(!faces.is_empty(), "no round face of radius {r}");
    faces
        .into_iter()
        .map(|face| BodyFace { body, face })
        .collect()
}

pub fn joint(name: &str, first: Vec<BodyFace>, second: Vec<BodyFace>, how: FaceJoint) -> Joint {
    started(name, first, second, how, StartGap::Closed)
}

pub fn started(
    name: &str,
    first: Vec<BodyFace>,
    second: Vec<BodyFace>,
    behaviour: FaceJoint,
    start: StartGap,
) -> Joint {
    Joint {
        name: name.into(),
        kind: JointKind::Faces {
            first,
            second,
            behaviour,
            start,
            reach: None,
        },
    }
}

pub fn hold(hold: Hold, faces: Vec<BodyFace>) -> Restraint {
    Restraint {
        hold,
        faces,
        narrow: Vec::new(),
    }
}

/// No motion around the z axis: keeps round parts in the middle and lets
/// them breathe.
pub fn no_turning() -> Hold {
    Hold::Directions {
        axes: Axes::Around {
            point: DVec3::ZERO,
            direction: DVec3::Z,
        },
        values: [None, Some(0.0), None],
    }
}

pub fn run(s: &Structure, loads: &[Load]) -> Result<StructureResult, AnalysisError> {
    watched(|w| compute_structure(s, loads, w))
}

pub fn watched<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stage: &mut |_| true,
        stopped: || false,
    })
}

/// Fails unless `got` is `want` up to the part `off` of it.
#[track_caller]
pub fn near(what: &str, got: f64, want: f64, off: f64) {
    println!(
        "on {what}: {got:.6e}, wanted {want:.6e}, off {:.2e}",
        (got / want - 1.0).abs()
    );
    assert!(
        (got - want).abs() <= off * want.abs(),
        "error in {what}: {got} is not {want} within {off}"
    );
}

/// Fails unless the vectors agree up to `off`.
#[track_caller]
pub fn same(what: &str, got: DVec3, want: DVec3, off: f64) {
    println!("on {what}: {got}, wanted {want}");
    assert!(
        got.distance(want) <= off,
        "error in {what}: {got} is not {want}"
    );
}
