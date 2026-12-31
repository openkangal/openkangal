// SPDX-License-Identifier: AGPL-3.0-or-later
//! The steps a user takes to make and check a part.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec2;

fn id_of(s: &Session, name: &str) -> FeatureId {
    let mut all = s.cx.doc.state.features.iter();
    all.find(|f| f.name == name).expect(name).id
}

/// A rectangle on the xy plane, then `command` with the length `length`.
pub fn from_rectangle(
    s: &mut Session,
    [lo, hi]: [(f64, f64); 2],
    command: &str,
    length: f64,
    reversed: bool,
) {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let p = [lo, (hi.0, lo.1), hi, (lo.0, hi.1)].map(DVec2::from);
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run(command));
    s.set_field("f_length", FieldValue::Length(length));
    if reversed {
        s.set_field("f_reversed", FieldValue::Bool(true));
    }
    s.ok();
    assert_eq!(s.error, None, "{command}");
    s.click_empty();
}

pub fn volume(s: &Session) -> f64 {
    s.cx.build.shapes[0].mesh.volume().abs()
}

pub fn choose(s: &mut Session, key: &str, row: usize) {
    let (rows, selected) = (0, Some(row));
    s.set_field(key, FieldValue::List { rows, selected });
}

/// The row of a list that starts with `words`.
pub fn row_of(s: &Session, key: &str, words: &str) -> Option<usize> {
    let rows = s.list_rows(key);
    let starts = |t: &Option<String>| t.as_ref().is_some_and(|t| t.starts_with(words));
    rows.iter().position(|r| starts(&r.text))
}

/// Chooses the finding that starts with `words`.
#[track_caller]
pub fn finding(s: &mut Session, words: &str) {
    let row = row_of(s, "f_make_found", words);
    let all = s.list_rows("f_make_found");
    choose(
        s,
        "f_make_found",
        row.unwrap_or_else(|| panic!("no {words}: {all:?}")),
    );
}
