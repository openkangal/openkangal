// SPDX-License-Identifier: AGPL-3.0-or-later
//! Detail taken away by name: in steps, made again the same, and with the
//! names of what is left untouched.

use super::*;
use glam::DVec3;
use kangal_kernel::boolean::subtract;
use kangal_kernel::brep::Solid;
use kangal_kernel::chamfer::{chamfer, ChamferSpec};
use kangal_kernel::geom::Frame;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::primitive::{make_box, make_cylinder};
use kangal_kernel::surface::Surface;
use kangal_kernel::tess::tessellate;

fn volume(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

/// Every face named by its number; the cylinders are pieces of one face.
fn named(solid: Solid) -> Body {
    let mut piece = 0;
    let faces = solid.faces.iter().enumerate().map(|(k, f)| {
        let is_round = matches!(f.surface, Surface::Cylinder(_));
        piece += u32::from(is_round);
        match is_round {
            true => FaceName::new(FeatureId(2), Role::Side, ElementId(1), piece - 1),
            false => FaceName::new(FeatureId(1), Role::Side, ElementId(k as u32 + 1), 0),
        }
    });
    Body {
        faces: faces.collect(),
        merged: Vec::new(),
        lone: Vec::new(),
        solid,
    }
}

/// A plate with holes of 4, 5 and 6 mm at x = 20, 40 and 60.
fn drilled() -> Body {
    let mut s = make_box(&Frame::WORLD, 80.0, 30.0, 10.0).unwrap();
    for (x, r) in [(20.0, 2.0), (40.0, 2.5), (60.0, 3.0)] {
        let frame = Frame {
            origin: DVec3::new(x, 15.0, -1.0),
            ..Frame::WORLD
        };
        let tool = make_cylinder(&frame, r, 12.0).unwrap();
        s = subtract(&s, &tool).unwrap().solid().unwrap().clone();
    }
    named(s)
}

fn axis_x(body: &Body, name: &FaceName) -> f64 {
    let f = body.resolve_faces(name).unwrap()[0];
    match &body.solid.faces[f].surface {
        Surface::Cylinder(c) => c.frame.origin.x,
        s => panic!("no hole: {s:?}"),
    }
}

#[test]
fn with_a_hole_gone_the_others_keep_their_names() {
    let body = drilled();
    let found = find(&body, &tessellate(&body.solid), 6.0).details;
    let sizes: Vec<f64> = found.iter().map(|d| d.size).collect();
    assert_eq!(sizes.len(), 3, "{sizes:?}");
    let middle = found.iter().find(|d| (d.size - 5.0).abs() < 1e-6).unwrap();
    let largest = found.iter().find(|d| (d.size - 6.0).abs() < 1e-6).unwrap();
    let away = take_away(&body, &[middle.faces.clone()], &mut || true);
    assert!(away.stay.is_empty());
    assert_eq!(away.steps.len(), 1);
    let (left, why) = again(&body, &away.steps);
    assert_eq!(why, None);
    assert!((axis_x(&left, &largest.faces[0]) - 60.0).abs() < 1e-9);
    let less = std::f64::consts::PI * 2.5 * 2.5 * 10.0;
    assert!((volume(&left.solid) - volume(&body.solid) - less).abs() < 1e-6);
    assert_eq!(gone(&body, &away.steps), middle.faces);
    let mut names = left.faces.clone();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), left.faces.len());
}

/// Two chamfers that meet at a corner cannot go in one step.
#[test]
fn chamfers_that_touch_go_one_after_the_other() {
    let mut s = make_box(&Frame::WORLD, 40.0, 30.0, 20.0).unwrap();
    for (a, b) in [
        ([0.0, 0.0, 20.0], [40.0, 0.0, 20.0]),
        ([0.0, 0.0, 20.0], [0.0, 30.0, 20.0]),
    ] {
        // The edge that goes on along the line from `a` to `b`.
        let (a, b) = (DVec3::from(a), DVec3::from(b));
        let along = (b - a).normalize();
        let off = |p: DVec3| (p - a).reject_from_normalized(along).length();
        let edge = s.edges.iter().position(|e| {
            off(s.vertices[e.start]) < 1e-9 && off(s.vertices[e.end]) < 1e-9 && e.start != e.end
        });
        let spec = ChamferSpec::symmetric(1.0);
        s = chamfer(&s, &[edge.unwrap()], &spec).unwrap().solid;
    }
    let body = named(s);
    let found = find(&body, &tessellate(&body.solid), 2.0).details;
    assert_eq!(found.len(), 2, "{found:?}");
    let faces: Vec<_> = found.into_iter().map(|d| d.faces).collect();
    let away = take_away(&body, &faces, &mut || true);
    assert_eq!((away.steps.len(), away.stay.len()), (2, 0));
    assert!((volume(&away.body.solid) - 24000.0).abs() < 1e-6);
    let (left, why) = again(&body, &away.steps);
    assert_eq!(why, None);
    assert!((volume(&left.solid) - 24000.0).abs() < 1e-6);
}

#[test]
fn a_stop_leaves_the_rest_untried() {
    let body = drilled();
    let found = find(&body, &tessellate(&body.solid), 6.0).details;
    let faces: Vec<_> = found.into_iter().map(|d| d.faces).collect();
    let mut asked = 0;
    let away = take_away(&body, &faces, &mut || {
        asked += 1;
        asked < 3
    });
    assert_eq!(away.steps.len(), 1);
    assert_eq!(away.steps[0].len(), 2);
    assert!(away.stay.is_empty());
}

#[test]
fn a_plain_body_has_faces_with_numbers() {
    let body = drilled();
    let mesh = tessellate(&body.solid);
    let plain = stand_in(&body, &mesh, StandIn::Box, FeatureId(9)).unwrap();
    assert!((volume(&plain.solid) - 24000.0).abs() < 1e-6);
    let third = FaceName::new(FeatureId(9), Role::Imported, ElementId(3), 0);
    assert_eq!(plain.resolve_faces(&third), Ok(vec![2]));
}
