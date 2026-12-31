// SPDX-License-Identifier: AGPL-3.0-or-later
//! Holes, outlines and chamfers read from their faces, and the comparison of
//! two solids: volumes by hand, π r² h and π h (R² + R r + r²) / 3.

use super::*;
use crate::boolean::{subtract, unite};
use crate::chamfer::{chamfer, ChamferSpec};
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cone, make_cylinder};
use crate::tess::tessellate;
use glam::DVec3;
use std::f64::consts::PI;

const BLOCK: f64 = 60.0 * 50.0 * 20.0;

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::WORLD
    }
}

fn block() -> Solid {
    make_box(&Frame::WORLD, 60.0, 50.0, 20.0).unwrap()
}

fn less(a: &Solid, b: &Solid) -> Solid {
    subtract(a, b).unwrap().solid().unwrap().clone()
}

/// A wall of radius `r` in the middle of the block from `lo` up to `hi`.
fn wall(r: f64, lo: f64, hi: f64) -> Solid {
    make_cylinder(&at(30.0, 25.0, lo), r, hi - lo).unwrap()
}

/// A cone there of radius `a` at `lo` and `b` at `hi`.
fn cone(a: f64, b: f64, lo: f64, hi: f64) -> Solid {
    make_cone(&at(30.0, 25.0, lo), a, b, hi - lo).unwrap()
}

/// The block without `tools`, its one hole and how much went.
fn drilled(tools: &[Solid]) -> (Result<Bore, Odd>, f64) {
    let s = tools.iter().fold(block(), |s, t| less(&s, t));
    let found = find_features(&s, &tessellate(&s), 5.0, &[]);
    assert_eq!(found.len(), 1, "{found:?}");
    let gone = BLOCK - solid_properties(&s).unwrap().volume;
    (read_bore(&s, &found[0].faces), gone)
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} != {b}");
}

#[test]
fn a_plain_hole_goes_through() {
    let (bore, gone) = drilled(&[wall(5.0, -1.0, 21.0)]);
    let bore = bore.unwrap();
    near(gone, 1570.796327);
    assert_eq!((bore.shape, bore.depth), (BoreShape::Simple, None));
    near(bore.diameter, 10.0);
}

#[test]
fn a_head_with_a_floor_is_counterbored() {
    let (bore, gone) = drilled(&[wall(5.5, -1.0, 21.0), wall(9.0, 9.0, 21.0)]);
    let bore = bore.unwrap();
    near(gone, 3654.457654);
    assert_eq!(bore.shape, BoreShape::Counterbored);
    near(bore.diameter, 11.0);
    near(bore.head_diameter, 18.0);
    near(bore.head_depth, 11.0);
    // From the end with the head.
    assert!(bore.dir.z < -0.5 && (bore.at.z - 20.0).abs() < 1e-9);
}

#[test]
fn a_cone_at_the_mouth_is_countersunk() {
    let (bore, gone) = drilled(&[wall(5.0, -1.0, 21.0), cone(5.0, 11.0, 15.0, 21.0)]);
    let bore = bore.unwrap();
    near(gone, 2094.395102);
    assert_eq!(bore.shape, BoreShape::Countersunk);
    near(bore.head_diameter, 20.0);
    near(bore.head_angle, PI / 2.0);
}

#[test]
fn a_point_at_the_end_is_a_drill_tip() {
    let half = 59f64.to_radians();
    let tip = 5.0 / half.tan();
    let (bore, gone) = drilled(&[wall(5.0, 5.0, 21.0), cone(0.0, 5.0, 5.0 - tip, 5.0)]);
    let bore = bore.unwrap();
    near(gone, 1256.749716);
    assert_eq!(bore.shape, BoreShape::Simple);
    near(bore.depth.unwrap(), 15.0);
    near(bore.tip.unwrap(), 2.0 * half);
}

#[test]
fn a_wide_wall_and_a_cone_are_counterdrilled() {
    let tools = [
        wall(4.0, -1.0, 21.0),
        cone(4.0, 8.0, 10.0, 14.0),
        wall(8.0, 14.0, 21.0),
    ];
    let (bore, gone) = drilled(&tools);
    let bore = bore.unwrap();
    near(gone, 2178.170906);
    assert_eq!(bore.shape, BoreShape::Counterdrilled);
    near(bore.head_depth, 6.0);
    near(bore.head_angle, PI / 2.0);
}

/// Three widths one after the other are no kind of hole.
#[test]
fn more_steps_are_refused() {
    let tools = [
        wall(4.5, -1.0, 21.0),
        wall(7.0, 10.0, 21.0),
        wall(9.0, 16.0, 21.0),
    ];
    assert_eq!(drilled(&tools).0, Err(Odd::Steps));
}

#[test]
fn a_pocket_is_the_outline_of_its_mouth() {
    let tool = make_box(&at(10.0, 10.0, 12.0), 30.0, 20.0, 9.0).unwrap();
    let s = less(&block(), &tool);
    let found = find_features(&s, &tessellate(&s), 5.0, &[]);
    let prism = read_prism(&s, &found[0].faces).unwrap();
    assert!(!prism.is_raised && prism.edges.len() == 4);
    near(prism.height.unwrap(), 8.0);
    // Looked into instead: nothing stands in it.
    let not = [found[0].faces.clone()];
    assert!(find_features(&s, &tessellate(&s), 5.0, &not).is_empty());
}

#[test]
fn a_boss_with_a_hole_is_told_when_it_is_looked_into() {
    let boss = unite(&block(), &wall(12.0, 15.0, 35.0)).unwrap();
    let s = less(boss.solid().unwrap(), &wall(3.0, 25.0, 36.0));
    let mesh = tessellate(&s);
    let found = find_features(&s, &mesh, 5.0, &[]);
    assert_eq!(found.len(), 1);
    assert_eq!(read_prism(&s, &found[0].faces), Err(Odd::Steps));
    let inside = find_features(&s, &mesh, 5.0, &[found[0].faces.clone()]);
    assert_eq!(inside.len(), 1);
    near(
        read_bore(&s, &inside[0].faces).unwrap().depth.unwrap(),
        10.0,
    );
}

/// 2 mm at 45°: 2 mm at the other side too.
#[test]
fn a_chamfer_has_a_length_and_an_angle() {
    let s = block();
    let on = |v: usize| s.vertices[v].y.abs() < 1e-9 && (s.vertices[v].z - 20.0).abs() < 1e-9;
    let e = s.edges.iter().position(|e| on(e.start) && on(e.end));
    let cut = chamfer(&s, &[e.unwrap()], &ChamferSpec::symmetric(2.0)).unwrap();
    let s = cut.solid;
    let mesh = tessellate(&s);
    let found = find_features(&s, &mesh, 5.0, &[]);
    assert_eq!((found.len(), found[0].kind), (1, Kind::Chamfer));
    let cut = read_cut(&s, &mesh, found[0].faces[0]).unwrap();
    near(cut.length, 2.0);
    near(cut.angle, PI / 4.0);
    near(cut.other[0], 2.0);
}

/// The same volume, 0.5 mm beside its place.
#[test]
fn a_hole_beside_its_place_is_not_the_same() {
    let hole = |x: f64| {
        less(
            &block(),
            &make_cylinder(&at(x, 25.0, -1.0), 5.0, 22.0).unwrap(),
        )
    };
    let (a, b) = (hole(30.0), hole(30.5));
    let area = PI * 10.0 * 20.0;
    assert!(is_same(&a, &hole(30.0), area));
    assert!(!is_same(&a, &b, area));
    assert!(!is_same(&a, &block(), area));
}
