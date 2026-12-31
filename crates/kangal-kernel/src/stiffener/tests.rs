// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the stiffener fill: a rib down into a box cavity (From Top), a
//! diagonal rib in the corner of an L bracket (From Side), the refusals.

use super::*;
use crate::boolean::unite;
use crate::check::check_solid_deep;
use crate::geom::{Frame, Plane};
use crate::measure::solid_properties;
use crate::primitive::make_box;
use crate::prism::{prism, FaceTag};
use crate::profile::{area, Loop, Region};
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use glam::DVec2;

fn bx(o: [f64; 3], d: [f64; 3]) -> Solid {
    let frame = Frame {
        origin: DVec3::from(o),
        ..Frame::WORLD
    };
    make_box(&frame, d[0], d[1], d[2]).unwrap()
}

/// The planar face of `s` with outward normal `n` through `p`.
fn plane_face(s: &Solid, p: [f64; 3], n: [f64; 3]) -> FaceId {
    let (p, n) = (DVec3::from(p), DVec3::from(n));
    (0..s.faces.len())
        .find(|&f| match s.faces[f].plane() {
            Some(pl) => {
                pl.normal().dot(n) > 1.0 - 1e-9 && pl.normal().dot(p - pl.origin).abs() < 1e-9
            }
            None => false,
        })
        .expect("no such face")
}

/// A 60 x 40 x 20 box with a 50 x 30 cavity 15 deep from its top.
fn cavity_box() -> Solid {
    let outer = bx([0.0; 3], [60.0, 40.0, 20.0]);
    let pocket = bx([5.0, 5.0, 5.0], [50.0, 30.0, 20.0]);
    match subtract(&outer, &pocket).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("empty"),
    }
}

/// A rib tool across the cavity along x, 2 thick about y = 20, from the
/// top (z = 20) down past the box; its ends and bottom are far.
fn cross_tool() -> (Solid, Vec<bool>) {
    let tool = bx([-80.0, 19.0, -50.0], [220.0, 2.0, 70.0]);
    let mut far = vec![false; tool.faces.len()];
    for (p, n) in [
        ([0.0, 0.0, -50.0], [0.0, 0.0, -1.0]),
        ([-80.0, 0.0, 0.0], [-1.0, 0.0, 0.0]),
        ([140.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
    ] {
        far[plane_face(&tool, p, n)] = true;
    }
    (tool, far)
}

fn valid(r: &Filled) -> f64 {
    let s = &r.solid;
    assert_eq!(check_solid(s), Ok(()));
    if let Err(d) = check_solid_deep(s) {
        panic!("deep check: {d:?}");
    }
    assert_eq!(r.faces.len(), s.faces.len());
    assert!(s.is_closed());
    assert_watertight(&tessellate_with(s, 64));
    solid_properties(s).expect("measurable").volume
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} != {b}");
}

/// Points along the profile (y = 20 on the top, x from 10 to 50).
fn top_anchors() -> Vec<DVec3> {
    (0..8)
        .map(|k| DVec3::new(10.0 + 40.0 * (f64::from(k) + 0.5) / 8.0, 20.0, 20.0))
        .collect()
}

#[test]
fn a_rib_from_the_top_fills_the_cavity_down_to_its_floor() {
    let body = cavity_box();
    let (tool, far) = cross_tool();
    let r = fill(&tool, &far, &top_anchors(), &body).unwrap();
    // 50 long between the walls, 2 thick, from the top down to the floor.
    close(valid(&r), 50.0 * 2.0 * 15.0);
    assert_eq!(r.solid.lumps.len(), 1);
    // Its sides and top come from the tool, its floor and ends from the body.
    assert!(r.faces.iter().any(|f| matches!(f, FillFace::Body(_))));
    assert!(r.faces.iter().any(|f| matches!(f, FillFace::Tool(_))));
    // United with the box it is one solid.
    let united = unite(&body, &r.solid).unwrap();
    let s = united.solid().expect("a solid");
    assert_eq!(s.lumps.len(), 1);
    let v = solid_properties(s).unwrap().volume;
    close(v, 60.0 * 40.0 * 20.0 - 50.0 * 30.0 * 15.0 + 1500.0);
}

#[test]
fn a_profile_beyond_the_material_is_refused() {
    let body = cavity_box();
    let (tool, far) = cross_tool();
    // A point of the profile outside the box: its air runs down past it.
    let mut anchors = top_anchors();
    anchors.push(DVec3::new(-10.0, 20.0, 20.0));
    assert_eq!(fill(&tool, &far, &anchors, &body), Err(FillError::Through));
}

#[test]
fn a_tool_inside_the_material_or_beside_it_meets_none() {
    let body = cavity_box();
    // Wholly inside a wall.
    let tool = bx([1.0, 1.0, 1.0], [2.0, 2.0, 2.0]);
    let far = vec![false; tool.faces.len()];
    let anchors = [DVec3::new(2.0, 2.0, 3.0)];
    assert_eq!(
        fill(&tool, &far, &anchors, &body),
        Err(FillError::NoMaterial)
    );
    // Closed air away from the box.
    let tool = bx([100.0, 0.0, 0.0], [2.0, 2.0, 2.0]);
    let anchors = [DVec3::new(101.0, 1.0, 2.0)];
    assert_eq!(
        fill(&tool, &far, &anchors, &body),
        Err(FillError::NoMaterial)
    );
    // Bad input.
    assert!(matches!(
        fill(&tool, &[], &anchors, &body),
        Err(FillError::BadInput(_))
    ));
    assert!(matches!(
        fill(&tool, &far, &[], &body),
        Err(FillError::BadInput(_))
    ));
}

/// An L bracket in the xz plane, 20 deep along y: a base 40 long and a
/// wall 40 high, both 5 thick.
fn bracket() -> Solid {
    let base = bx([0.0; 3], [40.0, 20.0, 5.0]);
    let wall = bx([0.0; 3], [5.0, 20.0, 40.0]);
    match unite(&base, &wall).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("empty"),
    }
}

#[test]
fn a_rib_from_the_side_fills_the_corner_of_a_bracket() {
    let body = bracket();
    // The plane of the profile: x and z, its normal -y; heights -11 to -9
    // put the rib between y = 9 and y = 11.
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    // The diagonal from (5, 30) to (30, 5), prolonged 40 both ways, swept
    // 60 towards the corner.
    let d = DVec2::new(1.0, -1.0).normalize();
    let n = DVec2::new(-1.0, -1.0).normalize();
    let (a, b) = (
        DVec2::new(5.0, 30.0) - d * 40.0,
        DVec2::new(30.0, 5.0) + d * 40.0,
    );
    let points = vec![a, b, b + n * 60.0, a + n * 60.0];
    let mut outer = Loop::polygon(points, vec![0, 1, 2, 3]);
    if area(&outer.points) < 0.0 {
        outer = outer.reversed();
    }
    let (tool, tags) = prism(
        &plane,
        &[Region {
            outer,
            holes: Vec::new(),
        }],
        -11.0,
        -9.0,
    );
    // Everything but the profile's face and the two flat sides is far.
    let far: Vec<bool> = tags
        .iter()
        .map(|t| matches!(t, FaceTag::Side { curve } if *curve != 0))
        .collect();
    let anchors: Vec<DVec3> = (1..8)
        .map(|k| {
            let p = DVec2::new(5.0, 30.0).lerp(DVec2::new(30.0, 5.0), f64::from(k) / 8.0);
            plane.point(p, -10.0)
        })
        .collect();
    let r = fill(&tool, &far, &anchors, &body).unwrap();
    // The triangle between the diagonal and the inner faces, 2 thick.
    close(valid(&r), 25.0 * 25.0 / 2.0 * 2.0);
    assert_eq!(r.solid.lumps.len(), 1);
}
