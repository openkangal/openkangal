// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::doc::Document;
use crate::params::{ParamKind, ParamRef};

fn gives(results: &[(&str, &str, f64)]) -> Computation {
    let one = |(name, quantity, value): &(&str, &str, f64)| Computed {
        head: Head {
            name: (*name).into(),
            quantity: (*quantity).into(),
        },
        value: *value,
        parameter: None,
    };
    Computation {
        name: "Dish".into(),
        as_parameters: true,
        shown: Shown {
            results: results.iter().map(one).collect(),
            ..Shown::default()
        },
        ..Computation::default()
    }
}

fn value(doc: &Document, name: &str) -> f64 {
    let p = doc.resolve_param(name).expect(name);
    doc.param_value(&p).unwrap().0
}

#[test]
fn results_are_parameters_that_stay_when_it_is_computed_again() {
    let mut doc = Document::new();
    let first = gives(&[("Gain", "level", 35.0), ("Width", "length", 600.0)]);
    let id = doc.keep_computation(first).unwrap();
    assert_eq!(value(&doc, "Dish Width"), 600.0);
    let twice = doc
        .add_user_param(ParamKind::Length, Some("Twice"), 0.0)
        .unwrap();
    doc.set_formula(&ParamRef::User(twice), "2 * `Dish Width`")
        .unwrap();
    let mut again = gives(&[("Width", "length", 500.0), ("Loss", "level", 1.0)]);
    again.id = id;
    assert_eq!(doc.keep_computation(again), Ok(id));
    assert_eq!(value(&doc, "Twice"), 1000.0);
    assert!(doc.resolve_param("Dish Gain").is_none());
    assert_eq!(value(&doc, "Dish Loss"), 1.0);
    assert_eq!(doc.state.computations.len(), 1);
    // Without it, what read it keeps the value.
    assert_eq!(doc.forget_computation(id), Ok(true));
    assert!(doc.resolve_param("Dish Width").is_none());
    assert_eq!(value(&doc, "Twice"), 1000.0);
    // An id is not given twice.
    assert_eq!(doc.keep_computation(gives(&[])), Ok(id + 1));
}

#[test]
fn a_second_one_has_a_name_of_its_own_and_a_quantity_without_a_kind_says_its_unit() {
    let mut doc = Document::new();
    let strong = [("Pressure", "pressure", 2.0)];
    doc.keep_computation(gives(&strong)).unwrap();
    doc.keep_computation(gives(&strong)).unwrap();
    let names: Vec<&str> = doc
        .state
        .computations
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["Dish", "Dish (2)"]);
    assert_eq!(value(&doc, "Dish (2) Pressure"), 2.0);
    let p = &doc.state.parameters.user[0];
    assert_eq!((p.kind, p.comment.as_str()), (ParamKind::Real, "MPa"));
    assert_eq!(p.folder, "Dish");
    let mut alone = gives(&strong);
    alone.as_parameters = false;
    let before = doc.state.parameters.user.len();
    doc.keep_computation(alone).unwrap();
    assert_eq!(doc.state.parameters.user.len(), before);
}

#[test]
fn a_file_brings_it_back() {
    let mut c = gives(&[("Gain", "level", 35.0)]);
    c.shown.tables.push(ShownTable {
        name: "Beams".into(),
        heads: vec![Head::default(); 2],
        rows: vec![vec![
            ShownCell::Text("along".into()),
            ShownCell::Number(1.5),
        ]],
    });
    c.shown.charts.push(ShownChart {
        name: "Gain".into(),
        lines: vec![ShownLine {
            name: "along".into(),
            points: vec![[0.0, 35.0]],
        }],
        ..ShownChart::default()
    });
    let text = serde_json::to_string(&c).unwrap();
    assert_eq!(serde_json::from_str::<Computation>(&text).unwrap(), c);
}
