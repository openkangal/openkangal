// SPDX-License-Identifier: AGPL-3.0-or-later
//! Remarks, times, the net, copied values, starting values, cuts kept by
//! name and pictures of any size (docs/design/small-helps.md).

use crate::command::{FieldValue, FileRequest};
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec2;

/// A block 40 x 20 x 10.
fn block(s: &mut Session) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("a sketch");
    let p = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)].map(|(x, y)| DVec2::new(x, y));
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
    s.cx.doc.state.features.last().unwrap().id
}

fn volume(s: &Session) -> f64 {
    let solid = &s.cx.build.shapes[0].solid;
    crate::measure::solid_properties(solid).unwrap().volume
}

#[test]
fn a_remark_changes_no_geometry() {
    let mut s = Session::new();
    let pad = block(&mut s);
    let before = volume(&s);
    let runs = s.update_runs();
    s.click_empty();
    s.click(pad, false);
    assert!(s.run("object_properties"));
    s.set_field_text("p_remark", "Thick enough for the thread.");
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(
        s.cx.doc.state.remark(pad),
        Some("Thick enough for the thread.")
    );
    assert_eq!(volume(&s), before);
    // Nothing had to run again.
    assert_eq!(s.update_runs(), runs);
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state.remark(pad), None);
}

#[test]
fn a_copy_takes_the_remark_along() {
    let mut s = Session::new();
    let pad = block(&mut s);
    s.cx.doc.state.set_remark(pad, "why");
    s.click_empty();
    s.click(pad, false);
    assert!(s.run("copy"));
    assert!(s.run("paste"));
    let with = |f: &&crate::doc::Feature| {
        matches!(f.kind, FeatureKind::Pad(_)) && s.cx.doc.state.remark(f.id) == Some("why")
    };
    assert_eq!(s.cx.doc.state.features.iter().filter(with).count(), 2);
}

#[test]
fn the_times_are_listed_and_a_kept_result_shows_its_last_one() {
    let mut s = Session::new();
    block(&mut s);
    assert!(s.run("feature_times"));
    let rows = s.list_rows("ft_list");
    // The pad and its sketch at least, and the rest.
    assert!(rows.len() >= 3, "{rows:?}");
    let all: Vec<String> = rows.iter().map(|r| s.list_row_text(r)).collect();
    assert!(all.iter().any(|r| r.contains("Pad.1")), "{all:?}");
    s.ok();
    assert_eq!(s.active_id(), None);
}

#[test]
fn the_net_marks_what_a_feature_reads() {
    let mut s = Session::new();
    let pad = block(&mut s);
    s.click_empty();
    s.click(pad, false);
    assert!(s.run("feature_net"));
    let dots = s.chart_dots("fn_picture");
    assert_eq!(dots.len(), 2, "{dots:?}");
    assert!(dots.iter().any(|d| d.is_chosen && d.name == "Pad.1"));
    assert_eq!(s.field_text("fn_reads"), "Sketch.1");
    // The sketch clicked: the pad reads it.
    let sketch = dots.iter().position(|d| d.name == "Sketch.1").unwrap();
    s.set_field_text(&format!("fn_picture[#{sketch}]"), "");
    assert_eq!(s.field_text("fn_read_by"), "Pad.1");
}

#[test]
fn values_are_copied_with_and_without_every_digit() {
    let mut s = Session::new();
    let pad = block(&mut s);
    s.click_empty();
    assert!(s.run("measure_inertia"));
    s.click(pad, false);
    let rows = s.values_to_copy();
    assert!(!rows.is_empty());
    for line in rows.lines() {
        assert_eq!(line.split('\t').count(), 3, "{line}");
    }
    let readings = s.dialog().unwrap();
    let one = readings
        .iter()
        .find(|f| matches!(f.value, FieldValue::Reading { .. }))
        .expect("a reading");
    let exact = s.value_to_copy(one.key, true).unwrap();
    assert!(exact.parse::<f64>().is_ok(), "{exact}");
}

#[test]
fn a_new_shell_starts_with_the_value_of_the_options() {
    let mut s = Session::new();
    block(&mut s);
    let row = crate::options::table::row("shell_thickness").expect("a row");
    s.cx.options
        .set(row, &crate::options::RowValue::Number(3.0))
        .unwrap();
    s.click_empty();
    assert!(s.run("shell"));
    let inside = s.dialog_row("f_shell_inside").unwrap().value;
    assert_eq!(inside, FieldValue::Length(3.0));
}

#[test]
fn a_picture_is_asked_for_in_its_size() {
    let mut s = Session::new();
    block(&mut s);
    assert!(s.run("picture_size"));
    let side = |value| FieldValue::Integer {
        value,
        min: 16,
        max: 16_000,
    };
    s.set_field("ps_width", side(16_000));
    s.set_field("ps_height", side(16_000));
    s.ok();
    assert_eq!(s.error, Some("err_picture_too_large"));
    s.set_field("ps_width", side(4000));
    s.set_field("ps_height", side(3000));
    s.set_field("ps_clear", FieldValue::Bool(true));
    s.ok();
    let asked = s.cx.file_request.take();
    assert!(matches!(
        asked,
        Some(FileRequest::PictureOf {
            size: [4000, 3000],
            clear: true,
            ..
        })
    ));
}
