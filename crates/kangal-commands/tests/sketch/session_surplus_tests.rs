// SPDX-License-Identifier: AGPL-3.0-or-later
//! A size the others give already (docs/design/sketch-options.md, "A size too
//! many"): read-only unless it is wanted as a size.

use crate::command::FieldValue;
use crate::parts::*;
use crate::session::Session;
use crate::sketch::{ConstraintId, Ref};
use kangal_solve::Status;

/// A rectangle 30 x 40 with a corner in the origin and both sides sized: its
/// lines, and the size of the bottom one.
fn sized_rectangle(s: &mut Session) -> (Vec<crate::sketch::ElementId>, ConstraintId) {
    sketch_on(s, "xy plane");
    let sides = rectangle(s, v2(0.0, 0.0), v2(30.0, 40.0));
    let width = length_dimension(s, sides[0], 30.0);
    length_dimension(s, sides[1], 40.0);
    assert_eq!(status(s), Status::Iso);
    (sides, width)
}

fn status(s: &Session) -> Status {
    s.sketch_solved.as_ref().unwrap().status
}

fn corners(sides: &[crate::sketch::ElementId]) -> [Ref; 2] {
    // The start of the bottom side and the end of the one after it.
    [Ref::start(sides[0]), Ref::end(sides[1])]
}

/// The diagonal by the Constraint tool, `as_size` chosen while its value waits
/// to be placed.
fn diagonal(s: &mut Session, ends: [Ref; 2], as_size: bool) -> ConstraintId {
    s.click_empty();
    run(s, "constraint");
    s.click_point(ends[0], false);
    s.click_point(ends[1], false);
    let asked = crate::i18n::tr(s.lang, "prompt_constraint_surplus");
    assert_eq!(s.prompt(), asked);
    let settings = s.tool_settings().expect("the settings window");
    assert!(settings.rows.iter().any(|f| f.key == "constraint_surplus"));
    if as_size {
        choose_size(s);
    }
    s.point(v2(20.0, 10.0), 0.0);
    assert_eq!(s.active_id(), None);
    let sketch = s.cx.active_sketch.unwrap();
    s.cx.doc
        .sketch(sketch)
        .unwrap()
        .constraints
        .last()
        .unwrap()
        .id
}

fn choose_size(s: &mut Session) {
    let options = &[];
    let selected = 1;
    s.set_field(
        "constraint_surplus",
        FieldValue::Choice { options, selected },
    );
}

fn value(s: &Session, id: ConstraintId) -> (f64, bool) {
    let sketch = s.cx.active_sketch.unwrap();
    let c = s.cx.doc.sketch(sketch).unwrap().constraint(id).unwrap();
    (c.kind.value().unwrap(), c.is_reference())
}

#[test]
fn a_diagonal_too_many_is_read_only() {
    let mut s = Session::new();
    let (sides, width) = sized_rectangle(&mut s);
    let c = diagonal(&mut s, corners(&sides), false);
    let (length, read_only) = value(&s, c);
    assert!((length - 50.0).abs() < 1e-9 && read_only, "{length}");
    assert_eq!(status(&s), Status::Iso, "nothing is over-defined");

    // It follows the others.
    set_dimension(&mut s, width, 9.0);
    assert!((value(&s, c).0 - 41.0).abs() < 1e-9);

    // One size gone, it can be a size itself.
    s.click_constraint(width, false);
    assert!(s.run("delete"));
    s.edit_constraint(c);
    s.set_field("f_reference", FieldValue::Bool(false));
    s.set_field("f_value", FieldValue::Length(50.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(status(&s), Status::Iso);
    let sketch = s.cx.active_sketch.unwrap();
    let far = s.cx.doc.sketch(sketch).unwrap().point(&corners(&sides)[1]);
    assert!((far.unwrap().x.abs() - 30.0).abs() < 1e-6, "{far:?}");
}

#[test]
fn it_stays_a_size_when_that_is_chosen() {
    let mut s = Session::new();
    let (sides, _) = sized_rectangle(&mut s);
    let c = diagonal(&mut s, corners(&sides), true);
    assert!(!value(&s, c).1);
    assert_eq!(status(&s), Status::Over);
}

/// The dialog asks as soon as the size is ticked; a size that is not one too
/// many brings no question.
#[test]
fn the_dialog_shows_the_question() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    let sides = rectangle(&mut s, v2(0.0, 0.0), v2(30.0, 40.0));
    let [a, b] = corners(&sides);
    let tick = |s: &mut Session| {
        s.click_empty();
        s.click_point(a, false);
        s.click_point(b, true);
        run(s, "constraint_dialog");
        assert!(has_row(s, "c_distance"));
        s.set_field("c_distance", FieldValue::Bool(true));
        has_row(s, "constraint_surplus")
    };
    assert!(!tick(&mut s), "it is the first size");
    s.cancel();
    // Cancel keeps the two points selected, and the Constraint tool would size their distance.
    s.click_empty();
    length_dimension(&mut s, sides[0], 30.0);
    length_dimension(&mut s, sides[1], 40.0);
    assert!(tick(&mut s));
    s.ok();
    assert_eq!(s.error, None);
    let sketch = s.cx.active_sketch.unwrap();
    let last = s.cx.doc.sketch(sketch).unwrap().constraints.last().unwrap();
    assert!(last.is_reference());
    assert_eq!(status(&s), Status::Iso);
}
