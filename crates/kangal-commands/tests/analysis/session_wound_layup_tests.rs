// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plies of a drawn Layup taken as wound (docs/design/winding-and-curing.md, "In a
//! Thin Part"): on a cylinder they pull like the same angles laid by hand.

use crate::analysis::Values;
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::sketch::SketchEntity;
use crate::static_case_tests::accepted;
use crate::steps::{choice, id_of, ok, v, wall};
use crate::workspace::Workspace;
use glam::DVec3;

const RADIUS: f64 = 50.0;
const LONG: f64 = 150.0;
/// Six layers of the first material of a new layup.
const THICK: f64 = 6.0 * 0.125;
const FORCE: f64 = 5_000.0;

/// Half a cylinder about z of these plies, 0 degrees along z, held at its foot and pulled
/// at its top. How far it moves, and the notes.
fn pulled(laminate: &str, wound: bool) -> (f64, Vec<String>) {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let half = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(RADIUS, 0.0),
        end: v(-RADIUS, 0.0),
    };
    let sheet = wall(&mut ws, "xy plane", &[half], LONG);
    assert!(ws.run("cmp_layup"));
    ws.click(sheet, false);
    let along = id_of(&ws, "xy plane");
    ws.click(along, false);
    ws.set_field_text("f_layup_laminate", laminate);
    let layup = ok(&mut ws);
    // The plies lie outside or inside.
    let (_, high) = (ws.cx.build.shape(layup).expect("a result").mesh)
        .bounds()
        .unwrap();
    let outside = high.y > RADIUS + 0.5 * THICK;
    let middle = RADIUS + if outside { 0.5 } else { -0.5 } * THICK;

    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_thin_part"));
    ws.set_field("f_ana_thin_made_of", choice(1));
    if wound {
        ws.set_field("f_ana_thin_wound", FieldValue::Bool(true));
        ws.set_field("f_ana_thin_opening", FieldValue::Length(20.0));
        ws.set_field("f_ana_thin_band", FieldValue::Length(10.0));
        let rows = ws.dialog().unwrap();
        assert!(!rows.iter().any(|f| f.key == "f_ana_thin_draped"));
    }
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(0.0, middle, 0.0), -DVec3::Z);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_force"));
    click_at(&mut ws, DVec3::new(0.0, middle, LONG), DVec3::Z);
    ws.set_field("f_ana_force_z", FieldValue::Number(FORCE));
    ws.ok();
    accepted(&ws);

    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let Values::Form(found) = &solution.values else {
        panic!("no form");
    };
    (found.numbers["max_displacement"][0], solution.notes.clone())
}

#[test]
fn wound_plies_pull_like_the_same_angles_laid_by_hand() {
    // The band turns at 25 mm: 30 degrees on the cylinder, both ways.
    let (wound, notes) = pulled("[90/0_4/90]", true);
    assert!(
        notes.iter().any(|n| n.contains("30.00 degrees")),
        "{notes:?}"
    );
    let (by_hand, _) = pulled("[90/30/-30/-30/30/90]", false);
    assert!(
        (wound / by_hand - 1.0).abs() < 0.05,
        "{wound} for {by_hand}"
    );
    // As drawn the fibres run along the pull and give way far less.
    let (drawn, _) = pulled("[90/0_4/90]", false);
    assert!(wound > 1.5 * drawn, "{wound} after {drawn}");
}
