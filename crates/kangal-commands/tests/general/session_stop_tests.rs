// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cancel in the middle of a feature that takes long, and results that are
//! not computed twice (docs/design/long-operations.md).
//!
//! The part is the grip sleeve of a flask, whose pattern of helical slots takes
//! long enough to be cancelled.

#[path = "../support/grip.rs"]
mod grip;
#[path = "../support/parts.rs"]
mod parts;

use grip::*;
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::progress::{install, Progress};
use kangal_core::session::Session;
use parts::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Runs `f` as the front end's worker does and cancels it a moment after
/// `when` first holds of its progress. Returns how long it went on after
/// Cancel, and the progress.
fn cancelled_when(
    s: &mut Session,
    when: impl Fn(&Progress) -> bool + Send + 'static,
    f: impl FnOnce(&mut Session),
) -> (Duration, Arc<Progress>) {
    let progress = Arc::new(Progress::new());
    let seen = progress.clone();
    let (done, ended) = std::sync::mpsc::channel::<()>();
    let watch = std::thread::spawn(move || {
        while !when(&seen) {
            if ended.recv_timeout(Duration::from_millis(1)).is_ok() {
                return None;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
        seen.cancel();
        Some(Instant::now())
    });
    {
        let _installed = install(progress.clone());
        f(s);
    }
    let end = Instant::now();
    let _ = done.send(());
    let at = watch.join().unwrap().expect("it ended before Cancel");
    (end.saturating_duration_since(at), progress)
}

/// Debug builds on a busy computer: far less than the pattern takes, more
/// than the second aimed at.
const SOON: Duration = Duration::from_secs(6);

fn shown_volume(s: &Session) -> f64 {
    volume(s, id(s, "PartBody"))
}

/// The names in the tree of the features marked to update.
fn waiting(s: &Session) -> Vec<String> {
    s.not_updated_features()
        .into_iter()
        .map(|f| name(s, f))
        .collect()
}

fn at_work_on(feature: &'static str) -> impl Fn(&Progress) -> bool + Send {
    move |p| p.status().feature == feature
}

#[test]
fn cancel_of_an_update_stops_inside_a_pattern_and_the_part_stays_in_the_view() {
    let mut s = Session::new();
    let slot = slotted_sleeve(&mut s);
    let one = shown_volume(&s);
    let pattern = s.cx.doc.add("CircPattern", all_round(slot, 9));
    let (late, progress) = cancelled_when(&mut s, at_work_on("CircPattern.1"), |s| s.refresh());
    assert!(late < SOON, "{late:?} after Cancel");
    assert!(progress.interrupted());
    assert!(s.update_interrupted());
    assert_eq!(waiting(&s), ["CircPattern.1"], "only what was stopped");
    assert!(errors(&s).is_empty(), "{:?}", errors(&s));
    assert!(
        (shown_volume(&s) - one).abs() < 1e-9,
        "the sleeve as before"
    );
    // Update finishes it.
    run(&mut s, "update");
    assert!(!s.update_interrupted());
    assert!(waiting(&s).is_empty());
    let nine = shown_volume(&s);
    assert!(nine < one - 1.0);

    // A change at the start of the tree, cancelled at the same place: what
    // the pattern made before stays in the view, marked to update.
    let pad = id(&s, "Pad.1");
    if let Some(kangal_core::doc::FeatureKind::Pad(p)) =
        s.cx.doc.feature_mut(pad).map(|f| &mut f.kind)
    {
        p.first.length = 112.5;
    }
    let (late, _) = cancelled_when(&mut s, at_work_on("CircPattern.1"), |s| s.refresh());
    assert!(late < SOON, "{late:?} after Cancel");
    assert_eq!(waiting(&s), ["CircPattern.1"]);
    assert!((shown_volume(&s) - nine).abs() < 1e-9, "not an empty view");
    assert_eq!(s.cx.build.home(pattern), id(&s, "PartBody"));

    // Cancel before the first feature: every result there is stays too.
    let progress = Arc::new(Progress::new());
    progress.cancel();
    {
        let _installed = install(progress);
        if let Some(kangal_core::doc::FeatureKind::Pad(p)) =
            s.cx.doc.feature_mut(pad).map(|f| &mut f.kind)
        {
            p.first.length = 113.0;
        }
        s.refresh();
    }
    let left = waiting(&s);
    for name in ["Pad.1", "Slot.1", "CircPattern.1"] {
        assert!(left.iter().any(|l| l == name), "{name} in {left:?}");
    }
    assert!((shown_volume(&s) - nine).abs() < 1e-9);
    run(&mut s, "update");
    assert!(waiting(&s).is_empty());
    assert!(shown_volume(&s) > nine + 1.0, "1 mm longer");
}

fn instances(s: &Session) -> i64 {
    match row(s, "f_cp_instances") {
        FieldValue::Integer { value, .. } => value,
        other => panic!("{other:?}"),
    }
}

#[test]
fn cancel_of_an_ok_comes_back_to_the_dialog_with_the_document_as_before() {
    let mut s = Session::new();
    let slot = slotted_sleeve(&mut s);
    let one = shown_volume(&s);
    let before = s.cx.doc.state.features.clone();
    let steps = s.cx.doc.undo_depth();
    // Previews wait, as in the window: OK computes it all.
    s.previews_later = true;
    pattern_dialog(&mut s, slot, 11);
    s.previews_later = false;
    let (late, progress) = cancelled_when(
        &mut s,
        |p| p.status().line == "progress_computing",
        |s| s.ok(),
    );
    assert!(late < SOON, "{late:?} after Cancel");
    // What was worked on had a name: the command's, no document was read.
    let status = progress.status();
    assert!(!status.feature.is_empty(), "{status:?}");
    assert_eq!(s.active_id(), Some("circ_pattern"));
    assert_eq!(instances(&s), 11, "the dialog keeps its values");
    assert_eq!(s.error, Some("err_stopped"));
    assert!(s.cx.doc.state.features == before, "no feature was added");
    assert_eq!(s.cx.doc.undo_depth(), steps);
    assert!(waiting(&s).is_empty() && !s.update_interrupted());
    assert!((shown_volume(&s) - one).abs() < 1e-9);
    // A smaller number goes through.
    integer(&mut s, "f_cp_instances", 3);
    ok(&mut s, "three slots");
    assert_eq!(waiting(&s), Vec::<String>::new());
    assert!(errors(&s).is_empty());
    let three = shown_volume(&s);
    assert!(three < one - 0.1);

    // Cancel in the update after the dialog's own check (the sleeve is
    // redefined, the pattern after it takes long): the same.
    let pad = id(&s, "Pad.1");
    let before = s.cx.doc.state.features.clone();
    s.activate(pad);
    length(&mut s, "f_length", 111.5);
    let (late, _) = cancelled_when(&mut s, at_work_on("CircPattern.1"), |s| s.ok());
    assert!(late < SOON, "{late:?} after Cancel");
    assert_eq!(s.active_id(), Some("pad"));
    assert_eq!(row(&s, "f_length"), FieldValue::Length(111.5));
    assert!(s.cx.doc.state.features == before);
    assert!(waiting(&s).is_empty() && !s.update_interrupted());
    assert!((shown_volume(&s) - three).abs() < 1e-9);
    ok(&mut s, "the shorter sleeve");
    assert!(waiting(&s).is_empty());
    assert!(shown_volume(&s) < three - 1.0);
}

/// The booleans of the preview are those of OK's check and of the update.
#[test]
fn the_update_after_an_ok_takes_the_result_the_dialog_computed() {
    let mut s = Session::new();
    let slot = slotted_sleeve(&mut s);
    let t = Instant::now();
    pattern_dialog(&mut s, slot, 7);
    let dialog = t.elapsed();
    let t = Instant::now();
    ok(&mut s, "seven slots");
    let update = t.elapsed();
    let made: FeatureId = last(&s);
    assert_eq!(name(&s, made), "CircPattern.1");
    assert!(errors(&s).is_empty());
    eprintln!("dialog {dialog:?}, OK and update {update:?}");
    assert!(update * 3 < dialog, "{update:?} after {dialog:?}");
}
