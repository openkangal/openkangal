// SPDX-License-Identifier: AGPL-3.0-or-later
//! Welds, joints of a mechanism, struts and dampers in the window
//! (docs/design/analysis-bodies.md, "Welds and connectors in the window"):
//! two halves of a steel bar of 120 by 20 by 10, end on end.

use crate::analysis::{Behaviour, Connection, JointDetail, JointValue, MotionValues};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, push_down, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::{accepted, solve, tree_row};
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::DVec3;

/// Row `row` of the choice `key`.
fn pick(ws: &mut Workspace, key: &'static str, row: usize) {
    let dialog = ws.dialog().unwrap();
    let field = dialog.iter().find(|f| f.key == key).expect("the choice");
    let FieldValue::Choice { options, .. } = field.value else {
        panic!("{key} is no choice");
    };
    let selected = row;
    ws.set_field(key, FieldValue::Choice { options, selected });
}

fn has_row(ws: &Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

/// The two halves, and the connection found between them open in its
/// dialog.
fn halves() -> Workspace {
    let mut ws = analysis_of(Made::TwoComponents);
    let id = connections(&ws)[0].id;
    ws.click_empty();
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    ws
}

fn connections(ws: &Workspace) -> &[Connection] {
    &ws.cx.doc.analysis().unwrap().connections
}

fn joints(ws: &Workspace) -> &[JointValue] {
    let a = ws.cx.doc.analysis().unwrap();
    &a.studies[0].solution.as_ref().unwrap().joints
}

#[test]
fn a_butt_weld_carries_the_bar() {
    let mut ws = halves();
    pick(&mut ws, "f_ana_behaviour", 7);
    // End on end there is no corner for a fillet, and the window says so.
    assert!(ws.field_text("f_ana_weld_found").contains("corner"));
    pick(&mut ws, "f_ana_weld_form", 1);
    assert!(!has_row(&ws, "f_ana_weld_line"), "its line is known");
    let found = ws.field_text("f_ana_weld_found");
    assert!(found.contains("20"), "{found}");
    assert!(!ws.analysis_symbols().is_empty(), "it is drawn");
    ws.set_field("f_ana_weld_repeats", FieldValue::Number(1e5));
    ws.ok();
    accepted(&ws);
    assert!(matches!(connections(&ws)[0].behaviour, Behaviour::Weld(_)));

    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    solve(&mut ws);
    let [weld] = joints(&ws) else {
        panic!("one weld");
    };
    let Some(JointDetail::Weld { pieces, .. }) = &weld.detail else {
        panic!("its pieces");
    };
    let down: f64 = pieces.iter().map(|p| p.force[2] * p.length).sum();
    assert!((down.abs() - 100.0).abs() < 0.5, "{down} N");
    let length: f64 = pieces.iter().map(|p| p.length).sum();
    assert!((length - 20.0).abs() < 1e-6);
    // 6000 N mm on 20 by 10 mm: 18 MPa.
    let stress = &weld.demands[0];
    println!("{:?}, {:?}", weld.demands, weld.remarks);
    assert!((stress.acting / 18.0 - 1.0).abs() < 0.25, "{stress:?}");
    assert!(weld.demands.iter().any(|d| d.what == "Life of the seam"));
    assert!(weld.remarks.iter().any(|r| r.contains("after EN 1993-1-8")));
    let used = pieces.iter().filter_map(|p| p.used).fold(0.0, f64::max);
    assert!(used > 0.0 && used < 1.0, "{used}");

    // The same seam as a root in a study of its own.
    assert!(begin_study(&mut ws, "ana_case_weld_fatigue"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_weld_root"), "{:?}", ws.error);
    ws.set_field("f_ana_root_throat", FieldValue::Length(10.0));
    ws.ok();
    accepted(&ws);
    let range = crate::rings::solved(&mut ws).numbers["range"][0];
    assert!((range / 18.0 - 1.0).abs() < 0.3, "{range} MPa");
}

/// A hinge across the bar, turned by a hundredth of a radian.
#[test]
fn a_hinge_turns_the_end_of_the_bar() {
    let mut ws = halves();
    pick(&mut ws, "f_ana_behaviour", 9);
    ws.set_field("f_ana_joint_round", FieldValue::Bool(false));
    for (key, v) in [("f_ana_joint_y", 1.0), ("f_ana_joint_z", 0.0)] {
        ws.set_field(key, FieldValue::Number(v));
    }
    pick(&mut ws, "f_ana_joint_turn_1", 2);
    ws.set_field("f_ana_joint_turn_1_by", FieldValue::Angle(0.01));
    ws.ok();
    accepted(&ws);
    let Behaviour::Joint(MotionValues { axis, .. }) = connections(&ws)[0].behaviour else {
        panic!("a joint");
    };
    assert_eq!(axis, Some([0.0, 1.0, 0.0]));
    tree_row(&ws, &format!("{} : Hinge", connections(&ws)[0].name));

    clamp(&mut ws);
    let moved = solve(&mut ws).max_displacement;
    // The corners of the free end are 60 mm along and 5 mm beside the hinge.
    let want = 0.01 * (LENGTH / 2.0).hypot(5.0);
    assert!((moved / want - 1.0).abs() < 0.01, "{moved} for {want}");
    let Some(JointDetail::Motion { motion, .. }) = joints(&ws)[0].detail else {
        panic!("how it moved");
    };
    assert!((motion[3] - 0.01).abs() < 1e-9, "{motion:?}");
}

#[test]
fn a_damper_slows_what_is_shaken() {
    let mut ws = analysis_of(Made::TwoComponents);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    assert!(ws.run("ana_strut"));
    assert_eq!(ws.active_id(), Some("ana_strut"));
    click_at(&mut ws, DVec3::new(30.0, 10.0, 10.0), DVec3::Z);
    ws.set_field(
        "f_ana_side_second",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    ws.set_field("f_ana_strut_stiffness", FieldValue::Number(0.0));
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_strut_none"));
    ws.set_field("f_ana_strut_damping", FieldValue::Number(0.5));
    ws.ok();
    accepted(&ws);
    let name = connections(&ws).last().unwrap().name.clone();
    tree_row(&ws, &format!("{name} : Damper"));
    // At rest it does nothing, which is said.
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let told = crate::analysis_state::structure_warnings(a, &a.studies[0], source);
    let idle = crate::analysis_state::Warning::IdleDamper(name.clone());
    assert_eq!(told, [idle]);
    solve(&mut ws);
    assert_eq!(joints(&ws).len(), 1, "the glued ends");

    assert!(begin_study(&mut ws, "ana_case_harmonic"));
    choose(&mut ws, "f_ana_copy", "Static.1");
    ws.ok();
    accepted(&ws);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().expect("computed");
    let said = |n: &&String| n.starts_with(&name) && n.contains("damping");
    assert!(
        solution.notes.iter().any(|n| said(&n)),
        "{:?}",
        solution.notes
    );

    // A blow does not leave it out in silence.
    assert!(begin_study(&mut ws, "ana_case_drop"));
    ws.ok();
    accepted(&ws);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    let Some(Status::Failed(why)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(why.contains(&name) && why.contains("damping"), "{why}");
}

/// A connection is turned from one thing into another and back without
/// keeping what does not belong to it.
#[test]
fn a_changed_behaviour_shows_its_own_rows() {
    let mut ws = halves();
    let rows = [
        (5, "f_ana_bolt_tightened"),
        (7, "f_ana_weld_throat"),
        (8, "f_ana_glue_thickness"),
        (9, "f_ana_joint_kind"),
        (10, "f_ana_strut_damping"),
    ];
    for (row, key) in rows {
        pick(&mut ws, "f_ana_behaviour", row);
        assert!(has_row(&ws, key), "{key}");
        let others = rows.iter().filter(|r| r.0 != row);
        assert!(others.into_iter().all(|r| !has_row(&ws, r.1)));
    }
    // A joint may stand on the ground, a weld may not.
    let empty = FieldValue::Slot {
        filled: None,
        active: false,
    };
    ws.set_field("f_ana_side_second", empty);
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_two_sides"));
    pick(&mut ws, "f_ana_behaviour", 9);
    ws.set_field("f_ana_joint_round", FieldValue::Bool(false));
    ws.ok();
    accepted(&ws);
    assert!(connections(&ws)[0].second.is_empty());
}

/// The welded bar falls on its end, then it is bent as one that may bend far:
/// cases in steps tell what its weld carries too.
#[test]
fn cases_in_steps_tell_what_a_weld_carries() {
    let mut ws = halves();
    pick(&mut ws, "f_ana_behaviour", 7);
    pick(&mut ws, "f_ana_weld_form", 1);
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    assert!(begin_study(&mut ws, "ana_case_drop"));
    let options = crate::analysis::Toward::KEYS;
    let selected = crate::analysis::Toward::NegX.index();
    ws.set_field("f_ana_toward", FieldValue::Choice { options, selected });
    let [weld] = &in_steps(&mut ws)[..] else {
        panic!("one weld");
    };
    let Some(JointDetail::Weld { pieces, .. }) = &weld.detail else {
        panic!("its pieces");
    };
    assert!(pieces.iter().any(|p| p.force[0].abs() > 0.0), "{pieces:?}");
    assert!(!weld.demands.is_empty() && !weld.remarks.is_empty());

    assert!(begin_study(&mut ws, "ana_case_nonlinear"));
    choose(&mut ws, "f_ana_copy", "Static.1");
    ws.set_field("f_ana_large", FieldValue::Bool(true));
    let [weld] = &in_steps(&mut ws)[..] else {
        panic!("one weld");
    };
    let Some(JointDetail::Weld { pieces, .. }) = &weld.detail else {
        panic!("its pieces");
    };
    let down: f64 = pieces.iter().map(|p| p.force[2] * p.length).sum();
    assert!((down.abs() - 100.0).abs() < 1.0, "{down} N");
}

/// Takes the open case and computes it: what its connections carry.
fn in_steps(ws: &mut Workspace) -> Vec<JointValue> {
    ws.ok();
    accepted(ws);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().expect("computed");
    solution.joints.clone()
}
