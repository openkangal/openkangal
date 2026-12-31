// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weld Fatigue study in the window (docs/design/weld-fatigue.md): a plate
//! with a block welded across it, pulled along.

use crate::analysis::Weight;
use crate::bars::{analyse, clamp, press};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::fatigue_tests::edit;
use crate::results_tests::set_choice;
use crate::rings::{number, solved};
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// The bar of the other tests, 120 by 20 by 10, with a block of 10 on the
/// middle of it.
fn plate() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let bar = rectangle(DVec2::ZERO, DVec2::new(120.0, 20.0));
    pad(&mut ws, false, bar, 10.0);
    let block = rectangle(DVec2::new(50.0, 0.0), DVec2::new(60.0, 20.0));
    pad(&mut ws, true, block, 10.0);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(4.0));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    // 100 MPa in the plate.
    press(&mut ws, -20_000.0);
    solve(&mut ws);
    ws
}

#[test]
fn a_toe_is_judged_by_its_class() {
    let mut ws = plate();
    assert!(ws.disabled_reason("ana_weld_toe").is_some());
    assert!(begin_study(&mut ws, "ana_case_weld_fatigue"));
    number(&mut ws, "f_ana_toe_safety", 1.0);
    ws.ok();
    accepted(&ws);
    // On the far side of the block, the top of the plate first.
    assert!(ws.run("ana_weld_toe"));
    click_at(&mut ws, DVec3::new(90.0, 10.0, 10.0), DVec3::Z);
    click_at(&mut ws, DVec3::new(60.0, 10.0, 15.0), DVec3::X);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let of = |v: &crate::analysis::FormValues, id: &str| v.numbers[id][0];
    let range = of(&v, "range");
    // A block on one side bends the plate and draws stress to its corner.
    assert!((90.0..180.0).contains(&range), "{range}");
    let used = of(&v, "used");
    let by_hand = (range / 90.0).powi(3);
    let rest = used - of(&v, "by_shear");
    assert!((rest / by_hand - 1.0).abs() < 0.02, "{rest} for {by_hand}");
    assert!((of(&v, "life") * used / 2e6 - 1.0).abs() < 1e-6);
    assert_eq!(v.tables["welds"].len(), 1);
    assert!(v.said.iter().any(|s| s.weight == Weight::Warning));
    assert!(v.said.iter().any(|s| s.text.contains("class 80")));

    // To the opposite and back: twice the range, eight times the damage.
    edit(&mut ws);
    set_choice(&mut ws, "f_ana_toe_comes", "ana_comes_reversed");
    ws.ok();
    accepted(&ws);
    let twice = solved(&mut ws);
    assert!((of(&twice, "range") / range - 2.0).abs() < 1e-6);
    let more = (of(&twice, "used") - of(&twice, "by_shear")) / rest;
    assert!((more / 8.0 - 1.0).abs() < 0.01, "{more}");
}

/// A cross joint: 400 N on each mm of the plate over two throats of 5 mm.
#[test]
fn a_root_goes_by_the_force_in_its_throat() {
    let mut ws = plate();
    assert!(begin_study(&mut ws, "ana_case_weld_fatigue"));
    number(&mut ws, "f_ana_toe_safety", 1.0);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_weld_root"), "{:?}", ws.error);
    set_choice(&mut ws, "f_ana_root_carries", "ana_root_typed");
    number(&mut ws, "f_ana_root_across", 400.0);
    ws.set_field("f_ana_root_throat", FieldValue::Length(5.0));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let of = |id: &str| v.numbers[id][0];
    assert!((of("range") - 40.0).abs() < 1e-9);
    let by_hand = (40.0f64 / 36.0).powi(3);
    assert!((of("used") / by_hand - 1.0).abs() < 1e-6);
    assert!(v.said[0].text.contains("The root cracks"));
    assert!(v.said.iter().any(|s| s.text.contains("Only the root")));
}

/// Two roots of class 36 that no cycle damages, with 10 and 20 MPa in their
/// throats: 3.6 and 1.8 times the loads for two million repeats. The least
/// one is told with its place, though it comes second.
#[test]
fn where_nothing_is_damaged_the_least_reserve_is_told() {
    let mut ws = plate();
    assert!(begin_study(&mut ws, "ana_case_weld_fatigue"));
    number(&mut ws, "f_ana_toe_safety", 1.0);
    ws.ok();
    accepted(&ws);
    for force in [100.0, 200.0] {
        assert!(ws.run("ana_weld_root"), "{:?}", ws.error);
        set_choice(&mut ws, "f_ana_root_carries", "ana_root_typed");
        number(&mut ws, "f_ana_root_across", force);
        ws.set_field("f_ana_root_throat", FieldValue::Length(5.0));
        ws.ok();
        accepted(&ws);
    }
    let v = solved(&mut ws);
    let of = |id: &str| v.numbers[id][0];
    assert_eq!(of("used"), 0.0);
    assert!((of("range") - 20.0).abs() < 1e-9);
    assert!((of("reserve") - 1.8).abs() < 1e-6, "{}", of("reserve"));
    let second = v.tables["welds"][1][0].clone();
    let crate::analysis::FormCell::Text(second) = second else {
        panic!("a name");
    };
    assert!(v.said[0].text.contains(&second), "{}", v.said[0].text);
}
