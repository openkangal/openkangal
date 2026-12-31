// SPDX-License-Identifier: AGPL-3.0-or-later
//! Yes and no, texts, choices, `if`, features that are there or not, and
//! what becomes of the readers of a deleted value (docs/design/values.md).

use super::expr::FormulaError;
use super::readers::Readers;
use super::value::Held;
use super::*;
use crate::doc::{Extrusion, FeatureKind};
use crate::sketch::{Sketch, Support};

fn part() -> (Document, FeatureId) {
    let mut doc = Document::new();
    let xy = doc.state.features[0].id;
    let sketch = doc.add(
        "Sketch",
        FeatureKind::Sketch(Sketch::new(Support::Plane(xy))),
    );
    let pad = doc.add("Pad", FeatureKind::Pad(Extrusion::new(sketch, 20.0)));
    (doc, pad)
}

fn user(doc: &mut Document, kind: ParamKind, name: &str, v: f64) -> ParamRef {
    ParamRef::User(doc.add_user_param(kind, Some(name), v).unwrap())
}

fn held(doc: &Document, r: &ParamRef) -> Held {
    doc.param_held(r).unwrap().0
}

fn text(words: &str) -> Held {
    Held::Text(words.into())
}

#[test]
fn a_wall_is_thicker_from_a_width_of_fifty_on() {
    let (mut doc, _) = part();
    let b = user(&mut doc, ParamKind::Length, "b", 40.0);
    let wall = user(&mut doc, ParamKind::Length, "Wall", 0.0);
    doc.set_formula(&wall, "if(b < 50, 8, 10)").unwrap();
    for (width, expected) in [(49.9, 8.0), (50.0, 10.0), (50.1, 10.0)] {
        doc.set_param_value(&b, width).unwrap();
        assert_eq!(held(&doc, &wall), Held::Number(expected), "{width}");
    }
}

#[test]
fn only_the_branch_taken_is_worked_out_but_both_are_read() {
    let (mut doc, _) = part();
    let n = user(&mut doc, ParamKind::Real, "n", 0.0);
    let q = user(&mut doc, ParamKind::Real, "q", 0.0);
    doc.set_formula(&q, "if(n > 0, 1 / n, 0)").unwrap();
    assert_eq!(held(&doc, &q), Held::Number(0.0));
    doc.set_param_value(&n, 4.0).unwrap();
    assert_eq!(held(&doc, &q), Held::Number(0.25));
    // The branch that is not taken today closes the circle all the same.
    assert!(matches!(
        doc.set_formula(&n, "if(1 > 2, q, 3)"),
        Err(ParamError::Formula(FormulaError::Cycle(_)))
    ));
}

#[test]
fn yes_and_no_are_no_numbers() {
    let (mut doc, _) = part();
    let b = user(&mut doc, ParamKind::Length, "b", 60.0);
    let wide = user(&mut doc, ParamKind::Truth, "Wide", 0.0);
    let h = user(&mut doc, ParamKind::Length, "H", 1.0);
    doc.set_formula(&wide, "b >= 50 and not b > 100").unwrap();
    assert_eq!(held(&doc, &wide), Held::Truth(true));
    doc.set_param_value(&b, 120.0).unwrap();
    assert_eq!(held(&doc, &wide), Held::Truth(false));
    doc.set_formula(&h, "if(Wide, 2mm, 3mm)").unwrap();
    assert_eq!(held(&doc, &h), Held::Number(3.0));
    assert!(doc.set_formula(&h, "Wide * 2").is_err());
    assert!(doc.set_formula(&h, "Wide").is_err());
    let other = user(&mut doc, ParamKind::Truth, "Other", 0.0);
    assert!(doc.set_formula(&other, "b").is_err());
}

#[test]
fn texts_are_joined_and_numbers_written_into_them() {
    let (mut doc, _) = part();
    user(&mut doc, ParamKind::Length, "b", 60.25);
    let title = user(&mut doc, ParamKind::Text, "Title", 0.0);
    doc.set_param_held(&title, &text("Bracket")).unwrap();
    let label = user(&mut doc, ParamKind::Text, "Label", 0.0);
    doc.set_formula(&label, "Title + \" \" + text(b, 1)")
        .unwrap();
    let Held::Text(written) = held(&doc, &label) else {
        panic!("a text");
    };
    assert!(written.starts_with("Bracket 60."), "{written}");
}

#[test]
fn a_choice_is_one_of_its_list() {
    let (mut doc, _) = part();
    let size = user(&mut doc, ParamKind::Choice, "Size", 0.0);
    let ParamRef::User(id) = size else {
        unreachable!()
    };
    let list = ["small", "large"].map(str::to_owned).to_vec();
    doc.set_param_options(id, list).unwrap();
    assert_eq!(held(&doc, &size), Held::Choice("small".into()));
    let h = user(&mut doc, ParamKind::Length, "H", 1.0);
    doc.set_formula(&h, "if(Size = \"large\", 30, 12)").unwrap();
    assert_eq!(held(&doc, &h), Held::Number(12.0));
    doc.set_param_held(&size, &Held::Choice("large".into()))
        .unwrap();
    assert_eq!(held(&doc, &h), Held::Number(30.0));
    let refused = doc.set_param_held(&size, &Held::Choice("huge".into()));
    assert!(matches!(
        refused,
        Err(ParamError::Formula(FormulaError::NotOffered { .. }))
    ));
}

#[test]
fn a_formula_says_whether_a_feature_is_there() {
    let (mut doc, pad) = part();
    let b = user(&mut doc, ParamKind::Length, "b", 60.0);
    let there = doc.switch_of(pad).expect("a pad can be switched");
    doc.set_formula(&there, "b > 50mm").unwrap();
    assert!(!doc.feature(pad).unwrap().deactivated);
    doc.set_param_value(&b, 30.0).unwrap();
    assert!(doc.feature(pad).unwrap().deactivated);
    assert!(doc.switched_by(&[pad]).is_some());
    doc.remove_formula(&there);
    assert!(doc.switched_by(&[pad]).is_none());
}

#[test]
fn what_reads_a_deleted_value_keeps_it_or_goes_too() {
    let (mut doc, pad) = part();
    let length = ParamRef::feature(pad, "FirstLimit\\Length");
    let h = user(&mut doc, ParamKind::Length, "H", 15.0);
    doc.set_formula(&length, "H * 2").unwrap();
    let ParamRef::User(id) = h else {
        unreachable!()
    };
    assert_eq!(doc.readers_shown(&h).len(), 1);
    let mut gone = doc.clone();
    doc.delete_param_as(id, Readers::KeepValue).unwrap();
    assert_eq!(doc.param_value(&length).unwrap().0, 30.0);
    assert_eq!(doc.formula_of(&length).as_deref(), Some("15mm * 2"));
    gone.delete_param_as(id, Readers::Delete).unwrap();
    assert_eq!(gone.param_value(&length).unwrap().0, 30.0);
    assert_eq!(gone.formula_of(&length), None);
}

#[test]
fn a_parameter_without_the_new_things_is_written_as_before() {
    let mut doc = Document::new();
    user(&mut doc, ParamKind::Length, "H", 15.0);
    let written = serde_json::to_value(&doc.state.parameters.user[0]).unwrap();
    let mut keys: Vec<&str> = written.as_object().unwrap().keys().map(|k| &**k).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["id", "kind", "name", "value"]);
}
