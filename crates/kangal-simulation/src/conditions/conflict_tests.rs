// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of conditions against each other on the bracket.

use super::test_model::{body, face, Model};
use super::*;
use crate::selection::{EntityRef, SelectionSet};

struct Study(ConditionSet);

impl Study {
    fn new() -> Self {
        Study(ConditionSet::default())
    }

    fn add(&mut self, kind: &str, on: &[EntityRef], values: &[(&str, f64, &str)]) -> ConditionId {
        let id = self.0.add(kind).unwrap();
        self.0
            .update(id, |c| {
                c.supports = on.iter().cloned().map(Support::Entity).collect();
                for (key, v, unit) in values {
                    c.values.insert(key.to_string(), Value::constant(*v, unit));
                }
                if c.spec().unwrap().direction != DirectionNeed::No {
                    c.direction = Some(Direction::Components([0.0, 0.0, -1.0]));
                }
            })
            .unwrap();
        id
    }

    fn hold(&mut self, on: &[EntityRef], axes: &[&str]) -> ConditionId {
        let id = self.add("held_directions", on, &[]);
        self.0
            .update(id, |c| {
                for a in axes {
                    c.choices.insert(a.to_string(), HELD.into());
                }
            })
            .unwrap();
        id
    }

    /// Condition number and code of every finding.
    fn found(&self) -> Vec<(u64, &'static str)> {
        let all = check_set(&self.0, &SelectionSet::default(), &Model::bracket());
        all.iter()
            .map(|f| (f.condition.0, f.reason.code()))
            .collect()
    }
}

#[test]
fn a_usual_study_has_no_findings() {
    let mut s = Study::new();
    s.add("clamp", &[face("hole1"), face("hole2")], &[]);
    s.add("surface_slider", &[face("bottom")], &[]);
    s.add("bearing_load", &[face("bore")], &[("force", 3.0, "kN")]);
    s.add("pressure", &[face("top")], &[("pressure", 1.0, "MPa")]);
    s.add("pressure", &[face("top")], &[("pressure", 0.5, "MPa")]);
    s.add("gravity", &[], &[]);
    assert_eq!(s.found(), []);
}

#[test]
fn a_moved_face_cannot_be_clamped() {
    let mut s = Study::new();
    s.add("clamp", &[face("wall"), face("bore")], &[]);
    let moved = s.add(
        "enforced_displacement",
        &[face("bore"), face("wall")],
        &[("x", 0.2, "mm")],
    );
    let all = check_set(&s.0, &SelectionSet::default(), &Model::bracket());
    assert_eq!(
        all.len(),
        1,
        "one finding for the pair, not one per face: {all:?}"
    );
    assert_eq!(
        all[0].reason,
        Reason::Contradiction {
            other: "Clamp.1".into(),
            on: "Face bore".into()
        }
    );
    assert_eq!(all[0].reason.severity(), Severity::Error);
    s.0.update(moved, |c| c.on = false).unwrap();
    assert_eq!(s.found(), [], "a condition that is off contradicts nothing");
}

#[test]
fn directions_are_compared_axis_by_axis() {
    let wall = [face("wall")];
    let moved = |a: &[(&str, f64, &str)], b: &[(&str, f64, &str)]| {
        let mut s = Study::new();
        s.add("enforced_displacement", &wall, a);
        s.add("enforced_displacement", &wall, b);
        s.found()
    };
    assert_eq!(moved(&[("x", 1.0, "mm")], &[("y", 2.0, "mm")]), []);
    assert_eq!(
        moved(&[("x", 1.0, "mm")], &[("x", 2.0, "mm")]),
        [(2, "contradiction")]
    );
    assert_eq!(
        moved(&[("x", 1.0, "mm")], &[("x", 0.1, "cm")]),
        [(2, "redundant")]
    );

    let mut s = Study::new();
    s.hold(&wall, &["x"]);
    s.add("enforced_displacement", &wall, &[("x", 1.0, "mm")]);
    assert_eq!(s.found(), [(2, "contradiction")]);
    let mut s = Study::new();
    s.hold(&wall, &["x"]);
    s.hold(&wall, &["y", "z"]);
    assert_eq!(s.found(), []);
    // All three axes held is a clamp.
    s.0.update(ConditionId(1), |c| {
        c.choices
            .extend(["y", "z"].map(|k| (k.into(), HELD.into())))
    })
    .unwrap();
    assert_eq!(s.found(), [(2, "redundant")]);
}

#[test]
fn other_axes_cannot_be_compared() {
    let wall = [face("wall")];
    let mut s = Study::new();
    s.add("enforced_displacement", &wall, &[("x", 1.0, "mm")]);
    let turned = s.hold(&wall, &["x"]);
    s.0.update(turned, |c| {
        c.axis_system = Some(Reference::new("turned", ""))
    })
    .unwrap();
    assert_eq!(s.found(), [(2, "may_contradict")]);
    let mut s = Study::new();
    s.add("surface_slider", &wall, &[]);
    s.add("enforced_displacement", &wall, &[("x", 1.0, "mm")]);
    assert_eq!(s.found(), [(2, "may_contradict")]);
}

#[test]
fn a_load_on_a_held_face_does_nothing() {
    let mut s = Study::new();
    s.add("pressure", &[face("wall")], &[("pressure", 1.0, "MPa")]);
    s.add("clamp", &[face("wall")], &[]);
    s.add("force", &[face("wall")], &[("force", 1.0, "N")]);
    assert_eq!(s.found(), [(1, "load_on_held"), (3, "load_on_held")]);
}

#[test]
fn one_physics_does_not_judge_the_other() {
    let mut s = Study::new();
    s.add("clamp", &[face("wall")], &[]);
    s.add(
        "fixed_temperature",
        &[face("wall")],
        &[("temperature", 80.0, "°C")],
    );
    assert_eq!(s.found(), []);
    s.add("heat_flux", &[face("wall")], &[("flux", 500.0, "W/m²")]);
    s.add(
        "fixed_temperature",
        &[face("wall")],
        &[("temperature", 353.15, "K")],
    );
    s.add(
        "fixed_temperature",
        &[face("wall")],
        &[("temperature", 90.0, "°C")],
    );
    let found = s.found();
    assert!(found.contains(&(3, "load_on_held")));
    assert!(found.contains(&(4, "redundant")));
    assert!(found.contains(&(5, "contradiction")));
}

#[test]
fn states_of_a_body_do_not_add_up() {
    let mut s = Study::new();
    let warm = [("temperature", 100.0, "°C")];
    s.add("temperature_load", &[body("bracket")], &warm);
    s.add("temperature_load", &[body("pin")], &warm);
    assert_eq!(s.found(), []);
    s.add("temperature_load", &[], &warm);
    assert_eq!(s.found(), [(3, "only_one"), (3, "only_one")]);
}

#[test]
fn an_isostatic_restraint_stands_alone() {
    let mut s = Study::new();
    s.add("isostatic", &[], &[]);
    s.add("pressure", &[face("bore")], &[("pressure", 1.0, "MPa")]);
    assert_eq!(s.found(), []);
    s.add("surface_slider", &[face("bottom")], &[]);
    assert_eq!(s.found(), [(1, "not_alone")]);
}
