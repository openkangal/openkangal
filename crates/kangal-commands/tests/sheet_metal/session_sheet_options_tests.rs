// SPDX-License-Identifier: AGPL-3.0-or-later
//! The refinements of the sheet metal tools (docs/design/general-options.md):
//! walls and flanges on a part of their edge with bend reliefs, a K factor
//! of a bend's own, and bend lines at the start or end of their bend.

use super::sheet_corner_tests::{bounds, click_edge};
use crate::command::{split_more, FieldValue};
use crate::doc::{FeatureId, FeatureKind, SmKFactor};
use crate::session::Session;
use crate::sheet_metal::SmBendLine;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::sheet::KFactor;
use std::f64::consts::FRAC_PI_2;

const T: f64 = 2.0;
const R: f64 = 3.0;
const S: f64 = R + T;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} vs {b}");
}

/// Chooses option `selected` of the list `key` of the open dialog.
fn choose(s: &mut Session, key: &'static str, selected: usize) {
    let rows = s.dialog().expect("the dialog is open");
    let Some(FieldValue::Choice { options, .. }) =
        rows.iter().find(|f| f.key == key).map(|f| f.value)
    else {
        panic!("no list {key}");
    };
    s.set_field(key, FieldValue::Choice { options, selected });
}

/// A plate `w` by `h` with the bend relief `relief` of the part.
pub(super) fn plate(s: &mut Session, w: f64, h: f64, relief: usize) {
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_thickness", FieldValue::Length(T));
    s.set_field("f_sm_bend_radius", FieldValue::Length(R));
    choose(s, "f_sm_extremity", relief);
    s.ok();
    assert_eq!(s.error, None);
    let p = [
        DVec2::ZERO,
        DVec2::new(w, 0.0),
        DVec2::new(w, h),
        DVec2::new(0.0, h),
    ];
    let lines = (0..4).map(|i| SketchEntity::Line {
        a: p[i],
        b: p[(i + 1) % 4],
    });
    let sketch = sketch(s, lines.collect());
    s.click_empty();
    assert!(s.run("sm_wall"));
    s.click(sketch, false);
    s.ok();
    assert_eq!(s.error, None);
}

pub(super) fn sketch(s: &mut Session, curves: Vec<SketchEntity>) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c);
    }
    assert!(s.run("exit_sketch"));
    id
}

pub(super) fn volume(s: &Session) -> f64 {
    kangal_kernel::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .unwrap()
        .volume
}

/// A base with a tab on one edge, set back from both ends with the part's
/// round relief, and a flange on the next edge with its own square one; the
/// flange is then moved along its edge and the file opened again.
#[test]
fn a_bracket_with_tabs_on_parts_of_its_edges() {
    let mut s = Session::new();
    plate(&mut s, 120.0, 80.0, 2);
    s.click_empty();
    assert!(s.run("sm_wall_on_edge"));
    click_edge(
        &mut s,
        DVec3::new(120.0, 0.0, T),
        DVec3::new(120.0, 80.0, T),
    );
    // The refinements stand after the More heading; the edge's rows take
    // nothing until the box is on.
    let rows = s.dialog().unwrap();
    let (basic, more) = split_more(&rows);
    assert!(basic.iter().all(|f| f.key != "f_sm_limits"));
    assert!(more.iter().any(|f| f.key == "f_sm_limits"));
    assert!(!s.field_enabled("f_sm_limit_start"));
    s.set_field("f_sm_limits", FieldValue::Bool(true));
    s.set_field("f_sm_limit_start", FieldValue::Length(15.0));
    s.set_field("f_sm_limit_end", FieldValue::Length(25.0));
    s.ok();
    assert_eq!(s.error, None);
    let tab = s.cx.committed.expect("made");
    assert_eq!(s.cx.build.errors, vec![]);
    let (_, hi) = bounds(&s);
    // The base keeps its edge beside the tab; the tab stands inside it.
    close(hi.x, 120.0);
    close(hi.z, 20.0);
    let body = s.cx.build.shapes[0].feature;
    let ba = FRAC_PI_2 * (R + KFactor::din(R, T) * T);
    let flat = s.flat_pattern(body).expect("a flat pattern");
    close(flat.extent().x, 120.0 - S + ba + 20.0 - S);
    close(flat.extent().y, 80.0);

    s.click_empty();
    assert!(s.run("sm_flange"));
    click_edge(&mut s, DVec3::new(0.0, 0.0, T), DVec3::new(120.0, 0.0, T));
    s.set_field("f_sm_limits", FieldValue::Bool(true));
    s.set_field("f_sm_limit_start", FieldValue::Length(30.0));
    s.set_field("f_sm_limit_end", FieldValue::Length(40.0));
    choose(&mut s, "f_sm_limit_relief", 2);
    s.set_field("f_sm_own_k", FieldValue::Bool(true));
    s.set_field("f_sm_k_own", FieldValue::Number(0.5));
    s.ok();
    assert_eq!(s.error, None);
    let flange = s.cx.committed.expect("made");
    assert_eq!(s.cx.build.errors, vec![]);
    let flat = s.flat_pattern(body).expect("a flat pattern");
    let own = FRAC_PI_2 * (R + 0.5 * T);
    close(flat.extent().y, 80.0 + own + 10.0);
    let before = volume(&s);

    // Moved along its edge it keeps its size.
    s.activate(flange);
    s.set_field("f_sm_limit_start", FieldValue::Length(20.0));
    s.set_field("f_sm_limit_end", FieldValue::Length(50.0));
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), before);

    // Limits longer than the edge are refused in words; Cancel keeps it.
    s.activate(tab);
    s.set_field("f_sm_limit_start", FieldValue::Length(70.0));
    s.ok();
    assert!(s.error.is_some());
    s.cancel();
    close(volume(&s), before);

    let text = s.cx.doc.to_json_at(None);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    close(volume(&t), before);
    let kinds: Vec<_> = (t.cx.doc.state.features.iter())
        .filter_map(|f| match &f.kind {
            FeatureKind::SmFlange(x) => Some((x.limits.unwrap(), x.k_factor)),
            _ => None,
        })
        .collect();
    assert_eq!(kinds.len(), 1);
    close(kinds[0].0.start, 20.0);
    assert_eq!(kinds[0].1, Some(SmKFactor::Value(0.5)));
}

/// A leg drawn 30 mm long in the blank: with the line at the start of its
/// bend the base stays exactly 70 mm to the bend.
#[test]
fn a_bend_line_at_the_start_of_its_bend_keeps_the_drawn_length() {
    let mut s = Session::new();
    plate(&mut s, 100.0, 40.0, 0);
    let line = sketch(
        &mut s,
        vec![SketchEntity::Line {
            a: DVec2::new(70.0, 0.0),
            b: DVec2::new(70.0, 40.0),
        }],
    );
    let ba = FRAC_PI_2 * (R + KFactor::din(R, T) * T);
    s.click_empty();
    assert!(s.run("sm_bend_from_flat"));
    s.click(line, false);
    choose(&mut s, "f_sm_bend_line", 1);
    s.ok();
    assert_eq!(s.error, None);
    let bend = s.cx.committed.expect("made");
    assert_eq!(s.cx.build.errors, vec![]);
    let (_, hi) = bounds(&s);
    close(hi.x, 70.0 + S);
    close(hi.z, S + 30.0 - ba);
    // At the end of the bend instead: the base is shorter by the bend.
    s.activate(bend);
    choose(&mut s, "f_sm_bend_line", 2);
    s.ok();
    assert_eq!(s.error, None);
    let (_, hi) = bounds(&s);
    close(hi.x, 70.0 - ba + S);
    close(hi.z, S + 30.0);
    let Some(FeatureKind::SmBendFromFlat(x)) = s.cx.doc.feature(bend).map(|f| &f.kind) else {
        panic!("the bend is there");
    };
    assert_eq!(x.line, SmBendLine::End);
}
