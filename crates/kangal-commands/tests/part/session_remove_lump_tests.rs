// SPDX-License-Identifier: AGPL-3.0-or-later
//! Remove Lump, driven through the session like a user (the dialog's rows and
//! an empty OK); the realistic parts are in tests/defeatured_parts.rs.

use crate::command::FieldValue;
use crate::session::Session;
use crate::sketch::SketchEntity;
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
    assert!(s.run("remove_lump"));
    let rows: Vec<&str> = s
        .dialog()
        .expect("the dialog is open")
        .iter()
        .map(|f| f.key)
        .collect();
    assert!(
        rows.contains(&"f_remove_lump_faces"),
        "no row f_remove_lump_faces"
    );
    assert!(
        rows.contains(&"f_remove_lump_keep"),
        "no row f_remove_lump_keep"
    );
    // OK says what is missing (or, until the geometry is written, that it
    // is not built) and keeps the dialog open.
    s.ok();
    assert_eq!(s.error, Some("err_remove_lump_no_faces"));
    assert!(s.dialog().is_some());
}
