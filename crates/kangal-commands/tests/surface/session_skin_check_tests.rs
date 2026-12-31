// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks of finished skins, in their dialogs and kept
//! (docs/design/judge-skins.md).

use crate::command::FieldValue;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;

fn row(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog_row(key).map(|f| f.value)
}

fn number(s: &Session, key: &str) -> f64 {
    match row(s, key) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

/// Two walls 0.3 apart. Kept, the colours stay without the dialog, go with
/// Hide/Show and follow a change and its undo.
#[test]
fn a_distance_is_held_against_a_limit() {
    let mut s = Session::new();
    let line = |y: f64| run_of_lines(&[v(0.0, y), v(100.0, y)]);
    let first = wall(&mut s, "xy plane", &line(0.0), 20.0);
    let second = wall(&mut s, "xy plane", &line(0.3), 20.0);
    assert!(s.run("gsd_distance_analysis"));
    s.click(first, false);
    s.set_field("f_an_keep", FieldValue::Bool(true));
    refused(&mut s, "err_sk_against_empty");
    into_box(&mut s, "f_sk_against");
    s.click(second, false);
    assert!((number(&s, "f_sk_largest") - 0.3).abs() < 1e-9);
    assert!((number(&s, "f_sk_bound") - 0.3).abs() < 1e-9);
    assert_eq!(row(&s, "f_sk_beyond"), None);
    assert_eq!(row(&s, "f_sk_verdict"), Some(FieldValue::Info("sk_failed")));
    length(&mut s, "f_sk_allowed", 0.5);
    assert_eq!(row(&s, "f_sk_verdict"), Some(FieldValue::Info("sk_passed")));
    let kept = ok(&mut s);
    assert_eq!(s.cx.doc.feature(kept).unwrap().name, "Distance Analysis.1");
    round_trip(&mut s, kept);

    let green = |s: &Session| {
        let shown = s.overlay().shaded;
        !shown.is_empty()
            && shown
                .iter()
                .all(|t| t.1.iter().all(|c| *c == [40, 170, 60]))
    };
    assert!(green(&s), "drawn without a dialog");
    s.click(kept, false);
    assert!(s.run("hide_show"));
    assert!(s.overlay().is_empty());
    s.click(kept, false);
    assert!(s.run("hide_show"));
    assert!(green(&s));

    s.activate(kept);
    length(&mut s, "f_sk_allowed", 0.1);
    s.ok();
    assert!(!s.overlay().shaded.is_empty() && !green(&s));
    assert!(s.run("undo"));
    assert!(green(&s));
}

/// Half a tube of radius 25: lines of light every so many degrees, and cuts
/// that are circles.
#[test]
fn light_and_cuts_are_drawn_and_kept() {
    let mut s = Session::new();
    let arc = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(25.0, 0.0),
        end: v(-25.0, 0.0),
    };
    let tube = wall(&mut s, "xy plane", &[arc], 30.0);
    assert!(s.run("gsd_light_lines"));
    s.click(tube, false);
    into_box(&mut s, "f_sk_way");
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    assert_eq!(row(&s, "f_sk_light_lines"), Some(FieldValue::Count(11)));
    s.set_field("f_sk_step_angle", FieldValue::Angle(30f64.to_radians()));
    assert_eq!(row(&s, "f_sk_light_lines"), Some(FieldValue::Count(5)));
    // Every place of a line is where the normal says so.
    for (ends, _) in s.overlay().coloured {
        for p in ends {
            let angle = (p.x / 25.0).acos().to_degrees() / 30.0;
            assert!((angle - angle.round()).abs() < 1e-6, "{p}");
        }
    }
    s.set_field("f_sk_light", choice(2));
    assert!(row(&s, "f_sk_eye").is_some());
    s.cancel();

    assert!(s.run("gsd_section_combs"));
    s.click(tube, false);
    length(&mut s, "f_sk_spacing", 10.0);
    s.set_field("f_sk_count", whole_number(3));
    assert_eq!(row(&s, "f_sk_cuts"), Some(FieldValue::Count(3)));
    assert!((number(&s, "f_an_min_radius") - 25.0).abs() < 1e-6);
    s.set_field("f_an_keep", FieldValue::Bool(true));
    let kept = ok(&mut s);
    round_trip(&mut s, kept);
    assert!(!s.overlay().coloured.is_empty());
    // Not shown while the shape changes: only in its dialog.
    s.activate(kept);
    s.set_field("f_an_shown", FieldValue::Bool(false));
    s.ok();
    assert!(s.overlay().is_empty());
}

/// Two walls end to end with a gap of 0.02.
#[test]
fn a_list_tells_what_fails_and_where() {
    let mut s = Session::new();
    let line = |a: f64, b: f64| run_of_lines(&[v(a, 0.0), v(b, 0.0)]);
    let first = wall(&mut s, "xy plane", &line(0.0, 100.0), 20.0);
    let second = wall(&mut s, "xy plane", &line(100.02, 200.0), 20.0);
    assert!(s.run("gsd_skin_checklist"));
    assert_eq!(row(&s, "f_sk_verdict"), Some(FieldValue::Info("an_none")));
    s.click(first, false);
    s.click(second, false);
    assert_eq!(row(&s, "f_sk_gap_faults"), Some(FieldValue::Count(1)));
    assert!((number(&s, "f_sk_gap_worst") - 0.02).abs() < 1e-9);
    assert_eq!(row(&s, "f_sk_short_faults"), None);
    assert_eq!(row(&s, "f_sk_verdict"), Some(FieldValue::Info("sk_failed")));
    let label = &s.overlay().labels[0];
    assert!((label.0.x - 100.0).abs() < 0.03 && label.1.contains("0.02"));
    length(&mut s, "f_sk_gap_limit", 0.05);
    assert_eq!(row(&s, "f_sk_verdict"), Some(FieldValue::Info("sk_passed")));
    // Eight open edges where none is allowed: each one can be shown.
    s.set_field("f_sk_open", FieldValue::Bool(true));
    assert_eq!(row(&s, "f_sk_open_faults"), Some(FieldValue::Count(8)));
    s.set_field("f_sk_fault", whole_number(8));
    assert_eq!(s.overlay().points.len(), 8);
    assert_eq!(s.overlay().labels.len(), 1);
    s.set_field("f_an_keep", FieldValue::Bool(true));
    let kept = ok(&mut s);
    round_trip(&mut s, kept);
    s.activate(kept);
    assert_eq!(row(&s, "f_sk_open"), Some(FieldValue::Bool(true)));
    assert_eq!(row(&s, "f_sk_gap_limit"), Some(FieldValue::Length(0.05)));
}
