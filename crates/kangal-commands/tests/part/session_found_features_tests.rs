// SPDX-License-Identifier: AGPL-3.0-or-later
//! Find Features, driven through the session like a user.

use crate::command::FieldValue;
use crate::common::products::{circle, pad, rectangle, top_face};
use crate::doc::FeatureKind;
use crate::naming::SubRef;
use crate::session::Session;
use glam::DVec2;
use std::f64::consts::PI;

const BLOCK: f64 = 60.0 * 40.0 * 10.0;

/// A block of 60 by 40 by 10 with two holes Ø8 through it, drawn as pockets.
fn drilled() -> Session {
    let mut s = Session::new();
    pad(
        &mut s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(60.0, 40.0)),
        10.0,
    );
    for x in [15.0, 45.0] {
        s.click_empty();
        assert!(s.run("sketch"));
        let (body, face) = top_face(&s);
        s.click_sub(body, SubRef::Face(face), false);
        circle(DVec2::new(x, 20.0), 4.0)(&mut s);
        assert!(s.run("exit_sketch"));
        assert!(s.run("pocket"));
        s.set_field("f_length", FieldValue::Length(12.0));
        s.ok();
        assert_eq!(s.error, None);
    }
    s
}

/// The volume of the body in work.
fn volume(s: &Session) -> f64 {
    let body = s.cx.build.input(&s.cx.doc, None).expect("a body");
    let solid = kangal_kernel::measure::solid_properties(&body.solid);
    solid.expect("a closed solid").volume
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-5, "{a} for {b}");
}

fn bodies(s: &Session) -> usize {
    s.cx.doc.bodies().len()
}

#[test]
fn a_read_block_gets_its_holes_back() {
    let mut s = drilled();
    assert!(s.run("found_features"));
    s.press("f_found_find");
    assert_eq!(s.list_rows("f_found_list").len(), 1);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(bodies(&s), 2);
    near(volume(&s), BLOCK - 2.0 * PI * 160.0);
    let hole = s.cx.doc.state.features.iter().find_map(|f| match &f.kind {
        FeatureKind::Hole(hole) => Some(hole),
        _ => None,
    });
    let hole = hole.expect("one hole at two places");
    assert!(hole.all_points && (hole.diameter - 8.0).abs() < 1e-9);
    assert!(s.run("undo"));
    assert_eq!(bodies(&s), 1);
    near(volume(&s), BLOCK - 2.0 * PI * 160.0);
}

#[test]
fn ok_shows_the_list_first_and_nothing_marked_is_refused() {
    let mut s = drilled();
    assert!(s.run("found_features"));
    s.ok();
    assert_eq!(s.error, Some("err_found_look"));
    s.press("f_found_all");
    s.ok();
    assert_eq!(s.error, Some("err_found_none"));
    assert_eq!(bodies(&s), 1);
    s.press("f_found_all");
    s.ok();
    assert_eq!((s.error, bodies(&s)), (None, 2));
}

#[test]
fn a_kind_taken_out_stays_faces() {
    let mut s = drilled();
    assert!(s.run("found_features"));
    s.press("f_found_find");
    s.set_field("f_found_holes", FieldValue::Bool(false));
    assert!(s.list_rows("f_found_list").is_empty());
    s.ok();
    assert_eq!(s.error, Some("err_found_none"));
}
