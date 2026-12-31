// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the set of conditions, its file and its words.

use super::test_model::{body, edge, face, Model};
use super::*;
use crate::selection::{EntityKind, ItemError, SelectionSet};

/// One condition of every kind with every kind of value.
fn full_set() -> ConditionSet {
    let mut set = ConditionSet::default();
    for spec in all_kinds() {
        let id = set.add(spec.id).unwrap();
        set.update(id, |c| {
            for v in spec.values {
                c.values.insert(
                    v.key.into(),
                    Value::constant(0.1, v.quantity.usual_unit().symbol),
                );
            }
            for k in spec.choices {
                c.choices.insert(k.key.into(), k.options[1].0.into());
            }
            c.supports = vec![Support::Entity(face("top"))];
        })
        .unwrap();
    }
    set
}

#[test]
fn a_file_keeps_everything() {
    let mut set = full_set();
    let mut selections = SelectionSet::default();
    let holes = selections.add(EntityKind::Face);
    set.update(ConditionId(1), |c| {
        c.on = false;
        c.supports = vec![Support::Selection(holes), Support::Entity(edge("rim1"))];
        c.axis_system = Some(Reference::new("turned", "Axis System.1"));
        c.direction = Some(Direction::Reference {
            reference: Reference::new("shaft_axis", ""),
            reversed: true,
        });
        c.values.insert("f".into(), Value::formula("load / 2"));
        let rows = vec![[0.0, 0.1], [1.0 / 3.0, 1e-300]];
        let (over_unit, unit) = ("mm".into(), "N".into());
        let (interpolation, outside) = (Interpolation::Smooth, Outside::Repeat);
        c.values.insert(
            "t".into(),
            Value::Table(Table {
                over: Variable::X,
                over_unit,
                unit,
                rows,
                interpolation,
                outside,
            }),
        );
    })
    .unwrap();
    set.update(ConditionId(2), |c| {
        c.direction = Some(Direction::Normal { inward: true })
    })
    .unwrap();
    set.update(ConditionId(3), |c| {
        c.direction = Some(Direction::Components([0.1, 0.2, 0.3]))
    })
    .unwrap();
    let text = serde_json::to_string(&set).unwrap();
    assert_eq!(serde_json::from_str::<ConditionSet>(&text).unwrap(), set);
}

#[test]
fn the_stored_form_is_stable() {
    let text = r#"{"version":1,"next_id":4,"items":[{"id":3,"name":"Pressure.1","kind":"pressure",
        "supports":[{"entity":{"kind":"face","body":"bracket","id":"top"}},{"selection":2}],
        "values":{"pressure":{"constant":{"value":5.0,"unit":"MPa"}}}}]}"#;
    let set: ConditionSet = serde_json::from_str(text).unwrap();
    let c = set.get(ConditionId(3)).unwrap();
    assert!(c.on);
    assert_eq!(c.supports.len(), 2);
    let value = c.value_at("pressure", &Point::default(), &Model::bracket());
    assert_eq!(value, Ok(Some(5.0)));
}

#[test]
fn a_kind_of_a_newer_program_is_kept() {
    let text = r#"{"version":1,"next_id":2,"items":[{"id":1,"name":"Wind.1","kind":"wind","values":
        {"speed":{"constant":{"value":30.0,"unit":"m/s"}}}}]}"#;
    let set: ConditionSet = serde_json::from_str(text).unwrap();
    let found = check_set(&set, &SelectionSet::default(), &Model::bracket());
    assert_eq!(
        found[0].reason.to_string(),
        "This program does not know the kind \"wind\"."
    );
    assert!(serde_json::to_string(&set).unwrap().contains("\"speed\""));
}

#[test]
fn a_broken_file_is_refused() {
    let item = r#"{"id":1,"name":"Clamp.1","kind":"clamp"}"#;
    let twice = format!(r#"{{"version":1,"next_id":2,"items":[{item},{item}]}}"#);
    let refused = serde_json::from_str::<ConditionSet>(&twice)
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("already a condition with the number 1"),
        "{refused}"
    );
    let newer = r#"{"version":9,"next_id":2,"items":[]}"#;
    let refused = serde_json::from_str::<ConditionSet>(newer)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("newer version (9)"), "{refused}");
}

#[test]
fn conditions_keep_their_number_and_have_names_of_their_own() {
    let mut set = ConditionSet::default();
    let a = set.add("pressure").unwrap();
    let b = set.add("pressure").unwrap();
    assert_eq!(set.get(b).unwrap().name, "Pressure.2");
    assert_eq!(set.add("wind"), Err(ItemError::UnknownKind("wind".into())));
    let refused = set.update(b, |c| {
        c.on = false;
        c.name = "Pressure.1".into();
    });
    assert!(refused.is_err());
    assert!(set.get(b).unwrap().on, "a refused change changes nothing");
    set.update(a, |c| c.id = ConditionId(55)).unwrap();
    assert!(set.get(a).is_some());

    let copy = set.duplicate(a).unwrap();
    let order: Vec<&str> = set.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(order, ["Pressure.1", "Pressure.3", "Pressure.2"]);
    set.remove(copy).unwrap();
    assert_eq!(set.add("clamp").unwrap(), ConditionId(4));
    // A number of the document's own counter.
    let mut set = ConditionSet::default();
    set.insert(Condition::new(ConditionId(40), "Clamp.1", "clamp"))
        .unwrap();
    assert_eq!(set.add("clamp").unwrap(), ConditionId(41));
}

#[test]
fn a_selection_in_use_is_not_removed() {
    let mut selections = SelectionSet::default();
    let holes = selections.add(EntityKind::Face);
    let mut set = ConditionSet::default();
    for kind in ["clamp", "pressure", "gravity"] {
        let id = set.add(kind).unwrap();
        if kind != "gravity" {
            set.update(id, |c| c.supports = vec![Support::Selection(holes)])
                .unwrap();
        }
    }
    assert_eq!(set.users_of(holes), [ConditionId(1), ConditionId(2)]);
    let refused = selections
        .remove_unused(holes, &set.user_names(holes))
        .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "the selection is used by Clamp.1, Pressure.1"
    );
}

#[test]
fn a_condition_in_words() {
    let mut selections = SelectionSet::default();
    let holes = selections.add(EntityKind::Face);
    selections.rename(holes, "Bolt holes").unwrap();
    let make = |kind: &str, name: &str, change: &dyn Fn(&mut Condition)| {
        let mut c = Condition::new(ConditionId(1), name, kind);
        change(&mut c);
        tree_line(&c, &selections)
    };
    let faces = |ids: &[&str]| {
        ids.iter()
            .map(|i| Support::Entity(face(i)))
            .collect::<Vec<_>>()
    };
    let pressure = |c: &mut Condition| {
        c.supports = faces(&["top", "wall", "bore"]);
        c.values
            .insert("pressure".into(), Value::constant(5.0, "MPa"));
    };
    assert_eq!(
        make("pressure", "Pressure.1", &pressure),
        "Pressure.1: 5 MPa on 3 faces"
    );
    assert_eq!(
        make("pressure", "Oil", &pressure),
        "Oil: Pressure, 5 MPa on 3 faces"
    );
    let force = |c: &mut Condition| {
        c.supports = faces(&["top"]);
        c.values.insert("force".into(), Value::constant(1.2, "kN"));
        c.direction = Some(Direction::Components([0.0, 0.0, -1.0]));
        c.on = false;
    };
    assert_eq!(
        make("force", "Distributed Force.1", &force),
        "Distributed Force.1: 1.2 kN along -Z on Face top (off)"
    );
    let clamp = |c: &mut Condition| c.supports = vec![Support::Selection(holes)];
    assert_eq!(make("clamp", "Clamp.1", &clamp), "Clamp.1: on Bolt holes");
    assert_eq!(make("clamp", "Clamp.1", &|_| {}), "Clamp.1: no support");
    let held = |c: &mut Condition| {
        c.supports = faces(&["top"]);
        c.choices.insert("x".into(), HELD.into());
        c.choices.insert("z".into(), HELD.into());
    };
    assert_eq!(
        make("held_directions", "Held Directions.1", &held),
        "Held Directions.1: X, Z held on Face top"
    );
    let gravity = |c: &mut Condition| c.direction = Some(Direction::Components([0.0, 0.0, -2.0]));
    assert_eq!(
        make("gravity", "Gravity.1", &gravity),
        "Gravity.1: 9806.65 mm/s² along -Z on the whole model"
    );
    let warm = |c: &mut Condition| {
        c.supports = vec![
            Support::Entity(body("pin")),
            Support::Entity(body("bracket")),
        ];
        c.values.insert("temperature".into(), Value::formula("hot"));
    };
    assert_eq!(
        make("temperature_load", "Temperature Load.1", &warm),
        "Temperature Load.1: temperature = hot, stress-free temperature 20 °C on 2 bodies"
    );
    let up = |c: &mut Condition| {
        c.supports = faces(&["top"]);
        c.values.insert("x".into(), Value::constant(0.5, "mm"));
    };
    assert_eq!(
        make("enforced_displacement", "Enforced Displacement.1", &up),
        "Enforced Displacement.1: X 0.5 mm on Face top"
    );
}

#[test]
fn the_report_shows_defaults_and_choices() {
    let mut c = Condition::new(ConditionId(1), "Fluid", "hydrostatic_pressure");
    c.supports = vec![Support::Entity(face("wall"))];
    c.values
        .insert("density".into(), Value::constant(998.2, "kg/m³"));
    c.on = false;
    let rows = report_rows(&c, &SelectionSet::default());
    let of = |label: &str| rows.iter().find(|r| r.0 == label).map(|r| r.1.as_str());
    assert_eq!(of("Kind"), Some("Hydrostatic Pressure"));
    assert_eq!(of("State"), Some("Off, not computed"));
    assert_eq!(of("Fluid density"), Some("998.2 kg/m³"));
    assert_eq!(of("Gravity"), Some("9806.65 mm/s²"));
    let pin = Condition::new(ConditionId(2), "Pin", "bearing_load");
    let rows = report_rows(&pin, &SelectionSet::default());
    assert!(rows.contains(&("Pressure over the angle".into(), "Cosine".into())));
}

#[test]
fn numbers_have_no_idle_digits() {
    for (x, text) in [
        (0.0, "0"),
        (5.0, "5"),
        (-0.25, "-0.25"),
        (1234567.0, "1234567"),
        (0.1 + 0.2, "0.3"),
        (100.0, "100"),
        (999999.96, "1000000"),
        (2.5e9, "2.5e9"),
        (1e-7, "1e-7"),
    ] {
        assert_eq!(number(x), text);
    }
}
