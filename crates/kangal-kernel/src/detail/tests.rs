// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small detail: parts with known counts and sizes, and volumes by hand once
//! the detail is taken away.

use super::*;
use crate::boolean::{subtract, unite, BooleanResult};
use crate::brep::EdgeId;
use crate::chamfer::{chamfer, ChamferSpec};
use crate::check::check_solid;
use crate::defeature::remove_faces;
use crate::fillet::fillet;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cylinder};
use crate::tess::tessellate;
use glam::DVec3;
use std::f64::consts::PI;

fn at(o: [f64; 3]) -> Frame {
    Frame {
        origin: DVec3::from(o),
        ..Frame::WORLD
    }
}

fn bx(o: [f64; 3], d: [f64; 3]) -> Solid {
    make_box(&at(o), d[0], d[1], d[2]).unwrap()
}

fn cyl(o: [f64; 3], r: f64, h: f64) -> Solid {
    make_cylinder(&at(o), r, h).unwrap()
}

fn one(r: BooleanResult) -> Solid {
    r.solid().expect("not empty").clone()
}

fn less(a: &Solid, b: &Solid) -> Solid {
    one(subtract(a, b).unwrap())
}

fn more(a: &Solid, b: &Solid) -> Solid {
    one(unite(a, b).unwrap())
}

/// The edge along X at `y`, `z`.
fn edge(s: &Solid, y: f64, z: f64) -> EdgeId {
    let on = |v: usize| (s.vertices[v].y - y).abs() < 1e-6 && (s.vertices[v].z - z).abs() < 1e-6;
    let along = |e: &crate::brep::Edge| on(e.start) && on(e.end) && e.start != e.end;
    s.edges.iter().position(along).expect("no such edge")
}

fn volume(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} != {b}");
}

/// A plate 100 × 60 × 12 with a bore Ø20, a boss Ø16 × 12 with a blind hole
/// Ø3 in its top, two holes Ø4 through, one of them sunk to Ø7, a pocket
/// 6 × 4 × 3, a round R3 and a chamfer of 1.5 along its lower edges.
fn plate() -> Solid {
    let mut s = bx([0.0; 3], [100.0, 60.0, 12.0]);
    s = less(&s, &cyl([75.0, 30.0, -1.0], 10.0, 14.0));
    s = more(&s, &cyl([20.0, 30.0, 12.0], 8.0, 12.0));
    s = less(&s, &cyl([20.0, 30.0, 18.0], 1.5, 7.0));
    s = less(&s, &cyl([45.0, 15.0, -1.0], 2.0, 14.0));
    s = less(&s, &cyl([45.0, 45.0, -1.0], 2.0, 14.0));
    s = less(&s, &cyl([45.0, 45.0, 8.0], 3.5, 5.0));
    s = less(&s, &bx([42.0, 28.0, 9.0], [6.0, 4.0, 4.0]));
    s = fillet(&s, &[edge(&s, 0.0, 0.0)], 3.0).unwrap().solid;
    chamfer(&s, &[edge(&s, 60.0, 0.0)], &ChamferSpec::symmetric(1.5))
        .unwrap()
        .solid
}

fn kinds(found: &[Detail]) -> Vec<(Kind, f64)> {
    found.iter().map(|d| (d.kind, d.size)).collect()
}

fn assert_sizes(found: &[Detail], expected: &[(Kind, f64)]) {
    let got = kinds(found);
    assert_eq!(got.len(), expected.len(), "{got:?}");
    for (g, e) in got.iter().zip(expected) {
        assert!(g.0 == e.0 && (g.1 - e.1).abs() < 1e-6, "{got:?}");
    }
}

#[test]
fn a_plate_gives_its_detail_by_kind_and_size() {
    let s = plate();
    let found = find(&s, &tessellate(&s), 8.0);
    let expected = [
        (Kind::Hole, 3.0),
        (Kind::Hole, 4.0),
        (Kind::Hole, 7.0),
        (Kind::Sunk, 4.0),
        (Kind::Round, 3.0),
        (Kind::Chamfer, 1.5 * 2.0_f64.sqrt()),
    ];
    assert_sizes(&found, &expected);
    // The stepped hole is one: two walls and the step.
    assert_eq!(found[2].faces.len(), 3);
    assert_eq!(find(&s, &tessellate(&s), 3.5).len(), 3);
    assert!(find(&s, &tessellate(&s), 0.0).is_empty());
}

#[test]
fn without_its_detail_the_plate_has_the_volume_of_the_rest() {
    let s = plate();
    let all: Vec<FaceId> = find(&s, &tessellate(&s), 8.0)
        .into_iter()
        .flat_map(|d| d.faces)
        .collect();
    let bare = remove_faces(&s, &all).unwrap().solid;
    assert_eq!(check_solid(&bare), Ok(()));
    let disc = |r: f64| PI * r * r * 12.0;
    close(volume(&bare), 100.0 * 60.0 * 12.0 - disc(10.0) + disc(8.0));
    // Six sides, the bore, the wall and the top of the boss.
    assert_eq!(bare.faces.len(), 9);
}

/// The hole in the top of a boss that goes is not listed beside it.
#[test]
fn a_small_boss_takes_its_hole_along() {
    let s = plate();
    let found = find(&s, &tessellate(&s), 20.0);
    let of = |k: Kind| found.iter().filter(|d| d.kind == k).count();
    assert_eq!((of(Kind::Raised), of(Kind::Hole)), (1, 3));
    let boss = found.iter().find(|d| d.kind == Kind::Raised).unwrap();
    assert!((boss.size - 16.0).abs() < 1e-6);
    assert_eq!(boss.faces.len(), 4);
}

/// An L of strokes 1 mm wide, 5 × 4, standing 0.5 mm above a plate, and the
/// same sunk beside it.
#[test]
fn letters_are_raised_or_sunk() {
    let base = bx([0.0; 3], [60.0, 30.0, 5.0]);
    let l = |x: f64, z: f64, h: f64| {
        let down = bx([x, 10.0, z], [1.0, 5.0, h]);
        more(&down, &bx([x, 10.0, z], [4.0, 1.0, h]))
    };
    let s = less(&more(&base, &l(10.0, 4.0, 1.5)), &l(30.0, 4.5, 2.0));
    let found = find(&s, &tessellate(&s), 4.0);
    assert_sizes(&found, &[(Kind::Sunk, 4.0), (Kind::Raised, 4.0)]);
    let faces: Vec<FaceId> = found.into_iter().flat_map(|d| d.faces).collect();
    let bare = remove_faces(&s, &faces).unwrap().solid;
    close(volume(&bare), 60.0 * 30.0 * 5.0);
}

/// The round end of a slot joins two walls that never meet: no round.
#[test]
fn the_end_of_a_slot_is_no_round() {
    let mut s = bx([0.0; 3], [50.0, 30.0, 8.0]);
    s = less(&s, &bx([-1.0, 13.0, -1.0], [21.0, 4.0, 10.0]));
    s = less(&s, &cyl([20.0, 15.0, -1.0], 2.0, 10.0));
    let found = find(&s, &tessellate(&s), 5.0);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_step_of_a_hair_is_a_sliver() {
    let base = bx([0.0; 3], [40.0, 30.0, 10.0]);
    let s = more(&base, &bx([0.0, 0.0, 9.0], [40.0, 15.0, 1.1]));
    let found = find(&s, &tessellate(&s), 4.0);
    let slivers: Vec<&Detail> = found.iter().filter(|d| d.kind == Kind::Sliver).collect();
    // The face between the two levels: 40 × 0.1.
    assert_eq!(slivers.len(), 1, "{found:?}");
    assert!((slivers[0].size - 2.0 * 4.0 / 80.2).abs() < 1e-9);
    // At each side of the step an edge of 0.1 stays when nothing goes; both
    // border on the sliver.
    assert_eq!(short_edges(&s, 4.0, &[]), 2);
    assert_eq!(short_edges(&s, 4.0, &found), 0);
}

#[test]
fn a_turned_block_is_replaced_by_the_block_without_its_hole() {
    let turn = 0.6_f64;
    let x = DVec3::new(turn.cos(), turn.sin(), 0.0);
    let frame = Frame {
        origin: DVec3::new(5.0, -3.0, 2.0),
        x,
        y: DVec3::Z.cross(x),
        z: DVec3::Z,
    };
    let block = make_box(&frame, 40.0, 20.0, 10.0).unwrap();
    let hole = Frame {
        origin: frame.origin + x * 20.0 + frame.y * 10.0 - DVec3::Z,
        ..Frame::WORLD
    };
    let s = less(&block, &make_cylinder(&hole, 4.0, 12.0).unwrap());
    let mesh = tessellate(&s);
    let plain = stand_in(&s, &mesh, StandIn::Box).unwrap();
    close(volume(&plain), 8000.0);
    assert_eq!(plain.faces.len(), 6);
    // Along its longest side: a circle around 20 × 10.
    let bar = stand_in(&s, &mesh, StandIn::Cylinder).unwrap();
    close(volume(&bar), PI * 125.0 * 40.0);
}

#[test]
fn a_stepped_shaft_is_replaced_by_the_bar_around_it() {
    let s = more(
        &cyl([1.0, 2.0, 0.0], 6.0, 50.0),
        &cyl([1.0, 2.0, 20.0], 9.0, 10.0),
    );
    let bar = stand_in(&s, &tessellate(&s), StandIn::Cylinder).unwrap();
    close(volume(&bar), PI * 81.0 * 50.0);
}
