// SPDX-License-Identifier: AGPL-3.0-or-later
//! The chamfer's modes by width and height and its limiting elements, and
//! the button that adds tangent faces, driven through the session like a
//! user (docs/design/fillet-options.md §9).

use super::fillet_options_tests::{
    bracket, choose, click_edge, click_plane_face, close, exact_volume, last, open_box, pad,
};
use crate::command::FieldValue;
use crate::doc::{ChamferMode, Document, FeatureKind};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};

fn keys(s: &Session) -> Vec<&'static str> {
    let rows = s.dialog().expect("the dialog is open");
    rows.into_iter().map(|f| f.key).collect()
}

#[test]
fn a_chamfer_by_its_width_and_by_its_height() {
    let mut s = bracket();
    let v0 = exact_volume(&s);
    assert!(s.run("edge_chamfer"));
    // A long edge of the rib's top, 40 long.
    click_edge(&mut s, [30.0, 17.0, 30.0]);
    choose(&mut s, "f_chamfer_mode", 2);
    let rows = keys(&s);
    assert!(rows.contains(&"f_chamfer_chord") && !rows.contains(&"f_chamfer_length1"));
    s.set_field("f_chamfer_chord", FieldValue::Length(2.0));
    s.set_field("f_chamfer_angle", FieldValue::Angle(30f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    let (sin, cos) = 30f64.to_radians().sin_cos();
    close(exact_volume(&s), v0 - 40.0 * 0.5 * 4.0 * sin * cos);

    s.activate(id);
    choose(&mut s, "f_chamfer_mode", 3);
    s.set_field("f_chamfer_height", FieldValue::Length(1.0));
    s.set_field("f_chamfer_angle", FieldValue::Angle(45f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    // A face 1 under the edge at 45 degrees is 2 wide: a triangle of area 1.
    close(exact_volume(&s), v0 - 40.0);
    let FeatureKind::Chamfer(c) = &s.cx.doc.feature(id).unwrap().kind else {
        panic!("a chamfer");
    };
    assert_eq!(c.mode, ChamferMode::HeightAngle);
    let read = Document::from_json(&s.cx.doc.to_json()).expect("it reads");
    assert_eq!(read.state.features, s.cx.doc.state.features);
}

#[test]
fn a_chamfer_between_two_faces_that_limit_it() {
    let mut s = bracket();
    let v0 = exact_volume(&s);
    assert!(s.run("edge_chamfer"));
    s.set_field("f_chamfer_length1", FieldValue::Length(2.0));
    // The plate's front edge, 80 long, between the planes of the rib's ends.
    click_edge(&mut s, [30.0, 0.0, 8.0]);
    open_box(&mut s, "f_fillet_limits");
    for x in [10.0, 50.0] {
        click_plane_face(&mut s, DVec3::new(x, 20.0, 20.0));
    }
    // Each on the side its face looks to: nothing is left of the edge.
    assert!(s.preview.is_none());
    for key in ["f_fillet_limit_1", "f_fillet_limit_2"] {
        s.set_field(key, FieldValue::Bool(true));
    }
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    close(exact_volume(&s), v0 - 40.0 * 2.0);
    // Without the first limit it runs to the plate's end.
    s.activate(id);
    open_box(&mut s, "f_fillet_limits");
    click_plane_face(&mut s, DVec3::new(10.0, 20.0, 20.0));
    s.ok();
    assert_eq!(s.error, None);
    close(exact_volume(&s), v0 - 50.0 * 2.0);
}

/// A block with rounded ends: its wall is four faces that run into each
/// other, one pick and the button take them all.
#[test]
fn the_faces_tangent_to_a_picked_one_come_into_the_box() {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let v = DVec2::new;
    let slot = [
        SketchEntity::Line {
            a: v(-10.0, -5.0),
            b: v(10.0, -5.0),
        },
        SketchEntity::Arc {
            center: v(10.0, 0.0),
            start: v(10.0, -5.0),
            end: v(10.0, 5.0),
        },
        SketchEntity::Line {
            a: v(10.0, 5.0),
            b: v(-10.0, 5.0),
        },
        SketchEntity::Arc {
            center: v(-10.0, 0.0),
            start: v(-10.0, 5.0),
            end: v(-10.0, -5.0),
        },
    ];
    pad(&mut s, &slot, 8.0);
    s.click_empty();
    assert!(s.run("thickness"));
    assert!(!keys(&s).contains(&"f_tangent_faces"));
    s.set_field("f_thickness_value", FieldValue::Length(1.0));
    let shape = &s.cx.build.shapes[0];
    let side = shape.solid.faces.iter().position(|f| {
        f.plane()
            .is_some_and(|p| p.normal().dot(DVec3::Y).abs() > 0.9)
    });
    let feature = shape.feature;
    s.click_sub(feature, SubRef::Face(side.unwrap()), false);
    s.press("f_tangent_faces");
    s.ok();
    assert_eq!(s.error, None);
    let FeatureKind::Thickness(t) = &s.cx.doc.feature(last(&s)).unwrap().kind else {
        panic!("a thickness");
    };
    assert_eq!(t.faces.len(), 4);
    let area = 20.0 * 12.0 + std::f64::consts::PI * 36.0;
    close(exact_volume(&s), area * 8.0);
}
