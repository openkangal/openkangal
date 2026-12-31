// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sessions with a face held from a point, a force in turned directions and
//! a pair of forces (docs/design/analysis-options.md, "From a point").

use crate::analysis::{Load, Motion, PointAxes, Restraint, StaticValues, Study};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::DVec3;

fn study(ws: &Workspace) -> Study {
    ws.cx.doc.analysis().unwrap().studies[0].clone()
}

fn choose(ws: &mut Workspace, key: &'static str, option: &str) {
    let fields = ws.dialog().expect("a dialog");
    let row = fields.iter().find(|f| f.key == key).map(|f| f.value);
    let Some(FieldValue::Choice { options, .. }) = row else {
        panic!("{key} is no choice: {row:?}");
    };
    let selected = options.iter().position(|o| *o == option).unwrap();
    ws.set_field(key, FieldValue::Choice { options, selected });
}

const TURNS: [&str; 3] = [
    "f_ana_point_turn_1",
    "f_ana_point_turn_2",
    "f_ana_point_turn_3",
];

/// Holds one end of the bar from a point beside it, in all six motions.
fn hold_the_start(ws: &mut Workspace) {
    assert!(ws.run("ana_displacement"));
    click_at(ws, DVec3::new(0.0, 10.0, 5.0), -DVec3::X);
    ws.set_field("f_ana_from_point", FieldValue::Bool(true));
    for key in ["f_ana_point_move_2", "f_ana_point_move_3"]
        .into_iter()
        .chain(TURNS)
    {
        choose(ws, key, "ana_motion_held");
    }
    ws.set_field("f_ana_own_point", FieldValue::Bool(true));
    ws.set_field("f_ana_point_x", FieldValue::Length(-50.0));
    ws.ok();
    accepted(ws);
}

fn end_force(ws: &mut Workspace, set: impl FnOnce(&mut Workspace)) {
    assert!(ws.run("ana_remote"));
    click_at(ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    set(ws);
    ws.ok();
    accepted(ws);
}

/// The reaction of the support at the point, which is all of it.
fn reaction(v: &StaticValues) -> DVec3 {
    assert_eq!(v.reactions.len(), 1, "{v:?}");
    let own = DVec3::from(v.reactions[0].force);
    assert!(own.distance(v.reaction.into()) < 1e-6, "{v:?}");
    own
}

/// 1000 N on 200 mm²: the bar held by the mean of its end is under 5 MPa
/// everywhere, up to that end. The force is typed along turned directions.
#[test]
fn a_bar_is_held_from_a_point() {
    let mut ws = analysis_of(Made::OneBody);
    hold_the_start(&mut ws);
    let Restraint::Point(own) = study(&ws).restraints[0].what else {
        panic!("{:?}", study(&ws).restraints);
    };
    assert_eq!(own.motions, [Motion::Held; 6]);
    assert_eq!(own.at, Some([-50.0, 0.0, 0.0]));
    end_force(&mut ws, |ws| {
        choose(ws, "f_ana_point_axes", "ana_axes_turned");
        let quarter = std::f64::consts::FRAC_PI_2;
        ws.set_field("f_ana_point_about_z", FieldValue::Angle(quarter));
        // Y turned back by a quarter turn about Z is minus X.
        ws.set_field("f_ana_force_y", FieldValue::Number(-1000.0));
    });
    let v = solve(&mut ws);
    assert!((v.max_von_mises - 5.0).abs() < 0.01, "{v:?}");
    let held = reaction(&v);
    assert!(held.distance(DVec3::X * -1000.0) < 0.1, "{held}");
    // It is opened again as it was made.
    let id = study(&ws).restraints[0].id;
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    let fields = ws.dialog().unwrap();
    let on = fields.iter().find(|f| f.key == "f_ana_from_point");
    assert_eq!(on.map(|f| f.value), Some(FieldValue::Bool(true)));
    ws.cancel();
    let Load::Remote { axes, .. } = study(&ws).loads[0].what else {
        panic!("{:?}", study(&ws).loads);
    };
    assert!(matches!(axes, PointAxes::Turned(_)));
}

/// A turn left free is said in words before anything is computed.
#[test]
fn what_a_point_leaves_free_is_refused() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.run("ana_displacement"));
    click_at(&mut ws, DVec3::new(0.0, 10.0, 5.0), -DVec3::X);
    ws.set_field("f_ana_from_point", FieldValue::Bool(true));
    for key in ["f_ana_point_move_2", "f_ana_point_move_3"] {
        choose(&mut ws, key, "ana_motion_held");
    }
    ws.ok();
    accepted(&ws);
    end_force(&mut ws, |ws| {
        ws.set_field("f_ana_force_x", FieldValue::Number(1000.0));
    });
    assert!(ws.run("ana_compute"));
    ws.ok();
    ws.cancel();
    let status = ws.analysis_status();
    assert!(matches!(status, Some(Status::Failed(_))), "{status:?}");
}

/// Two ends pulled together: pressed by 5 MPa between, and the support
/// carries nothing.
#[test]
fn a_pair_of_forces_leaves_nothing_for_the_support() {
    let mut ws = analysis_of(Made::OneBody);
    hold_the_start(&mut ws);
    assert!(ws.run("ana_force_pair"));
    click_at(&mut ws, DVec3::new(0.0, 10.0, 5.0), -DVec3::X);
    ws.set_field("f_ana_pair_force", FieldValue::Number(1000.0));
    ws.ok();
    assert_eq!(ws.active_id(), Some("ana_force_pair"), "one side is none");
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    ws.ok();
    accepted(&ws);
    let v = solve(&mut ws);
    assert!((v.max_von_mises - 5.0).abs() < 0.01, "{v:?}");
    assert!(reaction(&v).length() < 0.1, "{v:?}");
}
