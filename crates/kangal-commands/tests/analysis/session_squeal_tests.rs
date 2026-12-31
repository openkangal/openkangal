// SPDX-License-Identifier: AGPL-3.0-or-later
//! Squeal study in the window (docs/design/response-by-modes.md, "Squeal"): half a
//! bar pressed with its end on the other half, which turns about X.

use crate::analysis::{Behaviour, FormCell, Weight};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, press, Made};
use crate::bolt_tension_tests::edit;
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::rings::{number, solved};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec3;

fn whole(ws: &mut Workspace, key: &'static str, value: u32) {
    let (min, max) = (0, 200);
    ws.set_field(
        key,
        FieldValue::Integer {
            value: value.into(),
            min,
            max,
        },
    );
}

/// `slides`: the halves rub on each other, else they are one.
fn drawn(slides: bool) -> Workspace {
    let mut ws = analysis_of(Made::TwoBodies);
    if slides {
        edit(&mut ws, |_| true);
        let options = Behaviour::KEYS;
        let selected = 3;
        ws.set_field("f_ana_behaviour", FieldValue::Choice { options, selected });
        ws.ok();
        accepted(&ws);
    }
    assert!(begin_study(&mut ws, "ana_case_squeal"));
    whole(&mut ws, "f_ana_squeal_steps", 2);
    whole(&mut ws, "f_ana_squeal_narrowed", 0);
    number(&mut ws, "f_ana_squeal_from", 0.1);
    number(&mut ws, "f_ana_squeal_to", 0.3);
    whole(&mut ws, "f_ana_squeal_motions", 4);
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    press(&mut ws, 1000.0);
    assert!(ws.run("ana_elastic"));
    click_at(&mut ws, DVec3::new(90.0, 10.0, 0.0), -DVec3::Z);
    number(&mut ws, "f_ana_stiff_across", 10.0);
    number(&mut ws, "f_ana_stiff_along", 10.0);
    ws.ok();
    accepted(&ws);
    ws
}

fn turning(ws: &mut Workspace) {
    assert!(ws.run("ana_squeal_turning"));
    click_at(ws, DVec3::new(0.0, 10.0, 5.0), -DVec3::X);
    let options = &[
        "ana_turn_axis_faces",
        "ana_toward_x",
        "ana_toward_y",
        "ana_toward_z",
    ];
    let selected = 1;
    ws.set_field("f_ana_turn_axis", FieldValue::Choice { options, selected });
    number(ws, "f_ana_squeal_speed", 30.0);
    ws.ok();
    accepted(ws);
}

#[test]
fn a_bar_on_a_turning_one_is_followed_over_the_friction() {
    let mut ws = drawn(true);
    // It says what is missing.
    let status = ws.analysis_status();
    assert!(matches!(status, Some(Status::Incomplete(_))), "{status:?}");
    turning(&mut ws);
    let v = solved(&mut ws);
    assert_eq!(v.tables["frictions"].len(), 2);
    assert_eq!(v.tables["faces"].len(), 1);
    assert!(v.numbers["pressure"][0] > 0.0);
    let first = &v.tables["pictures"][0][0];
    assert!(matches!(first, FormCell::Text(t) if t.contains("steady sliding")));
    // It says either that it squeals or that it does not.
    let judged = |w: &Weight| matches!(w, Weight::Critical | Weight::Good);
    assert!(judged(&v.said[0].weight), "{:?}", v.said);
    assert!(ws.run("ana_results"));
    assert!(ws.preview.is_some());
    ws.cancel();
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(back.analysis(), ws.cx.doc.analysis());
}

#[test]
fn halves_that_are_one_cannot_rub() {
    let mut ws = drawn(false);
    turning(&mut ws);
    let id = ws.current_study().unwrap();
    ws.compute_studies(Some(id));
    ws.ok();
    let status = ws.analysis_status().map(|s| s.text(ws.lang)).unwrap();
    assert!(status.contains("let its faces part"), "{status}");
}
