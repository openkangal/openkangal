// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshing realistic parts built with the kernel: positive elements, a
//! closed boundary on the B-rep faces, nodes on the exact surfaces, angle
//! bounds and the volume of the B-rep.

mod common;

use common::*;
use kangal_volmesh::{mesh_solid, MeshOptions, NodeOn, Order};

#[test]
fn box_tet4_volume_is_exact() {
    let s = block(10.0, 4.0, 3.0);
    let mut o = MeshOptions::new(1.5);
    o.order = Order::Linear;
    let vm = mesh_solid(&s, &o).unwrap();
    report("box", &s, &vm);
    check_mesh(&s, &vm);
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    assert!(rel(v, 120.0) < 1e-12, "volume {v}");
    assert!(vm.stats.min_dihedral > 5.0);
    // Six faces, twelve edges named.
    assert_eq!(vm.mesh.side_sets.len(), 6);
    assert_eq!(
        vm.mesh
            .node_sets
            .keys()
            .filter(|k| k.starts_with("edge:"))
            .count(),
        12
    );
}

#[test]
fn bracket_with_holes_and_fillet() {
    let s = bracket();
    let vb = brep_volume(&s);
    let o = MeshOptions::new(4.0);
    let vm = mesh_solid(&s, &o).unwrap();
    report("bracket", &s, &vm);
    check_mesh(&s, &vm);
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    // Tet10 on the exact surfaces: the volume error is of order sag^2.
    assert!(rel(v, vb) < 2e-3, "volume {v} vs {vb}");
    assert!(
        vm.stats.min_dihedral > 5.0,
        "min dihedral {}",
        vm.stats.min_dihedral
    );
    assert!(vm.stats.min_jacobian_ratio > 0.1);
    // Every face of the bracket carries a side set.
    assert_eq!(vm.mesh.side_sets.len(), s.faces.len());
    // Hole nodes are classified on their faces.
    for f in cylinder_faces(&s, 4.0) {
        for &n in &vm.mesh.node_sets[&format!("face:{f}")] {
            assert!(matches!(
                vm.node_on[n as usize],
                NodeOn::Face(_) | NodeOn::Edge(_) | NodeOn::Vertex(_)
            ));
        }
    }
}

#[test]
fn shaft_with_grooves() {
    let s = shaft();
    let vb = brep_volume(&s);
    let o = MeshOptions::new(3.0);
    let vm = mesh_solid(&s, &o).unwrap();
    report("shaft", &s, &vm);
    check_mesh(&s, &vm);
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    assert!(rel(v, vb) < 2e-3, "volume {v} vs {vb}");
    assert!(
        vm.stats.min_dihedral > 5.0,
        "min dihedral {}",
        vm.stats.min_dihedral
    );
    // Linear elements underestimate the convex shaft.
    let mut o4 = MeshOptions::new(3.0);
    o4.order = Order::Linear;
    let v4 = kangal_volmesh::quality::volume(&mesh_solid(&s, &o4).unwrap().mesh);
    assert!(v4 < vb && rel(v4, vb) < 2e-2, "Tet4 volume {v4} vs {vb}");
}

#[test]
fn local_size_refines_a_face() {
    let s = bracket();
    let hole = cylinder_faces(&s, 5.0)[0];
    let coarse = mesh_solid(&s, &MeshOptions::new(6.0)).unwrap();
    let mut o = MeshOptions::new(6.0);
    o.local_sizes.push((hole, 1.0));
    let fine = mesh_solid(&s, &o).unwrap();
    let name = format!("face:{hole}");
    let (a, b) = (
        coarse.mesh.side_sets[&name].len(),
        fine.mesh.side_sets[&name].len(),
    );
    println!("hole triangles: {a} coarse, {b} with local size 1");
    assert!(b > 4 * a);
    check_mesh(&s, &fine);
}
