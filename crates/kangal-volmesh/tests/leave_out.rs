// SPDX-License-Identifier: AGPL-3.0-or-later
//! Details smaller than a given length are left out of the mesh
//! (docs/design/mesh-sizing.md, "Small details").

mod common;

use common::*;
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder};
use kangal_volmesh::{mesh_solid, MeshOptions, VolumeMesh};

/// A block 60 by 40 by 20 with a step of 0.05 along one edge and a hole of
/// radius 5.
fn stepped() -> Solid {
    let from = |p: [f64; 3]| Frame::new(p.into(), DVec3::Z, DVec3::X).unwrap();
    let step = make_box(&from([59.95, -1.0, 19.95]), 1.0, 42.0, 1.0).unwrap();
    let hole = make_cylinder(&from([20.0, 20.0, -1.0]), 5.0, 22.0).unwrap();
    subtract(&subtract(&block(60.0, 40.0, 20.0), &step), &hole)
}

fn meshed(s: &Solid, leave_out: Option<f64>) -> VolumeMesh {
    let mut o = MeshOptions::new(5.0);
    o.leave_out = leave_out;
    let vm = mesh_solid(s, &o).unwrap_or_else(|e| panic!("{e}"));
    report("small details", s, &vm);
    println!("{:?}", vm.stats.notes);
    vm
}

#[test]
fn a_tiny_step_is_left_out_and_the_rest_stays() {
    let s = stepped();
    let with = meshed(&s, None);
    let without = meshed(&s, Some(0.2));
    let v = kangal_volmesh::quality::volume(&without.mesh);
    assert!(rel(v, brep_volume(&s)) < 3e-3, "{v}");
    // Between the two sides of the step the elements were flat.
    assert!(with.stats.min_dihedral < 10.0);
    let note = &without.stats.notes[0];
    assert!(note.starts_with("2 small faces are left out"), "{note}");
    // The hole is no small detail: its nodes lie on it.
    let wall = cylinder_faces(&s, 5.0)[0];
    let block = &without.mesh.blocks[0];
    for (e, side) in &without.mesh.side_sets[&format!("face:{wall}")] {
        for n in kangal_field::TET_FACES[*side as usize] {
            let p = without.mesh.nodes[block.element(*e as usize)[n as usize] as usize];
            let r = (p[0] - 20.0).hypot(p[1] - 20.0);
            assert!((r - 5.0).abs() < 1e-9, "{r}");
        }
    }
    assert!(without.stats.min_dihedral > 10.0);
}

/// Where nothing goes, the search leaves the very mesh there was.
#[test]
fn a_part_without_small_details_loses_nothing() {
    let s = bracket();
    let [plain, searched] = [None, Some(0.05)].map(|l| meshed(&s, l));
    let faces = |m: &VolumeMesh| m.mesh.side_sets.values().filter(|s| !s.is_empty()).count();
    assert_eq!(faces(&searched), faces(&plain));
    assert!(searched.stats.notes.is_empty());
    assert_eq!(searched.mesh.nodes, plain.mesh.nodes);
    let v = kangal_volmesh::quality::volume(&searched.mesh);
    assert!(rel(v, brep_volume(&s)) < 1e-4, "{v}");
}
