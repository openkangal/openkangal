// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies on a slice of the bodies in the window (docs/design/slices.md): a
//! cantilever as a slice of a thin plate against the whole bar, and the
//! temperatures of a slice in a static study on the same one.

use crate::analysis::{SliceWay, StudyKind};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::bars::{analysis_of, choose_row, clamp, press, push_down, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::heat_tests::{compute, put};
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::DVec3;

const WAY: &str = "f_ana_slice";

/// A new study of `command` on a slice of this `way`, cut along the side of
/// the bar that is clicked.
fn sliced(ws: &mut Workspace, command: &str, way: usize) {
    assert!(begin_study(ws, command), "{command}");
    let dialog = ws.dialog().unwrap();
    let found = dialog.iter().find(|f| f.key == WAY).expect("no slices");
    let FieldValue::Choice { options, .. } = found.value else {
        panic!("{WAY} is no choice");
    };
    ws.set_field(
        WAY,
        FieldValue::Choice {
            options,
            selected: way,
        },
    );
    click_at(ws, DVec3::new(LENGTH / 2.0, 0.0, 5.0), -DVec3::Y);
}

fn is_like(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() < part, "{got} instead of {want}");
}

/// Of one body and of two that are joined: the bar bends as the whole one,
/// computed on some hundred flat elements.
#[test]
fn a_cantilever_bends_alike_on_a_slice() {
    for made in [Made::OneBody, Made::TwoBodies] {
        let mut ws = analysis_of(made);
        clamp(&mut ws);
        push_down(&mut ws, 500.0);
        let whole = solve(&mut ws);

        sliced(&mut ws, "ana_case_static", 1);
        let keys: Vec<_> = ws.dialog().unwrap().iter().map(|f| f.key).collect();
        // It is not refined, and a plate has its own thickness.
        assert!(!keys.contains(&"f_ana_refine") && !keys.contains(&"f_ana_slice_depth"));
        ws.ok();
        accepted(&ws);
        let own = {
            let a = ws.cx.doc.analysis().unwrap();
            let study = a.study(ws.current_study().unwrap()).unwrap();
            assert!(!study.needs_mesh());
            study.slice.expect("no slice")
        };
        assert_eq!(own.way, SliceWay::FlatStress);
        assert_eq!(own.toward.map(f64::abs), [0.0, 1.0, 0.0]);
        clamp(&mut ws);
        push_down(&mut ws, 500.0);
        let slice = solve(&mut ws);
        is_like(slice.max_displacement, whole.max_displacement, 0.02);
        is_like(slice.energy.unwrap(), whole.energy.unwrap(), 0.02);
        is_like(slice.reactions[0].force[2], 500.0, 1e-6);
        // About the middle of the clamped face, N·m.
        is_like(slice.reactions[0].moment[1].abs(), 0.5 * LENGTH, 1e-3);
        // Its picture has the thickness of the bar.
        let a = ws.cx.doc.analysis().unwrap();
        let solution = a.studies.last().unwrap().solution.as_ref().unwrap();
        assert!(solution.nodes > 0 && solution.elements > 0);
        assert_eq!(solution.joints.len(), usize::from(made as usize == 1));
    }
}

/// A warm bar between two walls: its slice takes the temperatures of a slice,
/// and the whole one is refused.
#[test]
fn temperatures_go_from_a_slice_to_the_same_slice() {
    let mut ws = analysis_of(Made::OneBody);
    sliced(&mut ws, "ana_case_heat", 1);
    ws.ok();
    accepted(&ws);
    for end in 0..2 {
        let hot = [("f_ana_degrees", 70.0 + ZERO_CELSIUS)];
        put(&mut ws, "ana_fixed_temperature", end, &hot);
    }
    let v = compute(&mut ws);
    assert!((v.highest - 70.0).abs() < 1e-6 && (v.lowest - 70.0).abs() < 1e-6);
    let heat = ws.current_study().unwrap();

    sliced(&mut ws, "ana_case_static", 1);
    choose_row(&mut ws, "f_ana_feed_temperature", 1);
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    let free = solve(&mut ws);
    // It grows by α ΔT over its length; the clamp holds one end only.
    let a = ws.cx.doc.analysis().unwrap();
    let taken = a.study(ws.current_study().unwrap()).unwrap();
    assert_eq!(taken.kind, StudyKind::Static);
    assert_eq!(taken.inputs[0].from, heat);
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let m = crate::analysis_state::material(a, taken, source).unwrap();
    let grown = m.thermal_expansion * 50.0 * LENGTH;
    is_like(free.max_displacement, grown, 0.03);

    // The whole bar cannot take what a slice has.
    let slice = taken.id;
    let mut next = a.clone();
    next.study_mut(slice).unwrap().slice = None;
    assert_eq!(next.links_hold(), Err("err_ana_slice_input"));
}

/// What a slice cannot say fails with its reason, and a face that is no axis
/// is not taken for one.
#[test]
fn a_slice_says_what_it_cannot_do() {
    let mut ws = analysis_of(Made::OneBody);
    sliced(&mut ws, "ana_case_static", 4);
    let toward = |ws: &Workspace| {
        let dialog = ws.dialog().unwrap();
        let of = |key| {
            dialog
                .iter()
                .find(|f| f.key == key)
                .map(|f| f.value.clone())
        };
        ["f_ana_slice_x", "f_ana_slice_y", "f_ana_slice_z"].map(of)
    };
    // Still along Z: a flat face has no axis.
    assert_eq!(toward(&ws)[2], Some(FieldValue::Number(1.0)));
    for key in ["f_ana_slice_x", "f_ana_slice_y", "f_ana_slice_z"] {
        ws.set_field(key, FieldValue::Number(0.0));
    }
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_slice_toward"));
    ws.cancel();

    sliced(&mut ws, "ana_case_static", 1);
    ws.set_field("f_ana_slice_x", FieldValue::Number(1.0));
    ws.set_field("f_ana_slice_y", FieldValue::Number(0.0));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    press(&mut ws, 100.0);
    // The plane across the bar meets neither its clamped nor its pushed end.
    assert!(ws.run("ana_compute"));
    ws.ok();
    let status = ws.analysis_status();
    assert!(
        matches!(&status, Some(crate::analysis_state::Status::Failed(why)) if why.contains("slice")),
        "{status:?}"
    );
}
