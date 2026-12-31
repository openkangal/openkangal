// SPDX-License-Identifier: AGPL-3.0-or-later
//! Layers of thin elements along faces of real parts
//! (docs/design/mesh-layers.md): the mesh stays closed on the exact faces,
//! its volume does not change, and the elements at the face have the height
//! asked for.

mod common;

use common::*;
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};
use kangal_volmesh::{mesh_solid, Layers, MeshOptions, VolumeMesh};

fn layered(s: &Solid, size: f64, layers: Vec<Layers>) -> VolumeMesh {
    let mut o = MeshOptions::new(size);
    o.layers = layers;
    let vm = mesh_solid(s, &o).unwrap_or_else(|e| panic!("{e}"));
    report("layers", s, &vm);
    println!("{:?}", vm.stats.notes);
    check_mesh(s, &vm);
    vm
}

/// The heights over face `f` of the corners of the elements on it that do
/// not lie on it, the lowest of each element.
fn heights(vm: &VolumeMesh, f: FaceId, height: impl Fn(DVec3) -> f64) -> Vec<f64> {
    let block = &vm.mesh.blocks[0];
    let on = &vm.mesh.side_sets[&format!("face:{f}")];
    let of = |&(e, _): &(u32, u8)| {
        let corners = block.element(e as usize)[..4].iter();
        let at = corners.map(|n| height(DVec3::from(vm.mesh.nodes[*n as usize])));
        at.filter(|h| *h > 1e-6).fold(f64::INFINITY, f64::min)
    };
    on.iter().map(of).collect()
}

/// The clamped end of a beam: five layers on a flat face with four free
/// sides, as high as asked for everywhere, and the volume to the last digit.
#[test]
fn a_flat_face_gets_layers_of_the_height_asked_for() {
    let s = block(100.0, 20.0, 10.0);
    let f = plane_face(&s, [0.0, 10.0, 5.0], [-1.0, 0.0, 0.0]);
    let l = Layers {
        faces: vec![f],
        first: 0.2,
        growth: 1.3,
        count: 5,
    };
    let plain = mesh_solid(&s, &MeshOptions::new(5.0)).unwrap();
    let vm = layered(&s, 5.0, vec![l.clone()]);
    let sides = vm.mesh.side_sets[&format!("face:{f}")].len();
    // Three elements in every layer below each triangle of the face.
    assert_eq!(vm.stats.tets, plain.stats.tets + 3 * 5 * sides);
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    assert!(rel(v, 20_000.0) < 1e-12, "{v}");
    for h in heights(&vm, f, |p| p.x) {
        assert!((h - 0.2).abs() < 1e-9, "{h}");
    }
    assert!(vm.stats.notes.is_empty(), "{:?}", vm.stats.notes);
}

/// The fillet of a bracket and the wall of a bolt hole. The layers on the
/// fillet run out at the flat faces it goes over into; those in the hole
/// follow its two rims.
#[test]
fn a_fillet_and_a_hole_get_layers() {
    let s = bracket();
    let fillet = cylinder_faces(&s, 5.0);
    let fillet = fillet.into_iter().find(|f| {
        let c = s.faces[*f].surface.project(DVec3::new(9.5, -20.0, 9.5));
        s.faces[*f]
            .surface
            .eval(c)
            .distance(DVec3::new(9.5, -20.0, 9.5))
            < 0.2
    });
    let holes = cylinder_faces(&s, 4.0);
    let layers = [vec![fillet.expect("the fillet")], holes.clone()].map(|faces| Layers {
        faces,
        first: 0.3,
        growth: 1.4,
        count: 3,
    });
    let vm = layered(&s, 4.0, layers.to_vec());
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    assert!(rel(v, brep_volume(&s)) < 2e-3, "{v}");
    let axis = |p: DVec3| {
        let near = if p.y > -20.0 { -10.0 } else { -30.0 };
        (p.x - 40.0).hypot(p.y - near) - 4.0
    };
    let mut all = heights(&vm, holes[0], axis);
    all.sort_by(f64::total_cmp);
    let middle = all[all.len() / 2];
    assert!((middle - 0.3).abs() < 0.03, "{middle}");
    assert!(vm.stats.min_jacobian_ratio > 0.1);
}

/// Every face of a shaft with grooves at once: corners between layered
/// faces, concave ones too.
#[test]
fn a_whole_shaft_gets_layers() {
    let s = shaft();
    let l = Layers {
        faces: (0..s.faces.len()).collect(),
        first: 0.2,
        growth: 1.3,
        count: 3,
    };
    let plain = mesh_solid(&s, &MeshOptions::new(4.0)).unwrap();
    let vm = layered(&s, 4.0, vec![l]);
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    assert!(rel(v, brep_volume(&s)) < 5e-3, "{v}");
    assert!(vm.stats.min_dihedral > 0.5);
    // Most triangles of the skin have three layers of three elements.
    let skin: usize = vm.mesh.side_sets.values().map(Vec::len).sum();
    assert!(vm.stats.tets > plain.stats.tets + 6 * skin);
}

/// Far too thick for the wall: the layers get thinner, the mesh stays good
/// and the notes say so.
#[test]
fn layers_that_do_not_fit_are_made_thinner() {
    let s = block(60.0, 40.0, 4.0);
    let faces = [[30.0, 20.0, 0.0], [30.0, 20.0, 4.0]];
    let faces = faces.map(|p| plane_face(&s, p, [0.0, 0.0, if p[2] > 0.0 { 1.0 } else { -1.0 }]));
    let l = Layers {
        faces: faces.to_vec(),
        first: 1.0,
        growth: 1.5,
        count: 3,
    };
    let plain = mesh_solid(&s, &MeshOptions::new(5.0)).unwrap();
    let vm = layered(&s, 5.0, vec![l]);
    assert!(vm.stats.tets > plain.stats.tets, "there are layers");
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    assert!(rel(v, 60.0 * 40.0 * 4.0) < 1e-12, "{v}");
    assert_eq!(vm.stats.notes.len(), 1);
}
