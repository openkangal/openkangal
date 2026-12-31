// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges and corners of a block and of a rod as nodes, and as supports.

use super::*;
use crate::{compute, free_motions, Action, Load, Material, MeshSpec, StaticCase, Watch};
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_box;

fn block() -> Solid {
    make_box(&Frame::WORLD, 60.0, 12.0, 8.0).expect("a block")
}

/// The straight edge whose ends are at `a` and `b`.
fn edge(solid: &Solid, a: DVec3, b: DVec3) -> Narrow {
    let at = |v: usize, p: DVec3| solid.vertices[v].distance(p) < 1e-9;
    let is = |e: &kangal_geom::brep::Edge| {
        (at(e.start, a) && at(e.end, b)) || (at(e.start, b) && at(e.end, a))
    };
    Narrow::Edge(solid.edges.iter().position(is).expect("the edge"))
}

fn corner(solid: &Solid, p: DVec3) -> Narrow {
    let is = |v: &DVec3| v.distance(p) < 1e-9;
    Narrow::Corner(solid.vertices.iter().position(is).expect("the corner"))
}

fn held(axes: [Option<f64>; 3], narrow: Vec<Narrow>) -> Restraint {
    Restraint {
        hold: Hold::Directions {
            axes: Axes::Part,
            values: axes,
        },
        faces: Vec::new(),
        narrow,
    }
}

const NO: Option<f64> = Some(0.0);

#[test]
fn the_nodes_of_an_edge_lie_on_it() {
    let s = block();
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let meshed = crate::mesh(&s, &MeshSpec::of_size(4.0), &mut watch).unwrap();
    let low = edge(&s, DVec3::ZERO, DVec3::new(0.0, 12.0, 0.0));
    let nodes = low.nodes(&s, &meshed.mesh).unwrap();
    assert!(nodes.len() >= 7, "{}", nodes.len());
    for n in nodes {
        let p = DVec3::from(meshed.mesh.nodes[n as usize]);
        assert!(p.x.abs() < 1e-9 && p.z.abs() < 1e-9, "{p}");
    }
    let end = corner(&s, DVec3::new(60.0, 12.0, 8.0));
    let [n] = end.nodes(&s, &meshed.mesh).unwrap()[..] else {
        panic!("one node");
    };
    let p = DVec3::from(meshed.mesh.nodes[n as usize]);
    assert!(p.distance(DVec3::new(60.0, 12.0, 8.0)) < 1e-9);
}

#[test]
fn a_clamped_edge_is_a_hinge() {
    let s = block();
    let low = edge(&s, DVec3::ZERO, DVec3::new(0.0, 12.0, 0.0));
    let clamp = Restraint {
        hold: Hold::Clamp,
        faces: Vec::new(),
        narrow: vec![low],
    };
    assert_eq!(free_motions(&s, std::slice::from_ref(&clamp)), 1);
    // Another edge that only stops the turn.
    let far = edge(&s, DVec3::new(60.0, 0.0, 0.0), DVec3::new(60.0, 12.0, 0.0));
    let rest = held([None, None, NO], vec![far]);
    assert_eq!(free_motions(&s, &[clamp, rest]), 0);
    let slide = Restraint {
        hold: Hold::Slide,
        faces: Vec::new(),
        narrow: vec![low],
    };
    assert!(check(&s, &slide).is_err());
}

/// Held in six directions at three corners, a stretched bar carries nothing
/// at its supports and is as long as F L / (E A) says.
#[test]
fn six_directions_in_three_corners_hold_a_bar_in_balance() {
    let s = block();
    let at = |x, y, z| corner(&s, DVec3::new(x, y, z));
    let restraints = vec![
        held([NO, NO, NO], vec![at(0.0, 0.0, 0.0)]),
        held([None, NO, NO], vec![at(60.0, 0.0, 0.0)]),
        held([None, None, NO], vec![at(0.0, 12.0, 0.0)]),
    ];
    let end = |x: f64| {
        let on = |f: &usize| {
            let own = s.faces[*f].loops.iter().flatten();
            let mut ends = own.map(|c| s.vertices[s.edges[c.edge].start]);
            ends.all(|p| (p.x - x).abs() < 1e-9)
        };
        (0..s.faces.len()).find(on).expect("the end")
    };
    let pull = |x: f64, f: f64| Load {
        action: Action::Force(DVec3::X * f),
        faces: vec![end(x)],
    };
    let force = 9600.0;
    let case = StaticCase {
        solid: &s,
        material: Material {
            young: 210_000.0,
            poisson: 0.3,
        },
        mesh: MeshSpec::of_size(4.0),
        restraints,
        loads: vec![pull(0.0, -force), pull(60.0, force)],
    };
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let r = compute(&case, &mut watch).unwrap();
    for reaction in &r.reactions {
        assert!(reaction.force.length() < 1e-5 * force, "{reaction:?}");
    }
    let longest = r.displacement.iter().map(|d| d.x).fold(0.0, f64::max);
    let want = force * 60.0 / (210_000.0 * 96.0);
    println!("{longest} mm, by hand {want} mm");
    assert!((longest / want - 1.0).abs() < 1e-4);
}

/// A bar clamped along one edge turns about it and nothing else; one that
/// slides on a face keeps two ways along it and the turn square to it.
#[test]
fn the_ways_left_are_told_by_their_axes() {
    let s = block();
    assert_eq!(crate::free_ways(&s, &[]), [true; 6]);
    let low = |v: &DVec3| v.x.abs() < 1e-9;
    let mesh = kangal_geom::tess::tessellate(&s);
    let foot = (0..s.faces.len()).find(|f| {
        let points = crate::motion::points(&s, &mesh, &[*f]);
        points.iter().all(|(p, _)| low(p))
    });
    let slide = Restraint {
        hold: Hold::Slide,
        faces: vec![foot.unwrap()],
        narrow: Vec::new(),
    };
    let ways = crate::free_ways(&s, &[slide]);
    assert_eq!(ways, [false, true, true, true, false, false]);
    let edge = edge(&s, DVec3::ZERO, DVec3::new(0.0, 12.0, 0.0));
    let ways = crate::free_ways(&s, &[held([NO; 3], vec![edge])]);
    assert_eq!(ways, [false, false, false, false, true, false]);
}
