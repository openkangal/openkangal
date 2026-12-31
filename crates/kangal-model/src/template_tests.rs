// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a template finds in its features (docs/design/feature-templates.md).

use crate::doc::{Document, Reference};
use crate::links::Place;

#[test]
fn an_empty_selection_gives_no_template() {
    let doc = Document::new();
    let template = doc.new_template("T", &[]);
    assert!(template.features.is_empty());
    assert!(doc.template_inputs(&template).is_empty());
}

#[test]
fn a_support_takes_planes_and_not_sketch_elements() {
    let doc = Document::new();
    let plane = doc.state.features[0].id;
    assert!(Place::Support.takes(&Reference::Plane(plane)));
    assert!(!Place::Face.takes(&Reference::Plane(plane)));
}
