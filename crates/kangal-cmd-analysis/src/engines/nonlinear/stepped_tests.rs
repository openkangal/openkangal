// SPDX-License-Identifier: AGPL-3.0-or-later
//! A table of steps as stages of the engine.

use super::*;
use crate::analysis::{
    Analysis, Item, Load, Loading, Motion, PointHold, Restraint, StepChange, StudyKind, Way,
};

const FIRST_BOLT: ItemId = 101;
const SECOND_BOLT: ItemId = 102;
const TENSION: f64 = 20_000.0;

/// A study with one load and these steps.
fn study(steps: Vec<LoadStep>) -> (Study, ItemId) {
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let asked = Loading {
        way: Way::Steps,
        ..Loading::USUAL
    };
    let id = a.add_study(StudyKind::Nonlinear(asked), mesh, None);
    let mut study = a.study(id).unwrap().clone();
    study.steps = steps;
    let load = 50;
    study.loads.push(Item {
        id: load,
        name: "Pressure.1".into(),
        supports: Vec::new(),
        groups: Vec::new(),
        what: Load::Pressure(2.0),
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    });
    (study, load)
}

const BODIES: [ItemId; 2] = [201, 202];

fn warm(_: usize, celsius: f64) -> Result<f64, String> {
    Ok(1e-5 * (celsius - 20.0))
}

fn made(bolts: &[(ItemId, Option<f64>)]) -> Made<'static> {
    Made {
        bolts: bolts.to_vec(),
        bodies: &BODIES,
        connections: &[FIRST_BOLT, SECOND_BOLT],
        warm: &warm,
    }
}

fn step(name: &str, cells: &[(ItemId, f64)]) -> LoadStep {
    let mut out = LoadStep::new(name.into());
    cells.iter().for_each(|c| out.set(c.0, Some(c.1)));
    out
}

#[test]
fn each_load_and_bolt_goes_its_own_way() {
    let (mut study, load) = study(Vec::new());
    let bolts = [(FIRST_BOLT, Some(TENSION)), (SECOND_BOLT, Some(TENSION))];
    let mut press = step("Press", &[(load, 3.0)]);
    press.kept = 2;
    study.steps = vec![
        step("First bolt", &[(FIRST_BOLT, 1.0)]),
        step("Second bolt", &[(SECOND_BOLT, 0.5)]),
        press,
        step("Loosen", &[(FIRST_BOLT, 0.0), (load, 1.0)]),
        LoadStep::new("Rest".into()),
    ];
    let made = stages(&study, 1, &made(&bolts)).unwrap();
    let pulls: Vec<_> = made.stages.iter().map(|s| s.pulls.clone()).collect();
    assert_eq!(pulls[0], [Some(TENSION), Some(0.0)]);
    assert_eq!(pulls[1], [None, Some(0.5 * TENSION)]);
    assert_eq!(pulls[2], [None, None]);
    assert_eq!(pulls[4], [Some(0.0), None]);
    assert_eq!(pulls[5], [Some(0.0), None], "it stays loose");
    let loads: Vec<f64> = made.stages.iter().map(|s| s.loads[0]).collect();
    assert_eq!(loads, [0.0, 0.0, 1.5, 3.0, 1.0, 1.0]);
    assert_eq!(made.ends, [1.0, 2.0, 2.5, 3.0, 4.0, 5.0]);
    let pauses: Vec<bool> = made.stages.iter().map(|s| s.pause).collect();
    assert_eq!(pauses, [true, true, false, true, true, true]);
}

#[test]
fn a_bolt_no_step_names_is_tightened_before_the_first() {
    let (mut study, load) = study(Vec::new());
    study.steps = vec![step("Press", &[(load, 1.0)])];
    let made = stages(&study, 1, &made(&[(FIRST_BOLT, Some(TENSION))])).unwrap();
    assert_eq!(made.stages.len(), 2);
    assert_eq!(made.stages[0].pulls, [Some(TENSION)]);
    assert_eq!(made.stages[1].pulls, [None]);
    assert_eq!(made.ends, [0.0, 1.0]);
}

#[test]
fn what_no_step_names_is_refused() {
    let (mut study, load) = study(Vec::new());
    assert!(stages(&study, 1, &made(&[])).is_err(), "no steps");
    study.steps = vec![LoadStep::new("Rest".into())];
    assert!(
        stages(&study, 1, &made(&[])).is_err(),
        "the load is in none"
    );
    study.steps = vec![step("Press", &[(load, 1.0)])];
    assert!(stages(&study, 1, &made(&[])).is_ok());
    assert!(
        stages(&study, 2, &made(&[])).is_err(),
        "what comes in is in none"
    );
    study.steps[0].set(StepCell::GIVEN, Some(1.0));
    assert_eq!(
        stages(&study, 2, &made(&[])).unwrap().stages[0].loads,
        [1.0, 1.0]
    );
}

/// A body that first comes is not there before; it comes over all the states
/// of its step, and steps without a change stay with what is there.
#[test]
fn what_comes_and_goes_is_told_stage_by_stage() {
    let (mut study, load) = study(Vec::new());
    let change = |item, there, free_at| StepChange {
        item,
        there,
        free_at,
    };
    let mut bead = LoadStep::new("Bead".into());
    bead.set_change(202, Some(change(202, true, Some(1020.0))));
    bead.kept = 2;
    let mut off = LoadStep::new("Off".into());
    off.set_change(202, Some(change(202, false, None)));
    study.steps = vec![
        step("Press", &[(load, 1.0)]),
        bead,
        step("More", &[(load, 2.0)]),
        off,
    ];
    let own = stages(&study, 1, &made(&[])).unwrap();
    let there: Vec<usize> = own.stages.iter().map(|s| s.there).collect();
    assert_eq!(there, [0, 1, 1, 1, 2]);
    let comes: Vec<f64> = own.stages.iter().map(|s| s.comes).collect();
    assert_eq!(comes, [1.0, 0.5, 1.0, 1.0, 1.0]);
    let bodies: Vec<_> = own.present.iter().map(|p| p.bodies.clone()).collect();
    assert_eq!(bodies, [[true, false], [true, true], [true, false]]);
    let cold = own.present[1].free_at[1].unwrap();
    assert!((cold - 0.01).abs() < 1e-12);
    let skins = || [0..4, 4..6].into_iter();
    assert_eq!(hidden(&own.present, &own.stages, 0, skins()), [4, 5]);
    assert!(hidden(&own.present, &own.stages, 1, skins()).is_empty());
    // Something that takes no part.
    study.steps[0].set_change(999, Some(change(999, true, None)));
    assert!(stages(&study, 1, &made(&[])).is_err());
}

/// A support from a point is a joint behind the others for the engine: it stays
/// while the faces held beside it are let go.
#[test]
fn what_holds_from_a_point_stays() {
    let (mut study, load) = study(Vec::new());
    let restraint = |id, what| Item {
        id,
        name: format!("Support.{id}"),
        supports: Vec::new(),
        groups: Vec::new(),
        what,
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    };
    let mut hold = PointHold::default();
    hold.motions[0] = Motion::Driven(0.5);
    study.restraints = vec![
        restraint(301, Restraint::Point(hold)),
        restraint(302, Restraint::Clamp),
    ];
    let go = |item| StepChange {
        item,
        there: false,
        free_at: None,
    };
    let mut press = step("Press", &[(load, 1.0)]);
    study.steps = vec![press.clone()];
    assert!(stages(&study, 1, &made(&[])).is_err(), "nothing moves it");
    press.moved = Some(1.0);
    press.set_change(302, Some(go(302)));
    study.steps = vec![press.clone()];
    let own = stages(&study, 1, &made(&[])).unwrap();
    assert_eq!(own.present[1].joints, [true; 3]);
    assert_eq!(own.present[1].restraints, [false]);
    press.set_change(301, Some(go(301)));
    study.steps = vec![press];
    assert!(stages(&study, 1, &made(&[])).is_err(), "it cannot go");
}
