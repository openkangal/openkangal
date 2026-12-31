// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Vibration study in the window (docs/design/bladed-wheel-case.md), the
//! first kind of study that is only described (docs/patterns/
//! study-kinds.md): a square plate with a square hole, computed on a quarter.

use crate::analysis::FormValues;
use crate::analysis_state::Status;
use crate::bars::{analyse, choose_row};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::pad;
use crate::common::studies::begin_study;
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// Half the side of the hole and of the plate, mm.
pub const HOLE: f64 = 10.0;
const PLATE: f64 = 40.0;
pub const THICK: f64 = 10.0;

/// The quarter around +X, cut out along the diagonals.
pub fn quarter(s: &mut Session) {
    assert!(s.run("profile"));
    let corners = [(HOLE, -HOLE), (PLATE, -PLATE), (PLATE, PLATE), (HOLE, HOLE)];
    for (x, y) in corners.into_iter().chain([corners[0]]) {
        s.point(DVec2::new(x, y), 0.01);
    }
}

pub fn cut(side: f64) -> (DVec3, DVec3) {
    let middle = 0.5 * (HOLE + PLATE);
    (
        DVec3::new(middle, side * middle, 0.5 * THICK),
        DVec3::new(-1.0, side, 0.0).normalize(),
    )
}

/// The wheel with its cuts and its hole held.
fn wheel() -> Workspace {
    let mut ws = with_cuts();
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(HOLE, 0.0, 0.5 * THICK), -DVec3::X);
    ws.ok();
    accepted(&ws);
    ws
}

/// The wheel with nothing that holds it yet.
fn with_cuts() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(&mut ws, false, quarter, THICK);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.disabled_reason("ana_sector_cuts").is_some());
    assert!(begin_study(&mut ws, "ana_case_bladed_wheel"));
    let whole = |value| FieldValue::Integer {
        value,
        min: 3,
        max: 1000,
    };
    ws.set_field("f_ana_wheel_sectors", whole(4));
    ws.set_field("f_ana_wheel_modes", whole(1));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_sector_cuts"));
    for (at, normal) in [cut(1.0), cut(-1.0)] {
        click_at(&mut ws, at, normal);
    }
    ws.ok();
    accepted(&ws);
    ws
}

pub(super) fn change(ws: &mut Workspace, key: &'static str, value: FieldValue) {
    let id = ws.current_study().unwrap();
    ws.click_empty();
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    ws.set_field(key, value);
    ws.ok();
    accepted(ws);
}

pub(super) fn solved(ws: &mut Workspace) -> FormValues {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    match &study.solution.as_ref().unwrap().values {
        crate::analysis::Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

/// At rest nothing strains it; the pull of the turning grows with the square
/// of the speed and lifts the frequencies.
#[test]
fn a_wheel_is_computed_on_a_quarter() {
    let mut ws = wheel();
    let still = solved(&mut ws);
    assert!(!still.numbers.contains_key("max_von_mises"));
    // 0, 1 and 2 waves, one motion each.
    assert_eq!(still.tables["modes"].len(), 3);
    let speed = |v| FieldValue::Number(v);
    change(&mut ws, "f_ana_wheel_speed", speed(10_000.0));
    assert_eq!(
        ws.analysis_status(),
        Some(Status::OutOfDate { computed: true })
    );
    let slow = solved(&mut ws);
    change(&mut ws, "f_ana_wheel_speed", speed(20_000.0));
    let fast = solved(&mut ws);
    let stress = |v: &FormValues| v.numbers["max_von_mises"][0];
    assert!((stress(&fast) / stress(&slow) - 4.0).abs() < 1e-6);
    // The false ones among its highest stresses are looked for here too.
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    let peaks = study.peaks().expect("its highest stresses");
    assert!(peaks.highest[0].is_false(), "{:?}", peaks.highest[0]);
    let away = study.number("max_von_mises_away").unwrap()[0];
    assert!(away > 0.0 && away < stress(&fast), "{away}");

    // Results: the state, then the motions; a click on one shows it.
    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Wheel Vibration.1");
    }
    let rows = ws.list_rows("f_ana_wheel_mode_table").len();
    assert_eq!(rows, fast.tables["modes"].len());
    assert!(!ws.field_text("ana_wheel_lowest").is_empty());
    choose_row(&mut ws, "f_ana_wheel_mode_table", rows - 1);
    assert!(ws.preview.is_some());
    ws.cancel();
}

#[test]
fn cuts_that_do_not_fit_the_sectors_are_named() {
    let mut ws = wheel();
    let five = FieldValue::Integer {
        value: 5,
        min: 3,
        max: 1000,
    };
    change(&mut ws, "f_ana_wheel_sectors", five);
    assert!(ws.run("ana_compute"));
    ws.ok();
    let status = ws.analysis_status().map(|s| s.text(ws.lang));
    assert!(status.unwrap().contains("72.000"));
}

/// A bed in the hole, like the shaft of the wheel: it goes into this case and
/// gives lower frequencies than a clamp.
#[test]
fn a_wheel_rests_on_its_shaft() {
    let lowest = |ws: &mut Workspace| solved(ws).numbers["lowest"][0];
    let held = lowest(&mut wheel());
    let mut ws = with_cuts();
    assert!(ws.run("ana_elastic"));
    click_at(&mut ws, DVec3::new(HOLE, 0.0, 0.5 * THICK), -DVec3::X);
    for (key, value) in [("f_ana_stiff_across", 500.0), ("f_ana_stiff_along", 200.0)] {
        ws.set_field(key, FieldValue::Number(value));
    }
    ws.ok();
    accepted(&ws);
    let study = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.study(study).unwrap().restraints.len(), 1);
    let resting = lowest(&mut ws);
    println!("{resting:.0} Hz on the bed, {held:.0} Hz held");
    assert!(resting > 0.0 && resting < held);
}

/// What the current case cannot take goes into no other one by itself: the
/// window names the case that does not take it and waits for a click.
#[test]
fn a_load_goes_into_no_other_case_unasked() {
    let mut ws = with_cuts();
    let shown = |ws: &Workspace| ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases");
    assert!(ws.run("ana_sector_cuts"));
    assert!(!shown(&ws), "it goes into the current case");
    ws.cancel();
    // A bladed wheel case takes no force on faces.
    assert!(ws.run("ana_force"));
    assert!(shown(&ws));
    assert_eq!(ws.list_rows("f_ana_cases").len(), 1);
    assert!(ws.field_text("f_ana_not_for").contains("Wheel Vibration.1"));
    click_at(&mut ws, DVec3::new(HOLE, 0.0, 0.5 * THICK), -DVec3::X);
    let loads = |ws: &Workspace| -> usize {
        let a = ws.cx.doc.analysis().unwrap();
        a.studies.iter().map(|s| s.loads.len()).sum()
    };
    let before = loads(&ws);
    ws.ok();
    assert!(ws.active_id().is_some(), "OK waits for a case");
    assert_eq!(loads(&ws), before);
    choose_row(&mut ws, "f_ana_cases", 0);
    ws.ok();
    accepted(&ws);
    assert_eq!(loads(&ws), before + 1);
}
