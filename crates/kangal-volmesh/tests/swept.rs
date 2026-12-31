// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts filled with layers of bricks and wedges (docs/design/swept-mesh.md).

mod common;

use common::*;
use glam::{DVec2, DVec3};
use kangal_fe::{solve, Material, Problem};
use kangal_field::ElementType;
use kangal_geom::brep::Solid;
use kangal_geom::geom::{Frame, Plane};
use kangal_geom::primitive::make_cylinder;
use kangal_geom::profile::{find_loops, regions, Curve2};
use kangal_volmesh::quality::{element_quality, volume};
use kangal_volmesh::{
    mesh_solid, Bias, MeshError, MeshOptions, Method, NodeOn, Order, Rings, Sweep, VolumeMesh,
};
use std::collections::BTreeMap;
use std::f64::consts::PI;

fn swept(size: f64, sweep: Sweep) -> MeshOptions {
    MeshOptions {
        method: Method::Swept(sweep),
        ..MeshOptions::new(size)
    }
}

fn layers(from: usize, count: usize) -> Sweep {
    Sweep {
        from: Some(from),
        layers: Some(count),
        ..Sweep::default()
    }
}

/// Every element good, every face of the mesh held twice or on the part, the
/// nodes of each face on its surface.
fn check(s: &Solid, vm: &VolumeMesh) {
    let m = &vm.mesh;
    for (e, q) in element_quality(m).unwrap().iter().enumerate() {
        assert!(q.scaled_jacobian.is_some_and(|j| j > 0.02), "element {e}");
    }
    let mut times: BTreeMap<Vec<u32>, usize> = BTreeMap::new();
    for (e, ty, _) in m.elements() {
        for k in 0..ty.faces().len() {
            let mut own = m.face_nodes(e, k).unwrap();
            own.sort_unstable();
            *times.entry(own).or_default() += 1;
        }
    }
    let sides: usize = m.side_sets.values().map(Vec::len).sum();
    assert!(times.values().all(|n| *n <= 2));
    assert_eq!(times.values().filter(|n| **n == 1).count(), sides);
    assert_eq!(vm.node_on.len(), m.nodes.len());
    for (f, face) in s.faces.iter().enumerate() {
        for &n in &m.node_sets[&format!("face:{f}")] {
            let p = DVec3::from(m.nodes[n as usize]);
            let off = face.surface.distance(p);
            assert!(off < 1e-6, "node {n} is {off:e} off face {f}");
            assert_ne!(vm.node_on[n as usize], NodeOn::Interior);
        }
    }
}

fn count(vm: &VolumeMesh, ty: ElementType) -> usize {
    let own = vm.mesh.blocks.iter().filter(|b| b.ty == ty);
    own.map(|b| b.len()).sum()
}

#[test]
fn a_box_becomes_a_grid_of_bricks() {
    let s = block(40.0, 20.0, 10.0);
    let from = plane_face(&s, [20.0, 10.0, 0.0], [0.0, 0.0, -1.0]);
    let vm = mesh_solid(&s, &swept(5.0, layers(from, 3))).unwrap();
    check(&s, &vm);
    assert_eq!(count(&vm, ElementType::Hex20), 8 * 4 * 3);
    assert_eq!(vm.mesh.element_count(), 8 * 4 * 3);
    assert!(rel(volume(&vm.mesh), 8000.0) < 1e-12);
    // Without middle nodes: allowed, for every brick has right angles.
    let linear = MeshOptions {
        order: Order::Linear,
        ..swept(5.0, layers(from, 3))
    };
    let vm = mesh_solid(&s, &linear).unwrap();
    assert_eq!(count(&vm, ElementType::Hex8), 8 * 4 * 3);
}

/// Thin layers at the start: the first of eight that grow to four times it.
#[test]
fn layers_are_crowded_where_wanted() {
    let s = block(4.0, 4.0, 2.0);
    let from = plane_face(&s, [2.0, 2.0, 0.0], [0.0, 0.0, -1.0]);
    let sweep = Sweep {
        bias: Bias::Start(4.0),
        ..layers(from, 8)
    };
    let vm = mesh_solid(&s, &swept(2.0, sweep)).unwrap();
    let above = vm.mesh.nodes.iter().map(|n| n[2]).filter(|z| *z > 0.06);
    let first = above.fold(f64::INFINITY, f64::min);
    assert!((first - 0.113_009).abs() < 1e-6, "{first}");
}

/// Without a face given the plate is swept through its holes; round walls are met by
/// the middle nodes, which leaves an error of the fourth order in the volume.
#[test]
fn a_plate_with_a_hole_is_swept_through_it() {
    let plate = block(40.0, 40.0, 6.0);
    let axis = Frame::new(DVec3::new(20.0, 20.0, -1.0), DVec3::Z, DVec3::X).unwrap();
    let s = subtract(&plate, &make_cylinder(&axis, 8.0, 8.0).unwrap());
    let vm = mesh_solid(&s, &swept(4.0, Sweep::default())).unwrap();
    check(&s, &vm);
    assert!(rel(volume(&vm.mesh), 6.0 * (1600.0 - 64.0 * PI)) < 1e-3);
    assert!(count(&vm, ElementType::Hex20) > count(&vm, ElementType::Wedge15));
    assert!(vm.stats.notes.iter().any(|n| n.starts_with("swept from")));
}

fn drilled() -> Solid {
    let axis = Frame::new(DVec3::new(20.0, 20.0, -1.0), DVec3::Z, DVec3::X).unwrap();
    subtract(
        &block(40.0, 40.0, 6.0),
        &make_cylinder(&axis, 5.0, 8.0).unwrap(),
    )
}

fn rings_of(s: &Solid) -> Rings {
    Rings {
        faces: cylinder_faces(s, 5.0),
        around: 24,
        width: None,
        count: None,
    }
}

/// Three rings of 24 bricks, their corners on circles of 5, 6.3, 7.9 and 10.
#[test]
fn a_hole_gets_rings_of_bricks() {
    let s = drilled();
    let opts = MeshOptions {
        rings: vec![rings_of(&s)],
        ..swept(4.0, Sweep::default())
    };
    let vm = mesh_solid(&s, &opts).unwrap();
    check(&s, &vm);
    assert!(rel(volume(&vm.mesh), 6.0 * (1600.0 - 25.0 * PI)) < 1e-4);
    let corners: std::collections::BTreeSet<u32> = vm
        .mesh
        .elements()
        .flat_map(|(_, ty, c)| &c[..ty.corner_count()])
        .copied()
        .collect();
    for k in 0..=3 {
        let r = 5.0 * 2f64.powf(f64::from(k) / 3.0);
        let on = corners.iter().map(|n| vm.mesh.nodes[*n as usize]);
        let on =
            on.filter(|p| p[2].abs() < 1e-9 && ((p[0] - 20.0).hypot(p[1] - 20.0) - r).abs() < 1e-6);
        assert_eq!(on.count(), 24, "at radius {r}");
    }
}

/// With tetrahedra the rings are layers along the wall, 24 pieces round each rim.
#[test]
fn tetrahedra_lie_in_rings_too() {
    let s = drilled();
    let opts = MeshOptions {
        rings: vec![rings_of(&s)],
        ..MeshOptions::new(4.0)
    };
    let vm = mesh_solid(&s, &opts).unwrap();
    let wall = &vm.mesh.node_sets[&format!("face:{}", cylinder_faces(&s, 5.0)[0])];
    let rim = wall
        .iter()
        .filter(|n| vm.mesh.nodes[**n as usize][2].abs() < 1e-9);
    assert_eq!(rim.count(), 48);
    let bad = MeshOptions {
        rings: vec![Rings {
            faces: vec![plane_face(&s, [1.0, 1.0, 0.0], [0.0, 0.0, -1.0])],
            ..rings_of(&s)
        }],
        ..MeshOptions::new(4.0)
    };
    assert!(matches!(mesh_solid(&s, &bad), Err(MeshError::BadInput(_))));
}

/// A cylinder has a wall that closes on itself.
#[test]
fn a_cylinder_is_swept_along_its_axis() {
    let s = make_cylinder(&Frame::WORLD, 10.0, 30.0).unwrap();
    let vm = mesh_solid(&s, &swept(4.0, Sweep::default())).unwrap();
    check(&s, &vm);
    assert!(rel(volume(&vm.mesh), 3000.0 * PI) < 2e-3);
}

fn quarter_ring() -> Solid {
    let [a, b, c, d] = [[10.0, 0.0], [20.0, 0.0], [0.0, 20.0], [0.0, 10.0]].map(DVec2::from);
    let arc = |start, end| Curve2::Arc {
        center: DVec2::ZERO,
        start,
        end,
    };
    let curves = [
        Curve2::Line { a, b },
        arc(b, c),
        Curve2::Line { a: c, b: d },
        // Arcs run anticlockwise: this one is the inner side backwards.
        arc(a, d),
    ];
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let found = regions(&find_loops(&curves, 1e-9));
    kangal_geom::prism::prism(&plane, &found, 0.0, 5.0).0
}

/// Four corners: a regular grid whose inner points lie on circles about the axis.
#[test]
fn a_quarter_ring_gets_a_regular_grid() {
    let s = quarter_ring();
    let from = plane_face(&s, [11.0, 11.0, 0.0], [0.0, 0.0, -1.0]);
    let vm = mesh_solid(&s, &swept(5.0, layers(from, 1))).unwrap();
    check(&s, &vm);
    assert_eq!(count(&vm, ElementType::Wedge15), 0);
    assert!(rel(volume(&vm.mesh), 5.0 * 75.0 * PI) < 1e-3);
    // Six pieces round the outside, 31.4 / 5, so six round the bore, where the
    // size alone asks for four; two across.
    assert_eq!(count(&vm, ElementType::Hex20), 2 * 6);
    // The size grows by a half per mm from 4.444 at the bore (the sag of 5 / 20)
    // to 5, and each of the two gets half of the elements that makes: they meet
    // at 14.967. The even pieces of the bore, 2.61 long, ask for nothing there;
    // with them it would be 14.16, and the outer one 5.84 long.
    let corners: std::collections::BTreeSet<u32> = (vm.mesh.elements())
        .flat_map(|(_, _, c)| &c[..8])
        .copied()
        .collect();
    let out = corners.iter().map(|n| {
        let p = vm.mesh.nodes[*n as usize];
        p[0].hypot(p[1])
    });
    let between: Vec<f64> = out.filter(|r| (10.001..19.999).contains(r)).collect();
    assert_eq!(between.len(), 2 * 7);
    assert!(
        between.iter().all(|r| (r - 14.967).abs() < 2e-3),
        "{between:?}"
    );
}

#[test]
fn a_part_that_cannot_be_swept_says_why() {
    let s = bracket();
    let refused = mesh_solid(&s, &swept(4.0, Sweep::default())).unwrap_err();
    let MeshError::NotSwept(why) = &refused else {
        panic!("{refused:?}");
    };
    assert!(why.contains("face"), "{why}");
    let opts = MeshOptions {
        method: Method::SweptIfPossible(Sweep::default()),
        ..MeshOptions::new(8.0)
    };
    let vm = mesh_solid(&s, &opts).unwrap();
    assert_eq!(count(&vm, ElementType::Tet10), vm.mesh.element_count());
    assert!(
        vm.stats.notes[0].contains("not swept"),
        "{:?}",
        vm.stats.notes
    );
    // A number of layers no sweep has, and one layer far thicker than the next.
    let s = block(4.0, 4.0, 2.0);
    assert!(mesh_solid(&s, &swept(1.0, layers(0, 0))).is_err());
    let steep = Sweep {
        bias: Bias::Start(50.0),
        ..layers(0, 2)
    };
    assert!(mesh_solid(&s, &swept(1.0, steep)).is_err());
}

/// A thick ring under inner pressure, a quarter of it in plane strain (Lame): the wall
/// moves out by `(1 + nu) p a (b² + (1 - 2 nu) a²) / (E (b² - a²))` at the bore.
#[test]
fn a_swept_ring_widens_as_lame_says() {
    let s = quarter_ring();
    let bottom = plane_face(&s, [11.0, 11.0, 0.0], [0.0, 0.0, -1.0]);
    let top = plane_face(&s, [11.0, 11.0, 5.0], [0.0, 0.0, 1.0]);
    let along_x = plane_face(&s, [15.0, 0.0, 2.0], [0.0, -1.0, 0.0]);
    let along_y = plane_face(&s, [0.0, 15.0, 2.0], [-1.0, 0.0, 0.0]);
    let bore = cylinder_faces(&s, 10.0)[0];
    let vm = mesh_solid(&s, &swept(2.5, layers(bottom, 1))).unwrap();
    let (e, nu, p) = (210_000.0, 0.3, 100.0);
    let mut problem = Problem::new(Material { e, nu });
    let mut hold = |face: usize, held: [bool; 3]| {
        let set = format!("face:{face}");
        problem.restrain_set(&vm.mesh, &set, held, 0.0).unwrap();
    };
    hold(bottom, [false, false, true]);
    hold(top, [false, false, true]);
    hold(along_x, [false, true, false]);
    hold(along_y, [true, false, false]);
    problem
        .pressure_on_side_set(&vm.mesh, &format!("face:{bore}"), p)
        .unwrap();
    let found = solve(&vm.mesh, &problem).unwrap();
    let want = (1.0 + nu) * p * 10.0 * (400.0 + (1.0 - 2.0 * nu) * 100.0) / (e * 300.0);
    for &n in &vm.mesh.node_sets[&format!("face:{bore}")] {
        let at = DVec3::from(vm.mesh.nodes[n as usize]);
        let moved = DVec3::from_slice(&found.displacement[3 * n as usize..]);
        let out = moved.dot(DVec3::new(at.x, at.y, 0.0).normalize());
        assert!(rel(out, want) < 5e-3, "{out} for {want}");
    }
}

/// Two layers through a plate, and two elements across the wall of a ring, are told by
/// name; three are not.
#[test]
fn a_wall_with_two_elements_across_is_told() {
    let told = |s: &Solid, size: f64, sweep: Sweep| {
        let vm = mesh_solid(s, &swept(size, sweep)).unwrap();
        let found = vm
            .stats
            .notes
            .iter()
            .find(|n| n.contains("across"))
            .cloned();
        found.unwrap_or_default()
    };
    let s = block(40.0, 40.0, 10.0);
    let from = plane_face(&s, [20.0, 20.0, 0.0], [0.0, 0.0, -1.0]);
    let text = told(&s, 5.0, layers(from, 2));
    assert!(text.starts_with("only 2 layers across 10.000 mm"), "{text}");
    assert_eq!(told(&s, 5.0, layers(from, 3)), "");
    let s = quarter_ring();
    let from = plane_face(&s, [11.0, 11.0, 0.0], [0.0, 0.0, -1.0]);
    let text = told(&s, 5.0, layers(from, 3));
    assert!(
        text.starts_with("only 2 elements across 10.000 mm"),
        "{text}"
    );
}
