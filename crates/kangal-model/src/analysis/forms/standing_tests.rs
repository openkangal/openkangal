// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of which studies take what a part carries.

use super::*;
use crate::analysis::{load_forms, Analysis, Filled, StudyKind};

fn usual(form: &'static LoadForm) -> Load {
    Load::Form(Filled::usual(form))
}

#[test]
fn only_studies_that_count_them_take_them() {
    let [mass, free, along] = [&CARRIED_MASS, &FREE_PART, &PRESSURE_ALONG].map(usual);
    let frequency = StudyKind::Frequency {
        modes: StudyKind::MODES,
    };
    let takes = |kind, load: &Load| taken_by(kind, load) == Some(true);
    let pair = usual(&FORCE_PAIR);
    for load in [&mass, &free, &along, &pair] {
        assert!(takes(StudyKind::Static, load));
    }
    assert!(takes(frequency, &mass) && !takes(frequency, &free) && !takes(frequency, &along));
    assert!(!takes(StudyKind::HeatSteady, &mass));
    assert_eq!(taken_by(StudyKind::Static, &Load::Pressure(1.0)), None);
    // Of the described kinds only the one that weighs a shape has it.
    for kind in StudyKind::all_new().filter(|k| k.form().is_some()) {
        let shaped = kind
            .form()
            .is_some_and(|f| f.of.id == crate::analysis::SHAPE.id);
        assert_eq!(takes(kind, &mass), shaped, "{}", kind.base());
        assert!(!takes(kind, &free), "{}", kind.base());
    }
}

#[test]
fn a_mass_and_a_free_part_load_nothing() {
    let mut a = Analysis::with_static_case();
    let item = |id, what| Item {
        id,
        name: format!("Load {id}"),
        supports: Vec::new(),
        groups: Vec::new(),
        what,
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    };
    let study = &mut a.studies[0];
    study.loads = vec![item(50, usual(&CARRIED_MASS)), item(51, usual(&FREE_PART))];
    assert!(study.is_let_free());
    assert_eq!(study.acting_loads().count(), 0);
    assert_eq!(study.not_taken().count(), 0);
    // A pressure of nothing says so; a mass of nothing too.
    assert!(usual(&PRESSURE_ALONG).is_zero() && !usual(&CARRIED_MASS).is_zero());
}

/// A file names a load by its id, and a form with its settings comes back.
#[test]
fn they_are_found_by_their_names_in_files() {
    for form in [&CARRIED_MASS, &FREE_PART, &PRESSURE_ALONG, &FORCE_PAIR] {
        assert_eq!(load_forms().filter(|f| f.id == form.id).count(), 1);
        let load = usual(form);
        let text = serde_json::to_string(&load).unwrap();
        assert_eq!(serde_json::from_str::<Load>(&text).unwrap(), load, "{text}");
    }
}
