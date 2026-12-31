// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two bodies meshed at once have the same nodes and triangles on the faces they share
//! (docs/design/mesh-shared.md).

mod common;

use common::*;
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::transform::Transform;
use kangal_volmesh::pair::{mesh_pair, same_faces};
use kangal_volmesh::{Influence, MeshError, MeshOptions, Region, VolumeMesh};
use std::collections::BTreeSet;

/// Blocks of 40 x 20 x 10 and `long` x 20 x 10, the second on the end of the first.
fn blocks(long: f64) -> [Solid; 2] {
    let next = Transform::translation(DVec3::X * 40.0);
    [
        block(40.0, 20.0, 10.0),
        block(long, 20.0, 10.0).transformed(&next),
    ]
}

fn all_faces(s: &Solid) -> Vec<usize> {
    (0..s.faces.len()).collect()
}

fn shared([a, b]: &[Solid; 2], size: f64) -> Vec<[usize; 2]> {
    same_faces([a, b], [&all_faces(a), &all_faces(b)], size)
}

/// The triangles of a face by the places of their nodes, to a billionth of a mm.
fn triangles(m: &VolumeMesh, face: usize) -> BTreeSet<Vec<[i64; 3]>> {
    let sides = &m.mesh.side_sets[&format!("face:{face}")];
    let place = |n: u32| m.mesh.nodes[n as usize].map(|x| (x * 1e7).round() as i64);
    let of = |(e, k): &(u32, u8)| {
        let nodes = m.mesh.face_nodes(*e as usize, *k as usize).unwrap();
        let mut all: Vec<[i64; 3]> = nodes.into_iter().map(place).collect();
        all.sort_unstable();
        all
    };
    sides.iter().map(of).collect()
}

#[test]
fn faces_with_one_outline_are_found() {
    let parts = blocks(30.0);
    let found = shared(&parts, 5.0);
    assert_eq!(found.len(), 1);
    let [f, g] = found[0];
    assert_eq!(f, plane_face(&parts[0], [40.0, 10.0, 5.0], [1.0, 0.0, 0.0]));
    assert_eq!(
        g,
        plane_face(&parts[1], [40.0, 10.0, 5.0], [-1.0, 0.0, 0.0])
    );
    // Narrower: the outline is another one.
    let next = Transform::translation(DVec3::X * 40.0);
    let narrow = block(30.0, 15.0, 10.0).transformed(&next);
    assert!(shared(&[parts[0].clone(), narrow], 5.0).is_empty());
    // In the same place, but looking the same way.
    let twice = [parts[0].clone(), parts[0].clone()];
    assert!(shared(&twice, 5.0).is_empty());
}

/// The second has finer elements, and a small ball of them at the shared face.
#[test]
fn both_get_the_triangles_the_finer_one_asks_for() {
    let parts = blocks(30.0);
    let faces = shared(&parts, 5.0);
    let coarse = MeshOptions::new(8.0);
    let mut fine = MeshOptions::new(5.0);
    fine.influences.push(Influence {
        region: Region::Sphere {
            center: DVec3::new(40.0, 5.0, 5.0),
            radius: 2.0,
        },
        size: 1.5,
    });
    let [a, b] = mesh_pair([&parts[0], &parts[1]], [&coarse, &fine], &faces).unwrap();
    for (part, mesh) in parts.iter().zip([&a, &b]) {
        check_mesh(part, mesh);
        assert!(mesh.stats.notes.is_empty(), "{:?}", mesh.stats.notes);
        assert!(
            rel(
                kangal_volmesh::quality::volume(&mesh.mesh),
                brep_volume(part)
            ) < 1e-9
        );
    }
    let [own, other] = [triangles(&a, faces[0][0]), triangles(&b, faces[0][1])];
    assert!(own.len() > 20, "{}", own.len());
    assert_eq!(own, other);
}

#[test]
fn what_is_for_one_body_only_is_refused_with_a_reason() {
    let parts = blocks(30.0);
    let faces = shared(&parts, 5.0);
    let plain = MeshOptions::new(5.0);
    let mut thin = plain.clone();
    thin.elements_across = Some(2);
    let solids = [&parts[0], &parts[1]];
    let none: &[[usize; 2]] = &[];
    for (opts, faces) in [([&plain, &thin], &faces[..]), ([&plain, &plain], none)] {
        let refused = mesh_pair(solids, opts, faces);
        assert!(matches!(refused, Err(MeshError::BadInput(_))));
    }
}
