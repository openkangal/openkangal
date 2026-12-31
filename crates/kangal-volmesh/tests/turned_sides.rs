// SPDX-License-Identifier: AGPL-3.0-or-later
//! The two cuts of a sector of a wheel get the same surface mesh, whatever asks
//! for finer elements on one of them (docs/design/mesh-turned-sides.md).

mod common;

use common::{block, brep_volume, check_mesh, plane_face, rel, report, subtract};
use glam::{DQuat, DVec2, DVec3};
use kangal_geom::brep::Solid;
use kangal_geom::geom::{Frame, Plane};
use kangal_geom::profile::{find_loops, regions, Curve2};
use kangal_volmesh::{mesh_solid, MeshOptions, NodeOn, Turned, VolumeMesh};
use std::f64::consts::FRAC_PI_3;

const BORE: f64 = 10.0;
const RIM: f64 = 30.0;
const THICK: f64 = 6.0;

fn on_circle(r: f64, angle: f64) -> DVec2 {
    DVec2::from_angle(angle) * r
}

/// A sixth of a ring from the X axis on; from the axis itself when `bore` is 0.
fn sector(bore: f64) -> Solid {
    let line = |a, b| Curve2::Line { a, b };
    let arc = |r| Curve2::Arc {
        center: DVec2::ZERO,
        start: on_circle(r, 0.0),
        end: on_circle(r, FRAC_PI_3),
    };
    let side = |angle| line(on_circle(bore, angle), on_circle(RIM, angle));
    let mut curves = vec![side(0.0), arc(RIM), side(FRAC_PI_3)];
    if bore > 0.0 {
        curves.push(arc(bore));
    }
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let regions = regions(&find_loops(&curves, 1e-9));
    assert_eq!(regions.len(), 1);
    kangal_geom::prism::prism(&plane, &regions, 0.0, THICK).0
}

/// The cuts of a sector: the low one, and the one 60 degrees further on.
fn cuts(s: &Solid) -> [usize; 2] {
    let turn = DQuat::from_rotation_z(FRAC_PI_3);
    let at = DVec3::new(20.0, 0.0, 0.5 * THICK);
    let low = plane_face(s, at.to_array(), [0.0, -1.0, 0.0]);
    let high = (0..s.faces.len()).find(|&f| {
        let face = &s.faces[f];
        let uv = face.surface.project(turn * at);
        face.surface.eval(uv).distance(turn * at) < 1e-9
            && face.normal(uv).dot(turn * DVec3::Y) > 0.999
    });
    [low, high.expect("the high cut")]
}

fn options(s: &Solid, size: f64) -> MeshOptions {
    let mut o = MeshOptions::new(size);
    o.turned = Some(Turned {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        angle: FRAC_PI_3,
        shift: DVec3::ZERO,
        faces: vec![cuts(s)],
    });
    o
}

/// The nodes of the low cut without a node of the high one where the turn brings
/// them, and the number of nodes on both.
fn unmet(s: &Solid, vm: &VolumeMesh) -> (usize, [usize; 2]) {
    let turn = DQuat::from_rotation_z(FRAC_PI_3);
    let of = |f: usize| -> Vec<DVec3> {
        let own = vm.mesh.node_sets[&format!("face:{f}")].iter();
        own.map(|&n| DVec3::from(vm.mesh.nodes[n as usize]))
            .collect()
    };
    let [low, high] = cuts(s).map(of);
    let lonely = |p: &&DVec3| !high.iter().any(|q| q.distance(turn * **p) < 1e-6);
    (low.iter().filter(lonely).count(), [low.len(), high.len()])
}

fn must_be_alike(name: &str, s: &Solid, o: &MeshOptions) -> VolumeMesh {
    let vm = mesh_solid(s, o).unwrap_or_else(|e| panic!("{name}: {e}"));
    report(name, s, &vm);
    check_mesh(s, &vm);
    let (lonely, count) = unmet(s, &vm);
    println!(
        "{name}: {lonely} of {count:?} without a twin, {:?}",
        vm.stats.notes
    );
    assert!(vm.stats.notes.is_empty(), "{:?}", vm.stats.notes);
    assert!(lonely == 0 && count[0] == count[1] && count[0] > 20);
    let volume = kangal_volmesh::quality::volume(&vm.mesh);
    assert!(rel(volume, brep_volume(s)) < 3e-3);
    assert!(vm.stats.min_dihedral > 10.0, "{}", vm.stats.min_dihedral);
    vm
}

#[test]
fn both_cuts_of_a_ring_are_meshed_alike() {
    let s = sector(BORE);
    must_be_alike("ring", &s, &options(&s, 3.0));
}

/// The size is asked for on one cut only; a hole near the other one pulls the
/// elements together there too.
#[test]
fn what_makes_one_cut_finer_makes_the_other_finer() {
    let whole = sector(BORE);
    let usual = must_be_alike("ring", &whole, &options(&whole, 3.0));
    let mut o = options(&whole, 3.0);
    o.local_sizes = vec![(cuts(&whole)[1], 1.2)];
    let finer = must_be_alike("one cut finer", &whole, &o);
    let of = |vm: &VolumeMesh| unmet(&whole, vm).1[0];
    assert!(of(&finer) > 2 * of(&usual));

    let near_low = Frame::new(DVec3::new(20.0, 3.0, -1.0), DVec3::Z, DVec3::X).unwrap();
    let hole = kangal_geom::primitive::make_cylinder(&near_low, 1.5, THICK + 2.0).unwrap();
    let drilled = subtract(&whole, &hole);
    must_be_alike(
        "a hole beside the low cut",
        &drilled,
        &options(&drilled, 3.0),
    );
}

/// The cuts meet on the axis: what lies there is its own twin.
#[test]
fn cuts_that_meet_on_the_axis_are_meshed_alike() {
    let s = sector(0.0);
    let vm = must_be_alike("wedge", &s, &options(&s, 3.0));
    let on_axis = |p: &[f64; 3]| p[0].hypot(p[1]) < 1e-9;
    let nodes = vm.mesh.nodes.iter().zip(&vm.node_on);
    let axis = nodes.filter(|(p, on)| on_axis(p) && matches!(on, NodeOn::Edge(_)));
    assert!(axis.count() > 0);
}

/// Faces that are no copies: a mesh all the same, and a note.
#[test]
fn sides_that_do_not_match_are_meshed_apart_and_said() {
    let s = block(20.0, 12.0, 8.0);
    let faces = [
        plane_face(&s, [10.0, 0.0, 4.0], [0.0, -1.0, 0.0]),
        plane_face(&s, [20.0, 6.0, 4.0], [1.0, 0.0, 0.0]),
    ];
    let mut o = MeshOptions::new(4.0);
    o.turned = Some(Turned {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        angle: FRAC_PI_3,
        shift: DVec3::ZERO,
        faces: vec![faces],
    });
    let vm = mesh_solid(&s, &o).unwrap();
    check_mesh(&s, &vm);
    assert!(vm
        .stats
        .notes
        .iter()
        .any(|n| n.contains("not meshed alike")));
}
