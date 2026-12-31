// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equal bodies are found and get one mesh (docs/design/mesh-shared.md).

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::*;
use kangal_geom::geom::Plane;
use kangal_geom::transform::Transform;

/// By 37 degrees about (1, 2, -2)/3, then shifted.
fn motion() -> Transform {
    let axis = DVec3::new(1.0, 2.0, -2.0);
    let turn = Transform::rotation(DVec3::ZERO, axis, 37f64.to_radians()).unwrap();
    turn.then(&Transform::translation(DVec3::new(120.0, -45.0, 8.0)))
}

#[test]
fn a_turned_and_shifted_body_is_found_again() {
    let wanted = motion();
    for part in [bracket(), shaft(), block(40.0, 20.0, 10.0)] {
        let found = rigid_copy(&part, &part.transformed(&wanted)).expect("a copy");
        let off = found.rot - wanted.rot;
        assert!(
            off.to_cols_array().iter().all(|v| v.abs() < 1e-12),
            "{off:?}"
        );
        assert!(found.translation.distance(wanted.translation) < 1e-10);
    }
}

#[test]
fn other_bodies_and_mirrored_ones_are_no_copies() {
    let part = bracket();
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let mirrored = part.transformed(&Transform::mirror(&plane));
    assert!(rigid_copy(&part, &mirrored).is_none());
    assert!(rigid_copy(&block(40.0, 20.0, 10.0), &block(40.0, 20.0, 10.001)).is_none());
    assert!(rigid_copy(&part, &shaft()).is_none());
}

/// The twentieth has the volume of the first to 1e-12, and its faces their names.
#[test]
fn a_moved_mesh_is_the_same_mesh_elsewhere() {
    let part = bracket();
    let spec = MeshSpec::of_size(6.0);
    let mut stage = |_| true;
    let mut watch = Watch {
        stage: &mut stage,
        stopped: || false,
    };
    let made = mesh(&part, &spec, &mut watch).unwrap();
    let (step, mut at) = (motion(), Transform::identity());
    for _ in 0..19 {
        at = at.then(&step);
    }
    let there = part.transformed(&at);
    let found = rigid_copy(&part, &there).expect("a copy");
    let moved = made.moved(&found, "Bracket").expect("a mesh");
    assert!(rel(moved.volume(), made.volume()) < 1e-12);
    assert_eq!(moved.mesh().side_sets, made.mesh().side_sets);
    // The nodes of a face stand on that face of the copy.
    for (f, face) in there.faces.iter().enumerate() {
        for &(e, k) in &moved.mesh().side_sets[&format!("face:{f}")] {
            let corners = moved.mesh().face_nodes(e as usize, k as usize).unwrap();
            let p = DVec3::from(moved.mesh().nodes[corners[0] as usize]);
            let on = face.surface.eval(face.surface.project(p));
            assert!(on.distance(p) < 1e-6, "face {f}: {p}");
        }
    }
}
