// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thickness of parts with known walls and gaps, and meshes with a wanted
//! number of elements across them. Design: `docs/design/proximity-sizing.md`.

mod common;

use common::*;
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::geom::{Frame, Plane};
use kangal_geom::primitive::{make_box, make_cylinder};
use kangal_geom::profile::{find_loops, regions};
use kangal_volmesh::proximity::{proximity_sources, ProximitySpec};
use kangal_volmesh::{mesh_solid, thickness_report, MeshOptions, Order, Space, VolumeMesh};
use std::collections::{HashSet, VecDeque};

/// A profile in x (first) and z (second), `length` long along y.
fn extruded(profile: &[[f64; 2]], length: f64) -> Solid {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let regs = regions(&find_loops(&polyline(profile), 1e-9));
    kangal_geom::prism::prism(&plane, &regs, 0.0, length).0
}

/// Walls 2 thick, 16 apart, on a base 3 thick; 10 long.
fn u_profile() -> Solid {
    extruded(
        &[
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 14.0],
            [18.0, 14.0],
            [18.0, 3.0],
            [2.0, 3.0],
            [2.0, 14.0],
            [0.0, 14.0],
        ],
        10.0,
    )
}

/// A block 30 x 20 x 10 with a pocket 0.8 from its side at x = 0 and 4
/// above its bottom.
fn pocketed() -> Solid {
    let f = Frame::new(DVec3::new(0.8, 5.0, 4.0), DVec3::Z, DVec3::X).unwrap();
    subtract(
        &block(30.0, 20.0, 10.0),
        &make_box(&f, 11.0, 10.0, 8.0).unwrap(),
    )
}

/// A tube of radii 10 and 9; the hole is `offset` off the axis.
fn tube(length: f64, offset: f64) -> Solid {
    let hole = Frame::new(DVec3::new(offset, 0.0, -1.0), DVec3::Z, DVec3::X).unwrap();
    subtract(
        &make_cylinder(&Frame::WORLD, 10.0, length).unwrap(),
        &make_cylinder(&hole, 9.0, length + 2.0).unwrap(),
    )
}

/// 30 long, 10 wide, rising from 0 to 6: 11.31 degrees.
fn wedge() -> Solid {
    extruded(&[[0.0, 0.0], [30.0, 0.0], [30.0, 6.0]], 10.0)
}

fn options(size: f64, across: Option<u32>) -> MeshOptions {
    let mut o = MeshOptions::new(size);
    o.elements_across = across;
    o.order = Order::Linear;
    o.improve = false;
    o
}

fn sources(s: &Solid, elements: u32, size: f64, min_size: f64) -> SourcesAndReport {
    let spec = ProximitySpec {
        elements,
        size,
        min_size,
        growth: 1.5,
    };
    proximity_sources(s, &kangal_geom::tess::tessellate(s), &spec)
}

type SourcesAndReport = (
    Vec<kangal_volmesh::proximity::SizeSource>,
    kangal_volmesh::ProximityReport,
);

/// Fewest element edges on a way from face `a` to face `b` (linear mesh).
fn elements_across(vm: &VolumeMesh, a: FaceId, b: FaceId) -> usize {
    let mut next = vec![HashSet::new(); vm.mesh.nodes.len()];
    for t in vm.mesh.blocks[0].conn.chunks(4) {
        for &i in t {
            next[i as usize].extend(t.iter().copied().filter(|&j| j != i));
        }
    }
    let goal: HashSet<u32> = vm.mesh.node_sets[&format!("face:{b}")]
        .iter()
        .copied()
        .collect();
    let mut steps = vec![usize::MAX; next.len()];
    let mut queue = VecDeque::new();
    for &n in &vm.mesh.node_sets[&format!("face:{a}")] {
        steps[n as usize] = 0;
        queue.push_back(n);
    }
    while let Some(n) = queue.pop_front() {
        if goal.contains(&n) {
            return steps[n as usize];
        }
        for &m in &next[n as usize] {
            if steps[m as usize] == usize::MAX {
                steps[m as usize] = steps[n as usize] + 1;
                queue.push_back(m);
            }
        }
    }
    panic!("faces {a} and {b} are not connected");
}

/// Longest element edge on a face (linear mesh).
fn longest_edge_on(vm: &VolumeMesh, face: FaceId) -> f64 {
    let m = &vm.mesh;
    let mut longest = 0.0f64;
    for &(e, k) in &m.side_sets[&format!("face:{face}")] {
        let c = m.blocks[0].element(e as usize);
        let p = kangal_field::TET_FACES[k as usize].map(|i| DVec3::from(m.nodes[c[i] as usize]));
        for i in 0..3 {
            longest = longest.max(p[i].distance(p[(i + 1) % 3]));
        }
    }
    longest
}

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} instead of {b}");
}

#[test]
fn thickness_of_a_box_is_its_three_sides() {
    let r = thickness_report(&block(20.0, 12.0, 2.0), None).unwrap();
    let values: Vec<f64> = r.pairs.iter().map(|p| p.value).collect();
    assert_eq!(values.len(), 3, "{values:?}");
    for (v, w) in values.iter().zip([2.0, 12.0, 20.0]) {
        close(*v, w, 1e-9);
    }
    let w = r.smallest_wall.unwrap();
    close(w.at[0].distance(w.at[1]), 2.0, 1e-9);
    assert!(r.smallest_gap.is_none() && r.sharp_edges.is_empty());
}

#[test]
fn thickness_of_a_u_profile_and_a_pocket() {
    let s = u_profile();
    let r = thickness_report(&s, None).unwrap();
    close(r.smallest_wall.unwrap().value, 2.0, 1e-9);
    close(r.smallest_gap.unwrap().value, 16.0, 1e-9);
    // The base: its lower face and the floor between the walls.
    let base = [
        plane_face(&s, [10.0, -5.0, 0.0], [0.0, 0.0, -1.0]),
        plane_face(&s, [10.0, -5.0, 3.0], [0.0, 0.0, 1.0]),
    ];
    let b = r
        .pairs
        .iter()
        .find(|p| p.space == Space::Wall && base.iter().all(|f| p.faces.contains(f)))
        .expect("the base is measured");
    close(b.value, 3.0, 1e-9);

    // Points far apart still find the small wall: every face is measured.
    for spacing in [None, Some(50.0)] {
        let r = thickness_report(&pocketed(), spacing).unwrap();
        let w = r.smallest_wall.unwrap();
        close(w.value, 0.8, 1e-9);
        for p in w.at {
            assert!((-1e-9..=0.8 + 1e-9).contains(&p.x), "place {p}");
            assert!((5.0 - 1e-6..=15.0 + 1e-6).contains(&p.y), "place {p}");
        }
        close(r.smallest_gap.unwrap().value, 10.0, 1e-9);
    }
}

#[test]
fn thickness_of_tubes_is_exact_on_the_curved_faces() {
    let r = thickness_report(&tube(10.0, 0.0), None).unwrap();
    close(r.smallest_wall.unwrap().value, 1.0, 1e-9);
    close(r.smallest_gap.unwrap().value, 18.0, 1e-9);
    // Off the axis by 0.5: 10 - 9 - 0.5 on one side.
    let w = thickness_report(&tube(10.0, 0.5), None)
        .unwrap()
        .smallest_wall
        .unwrap();
    close(w.value, 0.5, 1e-6);
    assert!(w.at[0].x > 9.0, "place {}", w.at[0]);
}

#[test]
fn thickness_of_realistic_parts() {
    // Bracket: 4 mm holes, 10 mm from the sides of the plate, leave 6 mm,
    // less than the 8 mm plate. The holes are the narrowest gaps.
    let r = thickness_report(&bracket(), None).unwrap();
    close(r.smallest_wall.unwrap().value, 6.0, 1e-6);
    close(r.smallest_gap.unwrap().value, 8.0, 1e-6);
    // Shaft: 16 through the bottom of the round groove, the rectangular
    // groove 3 wide.
    let r = thickness_report(&shaft(), None).unwrap();
    close(r.smallest_wall.unwrap().value, 16.0, 1e-3);
    close(r.smallest_gap.unwrap().value, 3.0, 1e-6);
}

#[test]
fn faces_meeting_at_an_edge() {
    // A sharp wedge: listed as a sharp edge, not as a wall of zero.
    let r = thickness_report(&wedge(), None).unwrap();
    close(r.smallest_wall.unwrap().value, 10.0, 1e-9);
    assert_eq!(r.sharp_edges.len(), 1);
    let e = r.sharp_edges[0];
    assert_eq!(e.space, Space::Wall);
    close(e.angle, (6.0f64 / 30.0).atan().to_degrees(), 1e-9);
    // The same slope with a blunt end 1 high.
    let blunt = extruded(&[[0.0, 0.0], [30.0, 0.0], [30.0, 7.0], [0.0, 1.0]], 10.0);
    let r = thickness_report(&blunt, None).unwrap();
    close(r.smallest_wall.unwrap().value, 1.0, 1e-3);
    assert!(r.sharp_edges.is_empty());
    // A sharp groove in a block, 2 wide and 6 deep.
    let groove = extruded(
        &[
            [0.0, 0.0],
            [22.0, 0.0],
            [22.0, 12.0],
            [12.0, 12.0],
            [11.0, 6.0],
            [10.0, 12.0],
            [0.0, 12.0],
        ],
        10.0,
    );
    let r = thickness_report(&groove, None).unwrap();
    assert_eq!(r.sharp_edges.len(), 1);
    assert_eq!(r.sharp_edges[0].space, Space::Gap);
    // The neighbour at a 60 degree corner is not an opposite wall.
    let prism = extruded(&[[0.0, 0.0], [20.0, 0.0], [10.0, 300f64.sqrt()]], 15.0);
    let r = thickness_report(&prism, None).unwrap();
    assert_eq!(r.pairs.len(), 1, "{:?}", r.pairs);
    close(r.pairs[0].value, 15.0, 1e-9);
    assert!(sources(&prism, 2, 5.0, 0.1).0.is_empty());
}

#[test]
fn bad_input_is_refused() {
    let s = block(4.0, 4.0, 4.0);
    assert!(thickness_report(&s, Some(0.0)).is_err());
    assert!(thickness_report(&s, Some(f64::NAN)).is_err());
    assert!(mesh_solid(&s, &options(2.0, Some(0))).is_err());
}

#[test]
fn a_wish_the_smallest_size_forbids_is_reported() {
    let plate = block(10.0, 10.0, 0.4);
    let (src, r) = sources(&plate, 2, 5.0, 1.0);
    assert!(src.iter().all(|s| (s.size - 1.0).abs() < 1e-12));
    assert_eq!(r.unmet.len(), 1);
    let u = r.unmet[0];
    assert_eq!((u.wanted, u.expected, u.sharp), (2, 1, false));
    close(u.thinnest.value, 0.4, 1e-9);
    // A size small enough: 0.4 / 2 on every source, nothing to report.
    let (src, r) = sources(&plate, 2, 5.0, 0.1);
    assert!(!src.is_empty() && src.iter().all(|s| (s.size - 0.2).abs() < 1e-9));
    assert!(r.unmet.is_empty());
    close(r.thinnest.unwrap().value, 0.4, 1e-9);
    // Where the thickness runs out to zero.
    let (_, r) = sources(&wedge(), 2, 4.0, 0.08);
    assert_eq!(r.unmet.len(), 1);
    assert!(r.unmet[0].sharp && r.unmet[0].expected == 1);
}

#[test]
fn thin_box_holds_the_elements() {
    let s = block(8.0, 6.0, 2.0);
    let low = plane_face(&s, [4.0, 3.0, 0.0], [0.0, 0.0, -1.0]);
    let high = plane_face(&s, [4.0, 3.0, 2.0], [0.0, 0.0, 1.0]);
    let plain = mesh_solid(&s, &options(4.0, None)).unwrap();
    assert!(plain.proximity.is_none());
    assert_eq!(elements_across(&plain, low, high), 1);
    for n in [2, 3] {
        let vm = mesh_solid(&s, &options(4.0, Some(n))).unwrap();
        report("thin box", &s, &vm);
        let got = elements_across(&vm, low, high);
        assert!(got >= n as usize, "{got} elements instead of {n}");
        assert!(vm.proximity.unwrap().unmet.is_empty());
    }
}

#[test]
fn u_profile_holds_the_elements_in_every_wall() {
    let s = u_profile();
    let vm = mesh_solid(&s, &options(6.0, Some(2))).unwrap();
    report("U profile", &s, &vm);
    for (a, na, b, nb) in [
        ([0.0, -5.0, 8.0], -1.0, [2.0, -5.0, 8.0], 1.0),
        ([18.0, -5.0, 8.0], -1.0, [20.0, -5.0, 8.0], 1.0),
    ] {
        let (a, b) = (
            plane_face(&s, a, [na, 0.0, 0.0]),
            plane_face(&s, b, [nb, 0.0, 0.0]),
        );
        assert!(elements_across(&vm, a, b) >= 2);
    }
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    assert!(rel(v, brep_volume(&s)) < 1e-9);
}

#[test]
fn a_pocket_near_a_wall_refines_only_there() {
    let s = pocketed();
    let outer = plane_face(&s, [0.0, 10.0, 7.0], [-1.0, 0.0, 0.0]);
    let inner = plane_face(&s, [0.8, 10.0, 7.0], [1.0, 0.0, 0.0]);
    let far = plane_face(&s, [30.0, 10.0, 5.0], [1.0, 0.0, 0.0]);
    let plain = mesh_solid(&s, &options(4.0, None)).unwrap();
    let vm = mesh_solid(&s, &options(4.0, Some(2))).unwrap();
    report("pocket", &s, &vm);
    assert!(elements_across(&vm, outer, inner) >= 2);
    let name = format!("face:{far}");
    let count = |m: &VolumeMesh| m.mesh.side_sets[&name].len();
    assert!(count(&vm) <= 2 * count(&plain), "the far side was refined");
}

#[test]
fn a_tube_holds_the_elements() {
    let s = tube(4.0, 0.0);
    let vm = mesh_solid(&s, &options(4.0, Some(2))).unwrap();
    report("tube", &s, &vm);
    for &a in &cylinder_faces(&s, 10.0) {
        for &b in &cylinder_faces(&s, 9.0) {
            assert!(elements_across(&vm, a, b) >= 2);
        }
    }
}

#[test]
fn both_faces_of_a_narrow_gap_are_refined() {
    // Two arms 12 wide, 2 apart, on a base 12 high.
    let s = extruded(
        &[
            [0.0, 0.0],
            [26.0, 0.0],
            [26.0, 18.0],
            [14.0, 18.0],
            [14.0, 12.0],
            [12.0, 12.0],
            [12.0, 18.0],
            [0.0, 18.0],
        ],
        10.0,
    );
    let vm = mesh_solid(&s, &options(5.0, Some(2))).unwrap();
    for (p, n) in [([12.0, -5.0, 15.0], 1.0), ([14.0, -5.0, 15.0], -1.0)] {
        let l = longest_edge_on(&vm, plane_face(&s, p, [n, 0.0, 0.0]));
        assert!(l <= 1.6, "edge {l} for a size of 1");
    }
}

#[test]
fn a_wedge_meshes_without_endless_refinement() {
    let s = wedge();
    let vm = mesh_solid(&s, &options(4.0, Some(2))).unwrap();
    report("wedge", &s, &vm);
    assert!(vm.stats.nodes < 20_000, "{} nodes", vm.stats.nodes);
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    assert!(rel(v, 0.5 * 30.0 * 6.0 * 10.0) < 1e-9, "volume {v}");
    assert!(vm.proximity.unwrap().unmet[0].sharp);
}

#[test]
fn a_chunky_block_keeps_its_mesh() {
    let s = block(20.0, 16.0, 12.0);
    let mut o = options(4.0, None);
    o.improve = true;
    let plain = mesh_solid(&s, &o).unwrap();
    o.elements_across = Some(2);
    let vm = mesh_solid(&s, &o).unwrap();
    assert_eq!(plain.mesh.nodes, vm.mesh.nodes);
    assert_eq!(plain.mesh.blocks[0].conn, vm.mesh.blocks[0].conn);
    let r = vm.proximity.unwrap();
    assert!(r.unmet.is_empty() && r.thinnest.is_none());
}

/// The thinnest wall alone is that of the whole report.
#[test]
fn the_smallest_wall_alone_is_the_one_of_the_report() {
    for s in [u_profile(), pocketed(), tube(20.0, 0.4), bracket()] {
        let all = thickness_report(&s, None).unwrap().smallest_wall.unwrap();
        let one = kangal_volmesh::smallest_wall(&s).unwrap().unwrap();
        close(one.value, all.value, 1e-9 * all.value);
    }
}
