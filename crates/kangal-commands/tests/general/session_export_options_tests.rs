// SPDX-License-Identifier: AGPL-3.0-or-later
//! The refinements of Export (docs/design/general-options.md, "Export"):
//! several bodies, named qualities, the unit, scale and place of a mesh
//! file, hidden bodies, and the settings kept for the next file.

use crate::command::{split_more, FieldValue, FileRequest, Pick};
use crate::common::plates::{field, id_of, pad_of, v};
use crate::export::Format;
use crate::session::Session;
use glam::DVec3;

fn choose(s: &mut Session, key: &str, selected: usize) {
    let options = &[];
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn chosen(s: &Session, key: &str) -> usize {
    match field(s, key) {
        FieldValue::Choice { selected, .. } => selected,
        other => panic!("{key}: {other:?}"),
    }
}

fn count(s: &Session) -> usize {
    match field(s, "f_triangles") {
        FieldValue::Count(n) => n,
        other => panic!("{other:?}"),
    }
}

fn bytes(s: &mut Session) -> Vec<u8> {
    s.ok();
    assert_eq!(s.error, None);
    match s.cx.file_request.take() {
        Some(FileRequest::Export { bytes, .. }) => bytes,
        other => panic!("no export request: {other:?}"),
    }
}

/// The box of a binary STL's corners.
fn stl_box(b: &[u8]) -> (DVec3, DVec3) {
    let n = u32::from_le_bytes(b[80..84].try_into().unwrap()) as usize;
    let at = |o: usize| f64::from(f32::from_le_bytes(b[o..o + 4].try_into().unwrap()));
    let (mut lo, mut hi) = (DVec3::MAX, DVec3::MIN);
    for t in 0..n {
        for k in 0..3 {
            let o = 84 + 50 * t + 12 + 12 * k;
            let p = DVec3::new(at(o), at(o + 4), at(o + 8));
            (lo, hi) = (lo.min(p), hi.max(p));
        }
    }
    (lo, hi)
}

/// A plate with a bore and a second body beside it.
fn two_bodies() -> Session {
    let mut s = Session::new();
    pad_of(&mut s, 40.0, 20.0, 10.0, Some((v(20.0, 10.0), 4.0)));
    s.click_empty();
    assert!(s.run("insert_body"));
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(100.0, 0.0), 0.0);
    s.point(v(120.0, 30.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(25.0));
    s.ok();
    assert_eq!(s.error, None);
    s
}

#[test]
fn a_printed_pair_of_bodies_in_inches_on_the_plate() {
    let mut s = two_bodies();
    let (first, second) = (id_of(&s, "PartBody"), id_of(&s, "Body.2"));
    s.click_empty();
    assert!(s.run("export"));
    let all = count(&s);
    // The refinements stand under More.
    let rows = s.dialog().unwrap();
    assert!(split_more(&rows).1.iter().any(|f| f.key == "f_export_unit"));
    // Bodies are added one by one; a second pick takes one out.
    s.click(first, false);
    let plate = count(&s);
    assert!(plate < all);
    assert!(!s.field_enabled("f_export_hidden"));
    s.click(second, false);
    assert_eq!(count(&s), all);
    let slot = |filled| FieldValue::Slot {
        filled,
        active: true,
    };
    assert_eq!(field(&s, "f_export_body"), slot(Some(Pick::Several(2))));
    s.click(first, false);
    assert_eq!(
        field(&s, "f_export_body"),
        slot(Some(Pick::Feature(second)))
    );
    s.click(first, false);

    // A quality sets both tolerances; a typed one makes them the user's own.
    assert_eq!(chosen(&s, "f_export_quality"), 1);
    choose(&mut s, "f_export_quality", 2);
    assert!(count(&s) > all);
    assert_eq!(field(&s, "f_linear_tolerance"), FieldValue::Length(0.002));
    s.set_field("f_linear_tolerance", FieldValue::Length(0.05));
    assert_eq!(chosen(&s, "f_export_quality"), 4);

    choose(&mut s, "f_export_unit", 2);
    s.set_field("f_export_scale", FieldValue::Number(2.0));
    s.set_field("f_export_grounded", FieldValue::Bool(true));
    let (lo, hi) = stl_box(&bytes(&mut s));
    // 120 x 30 x 25 mm, twice as large, in inches, its middle at x = y = 0.
    let size = DVec3::new(120.0, 30.0, 25.0) * 2.0 / 25.4;
    assert!((hi - lo).distance(size) < 1e-4, "{}", hi - lo);
    assert!(lo.distance(DVec3::new(-size.x / 2.0, -size.y / 2.0, 0.0)) < 1e-4);

    // The next export starts with these; a 3MF stays in millimetres.
    s.click_empty();
    assert!(s.run("export"));
    assert_eq!(chosen(&s, "f_export_unit"), 2);
    assert_eq!(field(&s, "f_export_scale"), FieldValue::Number(2.0));
    let mf = Format::ALL.iter().position(|f| *f == Format::ThreeMf);
    choose(&mut s, "f_format", mf.unwrap());
    assert!(!s.field_enabled("f_export_unit"));
    s.cancel();
}

/// A body selected before the command gives way to the first one picked in
/// the dialog; the next picks add to it.
#[test]
fn the_first_pick_replaces_the_body_selected_before() {
    let mut s = two_bodies();
    let (first, second) = (id_of(&s, "PartBody"), id_of(&s, "Body.2"));
    let filled = |s: &Session| match field(s, "f_export_body") {
        FieldValue::Slot { filled, .. } => filled,
        other => panic!("{other:?}"),
    };
    s.click(first, false);
    assert!(s.run("export"));
    assert_eq!(filled(&s), Some(Pick::Feature(first)));
    s.click(second, false);
    assert_eq!(filled(&s), Some(Pick::Feature(second)));
    s.click(first, false);
    assert_eq!(filled(&s), Some(Pick::Several(2)));
}

#[test]
fn hidden_bodies_are_written_only_when_asked() {
    let mut s = two_bodies();
    let second = id_of(&s, "Body.2");
    s.click(second, false);
    assert!(s.run("hide_show"));
    s.click_empty();
    assert!(s.run("export"));
    let shown = count(&s);
    s.set_field("f_export_hidden", FieldValue::Bool(true));
    assert!(count(&s) > shown);
    // Cancel keeps nothing for the next run.
    s.cancel();
    assert!(s.run("export"));
    assert_eq!(field(&s, "f_export_hidden"), FieldValue::Bool(false));
}
