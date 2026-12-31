// SPDX-License-Identifier: AGPL-3.0-or-later
//! Improve Shape in the window (docs/design/improve-shape.md): a bent bar
//! becomes lighter and stays as stiff, and goes into the part.

use crate::analysis::{item, FormValues, Values};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, push_down, Made};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::plates::field;
use crate::common::studies::begin_study;
use crate::doc::FeatureKind;
use crate::implicit::GridKind;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec3;

fn choose(ws: &mut Workspace, key: &'static str, selected: usize) {
    let FieldValue::Choice { options, .. } = field(ws, key) else {
        panic!("{key} is no choice");
    };
    ws.set_field(key, FieldValue::Choice { options, selected });
}

fn solved(ws: &Workspace) -> FormValues {
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    match &study.solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

/// How many shapes a study has put into the part.
fn features(ws: &Workspace, part: &str) -> usize {
    let given = |f: &&crate::doc::Feature| matches!(&f.kind, FeatureKind::Implicit(b) if b.origin.is_some());
    let all = ws.documents().into_iter();
    let mut docs = all.filter_map(|d| ws.document(d.id)).map(|s| &s.cx.doc);
    let own = docs.find(|d| d.meta.id == part).unwrap();
    own.state.features.iter().filter(given).count()
}

#[test]
fn a_bar_becomes_lighter_and_goes_into_the_part() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_improve"));
    choose(&mut ws, "f_ana_improve_result", 1);
    choose(&mut ws, "f_ana_improve_aim", 1);
    ws.set_field("f_ana_even_outwards", FieldValue::Length(3.0));
    ws.set_field("f_ana_even_inwards", FieldValue::Length(5.0));
    ws.set_field("f_ana_improve_wall", FieldValue::Length(4.0));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    // Nothing says yet what may move.
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
    if ws.active_id().is_some() {
        ws.cancel();
    }
    let id = ws.current_study().unwrap();
    ws.click_empty();
    ws.click(item(id), false);
    assert!(ws.run("ana_moving_faces"));
    click_at(&mut ws, DVec3::new(60.0, 10.0, 10.0), DVec3::Z);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let v = solved(&ws);
    let of = |id: &str| v.numbers[id][0];
    println!("{:?} {:?}", v.numbers, v.said);
    assert!(of("added") < -5.0, "{}", of("added"));
    assert!(of("after") <= 1.002 * of("before"));
    assert!(of("moved") > 0.5);
    assert_eq!(v.body.as_ref().unwrap().kind, GridKind::Field);

    let source = ws.cx.analysis.source.as_ref().unwrap();
    let part = source.link.id.clone();
    assert!(ws.run("ana_shape_to_part"));
    ws.ok();
    ws.take_file_request();
    assert_eq!(ws.error, None);
    assert_eq!(features(&ws, &part), 1);
    // The part is made anew without a fault.
    let docs = ws.documents().into_iter();
    let own = docs
        .filter_map(|d| ws.document(d.id))
        .find(|s| s.cx.doc.meta.id == part);
    let build = &own.unwrap().cx.build;
    assert!(build.errors.is_empty(), "{:?}", build.errors);
    assert!(ws.run("undo"));
    assert_eq!(features(&ws, &part), 0);
}
