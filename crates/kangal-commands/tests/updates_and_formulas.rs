// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an update reports, what a pasted body brings with it, and small rules
//! of formulas and windows, each shown on a realistic part.

#[path = "support/complex.rs"]
mod complex;
#[path = "support/parts.rs"]
mod parts;

use complex::*;
use kangal_core::doc::FeatureId;
use kangal_core::params::{ParamKind, ParamRef};
use kangal_core::session::Session;
use kangal_core::workspace::Workspace;
use parts::*;

kangal_commands::install_for_tests!();

fn error_text(s: &Session, f: FeatureId) -> String {
    s.cx.build
        .error_text(s.lang, f)
        .unwrap_or_else(|| "no error".into())
}

/// The bracket with its first pad broken through its length parameter.
fn bracket_with_failed_pad(s: &mut Session) -> Bracket {
    let b = bracket(s);
    let r = ParamRef::feature(b.pad, "FirstLimit\\Length");
    s.set_parameter(&r, "0").unwrap();
    assert!(s.cx.build.error(b.pad).is_some(), "{:?}", errors(s));
    b
}

/// The sketch of the rib (on the face z = 0 of Pad.1).
fn rib_sketch(s: &Session, b: &Bracket) -> FeatureId {
    let rib = s.cx.doc.feature(b.rib).unwrap();
    rib.kind
        .depends_on()
        .into_iter()
        .find(|d| {
            s.cx.doc
                .feature(*d)
                .is_some_and(|f| matches!(f.kind, kangal_core::doc::FeatureKind::Sketch(_)))
        })
        .expect("the rib's sketch")
}

/// Open end "a sketch whose support failed does not name it": the rib sketch of
/// the bracket lies on a face of Pad.1. When Pad.1 fails, the sketch should say
/// that its input failed and name Pad.1, like every solid feature does
/// (`err_upstream`).
///
/// The update stops at the failed pad: the sketch on its face
/// and the rib pad are not updated, with no failure of their own, so the pad is
/// the one failure Update Diagnosis lists.
#[test]
fn a_sketch_on_a_face_of_a_failed_pad_is_not_updated() {
    let mut s = Session::new();
    let b = bracket_with_failed_pad(&mut s);
    let sketch = rib_sketch(&s, &b);
    for f in [sketch, b.rib] {
        let text = error_text(&s, f);
        assert_eq!(s.cx.build.error(f), None, "{text}");
        assert!(s.cx.build.not_updated.contains(&f), "{}", name(&s, f));
    }
    assert!(s.cx.build.error(b.pad).is_some());
}

/// A redundant but consistent sketch (the plate's pocket circle with its typed
/// radius and a second dimension, the Diameter of the same size; Sketch Solving
/// Status says Over) is reported at update, as an over-constrained
/// sketch is: an update error on the sketch, in the tree and in Update Diagnosis.
#[test]
fn an_over_constrained_sketch_is_reported_at_update() {
    let mut s = Session::new();
    let p = plate(&mut s);
    let sketch =
        s.cx.doc
            .feature(p.pocket)
            .unwrap()
            .kind
            .profile_sketch()
            .unwrap();
    s.click_empty();
    s.activate(sketch);
    let circle =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .elements
            .iter()
            .find(|e| matches!(e.curve, kangal_core::sketch::SketchEntity::Circle { .. }))
            .unwrap()
            .id;
    // Read-only by itself since the sketch has it already: wanted as a size.
    surplus_dimension(&mut s, circle);
    exit(&mut s);
    s.click_empty();
    assert_eq!(
        s.cx.build.error(sketch),
        Some("err_sketch_over"),
        "{:?}",
        errors(&s)
    );
    assert!(s.tree_failure(sketch).is_some());
    assert!(!s.diagnosis_rows().is_empty());
}

/// Help > About is a window of the application: it stays open over another
/// document and stays closed once closed.
#[test]
fn the_about_window_does_not_depend_on_the_active_document() {
    let mut ws = Workspace::new();
    let first = ws.active_document().unwrap();
    assert!(ws.run("about"));
    assert!(ws.active().unwrap().about_open());
    assert!(ws.run("new"));
    assert!(
        ws.active().unwrap().about_open(),
        "About stays open over a new document"
    );
    ws.close_about();
    assert!(ws.activate_document(first));
    assert!(!ws.active().unwrap().about_open(), "closed for good");
}

/// The plate's body copied into a second document brings its formulas and
/// the user parameters they read; the copy follows those. Pasted again, it
/// reads the same parameters, not a second set.
#[test]
fn a_body_pasted_into_another_document_brings_its_formulas() {
    let mut ws = Workspace::new();
    let _p = plate(&mut ws);
    let relations = ws.cx.doc.state.parameters.relations.len();
    assert!(relations > 0);
    let body = ws.cx.doc.main_body().unwrap();
    ws.click_empty();
    ws.click(body, false);
    assert!(ws.run("copy"));
    assert!(ws.run("new"));
    assert!(ws.run("paste"));
    let s: &Session = &ws;
    assert_eq!(s.cx.doc.bodies().len(), 2);
    let user = s.cx.doc.state.parameters.user.len();
    assert_eq!(s.cx.doc.state.parameters.relations.len(), relations);
    assert!(user > 0);
    assert!(s.cx.doc.relation_errors().is_empty());
    assert!(ws.run("paste"));
    let s: &Session = &ws;
    assert_eq!(s.cx.doc.state.parameters.user.len(), user);
    assert_eq!(s.cx.doc.state.parameters.relations.len(), 2 * relations);
}

/// Open end "sketch value bar not taking parameter names": the value bar
/// of the Sketcher reads what is typed with the display number format
/// (`kangal-app/src/value_bar.rs`, `NumberFormat::parse`), which knows no
/// parameter names, while every dialog row takes `W / 2`
/// (`Session::read_typed`).
#[test]
fn the_value_bar_number_format_does_not_read_parameter_names() {
    let mut s = Session::new();
    let _p = plate(&mut s);
    assert!(s.read_typed(ParamKind::Length, "W / 4").is_ok());
    assert!(s.number_format().parse(ParamKind::Length, "W / 4").is_err());
}

/// Open end "relations not renamable from the tree": the session renames a
/// relation (`rename_parameter` takes a relation's id), but the tree's
/// contextual menu offers Rename only for user parameters
/// (`kangal-app/src/tree_params.rs`, `ParamNode::User`), and a relation is no
/// selection item, so Edit > Rename cannot reach it either.
#[test]
fn a_relation_can_be_renamed_through_the_session() {
    let mut s = Session::new();
    let _p = plate(&mut s);
    let r = s.cx.doc.state.parameters.relations[0].id;
    s.rename_parameter(r, "PlateThickness").unwrap();
    assert_eq!(
        s.cx.doc.state.parameters.relations[0].name,
        "PlateThickness"
    );
    s.click_empty();
    assert!(!s.enabled("rename"), "Rename needs a selected feature");
}
