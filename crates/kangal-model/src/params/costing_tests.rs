// SPDX-License-Identifier: AGPL-3.0-or-later
//! Costings as part of the parameters: what reads them, circles, deleting.

use super::costing::{Costing, Outcome, TOTAL};
use super::expr::FormulaError;
use super::*;
use crate::doc::{Extrusion, FeatureKind};
use kangal_base::price::Sum;

fn part() -> (Document, ParamRef, ParamRef) {
    let mut doc = Document::new();
    let xy = doc.state.features[0].id;
    let pad = doc.add("Pad", FeatureKind::Pad(Extrusion::new(xy, 20.0)));
    let id = doc.set_costing(Costing::new(pad, "mill"), &[]).unwrap();
    let total = doc.costing(id).unwrap().results[TOTAL];
    let height = ParamRef::feature(pad, "FirstLimit\\Length");
    (doc, height, ParamRef::User(total))
}

fn came_to(doc: &mut Document, amount: Option<f64>) {
    let mut total = Sum::default();
    total.add(Some(5.0), 1.0);
    total.add(amount, 1.0);
    let id = doc.costs()[0].id;
    let outcome = Outcome {
        results: [(TOTAL.to_owned(), total)].into(),
        stamp: "x".into(),
        ..Outcome::default()
    };
    doc.keep_cost(id, outcome);
}

#[test]
fn a_cost_is_read_once_it_is_known_and_never_as_nothing() {
    let (mut doc, _, cost) = part();
    let waits = doc.known_value(&cost);
    assert!(matches!(waits, Err(FormulaError::NotKnown { .. })));
    came_to(&mut doc, None);
    assert!(doc.known_value(&cost).is_err());
    assert_eq!(doc.param_value(&cost).unwrap().0, 5.0, "at least");
    came_to(&mut doc, Some(2.0));
    assert_eq!(doc.known_value(&cost).unwrap().0, 7.0);
    let twice = doc.add_user_param(ParamKind::Real, None, 0.0).unwrap();
    doc.set_formula(&ParamRef::User(twice), "`Cost.1` * 2")
        .unwrap();
    assert_eq!(doc.param_value(&ParamRef::User(twice)).unwrap().0, 14.0);
    assert!(doc.set_param_value(&cost, 1.0).is_err());
    assert!(doc.set_formula(&cost, "1").is_err());
}

#[test]
fn nothing_of_the_shape_follows_from_its_cost() {
    let (mut doc, height, cost) = part();
    came_to(&mut doc, Some(2.0));
    let refused = doc.set_formula(&height, "`Cost.1` * 1mm");
    assert!(matches!(
        refused,
        Err(ParamError::Formula(FormulaError::Cycle(_)))
    ));
    let own = doc
        .add_user_param(ParamKind::Real, Some("Price"), 3.0)
        .unwrap();
    let own = ParamRef::User(own);
    let mut costing = doc.costs()[0].clone();
    costing.links.insert("price_light".into(), own.clone());
    doc.set_costing(costing.clone(), &[]).unwrap();
    assert!(doc.follows_cost(&cost) && !doc.follows_cost(&own));
    let circle = doc.set_formula(&own, "`Cost.1` / 2");
    assert!(matches!(
        circle,
        Err(ParamError::Formula(FormulaError::Cycle(_)))
    ));
    // The same circle closed from the other side.
    costing.links.insert("mill_rate".into(), cost);
    assert!(doc.set_costing(costing, &[]).is_err());
}

#[test]
fn a_costing_goes_with_its_parameters_and_leaves_the_price() {
    let (mut doc, _, cost) = part();
    let body = doc.costs()[0].body;
    let first = doc.costs()[0].id;
    let all = ["material", "work"];
    let second = doc.set_costing(Costing::new(body, "bought"), &all).unwrap();
    assert!(doc.costing(first).unwrap().alternative, "one counts");
    assert_eq!(doc.state.parameters.user.len(), 4);
    let own = doc.costing(second).unwrap().clone();
    let work = own.results["work"];
    doc.delete_param(work).unwrap();
    assert!(!doc.costing(second).unwrap().results.contains_key("work"));
    // Without its total there is no cost.
    let ParamRef::User(total) = cost else {
        unreachable!()
    };
    doc.delete_param(total).unwrap();
    assert!(doc.costing(first).is_none());
    doc.delete_param(second).unwrap();
    assert!(doc.costs().is_empty() && doc.state.parameters.user.is_empty());
}
