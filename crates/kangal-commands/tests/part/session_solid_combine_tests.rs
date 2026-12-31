// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solid Combine, driven through the session like a user (the dialog's rows and
//! an empty OK, a face and a slanted direction); more parts are in tests/defeatured_parts.rs.

use super::rib_tests::{close, last, line, rect, sketch, v, volume, XY, ZX};
use crate::command::FieldValue;
use crate::doc::FeatureKind;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;

/// A 40 x 20 x 10 block padded from a sketch on the xy plane.
fn block() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let p = [
        DVec2::new(0.0, 0.0),
        DVec2::new(40.0, 0.0),
        DVec2::new(40.0, 20.0),
        DVec2::new(0.0, 20.0),
    ];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    s
}

#[test]
fn the_dialog_opens_with_its_rows_and_waits_for_input() {
    let mut s = block();
    s.click_empty();
    assert!(s.run("solid_combine"));
    let rows: Vec<&str> = s
        .dialog()
        .expect("the dialog is open")
        .iter()
        .map(|f| f.key)
        .collect();
    assert!(
        rows.contains(&"f_solid_combine_first"),
        "no row f_solid_combine_first"
    );
    assert!(
        rows.contains(&"f_solid_combine_second"),
        "no row f_solid_combine_second"
    );
    // OK says what is missing (or, until the geometry is written, that it
    // is not built) and keeps the dialog open.
    s.ok();
    assert_eq!(s.error, Some("err_solid_combine_no_first"));
    assert!(s.dialog().is_some());
}

/// A sketch selected before the command is the first profile only; the second
/// box waits.
#[test]
fn a_selected_sketch_fills_one_box() {
    let mut s = block();
    let features = &s.cx.doc.state.features;
    let is_sketch = |f: &&crate::doc::Feature| matches!(f.kind, FeatureKind::Sketch(_));
    let sketch = features.iter().find(is_sketch).expect("a sketch").id;
    s.click_empty();
    s.click(sketch, false);
    assert!(s.run("solid_combine"));
    let rows = s.dialog().expect("the dialog is open");
    let filled = |key: &str| {
        let row = rows.iter().find(|f| f.key == key).expect("its row");
        matches!(
            row.value,
            FieldValue::Slot {
                filled: Some(_),
                ..
            }
        )
    };
    assert!(filled("f_solid_combine_first"));
    assert!(!filled("f_solid_combine_second"));
    s.ok();
    assert_eq!(s.error, Some("err_solid_combine_no_second"));
}

/// The block's top face, 40 x 20, against a side view 10 x 15 carried along
/// the diagonal of x and y: a slanted wall 10 wide over the 20 of the
/// block's depth, 15 high; 5 of that stand above the block.
#[test]
fn a_face_is_combined_with_a_slanted_side_view() {
    let mut s = block();
    let shape = &s.cx.build.shapes[0];
    let body = shape.feature;
    let is_top = |f: &kangal_kernel::brep::Face| {
        let plane = f.plane();
        plane.is_some_and(|p| p.normal().z > 0.9 && (p.origin.z - 10.0).abs() < 1e-9)
    };
    let top = shape.solid.faces.iter().position(is_top).expect("a top");
    let diagonal = sketch(&mut s, XY, &[line(v(0.0, 0.0), v(10.0, 10.0))]);
    let side = sketch(&mut s, ZX, &rect(v(0.0, 0.0), v(15.0, 10.0)));
    s.click_empty();
    assert!(s.run("solid_combine"));
    s.click_sub(body, SubRef::Face(top), false);
    s.click(side, false);
    let direction = FieldValue::Slot {
        filled: None,
        active: true,
    };
    s.set_field("f_solid_combine_second_direction", direction);
    s.click_sketch_element(diagonal, ElementId(1), false);
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 8000.0 + 10.0 * 20.0 * 5.0);
    let made = last(&s);
    let FeatureKind::SolidCombine(x) = &s.cx.doc.feature(made).unwrap().kind else {
        panic!("no Solid Combine");
    };
    assert!(x.first_profile.is_some() && x.first_direction.is_none());
    assert!(x.second_profile.is_none() && x.second_direction.is_some());
    // Redefined without a change it is the same.
    s.activate(made);
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 9000.0);
}

/// A direction that lies in the plane of its own profile.
#[test]
fn a_direction_in_the_plane_of_the_profile_is_refused() {
    let mut s = block();
    let plan = sketch(&mut s, XY, &rect(v(0.0, 0.0), v(30.0, 20.0)));
    let side = sketch(&mut s, ZX, &rect(v(0.0, 0.0), v(15.0, 10.0)));
    let slanted = sketch(&mut s, XY, &[line(v(0.0, 0.0), v(10.0, 10.0))]);
    s.click_empty();
    assert!(s.run("solid_combine"));
    s.click(plan, false);
    s.click(side, false);
    let first = FieldValue::Slot {
        filled: None,
        active: true,
    };

    s.set_field("f_solid_combine_first_direction", first);
    s.click_sketch_element(slanted, ElementId(1), false);
    s.ok();
    assert_eq!(s.error, Some("err_direction_in_plane"));
}
