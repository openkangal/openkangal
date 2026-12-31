// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plugin's result made again in place: what is built on it stays.

use super::change::Place;
use super::{FromIds, PluginResult};
use crate::doc::{Document, Extrusion, FeatureId, FeatureKind};
use crate::naming::{FaceName, Role};
use crate::params::ParamKind;
use crate::sketch::{ElementId, Sketch, SketchEntity, Support};
use glam::DVec2;

fn outline(on: Support, width: f64) -> FeatureKind {
    let mut sketch = Sketch::new(on);
    let at = |x, y| DVec2::new(x, y);
    let corners = [at(0.0, 0.0), at(width, 0.0), at(width, 10.0), at(0.0, 10.0)];
    for i in 0..4 {
        sketch.add(SketchEntity::Line {
            a: corners[i],
            b: corners[(i + 1) % 4],
        });
    }
    FeatureKind::Sketch(sketch)
}

/// What the script of the test does: a plate, and on it `pegs` pads.
fn script(doc: &mut Document, width: f64, pegs: usize) {
    let from = FromIds::now(doc);
    let plane = Support::Plane(FeatureId(1));
    let outer = doc.add("Sketch", outline(plane, width));
    let plate = doc.add("Pad", FeatureKind::Pad(Extrusion::new(outer, 5.0)));
    doc.feature_mut(plate).unwrap().name = format!("Plate {width}");
    let top = Support::Face(FaceName::new(plate, Role::EndCap, ElementId(1), 0));
    for _ in 0..pegs {
        let sketch = doc.add("Sketch", outline(top, 2.0));
        doc.add("Pad", FeatureKind::Pad(Extrusion::new(sketch, 3.0)));
    }
    let _ = doc.add_user_param(ParamKind::Length, Some("Plate width"), width);
    let result = PluginResult {
        plugin: "plates".into(),
        ..PluginResult::default()
    };
    assert!(doc.remember_result(result, from));
}

/// The result again with other values, as a run does it.
fn again(doc: &mut Document, at: FeatureId, width: f64, pegs: usize) -> Result<(), String> {
    let before = doc.before_result(at).expect("a result");
    let mut after = before.without_history();
    script(&mut after, width, pegs);
    let change = doc.result_change(at, &before, &after)?;
    // As a journal keeps it.
    let text = serde_json::to_string(&change).unwrap();
    let read = serde_json::from_str(&text).unwrap();
    assert_eq!(change, read);
    doc.apply_change(&read)
}

fn ids(doc: &Document) -> Vec<u64> {
    doc.state.features.iter().map(|f| f.id.0).collect()
}

fn width(doc: &Document, sketch: FeatureId) -> f64 {
    match doc.sketch(sketch).unwrap().elements[0].curve {
        SketchEntity::Line { b, .. } => b.x,
        _ => 0.0,
    }
}

/// The part, the sketch and pad of its plate, and a feature on the plate's
/// top face.
fn part(pegs: usize) -> (Document, FeatureId, FeatureId, FeatureId) {
    let mut doc = Document::new();
    script(&mut doc, 40.0, pegs);
    let made: Vec<FeatureId> = doc.state.plugin_results[0]
        .made
        .iter()
        .map(|m| m.feature)
        .collect();
    let top = FaceName::new(made[1], Role::EndCap, ElementId(1), 0);
    let own = doc.add("Sketch", outline(Support::Face(top), 4.0));
    doc.check().unwrap();
    (doc, made[0], made[1], own)
}

#[test]
fn other_values_keep_the_ids_and_what_stands_on_them() {
    let (mut doc, sketch, pad, own) = part(1);
    let kind = doc.feature(own).unwrap().kind.clone();
    let before = ids(&doc);
    doc.feature_mut(sketch).unwrap().hidden = true;
    again(&mut doc, pad, 60.0, 1).unwrap();
    assert_eq!(ids(&doc), before);
    assert_eq!(width(&doc, sketch), 60.0);
    assert_eq!(doc.feature(own).unwrap().kind, kind);
    assert!(doc.feature(sketch).unwrap().hidden, "as the user left it");
    assert_eq!(doc.feature(pad).unwrap().name, "Plate 60");
    let user = &doc.state.parameters.user;
    assert_eq!((user.len(), user[0].value), (1, 60.0));
    assert_eq!(doc.state.plugin_results.len(), 1);
    // And once more, from what is remembered now.
    again(&mut doc, sketch, 50.0, 1).unwrap();
    assert_eq!(ids(&doc), before);
    assert_eq!(width(&doc, sketch), 50.0);
}

#[test]
fn a_name_the_user_gave_stays() {
    let (mut doc, _, pad, _) = part(0);
    doc.feature_mut(pad).unwrap().name = "Base".into();
    again(&mut doc, pad, 60.0, 0).unwrap();
    assert_eq!(doc.feature(pad).unwrap().name, "Base");
}

#[test]
fn more_and_fewer_features_come_and_go() {
    let (mut doc, sketch, pad, own) = part(1);
    again(&mut doc, pad, 40.0, 3).unwrap();
    // Two pegs more: they stand after the first, before the user's sketch.
    let at = |id| doc.index(id).unwrap();
    let made = doc.state.plugin_results[0].made.clone();
    assert_eq!(made.len(), 8);
    assert!(made.iter().all(|m| at(m.feature) < at(own)));
    again(&mut doc, sketch, 40.0, 0).unwrap();
    assert_eq!(doc.state.plugin_results[0].made.len(), 2);
    assert!(doc.feature(own).is_some());
    doc.check().unwrap();
}

#[test]
fn what_something_else_needs_does_not_go() {
    let (mut doc, _, pad, _) = part(1);
    let peg = doc.state.plugin_results[0].made[3].feature;
    let top = FaceName::new(peg, Role::EndCap, ElementId(1), 0);
    let mine = doc.add("Sketch", outline(Support::Face(top), 1.0));
    doc.feature_mut(mine).unwrap().name = "Mine".into();
    let state = doc.state.clone();
    let why = again(&mut doc, pad, 40.0, 0).unwrap_err();
    assert!(why.starts_with("Mine needs"), "{why}");
    assert_eq!(doc.state, state);
}

#[test]
fn a_deleted_feature_comes_back_under_its_id() {
    let (mut doc, sketch, pad, own) = part(1);
    let peg = doc.state.plugin_results[0].made[3].feature;
    doc.delete(peg);
    again(&mut doc, sketch, 45.0, 1).unwrap();
    assert!(doc.feature(peg).is_some());
    assert!(doc.index(peg) < doc.index(own));
    assert!(doc.result_may_use(pad, FeatureId(1)));
    assert!(!doc.result_may_use(pad, own));
}

#[test]
fn a_result_goes_with_its_last_feature() {
    let (mut doc, sketch, ..) = part(0);
    doc.delete(sketch);
    assert!(doc.state.plugin_results.is_empty());
}

#[test]
fn a_change_that_fits_nowhere_changes_nothing() {
    let (mut doc, _, pad, _) = part(0);
    let before = doc.before_result(pad).unwrap();
    let mut after = before.without_history();
    script(&mut after, 60.0, 1);
    let mut change = doc.result_change(pad, &before, &after).unwrap();
    let lost = change.features.last_mut().unwrap();
    lost.at = Place::After(FeatureId(4000));
    let state = doc.state.clone();
    assert!(doc.apply_change(&change).is_err());
    assert_eq!(doc.state, state);
    assert!(doc.forget_result(pad));
    assert!(doc.before_result(pad).is_none());
}

#[test]
fn what_was_changed_by_hand_is_named() {
    let (mut doc, sketch, pad, _) = part(1);
    assert_eq!(doc.changed_by_hand(pad), Vec::<String>::new());
    // Also after it was made again and read from a file.
    again(&mut doc, pad, 60.0, 1).unwrap();
    let mut doc = Document::read(&doc.to_json()).unwrap();
    assert_eq!(doc.changed_by_hand(pad), Vec::<String>::new());
    // Less than a solver's step is no change; a name is kept anyway.
    let mut long = |by: f64| {
        let FeatureKind::Pad(p) = &mut doc.feature_mut(pad).unwrap().kind else {
            panic!("a pad");
        };
        *p = Extrusion::new(sketch, 5.0 + by);
        doc.feature_mut(pad).unwrap().name = "Base".into();
        doc.changed_by_hand(sketch)
    };
    assert!(long(1e-10).is_empty());
    assert_eq!(long(1.0), ["Base"]);
    long(0.0);
    let peg = doc.state.plugin_results[0].made[3].clone();
    doc.delete(peg.feature);
    doc.state.parameters.user[0].value = 7.0;
    assert_eq!(doc.changed_by_hand(pad), [peg.name.as_str(), "Plate width"]);
}

#[test]
fn a_look_and_a_parameters_name_the_user_gave_stay() {
    let (mut doc, sketch, pad, _) = part(0);
    let red = crate::graphics::Graphics {
        fill: Some([200, 0, 0]),
        ..Default::default()
    };
    doc.state.graphics.set(pad, red);
    doc.state.parameters.user[0].name = "Mine".into();
    assert!(doc.changed_by_hand(pad).is_empty());
    for width in [60.0, 70.0] {
        again(&mut doc, sketch, width, 0).unwrap();
        assert_eq!(doc.state.graphics.of(pad), red);
        let user = &doc.state.parameters.user;
        assert_eq!((user.len(), user[0].name.as_str()), (1, "Mine"));
        assert_eq!(user[0].value, width);
        assert!(doc.changed_by_hand(pad).is_empty());
    }
}
