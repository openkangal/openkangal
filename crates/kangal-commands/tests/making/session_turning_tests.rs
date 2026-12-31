// SPDX-License-Identifier: AGPL-3.0-or-later
//! Programs for a lathe, driven through the session like a user (docs/design/
//! turning-paths.md): what is written is read back.

use crate::command::{FieldValue, FileRequest};
use crate::parts::{self, axis, click_face, exit, polygon, sketch_on, v2};
use crate::session::Session;
use glam::DVec3;
use kangal_paths::lathe::words::read;
use kangal_paths::lathe::Step;

/// About x: 30 across to x 40, then 45 to 80 and 56 to 120. The front is at x 0.
fn shaft() -> Session {
    let mut s = Session::new();
    let sketch = sketch_on(&mut s, "xy plane");
    polygon(
        &mut s,
        &[
            v2(0.0, 0.0),
            v2(0.0, 15.0),
            v2(40.0, 15.0),
            v2(40.0, 22.5),
            v2(80.0, 22.5),
            v2(80.0, 28.0),
            v2(120.0, 28.0),
            v2(120.0, 0.0),
        ],
    );
    axis(&mut s, v2(-10.0, 0.0), v2(130.0, 0.0));
    exit(&mut s);
    parts::shaft(&mut s, sketch);
    s.click_empty();
    s
}

fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

fn written(s: &mut Session) -> Vec<Step> {
    s.press("f_frm_compute");
    let said = s.field_text("f_tpa_said");
    s.press("f_tpa_write");
    assert_eq!(s.error, None, "{said}");
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no file: {said}");
    };
    let text = String::from_utf8(bytes).unwrap();
    read(&text).expect("it reads back").steps
}

fn open(s: &mut Session, kind: usize) {
    assert!(s.run("make_turning_program"));
    click_face(s, DVec3::new(0.0, 5.0, 3.0), false);
    assert_eq!(s.error, None);
    s.set_field("f_trn_kind", choice(kind));
    s.set_field("f_trn_bar", FieldValue::Length(60.0));
    s.set_field("f_trn_most", FieldValue::Number(2500.0));
}

/// The radius of the shaft behind its front.
fn part(z: f64) -> f64 {
    match -z {
        d if d < 0.0 => 0.0,
        d if d <= 40.0 => 15.0,
        d if d <= 80.0 => 22.5,
        _ => 28.0,
    }
}

#[test]
fn a_stepped_shaft_is_turned_from_its_bar() {
    let mut s = shaft();
    for kind in 0..3 {
        open(&mut s, kind);
        let steps = written(&mut s);
        for p in steps.iter().map(Step::end) {
            // Under the middle of the nose, 0.4 from the point that is told.
            let r = part(p.x + 0.4);
            assert!(r == 0.0 || p.y > r - 0.05, "{kind}: {p}");
        }
        let least = steps.iter().map(|p| p.end().y).fold(99.0, f64::min);
        let want = [-0.4, 15.0, 14.6][kind];
        assert!((least - want).abs() < 0.45, "{kind}: {least}");
    }
}

#[test]
fn no_turns_are_guessed_and_a_thread_needs_room() {
    let mut s = shaft();
    open(&mut s, 1);
    s.set_field("f_trn_most", FieldValue::Number(0.0));
    s.press("f_frm_compute");
    assert!(s.field_text("f_tpa_said").contains("most turns"));
    open(&mut s, 4);
    s.set_field("f_trn_to", FieldValue::Length(36.0));
    s.press("f_frm_compute");
    let said = s.field_text("f_tpa_said");
    assert!(said.contains("no room"), "{said}");
    s.set_field("f_trn_to", FieldValue::Length(20.0));
    let steps = written(&mut s);
    let cuts = steps.iter().filter(|p| matches!(p, Step::Thread { .. }));
    assert_eq!(cuts.count(), 9);
    open(&mut s, 3);
    s.press("f_frm_compute");
    assert!(s.field_text("f_tpa_said").contains("no groove left"));
    open(&mut s, 5);
    let steps = written(&mut s);
    assert!(steps.iter().all(|p| (p.end().x + 123.0).abs() < 1e-3));
}

#[test]
fn a_kept_path_has_its_most_turns_or_is_not_opened() {
    let mut s = shaft();
    open(&mut s, 1);
    s.press("f_frm_compute");
    s.ok();
    let kept = s.cx.doc.state.shop.paths.clone();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].most_turns, Some(2500.0));
    // It brings its own most turns: a new window has none.
    assert!(s.run("make_path_list"));
    s.press("f_pal_open");
    assert_eq!(s.active_id(), Some("make_turning_program"));
    s.press("f_frm_compute");
    s.ok();
    assert_eq!(s.cx.doc.state.shop.paths, kept);
    s.cx.doc.state.shop.paths[0].most_turns = None;
    assert!(s.run("make_path_list"));
    s.press("f_pal_open");
    assert_eq!(s.error, Some("err_pal_lacks"));
    assert_eq!(s.active_id(), Some("make_path_list"));
}
