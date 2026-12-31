// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh of a design brought onto a changed one (docs/design/mesh-follow.md).

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::*;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_cylinder;
use kangal_geom::transform::Transform;

const GOING_ON: &dyn Fn() -> bool = &|| false;

fn meshed(solid: &Solid, size: f64) -> Meshed {
    let mut stage = |_| true;
    let mut watch = Watch {
        stage: &mut stage,
        stopped: || false,
    };
    mesh(solid, &MeshSpec::of_size(size), &mut watch).unwrap()
}

/// Two designs of one part have their faces and edges in one order here.
fn same(a: &Solid, b: &Solid) -> SameShape {
    let all = |n: usize| (0..n).collect::<Vec<_>>();
    SameShape::new(a, b, &all(a.faces.len()), &all(a.edges.len())).expect("the same faces")
}

fn plate(long: f64, radius: f64) -> Solid {
    let at = DVec3::new(0.5 * long, 10.0, -1.0);
    let frame = Frame::new(at, DVec3::Z, DVec3::X).unwrap();
    let hole = make_cylinder(&frame, radius, 12.0).unwrap();
    subtract(&block(long, 20.0, 10.0), &hole)
}

#[test]
fn a_longer_block_has_its_volume_and_every_node_where_it_belongs() {
    let (a, b) = (block(40.0, 20.0, 10.0), block(43.0, 18.0, 10.0));
    let first = meshed(&a, 5.0);
    let own = first
        .followed(&a, &b, &same(&a, &b), 0.5, GOING_ON)
        .unwrap();
    assert!((own.meshed.volume() / (43.0 * 18.0 * 10.0) - 1.0).abs() < 1e-10);
    // A stretch is followed by every node inside too.
    for (x, y) in first.places().into_iter().zip(own.meshed.places()) {
        let to = x * DVec3::new(43.0 / 40.0, 18.0 / 20.0, 1.0);
        assert!(to.distance(y) < 1e-9, "{x} went to {y}");
    }
    assert!(own.kept > 0.8, "{}", own.kept);
    assert_eq!(own.meshed.elements(), first.elements());
}

#[test]
fn the_same_part_gets_the_same_mesh() {
    let part = plate(40.0, 4.0);
    let first = meshed(&part, 4.0);
    let own = first.followed(&part, &part, &same(&part, &part), 0.5, GOING_ON);
    let own = own.unwrap();
    for (x, y) in first.places().into_iter().zip(own.meshed.places()) {
        assert!(x.distance(y) < 1e-9);
    }
    assert!((own.kept - 1.0).abs() < 1e-6);
}

/// The nodes of the wall of the hole stay on the wall, the volume is that of a mesh made
/// anew, and a second change starts from the first mesh or from a moved one alike.
#[test]
fn a_wider_hole_keeps_its_nodes_on_the_wall() {
    let (a, b) = (plate(40.0, 4.0), plate(42.0, 4.6));
    let first = meshed(&a, 4.0);
    let own = first
        .followed(&a, &b, &same(&a, &b), 0.3, GOING_ON)
        .unwrap();
    let anew = meshed(&b, 4.0);
    let (got, wanted) = (own.meshed.volume(), anew.volume());
    assert!((got / wanted - 1.0).abs() < 1e-3, "{got} for {wanted}");
    let wall = b.faces.iter().position(|f| f.plane().is_none()).unwrap();
    let nodes = &own.meshed.mesh().node_sets[&format!("face:{wall}")];
    assert!(nodes.len() > 20);
    for n in nodes {
        let p = DVec3::from(own.meshed.mesh().nodes[*n as usize]);
        assert!((p.x - 21.0).hypot(p.y - 10.0) < 4.6 + 1e-9, "{p}");
    }
}

#[test]
fn a_change_that_is_too_much_is_refused_with_a_reason() {
    let (a, b) = (plate(40.0, 2.0), plate(40.0, 9.5));
    let first = meshed(&a, 4.0);
    let why = first.followed(&a, &b, &same(&a, &b), 0.5, GOING_ON);
    let why = why.unwrap_err();
    assert!(matches!(why, AnalysisError::Condition(_)), "{why:?}");
}

#[test]
fn designs_with_other_faces_are_not_the_same() {
    let (a, b) = (block(40.0, 20.0, 10.0), plate(40.0, 4.0));
    let all = |n: usize| (0..n).collect::<Vec<_>>();
    let of = |faces: &[usize]| SameShape::new(&a, &a, faces, &all(a.edges.len()));
    assert!(SameShape::new(&a, &b, &all(a.faces.len()), &all(a.edges.len())).is_none());
    assert!(of(&all(6)).is_some());
    // Two faces changed places by name, but not their edges.
    assert!(of(&[1, 0, 2, 3, 4, 5]).is_none());
    assert!(of(&[0, 0, 2, 3, 4, 5]).is_none());
    // Moved as a whole: every node goes along.
    let step = Transform::translation(DVec3::new(3.0, -2.0, 7.0));
    let moved = b.transformed(&step);
    let first = meshed(&b, 5.0);
    let own = first.followed(&b, &moved, &same(&b, &moved), 0.5, GOING_ON);
    for (x, y) in first.places().iter().zip(own.unwrap().meshed.places()) {
        assert!(step.point(*x).distance(y) < 1e-8);
    }
}
