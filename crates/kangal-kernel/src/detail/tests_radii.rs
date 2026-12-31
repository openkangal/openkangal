// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fillets of a solid by radius: known from what was rounded.

use super::radii::{by_radius, fillets};
use crate::boolean::subtract;
use crate::brep::{EdgeId, Solid};
use crate::fillet::{fillet, fillet_variable, FilletOptions, LawKind, VariableRadius};
use crate::geom::Frame;
use crate::primitive::{make_box, make_cylinder};
use glam::DVec3;

fn bx(o: [f64; 3], d: [f64; 3]) -> Solid {
    let at = Frame {
        origin: DVec3::from(o),
        ..Frame::WORLD
    };
    make_box(&at, d[0], d[1], d[2]).unwrap()
}

/// The edge from `a` to `b`, either way round.
fn edge(s: &Solid, a: [f64; 3], b: [f64; 3]) -> EdgeId {
    let is = |v: usize, p: [f64; 3]| s.vertices[v].distance(DVec3::from(p)) < 1e-6;
    let found = |e: &crate::brep::Edge| {
        (is(e.start, a) && is(e.end, b)) || (is(e.start, b) && is(e.end, a))
    };
    s.edges.iter().position(found).expect("no such edge")
}

/// Least and largest radius and how many, row by row.
fn rows(s: &Solid) -> Vec<(f64, f64, usize)> {
    let all = fillets(s);
    let row = |r: &Vec<usize>| (all[r[0]].least, all[r[0]].most, r.len());
    by_radius(&all).iter().map(row).collect()
}

fn assert_rows(s: &Solid, expected: &[(f64, f64, usize)]) {
    let got = rows(s);
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-3;
    let same = got.len() == expected.len()
        && (got.iter().zip(expected)).all(|(g, e)| near(g.0, e.0) && near(g.1, e.1) && g.2 == e.2);
    assert!(same, "{got:?}, not {expected:?}");
}

/// A block with a step, 60 long: six edges along x that do not touch.
fn stepped() -> Solid {
    let whole = bx([0.0; 3], [60.0, 40.0, 30.0]);
    let step = bx([-5.0, 20.0, 15.0], [70.0, 25.0, 20.0]);
    subtract(&whole, &step).unwrap().solid().unwrap().clone()
}

#[test]
fn four_edges_of_three_and_two_of_five_are_two_rows() {
    let along = |s: &Solid, y: f64, z: f64| edge(s, [0.0, y, z], [60.0, y, z]);
    let s = stepped();
    assert_rows(&s, &[]);
    let small = [(0.0, 0.0), (40.0, 0.0), (40.0, 15.0), (20.0, 30.0)];
    let small = small.map(|(y, z)| along(&s, y, z));
    let s = fillet(&s, &small, 3.0).unwrap().solid;
    // One of them is the inner corner of the step.
    let large = [along(&s, 0.0, 30.0), along(&s, 20.0, 15.0)];
    let s = fillet(&s, &large, 5.0).unwrap().solid;
    assert_rows(&s, &[(3.0, 3.0, 4), (5.0, 5.0, 2)]);
}

#[test]
fn the_balls_in_the_corners_are_no_fillets_of_their_own() {
    let s = bx([0.0; 3], [40.0, 30.0, 20.0]);
    let all: Vec<EdgeId> = (0..s.edges.len()).collect();
    let s = fillet(&s, &all, 4.0).unwrap().solid;
    assert_rows(&s, &[(4.0, 4.0, 12)]);
    // They have the colour of one of them all the same: 12 edges, 8 corners.
    let faces: usize = fillets(&s).iter().map(|f| f.faces.len()).sum();
    assert_eq!(faces, 20);
}

#[test]
fn a_changing_radius_is_a_row_from_least_to_largest() {
    let s = bx([0.0; 3], [60.0, 40.0, 20.0]);
    let (a, b) = ([60.0, 0.0, 0.0], [60.0, 0.0, 20.0]);
    let radii = VariableRadius {
        radius: 5.0,
        points: vec![(DVec3::from(a), 3.0), (DVec3::from(b), 8.0)],
        law: LawKind::Linear,
    };
    let e = edge(&s, a, b);
    let s = fillet_variable(&s, &[e], &radii, &FilletOptions::default());
    let s = s.unwrap().solid;
    let other = edge(&s, [0.0, 40.0, 0.0], [0.0, 40.0, 20.0]);
    let s = fillet(&s, &[other], 3.0).unwrap().solid;
    assert_rows(&s, &[(3.0, 3.0, 1), (3.0, 8.0, 1)]);
}

#[test]
fn a_cylinder_and_a_bore_are_no_fillets() {
    let rod = make_cylinder(&Frame::WORLD, 10.0, 30.0).unwrap();
    assert_rows(&rod, &[]);
    let block = bx([-20.0, -20.0, 5.0], [40.0, 40.0, 10.0]);
    let drilled = subtract(&block, &rod).unwrap().solid().unwrap().clone();
    assert_rows(&drilled, &[]);
}
