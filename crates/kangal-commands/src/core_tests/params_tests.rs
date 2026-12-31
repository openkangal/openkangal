// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `params` that need the built-in modules (a command or a
//! text); the others are with the code.

use crate::doc::{Document, FeatureId};
use crate::doc::{Extrusion, FeatureKind};
use crate::params::expr::FormulaError;
use crate::params::*;
use crate::sketch::{Sketch, Support};

/// A part with a (geometry-less) sketch and a pad of 20 mm on it.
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

fn length(pad: FeatureId) -> ParamRef {
    ParamRef::feature(pad, "FirstLimit\\Length")
}

fn value(doc: &Document, r: &ParamRef) -> f64 {
    doc.param_value(r).unwrap().0
}

#[test]
fn a_formula_broken_later_is_an_error_of_the_feature_it_drives() {
    let (mut doc, pad) = part();
    let a = doc
        .add_user_param(ParamKind::Length, Some("A"), 4.0)
        .unwrap();
    doc.set_formula(&length(pad), "sqrt(A * 1mm)").unwrap();
    assert_eq!(value(&doc, &length(pad)), 2.0);
    doc.set_param_value(&ParamRef::User(a), -4.0).unwrap();
    assert_eq!(value(&doc, &length(pad)), 2.0, "the last good value stays");
    let failures = doc.formula_failures();
    assert_eq!(failures, vec![(pad, FormulaError::Domain("sqrt"))]);
    let build = crate::build::build(&doc);
    assert_eq!(build.error(pad), Some("err_formula"));
    let text = build.error_text(crate::i18n::Lang::En, pad).unwrap();
    assert!(text.contains("sqrt"), "{text}");
}
