// SPDX-License-Identifier: AGPL-3.0-or-later
//! What leads back between studies: joining, cutting, order, files.

use super::*;
use crate::analysis::{Filled, ALTERNATING, LOSSES, SOLUTION};
use crate::doc::Document;

/// A field and the heat it makes: their ids, and that of a static case.
fn heated() -> (Analysis, [ItemId; 3]) {
    let mut a = Analysis::with_static_case();
    let rest = a.studies[0].id;
    let mesh = a.meshes[0].id;
    let field = StudyKind::Form(Filled::usual(&ALTERNATING));
    let field = a.add_study(field, mesh, None);
    let heat = a.add_study(StudyKind::HeatSteady, mesh, None);
    a.join(field, heat, LOSSES).unwrap();
    (a, [field, heat, rest])
}

#[test]
fn temperatures_come_back_into_what_made_them() {
    let (mut a, [field, heat, rest]) = heated();
    assert_eq!(a.ring_of(heat), [heat]);
    let can: Vec<&str> = a
        .joins(heat, field)
        .unwrap()
        .iter()
        .map(|f| f.what)
        .collect();
    assert_eq!(can, [TEMPERATURE]);
    a.join(heat, field, TEMPERATURE).unwrap();
    let own = a.study(field).unwrap();
    assert!(own.inputs.is_empty(), "the links make no circle");
    assert_eq!(own.back, [Back::new(heat, TEMPERATURE)]);
    assert_eq!(a.links_hold(), Ok(()));
    assert_eq!(a.joins(heat, field).unwrap_err(), "err_ana_join_there");
    // The field first, whichever is asked for, and both always.
    for id in [field, heat] {
        assert_eq!(a.ring_of(id), [field, heat]);
        assert_eq!(a.with_inputs(&[id]), [field, heat]);
    }
    assert_eq!(a.ring_of(rest), [rest]);
    // A static case has nothing that could.
    assert!(a.leads_back(rest, field).is_empty());
    assert!(a.without_back().studies.iter().all(|s| s.back.is_empty()));
}

#[test]
fn it_goes_with_the_way_there() {
    let (mut a, [field, heat, _]) = heated();
    a.join(heat, field, TEMPERATURE).unwrap();
    let whole = a.clone();
    a.part(heat, field, TEMPERATURE);
    assert!(a.study(field).unwrap().back.is_empty());
    let mut a = whole.clone();
    a.part(field, heat, LOSSES);
    assert!(a.study(field).unwrap().back.is_empty());
    let mut a = whole.clone();
    a.set_inputs(heat, Vec::new()).unwrap();
    assert!(a.study(field).unwrap().back.is_empty());
    let mut a = whole;
    assert!(a.remove(&[heat]));
    assert!(a.study(field).unwrap().back.is_empty());
}

#[test]
fn a_file_keeps_it_and_says_what_is_wrong() {
    let (mut a, [field, heat, _]) = heated();
    let back = Back {
        limit: 0.01,
        way: BackWay::Part,
        part: 0.25,
        ..Back::new(heat, TEMPERATURE)
    };
    a.answer(field, back.clone()).unwrap();
    let read = |a: &Analysis| {
        let mut doc = Document::new_analysis("A".into());
        doc.state.analysis = Some(a.clone().into());
        Document::read(&doc.to_json_at(None))
    };
    let again = read(&a).unwrap();
    let own = again.analysis().unwrap().study(field).unwrap().back.clone();
    assert_eq!(own, [back]);
    let refused = |change: &dyn Fn(&mut Study)| {
        let mut a = a.clone();
        change(a.study_mut(field).unwrap());
        let why = read(&a).err().map(|e| format!("{e:?}"));
        assert!(why.unwrap_or_default().contains("err_ana_back_kind"));
    };
    refused(&|s| s.back[0].limit = 0.0);
    refused(&|s| s.back[0].most = 1);
    refused(&|s| s.back[0].what = SOLUTION.into());
    refused(&|s| s.back[0].from = 1_000);
    refused(&|s| s.back.push(s.back[0].clone()));
    let mut bad = Back::new(heat, TEMPERATURE);
    bad.part = 0.0;
    assert_eq!(a.answer(field, bad), Err("err_ana_back_values"));
}
