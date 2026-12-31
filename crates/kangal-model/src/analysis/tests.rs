// SPDX-License-Identifier: AGPL-3.0-or-later
//! The analysis document on its own: ids, what a removal takes along, the
//! checks of a file and the links between studies.

use super::graph::check_inputs;
use super::*;
use crate::doc::Document;

/// A static case and `more` cases on its mesh.
fn cases(more: usize) -> Analysis {
    let mut a = Analysis::with_static_case();
    let mesh = a.meshes[0].id;
    for _ in 0..more {
        a.add_study(StudyKind::Static, mesh, None);
    }
    a
}

fn take(a: &mut Analysis, to: usize, from: ItemId, what: &str) {
    a.studies[to].inputs.push(Input::new(from, what));
}

/// What reading a file with `a` in it says; `None` when it opens.
fn refusal(a: &Analysis) -> Option<String> {
    let mut doc = Document::new_analysis("A".into());
    doc.state.analysis = Some(a.clone().into());
    let read = Document::read(&doc.to_json_at(None));
    read.err().map(|e| format!("{e:?}"))
}

#[test]
fn ids_are_never_given_twice() {
    let mut a = cases(1);
    let gone = a.studies[1].id;
    let next = a.next_id;
    assert!(a.remove(&[gone]));
    assert_eq!(a.next_id, next);
    let mesh = a.meshes[0].id;
    let new = a.add_study(StudyKind::Static, mesh, None);
    assert!(new >= next);
    assert_eq!(a.study(new).unwrap().name, "Static.3");
    assert_eq!(refusal(&a), None);
}

#[test]
fn every_study_can_go_and_what_nothing_uses_goes() {
    let mut a = cases(0);
    let only = a.studies[0].id;
    a.set_material(only, crate::material::builtin("Steel"));
    assert_eq!(a.materials.len(), 1);
    let mesh = a.meshes[0].id;
    let second = a.add_study(StudyKind::Frequency { modes: 3 }, mesh, None);
    assert!(a.remove(&[only]));
    assert_eq!(a.studies.len(), 1);
    assert!(a.materials.is_empty(), "no study uses it now");
    assert_eq!(a.meshes.len(), 1, "the other study does");
    assert!(a.remove(&[second]));
    assert!(a.studies.is_empty());
    assert_eq!(a.meshes.len(), 1, "a mesh stays for the next study");
    assert_eq!(refusal(&a), None);
}

#[test]
fn a_material_is_shared_by_the_studies_that_had_the_same() {
    let mut a = cases(1);
    let [first, second] = [a.studies[0].id, a.studies[1].id];
    a.set_material(first, crate::material::builtin("Steel"));
    a.set_material(second, crate::material::builtin("Aluminium 6061-T6"));
    assert_eq!(a.materials.len(), 1);
    let of = |a: &Analysis, id| {
        let study = a.study(id).unwrap();
        a.material_of(study).map(|m| m.name.clone())
    };
    assert_eq!(of(&a, first), of(&a, second));
    a.set_material(second, None);
    assert_eq!(of(&a, first), None);
    assert!(a.materials.is_empty());
}

#[test]
fn broken_references_are_refused_with_their_reason() {
    let refused = |change: &dyn Fn(&mut Analysis), why: &str| {
        let mut a = cases(1);
        change(&mut a);
        let said = refusal(&a).unwrap_or_default();
        assert!(said.contains(why), "{why}: {said}");
    };
    refused(&|a| a.studies[1].mesh = 99, "err_ana_unknown_mesh");
    refused(
        &|a| a.studies[1].material = Some(99),
        "err_ana_unknown_material",
    );
    refused(&|a| a.meshes.clear(), "err_ana_file");
    refused(&|a| a.studies[1].id = a.studies[0].id, "err_ana_file");
    refused(&|a| a.next_id = 2, "err_ana_file");
    refused(&|a| a.next_id = ItemId::MAX, "err_ana_file");
    refused(
        &|a| a.studies[1].kind = StudyKind::Frequency { modes: 0 },
        "err_ana_file",
    );
    // Its sensors are those of a static case.
    refused(
        &|a| a.studies[1].kind = StudyKind::Frequency { modes: 5 },
        "err_ana_file",
    );
    refused(&|a| take(a, 1, 99, "displacement"), "err_ana_input_unknown");
    // A known study, but a result no study takes: not left out silently.
    refused(
        &|a| {
            let from = a.studies[0].id;
            take(a, 1, from, "displacement");
        },
        "err_ana_input_kind",
    );
}

/// A combined case takes whole solutions, of cases with stresses on its own
/// mesh and nothing else; nothing else takes one.
#[test]
fn only_a_combined_case_takes_solutions_and_only_on_its_mesh() {
    let combined = || {
        let mut a = cases(1);
        let mesh = a.meshes[0].id;
        a.add_study(StudyKind::Combined, mesh, None);
        let [first, second] = [a.studies[0].id, a.studies[1].id];
        take(&mut a, 2, first, SOLUTION);
        take(&mut a, 2, second, SOLUTION);
        a.studies[2].inputs[1].factor = -0.5;
        a
    };
    assert_eq!(refusal(&combined()), None);
    let refused = |change: &dyn Fn(&mut Analysis), why: &str| {
        let mut a = combined();
        change(&mut a);
        let said = refusal(&a).unwrap_or_default();
        assert!(said.contains(why), "{why}: {said}");
    };
    // Its nodes are others than those of the sum.
    refused(
        &|a| a.studies[0].refine = Some(Refinement::USUAL),
        "err_ana_input_kind",
    );
    refused(
        &|a| {
            let mut other = a.meshes[0].clone();
            other.id = a.next_id;
            a.next_id += 1;
            a.studies[1].mesh = other.id;
            a.meshes.push(other);
        },
        "err_ana_input_kind",
    );
    refused(
        &|a| {
            let from = a.studies[0].id;
            take(a, 1, from, SOLUTION);
        },
        "err_ana_input_kind",
    );
    refused(
        &|a| a.studies[2].refine = Some(Refinement::USUAL),
        "err_ana_file",
    );
    // The cases it is made of stay.
    let mut a = combined();
    let first = a.studies[0].id;
    assert!(!a.can_remove_study(first));
    assert!(!a.remove(&[first]));
}

#[test]
fn values_that_mean_nothing_are_refused() {
    let push = |r: Option<Restraint>, l: Option<Load>, detail: MeshDetail| {
        let mut a = cases(0);
        a.meshes[0].detail = detail;
        if let Some(what) = r {
            let (id, name) = a.name_new(what.base());
            let supports = Vec::new();
            a.studies[0].restraints.push(Item {
                id,
                name,
                supports,
                groups: Vec::new(),
                what,
                over_time: Vec::new(),
                rows: Vec::new(),
                varies: None,
            });
        }
        if let Some(what) = l {
            let (id, name) = a.name_new(what.base());
            let supports = Vec::new();
            a.studies[0].loads.push(Item {
                id,
                name,
                supports,
                groups: Vec::new(),
                what,
                over_time: Vec::new(),
                rows: Vec::new(),
                varies: None,
            });
        }
        refusal(&a)
    };
    let usual = MeshDetail::default();
    assert_eq!(push(None, None, usual), None);
    let soft = |across| Restraint::Elastic { across, along: 0.0 };
    assert_eq!(push(Some(soft(5.0)), None, usual), None);
    assert!(push(Some(soft(-5.0)), None, usual).is_some());
    let water = |up| Load::Liquid {
        density: 1000.0,
        level: 0.0,
        up,
    };
    assert_eq!(push(None, Some(water([0.0, 0.0, 1.0])), usual), None);
    assert!(push(None, Some(water([0.0; 3])), usual).is_some());
    for wrong in [
        MeshDetail {
            growth: Some(0.5),
            ..usual
        },
        MeshDetail {
            across: Some(0),
            ..usual
        },
        MeshDetail {
            min_size: Some(-1.0),
            ..usual
        },
        MeshDetail {
            per_circle: Some(1),
            ..usual
        },
    ] {
        assert!(push(None, None, wrong).is_some(), "{wrong:?}");
    }
}

#[test]
fn the_inputs_of_studies_form_no_circle() {
    let mut a = cases(2);
    for s in &mut a.studies[1..] {
        s.kind = StudyKind::Combined;
    }
    let ids: Vec<ItemId> = a.studies.iter().map(|s| s.id).collect();
    // 0 -> 1 -> 2, and 0 -> 2: a graph, not a circle.
    take(&mut a, 1, ids[0], SOLUTION);
    take(&mut a, 2, ids[1], SOLUTION);
    take(&mut a, 2, ids[0], SOLUTION);
    assert_eq!(check_inputs(&a.studies), Ok(()));
    let mut closed = a.clone();
    take(&mut closed, 0, ids[2], SOLUTION);
    let said = check_inputs(&closed.studies).unwrap_err();
    assert_eq!(said.0, "err_ana_input_cycle");
    let mut own = cases(0);
    let id = own.studies[0].id;
    take(&mut own, 0, id, SOLUTION);
    let said = check_inputs(&own.studies).unwrap_err();
    assert_eq!(said, ("err_ana_input_cycle", "Static.1".into()));
    // A study whose result goes into another one stays.
    assert!(!a.can_remove_study(ids[0]));
    assert!(a.can_remove_study(ids[2]));
}

/// Whoever reads a result by its description gets the numbers the solution
/// has, and names that are there once.
#[test]
fn every_kind_says_what_it_gives() {
    for kind in StudyKind::all_new() {
        let gives = kind.about().gives;
        assert!(!gives.numbers.is_empty());
        // Without the mesh of the bodies there may be numbers and tables alone.
        let charts = kind.form().map_or(0, |f| f.of.charts.len());
        let has_mesh = kind.about().basis == super::kinds::Basis::Mesh;
        let shows = !gives.fields.is_empty() || charts > 0;
        assert!(shows || !has_mesh, "{}", kind.base());
        for (i, g) in gives.numbers.iter().enumerate() {
            assert!(gives.numbers[..i].iter().all(|other| other.id != g.id));
        }
    }
    let mut a = Analysis::with_static_case();
    let study = &mut a.studies[0];
    assert_eq!(study.number("max_von_mises"), None);
    let values = Values::Static(StaticValues {
        max_von_mises: 45.5,
        reaction: [1.0, 2.0, 3.0],
        ..StaticValues::default()
    });
    study.solution = Some(Solution::new("0".into(), 10, 5, values));
    assert_eq!(study.number("max_von_mises"), Some(vec![45.5]));
    assert_eq!(study.number("reaction"), Some(vec![1.0, 2.0, 3.0]));
    assert_eq!(study.number("energy"), None);
    assert_eq!(study.number("frequencies"), None);
}

#[test]
fn members_of_a_later_version_are_written_back() {
    let mut doc = Document::new_analysis("A".into());
    let mut file: serde_json::Value = serde_json::from_str(&doc.to_json_at(None)).unwrap();
    file["document"]["later"] = serde_json::json!({"kept": [1, 2.5]});
    doc = Document::read(&file.to_string()).unwrap();
    let again: serde_json::Value = serde_json::from_str(&doc.to_json_at(None)).unwrap();
    assert_eq!(again["document"], file["document"]);
}

#[test]
fn stresses_that_stay_are_never_multiplied() {
    let mut a = cases(1);
    let printed = a.studies[0].id;
    take(&mut a, 1, printed, RESIDUAL);
    let [plain, holds] = [&a.studies[0], &a.studies[1]];
    assert!(plain.stress_follows_loads() && !holds.stress_follows_loads());
    let mut met = 0;
    for kind in StudyKind::all_new() {
        for feed in kind.about().feeds {
            if feed.choice == FeedChoice::Factor && (feed.from)(plain) {
                assert!(!(feed.from)(holds), "{} of {:?}", feed.what, kind);
                met += 1;
            }
        }
    }
    assert!(met >= 5, "{met}: combined, fatigue, crack, creep and weld");
}

/// A frequency case cannot use a pressure: copying names it, and one that got
/// into a study otherwise is named by the study.
#[test]
fn a_study_names_the_conditions_it_cannot_take() {
    let mut a = cases(0);
    let (from, mesh) = (a.studies[0].id, a.meshes[0].id);
    fn item<T>(id: ItemId, name: &str, what: T) -> Item<T> {
        Item {
            id,
            name: name.to_owned(),
            supports: Vec::new(),
            groups: Vec::new(),
            what,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        }
    }
    let study = a.study_mut(from).unwrap();
    (study.restraints).push(item(901, "Clamp.1", Restraint::Clamp));
    (study.loads).push(item(902, "Pressure.1", Load::Pressure(1.0)));
    let to = a.add_study(StudyKind::Frequency { modes: 3 }, mesh, None);
    assert_eq!(a.copy_conditions(from, to), ["Pressure.1"]);
    assert_eq!(a.study(to).unwrap().not_taken().count(), 0);
    let loads = a.study(from).unwrap().loads.clone();
    a.study_mut(to).unwrap().loads = loads;
    let names: Vec<_> = a.study(to).unwrap().not_taken().map(|i| i.name).collect();
    assert_eq!(names, ["Pressure.1"]);
}

/// To accept a pick again, or to pick the same face anew, changes only what
/// it says of the face.
#[test]
fn what_a_pick_says_of_its_face_is_part_of_the_analysis() {
    use crate::naming::{FaceName, Role, Seen, SeenKind};
    let bare = Support {
        component: Vec::new(),
        body: crate::doc::FeatureId(4),
        face: FaceName::new(
            crate::doc::FeatureId(3),
            Role::Side,
            crate::sketch::ElementId(1),
            2,
        ),
        label: "Side.1[2]".into(),
        edge: None,
    };
    let seen = |x: f64| {
        let mut s = bare.clone();
        s.face.seen = Some(Seen {
            kind: SeenKind::Plane,
            at: [x, 0.0, 0.0],
            dir: [1.0, 0.0, 0.0],
            radius: 0.0,
            size: 40.0,
            of: 3,
            alike: 2,
            made: 0,
        });
        s
    };
    assert!(bare != seen(1.0) && seen(1.0) != seen(2.0));
    assert_eq!(seen(1.0), seen(1.0));
    assert!(bare.is_same(&seen(1.0)));
}
