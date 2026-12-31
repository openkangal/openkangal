// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sessions with carried masses, a free part and loads switched off
//! (docs/design/carried-masses.md, docs/design/free-parts.md).

use crate::analysis::Study;
use crate::analysis_state::{missing, Missing};
use crate::bars::{analysis_of, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::edge_supports_tests::part_of_bar;
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_core::RowMark;

fn study(ws: &Workspace) -> Study {
    ws.cx.doc.analysis().unwrap().studies[0].clone()
}

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

/// Pulls the end of the bar along it with 1000 N.
fn pull_the_end(ws: &mut Workspace) {
    assert!(ws.run("ana_force"));
    click_at(ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    number(ws, "f_ana_force_x", 1000.0);
    ws.ok();
    accepted(ws);
}

#[test]
fn a_free_part_needs_no_support() {
    let mut ws = analysis_of(Made::OneBody);
    pull_the_end(&mut ws);
    let lacks = |ws: &Workspace| {
        let a = ws.cx.doc.analysis().unwrap();
        missing(a, &a.studies[0], &ws.cx.analysis).contains(&Missing::Restraint)
    };
    assert!(lacks(&ws));
    assert!(ws.run("ana_free_part"));
    ws.ok();
    accepted(&ws);
    assert!(!lacks(&ws));
    assert!(study(&ws).is_let_free());
    // 1000 N on 200 mm², falling straight to nothing at the other end.
    let v = solve(&mut ws);
    assert!((v.max_von_mises - 5.0).abs() < 0.3, "{v:?}");
}

#[test]
fn a_load_is_switched_off_and_on_in_the_tree() {
    let mut ws = analysis_of(Made::OneBody);
    pull_the_end(&mut ws);
    let id = study(&ws).loads[0].id;
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_switch"));
    assert!(study(&ws).loads.is_empty() && study(&ws).is_off(id));
    let rows = ws.analysis_tree();
    let row = rows
        .iter()
        .find(|r| r.item == Some(crate::analysis::item(id)));
    assert_eq!(row.map(|r| r.mark), Some(RowMark::Off));
    assert!(ws.run("ana_switch"));
    assert!(!study(&ws).is_off(id));
    assert_eq!(study(&ws).loads.len(), 1);
    // Nothing selected that can be switched.
    ws.click_empty();
    assert!(!ws.run("ana_switch"));
}

#[test]
fn a_carried_mass_is_typed_and_kept() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.run("ana_carried_mass"));
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    number(&mut ws, "f_ana_carried_mass", 2.5);
    ws.ok();
    accepted(&ws);
    let own = study(&ws);
    let crate::analysis::Load::Form(f) = own.loads[0].what else {
        panic!("{:?}", own.loads[0].what);
    };
    assert_eq!(f.settings.get("mass"), 2.5);
    assert_eq!(own.loads[0].name, "Carried Mass.1");
    assert_eq!(own.acting_loads().count(), 0);
}

#[test]
fn a_force_acts_on_an_edge_but_not_with_faces() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.run("ana_force"));
    let end = DVec3::new(LENGTH, 10.0, 5.0);
    let line = [DVec3::X * LENGTH, DVec3::new(LENGTH, 20.0, 0.0)];
    let (f, edge) = part_of_bar(&ws, &line);
    ws.click_sub(f, edge, false);
    number(&mut ws, "f_ana_force_z", -50.0);
    click_at(&mut ws, end, DVec3::X);
    ws.ok();
    assert_eq!(ws.active_id(), Some("ana_force"));
    click_at(&mut ws, end, DVec3::X);
    ws.ok();
    accepted(&ws);
    assert!(study(&ws).loads[0].supports[0].edge.is_some());
}
