// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thread belongs to its hole (docs/design/thread-table.md): the thread of
//! the last hole goes with the diameter of the next one or goes off, one that
//! cannot be cut is refused, and a part that holds one opens with a warning.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind, Thread, ThreadStandard};
use crate::parts::*;
use crate::session::Session;

/// A plate of 100 x 60 x 12 mm.
fn plate(s: &mut Session) {
    sketch_on(s, "xy plane");
    rectangle(s, v2(0.0, 0.0), v2(100.0, 60.0));
    let sk = exit(s);
    pad(s, sk, 12.0);
}

fn thread_of(s: &Session, id: FeatureId) -> Thread {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Hole(h) => h.thread,
        k => panic!("not a hole: {k:?}"),
    }
}

/// A plate with one M10 hole; the hole.
fn with_m10(s: &mut Session) -> FeatureId {
    plate(s);
    hole(s, v3(20.0, 20.0, 12.0), |s| {
        flag(s, "f_hole_threaded", true);
        choose(s, "f_thread_standard", "ts_metric_coarse");
        choose(s, "f_thread_size", "M10");
        assert_eq!(row(s, "f_hole_diameter"), FieldValue::Length(8.5));
    })
}

/// Opens Hole on the plate at `x`.
fn start(s: &mut Session, x: f64) {
    s.click_empty();
    run(s, "hole");
    click_face(s, v3(x, 20.0, 12.0), false);
}

#[test]
fn a_hole_of_four_does_not_take_the_thread_of_the_last_one() {
    let mut s = Session::new();
    with_m10(&mut s);
    // The same hole again: the thread is kept, there is nothing to say.
    let second = hole(&mut s, v3(40.0, 20.0, 12.0), |s| {
        assert_eq!(row(s, "f_hole_threaded"), FieldValue::Bool(true));
        assert!(!has_row(s, "f_hole_state"));
    });
    assert_eq!(thread_of(&s, second).diameter, 10.0);
    // 4 mm: no metric tap drill, a plain hole, and the dialog says so.
    start(&mut s, 60.0);
    length(&mut s, "f_hole_diameter", 4.0);
    assert_eq!(row(&s, "f_hole_threaded"), FieldValue::Bool(false));
    let note = s.field_text("f_hole_state");
    assert!(
        note.contains("switched off") && note.contains("M10"),
        "{note}"
    );
    // Back at the diameter of the last one its thread is back.
    length(&mut s, "f_hole_diameter", 8.5);
    assert_eq!(row(&s, "f_thread_diameter"), FieldValue::Length(10.0));
    assert!(!has_row(&s, "f_hole_state"));
    length(&mut s, "f_hole_diameter", 4.0);
    ok(&mut s, "a plain hole of 4 mm");
    let plain = last(&s);
    assert!(!thread_of(&s, plain).threaded);
    // Threaded ticked on such a hole starts from the hole.
    start(&mut s, 80.0);
    flag(&mut s, "f_hole_threaded", true);
    assert!(!has_row(&s, "f_hole_state"));
    ok(&mut s, "a thread for 4 mm");
    let made = thread_of(&s, last(&s));
    assert!(made.threaded && made.diameter > 4.0 && made.diameter < 5.0);
}

#[test]
fn a_kept_thread_becomes_the_size_the_hole_is_drilled_for() {
    let mut s = Session::new();
    with_m10(&mut s);
    let small = hole(&mut s, v3(60.0, 20.0, 12.0), |s| {
        length(s, "f_hole_diameter", 5.0);
        length(s, "f_hole_depth", 6.0);
        let note = s.field_text("f_hole_state");
        assert!(note.contains("M10, now M6"), "{note}");
        // No deeper than the hole.
        assert_eq!(row(s, "f_thread_depth"), FieldValue::Length(6.0));
    });
    let t = thread_of(&s, small);
    assert_eq!((t.diameter, t.pitch), (6.0, 1.0));
    assert_eq!(t.standard, ThreadStandard::MetricCoarse);
}

#[test]
fn a_thread_chosen_for_a_hole_that_does_not_carry_it_is_refused() {
    let mut s = Session::new();
    let made = with_m10(&mut s);
    s.activate(made);
    for (diameter, why) in [
        (4.0, "err_thread_hole_too_narrow"),
        (10.0, "err_thread_hole_too_wide"),
    ] {
        s.set_field("f_hole_diameter", FieldValue::Length(diameter));
        let note = s.field_text("f_hole_state");
        assert!(note.contains("tap drill 8.5 mm"), "{note}");
        s.ok();
        assert_eq!(s.error, Some(why));
    }
    s.set_field("f_hole_diameter", FieldValue::Length(8.6));
    ok(&mut s, "a drill a little over");
    assert_eq!(thread_of(&s, made).standard, ThreadStandard::MetricCoarse);
}

#[test]
fn a_part_that_holds_such_a_hole_opens_with_a_warning() {
    let mut s = Session::new();
    let made = with_m10(&mut s);
    let mut file: serde_json::Value = serde_json::from_str(&s.document_text()).unwrap();
    for f in file["document"]["features"].as_array_mut().unwrap() {
        if let Some(hole) = f["kind"].get_mut("Hole") {
            hole["diameter"] = 4.0.into();
        }
    }
    let mut t = Session::new();
    assert!(t.opened(&file.to_string(), None));
    assert_eq!(t.cx.build.error(made), Some("warn_thread_not_cut"));
    assert!(!t.cx.build.failed(made) && !t.cx.build.any_failed());
    assert_eq!(t.warned_features(), [made]);
    let said = t.tree_warning(made).unwrap();
    assert!(said.contains("hole 4 mm, tap drill 8.5 mm"), "{said}");
    // The hole is there as the file has it, and its thread too.
    assert_eq!(thread_of(&t, made).diameter, 10.0);
    let body = id(&t, "PartBody");
    let gone = std::f64::consts::PI * 4.0 * 10.0;
    assert!((volume(&t, body) - (72_000.0 - gone)).abs() < 1e-3);
}

#[test]
fn a_diameter_set_as_a_parameter_warns_and_the_warning_goes_with_it() {
    let mut s = Session::new();
    let made = with_m10(&mut s);
    let diameter = crate::params::ParamRef::feature(made, "Diameter");
    s.set_parameter(&diameter, "4").unwrap();
    assert_eq!(s.cx.build.error(made), Some("warn_thread_not_cut"));
    s.set_parameter(&diameter, "8.5").unwrap();
    assert_eq!(s.cx.build.error(made), None);
}

/// The name of the size shown: of the thread, else of the screw.
fn size_shown(s: &Session) -> String {
    let key = match row(s, "f_hole_threaded") {
        FieldValue::Bool(true) => "f_thread_size",
        _ => "f_hole_screw",
    };
    match row(s, key) {
        FieldValue::Choice { options, selected } => options[selected].to_owned(),
        other => panic!("{key}: {other:?}"),
    }
}

/// Every order of the steps `left` after `done`.
fn orders<'a>(done: Vec<&'a str>, left: &[&'a str], out: &mut Vec<Vec<&'a str>>) {
    if left.is_empty() {
        out.push(done);
        return;
    }
    for (i, step) in left.iter().enumerate() {
        let mut rest = left.to_vec();
        rest.remove(i);
        orders([done.clone(), vec![*step]].concat(), &rest, out);
    }
}

#[test]
fn the_size_chosen_stays_the_size_in_every_order() {
    let mut s = Session::new();
    plate(&mut s);
    let mut all = Vec::new();
    orders(
        Vec::new(),
        &["size", "threaded", "type", "standard", "depth"],
        &mut all,
    );
    for order in all {
        s.cancel();
        s.cx.memory.hole = None;
        start(&mut s, 20.0);
        let threaded = |s: &Session| row(s, "f_hole_threaded") == FieldValue::Bool(true);
        for step in &order {
            match *step {
                "size" if threaded(&s) => {
                    if !has_row(&s, "f_thread_size") {
                        choose(&mut s, "f_thread_standard", "ts_metric_coarse");
                    }
                    choose(&mut s, "f_thread_size", "M6");
                }
                "size" => choose(&mut s, "f_hole_screw", "M6"),
                "threaded" => flag(&mut s, "f_hole_threaded", true),
                "type" => choose(&mut s, "f_hole_type", "ht_counterbored"),
                // There is one once the hole is threaded.
                "standard" if threaded(&s) => {
                    choose(&mut s, "f_thread_standard", "ts_metric_coarse")
                }
                "standard" => {}
                _ => length(&mut s, "f_hole_depth", 9.0),
            }
        }
        assert_eq!(size_shown(&s), "M6", "{order:?}");
        let shown = ["f_thread_diameter", "f_thread_pitch", "f_hole_diameter"].map(|k| row(&s, k));
        let want = [6.0, 1.0, 5.0].map(FieldValue::Length);
        assert_eq!(shown, want, "{order:?}");
        // The head for its screw, and back to the hole for the screw.
        let head = row(&s, "f_hole_head_diameter");
        assert_eq!(head, FieldValue::Length(11.0), "{order:?}");
        flag(&mut s, "f_hole_threaded", false);
        assert_eq!(size_shown(&s), "M6", "{order:?}");
        assert_eq!(row(&s, "f_hole_diameter"), FieldValue::Length(6.6));
        flag(&mut s, "f_hole_threaded", true);
        assert_eq!(size_shown(&s), "M6", "{order:?}");
        assert!(s.ok_ready() == Some(Ok(())), "{order:?}");
    }
}

#[test]
fn a_size_comes_back_after_a_standard_that_has_none_like_it() {
    let mut s = Session::new();
    plate(&mut s);
    start(&mut s, 20.0);
    choose(&mut s, "f_hole_screw", "M3");
    flag(&mut s, "f_hole_threaded", true);
    for standard in ["ts_metric_fine", "ts_unified_coarse"] {
        choose(&mut s, "f_thread_standard", standard);
        choose(&mut s, "f_thread_standard", "ts_metric_coarse");
        assert_eq!(size_shown(&s), "M3", "after {standard}");
    }
    // Loose stays loose through the thread.
    flag(&mut s, "f_hole_threaded", false);
    choose(&mut s, "f_hole_fit", "fit_loose");
    flag(&mut s, "f_hole_threaded", true);
    flag(&mut s, "f_hole_threaded", false);
    assert_eq!(row(&s, "f_hole_diameter"), FieldValue::Length(3.6));
    // A thread typed by its values is of no size, and says so after.
    flag(&mut s, "f_hole_threaded", true);
    length(&mut s, "f_thread_diameter", 3.1);
    assert!(!has_row(&s, "f_thread_size"));
}
