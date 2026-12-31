// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of the session, driven as a user would, and their helpers.

mod constraints;
mod face_sketches;
mod files;
mod part_flow;
mod selection;
mod sketch_drawing;
mod sketch_status;

use crate::command::{Field, FieldValue, FileRequest, SelFilter, SelItem, ViewRequest};
use crate::doc::FeatureId;
use crate::i18n::Lang;
use crate::naming::{Role, SubRef};
use crate::session::*;
use crate::sketch::{ElementId, Ref, SketchEntity};
use crate::workbench::WorkbenchId;
use glam::DVec2;

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn selected(s: &Session) -> Vec<FeatureId> {
    s.cx.selected_features().collect()
}

/// Command -> selection: the full flow, as a user would drive it.
fn sketch_rectangle(s: &mut Session) {
    assert!(s.run("sketch"));
    assert_eq!(s.request().pick, Some(SelFilter::SketchSupport));
    assert_eq!(s.prompt(), "Select a plane or a planar face");
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    assert_eq!(s.cx.workbench, WorkbenchId::Sketcher);
    assert_eq!(s.active_id(), None);
    assert!(matches!(
        s.cx.last_view_request(),
        Some(ViewRequest::NormalTo(_))
    ));

    assert!(s.run("rectangle"));
    assert!(s.request().point);
    s.point(v(0.0, 0.0), 0.5);
    s.hover(v(30.0, 10.0), 0.5);
    assert_eq!(s.rubber().len(), 4);
    s.point(v(40.0, 20.0), 0.5);
    assert_eq!(s.active_id(), None, "sketch tools end after one creation");

    assert!(s.run("exit_sketch"));
    assert_eq!(s.cx.workbench, WorkbenchId::PartDesign);
    assert_eq!(
        selected(s),
        vec![id_of(s, "Sketch.1")],
        "the sketch stays selected"
    );
}

fn padded() -> Session {
    let mut s = Session::new();
    sketch_rectangle(&mut s);
    s.run("pad");
    s.ok();
    s
}

/// Elements of the sketch being edited, in order.
fn elements(s: &Session) -> Vec<ElementId> {
    let sketch = s.cx.active_sketch.unwrap();
    s.cx.doc
        .sketch(sketch)
        .unwrap()
        .elements
        .iter()
        .map(|e| e.id)
        .collect()
}

fn line_ends(s: &Session, id: ElementId) -> (DVec2, DVec2) {
    let sketch = s.cx.active_sketch.unwrap();
    match s.cx.doc.sketch(sketch).unwrap().element(id).unwrap().curve {
        SketchEntity::Line { a, b } => (a, b),
        _ => panic!("not a line"),
    }
}

/// Opens the constraint dialog and ticks or unticks `key`.
fn constraint_dialog(s: &mut Session, key: &str, on: bool) {
    assert!(s.run("constraint_dialog"));
    assert_eq!(s.active_id(), Some("constraint_dialog"), "{:?}", s.notice);
    s.set_field(key, FieldValue::Bool(on));
    s.ok();
    assert_eq!(s.active_id(), None);
}

/// The index of the face of `feature` with this role (and, if given, element).
fn face(s: &Session, feature: FeatureId, role: Role, element: Option<u32>) -> usize {
    let shape = s.cx.build.shape(feature).unwrap();
    (0..shape.faces.len())
        .find(|&f| {
            shape.faces[f].feature == feature
                && shape.faces[f].role == role
                && element.is_none_or(|e| shape.faces[f].element == ElementId(e))
        })
        .unwrap()
}
