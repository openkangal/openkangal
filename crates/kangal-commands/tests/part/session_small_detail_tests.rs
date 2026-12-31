// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small Detail, driven through the session like a user.

use crate::command::FieldValue;
use crate::common::products::{circle, pad, rectangle, top_face};
use crate::doc::FeatureKind;
use crate::naming::SubRef;
use crate::session::Session;
use glam::DVec2;
use std::f64::consts::PI;

const BLOCK: f64 = 40.0 * 20.0 * 10.0;

/// A block of 40 by 20 by 10 with through holes of 2 and 8 mm.
fn drilled() -> Session {
    let mut s = Session::new();
    pad(
        &mut s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(40.0, 20.0)),
        10.0,
    );
    for (x, r) in [(8.0, 1.0), (28.0, 4.0)] {
        s.click_empty();
        assert!(s.run("sketch"));
        let (body, face) = top_face(&s);
        s.click_sub(body, SubRef::Face(face), false);
        circle(DVec2::new(x, 10.0), r)(&mut s);
        assert!(s.run("exit_sketch"));
        assert!(s.run("pocket"));
        s.set_field("f_length", FieldValue::Length(12.0));
        s.ok();
        assert_eq!(s.error, None);
    }
    near(&s, BLOCK - PI * 170.0);
    s
}

fn near(s: &Session, expected: f64) {
    let solid = &s.cx.build.shapes[0].solid;
    let volume = kangal_kernel::measure::solid_properties(solid);
    let volume = volume.expect("a closed solid").volume;
    assert!((volume - expected).abs() < 1e-6, "{volume} for {expected}");
}

fn choose_row(s: &mut Session, row: usize) {
    let rows = s.list_rows("f_detail_list").len();
    let selected = Some(row);
    s.set_field("f_detail_list", FieldValue::List { rows, selected });
}

fn removed(s: &Session) -> usize {
    let features = s.cx.doc.state.features.iter();
    features
        .filter(|f| matches!(f.kind, FeatureKind::RemoveFace(_)))
        .count()
}

/// A sixteenth of 40 mm is 2.5 mm: the hole of 2 mm is listed alone.
#[test]
fn the_small_hole_goes_and_the_large_one_stays() {
    let mut s = drilled();
    assert!(s.run("small_detail"));
    assert_eq!(s.list_rows("f_detail_list").len(), 1);
    choose_row(&mut s, 0);
    s.press("f_detail_try");
    assert!(s.preview_replaces().is_some());
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(removed(&s), 1);
    near(&s, BLOCK - PI * 160.0);
    assert!(s.run("undo"));
    assert_eq!(removed(&s), 0);
    near(&s, BLOCK - PI * 170.0);
}

#[test]
fn what_is_kept_stays_and_nothing_chosen_is_refused() {
    let mut s = drilled();
    assert!(s.run("small_detail"));
    s.set_field("f_detail_below", FieldValue::Length(9.0));
    assert_eq!(s.list_rows("f_detail_list").len(), 2);
    // Nothing but slivers goes unasked.
    s.ok();
    assert_eq!(s.error, Some("err_detail_none"));
    // By size: the hole of 2 mm is first.
    s.press("f_detail_all");
    choose_row(&mut s, 0);
    s.ok();
    assert_eq!(s.error, None);
    near(&s, BLOCK - PI * 10.0);
}

#[test]
fn a_kind_that_is_not_shown_stays() {
    let mut s = drilled();
    assert!(s.run("small_detail"));
    s.press("f_detail_all");
    s.set_field("f_detail_holes", FieldValue::Bool(false));
    assert!(s.list_rows("f_detail_list").is_empty());
    s.ok();
    assert_eq!(s.error, Some("err_detail_none"));
}
