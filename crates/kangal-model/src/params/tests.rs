// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameter table on a document: user parameters, relations on feature
//! numbers, evaluation order, cycles, renames, deletes and the file check.

use super::expr::FormulaError;
use super::*;
use crate::doc::{Extrusion, FeatureKind};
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
fn a_formula_drives_a_feature_number_and_follows_its_parameter() {
    let (mut doc, pad) = part();
    let h = doc
        .add_user_param(ParamKind::Length, Some("H"), 30.0)
        .unwrap();
    doc.set_formula(&length(pad), "H * 2").unwrap();
    assert_eq!(value(&doc, &length(pad)), 60.0);
    doc.set_param_value(&ParamRef::User(h), 5.0).unwrap();
    assert_eq!(value(&doc, &length(pad)), 10.0);
    assert_eq!(doc.formula_of(&length(pad)).as_deref(), Some("H * 2"));
    // A driven number refuses a plain value.
    assert!(matches!(
        doc.set_param_value(&length(pad), 1.0),
        Err(ParamError::Driven(_))
    ));
    assert!(doc.remove_formula(&length(pad)));
    assert_eq!(value(&doc, &length(pad)), 10.0, "the value stays");
    doc.set_param_value(&length(pad), 1.0).unwrap();
    assert_eq!(value(&doc, &length(pad)), 1.0);
}

#[test]
fn default_names_follow_the_kind_and_names_are_checked() {
    let (mut doc, _) = part();
    let a = doc.add_user_param(ParamKind::Length, None, 1.0).unwrap();
    let b = doc.add_user_param(ParamKind::Angle, None, 1.0).unwrap();
    let c = doc.add_user_param(ParamKind::Length, None, 1.0).unwrap();
    let names: Vec<&str> = doc
        .state
        .parameters
        .user
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, ["Length.1", "Angle.1", "Length.2"]);
    assert!(a < b && b < c);
    for bad in ["", "sin", "pi", "a\\b", "`x`", "#3"] {
        assert!(
            matches!(
                doc.add_user_param(ParamKind::Real, Some(bad), 0.0),
                Err(ParamError::BadName(_))
            ),
            "{bad:?}"
        );
    }
    assert!(matches!(
        doc.add_user_param(ParamKind::Real, Some("Length.1"), 0.0),
        Err(ParamError::NameTaken(_))
    ));
    // An integer is whole.
    let n = doc
        .add_user_param(ParamKind::Integer, Some("N"), 2.6)
        .unwrap();
    assert_eq!(value(&doc, &ParamRef::User(n)), 3.0);
}

#[test]
fn renaming_a_parameter_or_the_feature_keeps_the_formula() {
    let (mut doc, pad) = part();
    let h = doc
        .add_user_param(ParamKind::Length, Some("H"), 30.0)
        .unwrap();
    let w = doc
        .add_user_param(ParamKind::Length, Some("W"), 1.0)
        .unwrap();
    doc.set_formula(&ParamRef::User(w), "Pad.1\\FirstLimit\\Length + H")
        .unwrap();
    doc.set_formula(&length(pad), "H").unwrap();
    assert_eq!(value(&doc, &ParamRef::User(w)), 60.0);
    doc.rename_param(h, "Height").unwrap();
    doc.feature_mut(pad).unwrap().name = "Base".into();
    assert_eq!(
        doc.formula_of(&ParamRef::User(w)).as_deref(),
        Some("Base\\FirstLimit\\Length + Height")
    );
    doc.set_param_value(&ParamRef::User(h), 4.0).unwrap();
    assert_eq!(value(&doc, &ParamRef::User(w)), 8.0);
    // A name with a space is written in backquotes and read back.
    doc.rename_param(h, "base height").unwrap();
    assert_eq!(
        doc.formula_of(&length(pad)).as_deref(),
        Some("`base height`")
    );
    doc.set_formula(&length(pad), "`base height` * 3").unwrap();
    assert_eq!(value(&doc, &length(pad)), 12.0);
    // A path with the body in front is understood too.
    doc.set_formula(&ParamRef::User(w), "PartBody\\Base\\FirstLimit\\Length / 2")
        .unwrap();
    assert_eq!(value(&doc, &ParamRef::User(w)), 6.0);
}

#[test]
fn cycles_dimension_errors_and_unknown_names_are_refused_with_the_reason() {
    let (mut doc, pad) = part();
    let a = doc
        .add_user_param(ParamKind::Length, Some("A"), 1.0)
        .unwrap();
    let b = doc
        .add_user_param(ParamKind::Length, Some("B"), 2.0)
        .unwrap();
    doc.set_formula(&ParamRef::User(a), "B + 1").unwrap();
    let e = doc.set_formula(&ParamRef::User(b), "A * 2").unwrap_err();
    assert!(
        matches!(e, ParamError::Formula(FormulaError::Cycle(_))),
        "{e:?}"
    );
    let e = doc.set_formula(&ParamRef::User(b), "B + 1").unwrap_err();
    assert!(
        matches!(e, ParamError::Formula(FormulaError::Cycle(_))),
        "{e:?}"
    );
    let e = doc.set_formula(&length(pad), "30deg").unwrap_err();
    assert!(matches!(
        e,
        ParamError::Formula(FormulaError::Result { .. })
    ));
    let e = doc.set_formula(&length(pad), "Q * 2").unwrap_err();
    assert_eq!(
        e,
        ParamError::Formula(FormulaError::UnknownName("Q".into()))
    );
    // Nothing was stored by the refusals.
    assert_eq!(doc.state.parameters.relations.len(), 1);
}

#[test]
fn relations_are_evaluated_in_dependency_order_not_list_order() {
    let (mut doc, pad) = part();
    let a = doc
        .add_user_param(ParamKind::Length, Some("A"), 1.0)
        .unwrap();
    let b = doc
        .add_user_param(ParamKind::Length, Some("B"), 0.0)
        .unwrap();
    // The pad reads B before B's own formula is made.
    doc.set_formula(&length(pad), "B + 1").unwrap();
    doc.set_formula(&ParamRef::User(b), "A * 10").unwrap();
    assert_eq!(value(&doc, &length(pad)), 11.0);
    doc.set_param_value(&ParamRef::User(a), 2.0).unwrap();
    assert_eq!(value(&doc, &ParamRef::User(b)), 20.0);
    assert_eq!(value(&doc, &length(pad)), 21.0);
}

#[test]
fn deleting_a_parameter_takes_the_formulas_that_use_it() {
    let (mut doc, pad) = part();
    let a = doc
        .add_user_param(ParamKind::Length, Some("A"), 4.0)
        .unwrap();
    let b = doc
        .add_user_param(ParamKind::Length, Some("B"), 4.0)
        .unwrap();
    doc.set_formula(&length(pad), "A").unwrap();
    doc.set_formula(&ParamRef::User(a), "B * 2").unwrap();
    doc.delete_param(b).unwrap();
    assert!(doc
        .state
        .parameters
        .relation_of(&ParamRef::User(a))
        .is_none());
    assert!(doc.state.parameters.relation_of(&length(pad)).is_some());
    doc.delete_param(a).unwrap();
    assert!(doc.state.parameters.relations.is_empty());
    assert_eq!(value(&doc, &length(pad)), 8.0);
}

#[test]
fn deleting_a_feature_takes_the_formulas_on_its_numbers() {
    let (mut doc, pad) = part();
    let w = doc
        .add_user_param(ParamKind::Length, Some("W"), 4.0)
        .unwrap();
    doc.set_formula(&length(pad), "W").unwrap();
    doc.set_formula(&ParamRef::User(w), "1 + 2").unwrap();
    let reader = doc
        .add_user_param(ParamKind::Length, Some("R"), 0.0)
        .unwrap();
    doc.set_formula(&ParamRef::User(reader), "Pad.1\\FirstLimit\\Offset + 1")
        .unwrap();
    // Without its children: the formula that reads it stays, broken.
    doc.delete_with(pad, false);
    assert_eq!(doc.state.parameters.relations.len(), 2);
    let errors = doc.relation_errors();
    assert_eq!(errors.len(), 1);
    assert!(matches!(errors[0].1, FormulaError::Missing(_)));
    assert!(doc.check().is_ok(), "a broken reference is no file error");
}

#[test]
fn the_check_finds_dangling_ids_and_two_relations_on_one_target() {
    let (mut doc, pad) = part();
    let a = doc
        .add_user_param(ParamKind::Length, Some("A"), 4.0)
        .unwrap();
    doc.set_formula(&length(pad), "A").unwrap();
    assert!(doc.check().is_ok());
    let mut bad = doc.clone();
    bad.state.parameters.relations[0].formula = "{u:77}".into();
    assert!(matches!(
        bad.check(),
        Err(crate::doc::Problem::BadRelation(_))
    ));
    let mut bad = doc.clone();
    let mut twice = bad.state.parameters.relations[0].clone();
    twice.id = ParamId(50);
    bad.state.parameters.next_id = 51;
    bad.state.parameters.relations.push(twice);
    assert!(matches!(
        bad.check(),
        Err(crate::doc::Problem::BadRelation(_))
    ));
    let mut bad = doc.clone();
    bad.state.parameters.user[0].id = ParamId(99);
    assert_eq!(bad.check(), Err(crate::doc::Problem::BadParameter(99)));
    let mut bad = doc.clone();
    bad.state.parameters.relations[0].formula = "A + ".into();
    assert!(bad.check().is_err());
    let _ = a;
}

#[test]
fn the_table_survives_a_save_and_a_file_without_it_reads_empty() {
    let (mut doc, pad) = part();
    doc.add_user_param(ParamKind::Angle, Some("Tilt"), 0.5)
        .unwrap();
    doc.set_formula(&length(pad), "Tilt * 0 + 15").unwrap_err();
    doc.set_formula(&length(pad), "15 + 0mm * sin(Tilt)")
        .unwrap();
    let text = doc.to_json_at(None);
    let back = Document::from_json(&text).unwrap();
    assert_eq!(back.state.parameters, doc.state.parameters);
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["version"], crate::doc::FORMAT_VERSION);
    assert_eq!(
        v["document"]["parameters"]["relations"][0]["formula"],
        "15 + 0mm * sin({u:1})"
    );
    let empty = Document::new().to_json_at(None);
    let v: serde_json::Value = serde_json::from_str(&empty).unwrap();
    assert!(v["document"].get("parameters").is_none());
}

#[test]
fn rows_list_user_parameters_then_every_feature_number() {
    let (mut doc, pad) = part();
    doc.add_user_param(ParamKind::Real, Some("k"), 2.0).unwrap();
    doc.set_formula(&length(pad), "k * 10").unwrap();
    let rows = doc.param_rows();
    assert_eq!(rows[0].name, "k");
    assert!(rows[0].user);
    let row = rows
        .iter()
        .find(|r| r.name == "Pad.1\\FirstLimit\\Length")
        .unwrap();
    assert_eq!(row.value, 20.0);
    assert_eq!(row.relation.as_ref().unwrap().1, "k * 10");
    assert!(rows.iter().any(|r| r.name == "Pad.1\\SecondLimit\\Offset"));
}

/// A value typed into the Sketcher value bar may name parameters: they are read
/// at their values now, nothing is kept.
#[test]
fn a_typed_value_reads_parameters_by_name() {
    let (mut doc, pad) = part();
    doc.add_user_param(ParamKind::Length, Some("W"), 40.0)
        .unwrap();
    let f = BareUnits::FORMULA;
    assert_eq!(doc.typed_value(ParamKind::Length, "W / 4", f), Ok(10.0));
    assert_eq!(doc.typed_value(ParamKind::Length, "2 * 5mm", f), Ok(10.0));
    assert_eq!(doc.typed_value(ParamKind::Length, "W / 4 + 2", f), Ok(12.0));
    assert!(doc.typed_value(ParamKind::Length, "Q / 4", f).is_err());
    // An angle from a length is refused.
    assert!(doc.typed_value(ParamKind::Angle, "W", f).is_err());
    // Nothing was kept on the document.
    assert!(doc.formula_of(&length(pad)).is_none());
    assert_eq!(doc.state.parameters.relations.len(), 0);
}
