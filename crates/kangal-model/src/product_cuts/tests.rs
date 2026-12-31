// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drilled stacks against volumes worked out by hand.

use super::*;
use crate::body::Body;
use crate::build::{Form, Shape, ShapeData};
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use kangal_kernel::check::check_solid;
use kangal_kernel::geom::Frame;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::primitive::make_box;
use kangal_kernel::tess::tessellate;
use kangal_kernel::transform::Transform;
use std::f64::consts::PI;

/// A plate 60 x 40, from its zero up.
fn plate(height: f64) -> Shape {
    let solid = make_box(&Frame::WORLD, 60.0, 40.0, height).unwrap();
    let name = |k| FaceName::new(FeatureId(1), Role::Side, ElementId(k as u32), 0);
    let faces = (0..solid.faces.len()).map(name).collect();
    let body = Body::new(solid, faces);
    let form = Form::new(tessellate(&body.solid), &body.solid.vertices);
    Shape::new(ShapeData {
        feature: FeatureId(1),
        index: form.index(),
        solid: body.solid,
        mesh: form.mesh(),
        faces: body.faces,
        merged: Vec::new(),
        lone: Vec::new(),
        moved: None,
        from: None,
    })
}

fn volume(s: &Shape) -> f64 {
    assert_eq!(check_solid(&s.solid), Ok(()));
    solid_properties(&s.solid).unwrap().volume
}

fn cut(point: DVec3) -> ProductCut {
    ProductCut {
        id: 9,
        name: "Drilling.1".into(),
        points: vec![point.to_array()],
        direction: [0.0, 0.0, -1.0],
        targets: Vec::new(),
        screw: None,
        tapped: false,
        extra: Map::new(),
    }
}

fn target(diameter: f64) -> CutTarget {
    CutTarget {
        path: vec![1],
        diameter,
        depth: None,
        head: None,
        at: Placement::IDENTITY,
    }
}

fn close(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-6 * want.abs(), "{got} vs {want}");
}

/// Cover 8, seal 2 and frame 20: the cover 9 wide, the frame 6.8.
#[test]
fn a_cover_and_a_frame_are_drilled_and_the_seal_is_not() {
    let (cover, seal, frame) = (plate(8.0), plate(2.0), plate(20.0));
    let up = |z| Transform::translation(DVec3::Z * z);
    let here = |part, at, shape: &Shape| PartHere {
        part,
        path: vec![part],
        name: String::new(),
        document: String::new(),
        at,
        hidden: false,
        shapes: vec![shape.clone()],
    };
    let parts = [
        here(1, up(0.0), &frame),
        here(2, up(22.0), &cover),
        here(3, up(20.0), &seal),
    ];
    let c = cut(DVec3::new(30.0, 20.0, 30.0));
    let met = met_by(&parts, DVec3::from_array(c.points[0]), c.dir(), 9.0);
    let order: Vec<usize> = met.iter().map(|m| m.index).collect();
    assert_eq!(order, [1, 2, 0]);
    for (m, [from, to]) in met.iter().zip([[0.0, 8.0], [8.0, 10.0], [10.0, 30.0]]) {
        assert!((m.span[0] - from).abs() < 1e-9 && (m.span[1] - to).abs() < 1e-9);
        close(m.filled, 1.0);
    }
    let made = |shape: &Shape, z: f64, t: &CutTarget| {
        let todo = Todo {
            cut: &c,
            target: t,
            at: up(z),
        };
        let d = drilled(shape, &[todo], &[]);
        assert!(d.missed.is_empty() && d.failed.is_empty());
        volume(shape) - volume(&d.shape)
    };
    close(made(&cover, 22.0, &target(9.0)), 508.9380);
    close(made(&frame, 0.0, &target(6.8)), 726.3362);
    // 12 deep, and the point of the drill.
    let blind = CutTarget {
        depth: Some(12.0),
        ..target(6.8)
    };
    let r: f64 = 3.4;
    let tip = r / 59f64.to_radians().tan();
    close(made(&frame, 0.0, &blind), PI * r * r * (12.0 + tip / 3.0));
    // A head 15 wide and 5 deep.
    let head = CutTarget {
        head: Some([15.0, 5.0]),
        ..target(9.0)
    };
    close(
        made(&cover, 22.0, &head),
        PI * (7.5 * 7.5 * 5.0 + 4.5 * 4.5 * 3.0),
    );
}

/// A plate of 10 leaning by 30 degrees: a round hole takes its area times the
/// way of its axis, 11.5470.
#[test]
fn a_leaning_plate_is_drilled_through() {
    let shape = plate(10.0);
    let at = Transform::rotation(DVec3::ZERO, DVec3::Y, PI / 6.0).unwrap();
    let top = at.point(DVec3::new(30.0, 20.0, 10.0));
    let c = cut(top + DVec3::Z * 5.0);
    let t = target(8.0);
    let todo = Todo {
        cut: &c,
        target: &t,
        at,
    };
    let d = drilled(&shape, &[todo], &[]);
    close(volume(&shape) - volume(&d.shape), 580.4158);
}

/// The same hole in two of three parts, one of them turned: two shapes.
#[test]
fn equal_parts_drilled_alike_share_a_shape() {
    let shape = plate(10.0);
    let hole = DVec3::new(15.0, 15.0, 10.0);
    let turned = Transform::rotation(DVec3::ZERO, DVec3::Z, PI / 2.0).unwrap();
    let t = target(8.0);
    let mut known: Vec<Drilled> = Vec::new();
    for (at, off) in [
        (Transform::identity(), DVec3::ZERO),
        (turned, DVec3::ZERO),
        (Transform::identity(), DVec3::X * 5.0),
    ] {
        let c = cut(at.point(hole + off));
        let todo = Todo {
            cut: &c,
            target: &t,
            at,
        };
        let d = drilled(&shape, &[todo], &known);
        known.push(d);
    }
    assert!(Shape::ptr_eq(&known[0].shape, &known[1].shape));
    assert!(!Shape::ptr_eq(&known[0].shape, &known[2].shape));
}

/// A drill beside the part leaves it as it is and says so.
#[test]
fn a_part_that_is_not_reached_is_told() {
    let shape = plate(10.0);
    let c = cut(DVec3::new(100.0, 20.0, 10.0));
    let t = target(8.0);
    let todo = Todo {
        cut: &c,
        target: &t,
        at: Transform::identity(),
    };
    let d = drilled(&shape, &[todo], &[]);
    assert_eq!(d.missed, [9]);
    assert!(Shape::ptr_eq(&d.shape, &shape));
}
