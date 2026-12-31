// SPDX-License-Identifier: AGPL-3.0-or-later
//! Face groups that find their faces by conditions, the table of all items
//! and half models (docs/design/analysis-bodies.md, "Groups";
//! docs/design/analysis-options.md).

use crate::analysis::{Analysis, FillRule, Load, Restraint};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, press, push_down, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::{FieldValue, Pick};
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::DVec3;

fn analysis(ws: &Workspace) -> &Analysis {
    ws.cx.doc.analysis().unwrap()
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

fn value(ws: &Workspace, key: &str) -> Option<FieldValue> {
    let fields = ws.dialog().expect("a dialog");
    fields.iter().find(|f| f.key == key).map(|f| f.value)
}

fn button(ws: &mut Workspace, key: &'static str) {
    ws.set_field(key, FieldValue::Button { enabled: true });
}

/// The two ends of the bar: the faces that look along X, either way.
fn ends(ws: &mut Workspace) {
    assert!(ws.run("ana_face_group"));
    choose(ws, "f_ana_fill", "ana_fill_asked");
    choose(ws, "f_ana_rule_kind", "ana_rule_is_facing");
    ws.set_field("f_ana_rule_along_x", FieldValue::Number(1.0));
    ws.set_field("f_ana_rule_along_z", FieldValue::Number(0.0));
    assert_eq!(value(ws, "f_ana_group_count"), Some(FieldValue::Count(1)));
    button(ws, "f_ana_rule_add");
    choose(ws, "f_ana_rule_kind", "ana_rule_is_facing");
    ws.set_field("f_ana_rule_along_x", FieldValue::Number(-1.0));
    ws.set_field("f_ana_rule_along_z", FieldValue::Number(0.0));
    assert_eq!(value(ws, "f_ana_group_count"), Some(FieldValue::Count(0)));
    choose(ws, "f_ana_rule_together", "ana_rule_any_holds");
    assert_eq!(value(ws, "f_ana_group_count"), Some(FieldValue::Count(2)));
}

#[test]
fn conditions_find_faces_and_a_click_leaves_one_out() {
    let mut ws = analysis_of(Made::OneBody);
    ends(&mut ws);
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    assert_eq!(value(&ws, "f_ana_group_count"), Some(FieldValue::Count(1)));
    assert_eq!(
        value(&ws, "f_ana_group_dropped"),
        Some(FieldValue::Count(1))
    );
    ws.ok();
    accepted(&ws);
    let group = &analysis(&ws).groups[0];
    assert_eq!(group.rule, FillRule::Asked);
    assert_eq!((group.found.len(), group.dropped.len()), (1, 1));
    // Opened again it shows the same, and the click takes the face back.
    let id = group.id;
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    assert_eq!(value(&ws, "f_ana_group_count"), Some(FieldValue::Count(1)));
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    assert_eq!(value(&ws, "f_ana_group_count"), Some(FieldValue::Count(2)));
    ws.ok();
    accepted(&ws);
    assert_eq!(analysis(&ws).groups[0].found.len(), 2);
}

/// What the rule finds now is told, and taken only when it is asked for.
#[test]
fn a_group_is_filled_again_in_compute() {
    let mut ws = analysis_of(Made::OneBody);
    ends(&mut ws);
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    // As if one end had come later.
    let a = ws.cx.doc.analysis_mut().unwrap();
    let group = a.groups[0].id;
    a.groups[0].found.pop();
    let load = crate::analysis::Item {
        id: a.new_id(),
        name: "Pressure.1".to_owned(),
        supports: Vec::new(),
        groups: vec![group],
        what: Load::Pressure(1.0),
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    };
    a.studies[0].loads.push(load);
    let source = ws.cx.analysis.source.clone().unwrap();
    let changes = crate::analysis_rules::changes(analysis(&ws), &source);
    assert_eq!(
        (changes.len(), changes[0].new.len(), changes[0].gone),
        (1, 1, 0)
    );
    let rows = ws.analysis_tree();
    assert!(
        rows.iter().any(|r| r.text.contains("1 new, 0 gone")),
        "{rows:?}"
    );
    assert!(ws.run("ana_compute"));
    button(&mut ws, "f_ana_take_found");
    assert_eq!(analysis(&ws).groups[0].found.len(), 2);
    ws.cancel();
    assert!(crate::analysis_rules::changes(analysis(&ws), &source).is_empty());
}

#[test]
fn marked_rows_are_changed_together() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, 100.0);
    push_down(&mut ws, 30.0);
    assert!(ws.run("ana_all_items"));
    let table = ws.sheet("f_ana_items");
    assert_eq!(table.rows.len(), 3);
    choose(&mut ws, "f_ana_items_kind", "ana_items_loads");
    assert_eq!(ws.sheet("f_ana_items").rows.len(), 2);
    button(&mut ws, "f_ana_mark_all");
    // They differ in X and Z; only Y is written.
    assert!(value(&ws, "f_ana_items_unlike").is_some());
    ws.set_field("f_ana_force_y", FieldValue::Number(7.0));
    ws.set_field_text("f_ana_items[#0, #7]", "no");
    ws.set_field_text("f_ana_items[#0, #0]", "Side.1");
    ws.ok();
    accepted(&ws);
    let study = &analysis(&ws).studies[0];
    assert!(study.loads.is_empty());
    let own: Vec<Load> = study.off.loads.iter().map(|l| l.what).collect();
    assert_eq!(
        own,
        [
            Load::DistributedForce([-100.0, 7.0, 0.0]),
            Load::DistributedForce([0.0, 7.0, -30.0])
        ]
    );
    assert_eq!(study.off.loads[0].name, "Side.1");
    assert!(ws.run("undo"));
    assert_eq!(analysis(&ws).studies[0].loads.len(), 2);
}

/// A half of a bar pulled at both ends: the plane of the cut holds it along,
/// and what is left free has to be held besides.
#[test]
fn a_cut_face_is_held_as_the_other_half_would() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.run("ana_half_model"));
    for (at, n) in [
        (DVec3::new(0.0, 10.0, 5.0), -DVec3::X),
        (DVec3::new(60.0, 0.0, 5.0), -DVec3::Y),
        (DVec3::new(60.0, 10.0, 0.0), -DVec3::Z),
    ] {
        click_at(&mut ws, at, n);
    }
    assert!(matches!(
        value(&ws, "f_ana_faces"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Several(3)),
            ..
        })
    ));
    ws.ok();
    accepted(&ws);
    let held = &analysis(&ws).studies[0].restraints;
    assert_eq!(held.len(), 3, "one for each plane");
    assert!(held.iter().all(|r| r.what == Restraint::SurfaceSlider));
    press(&mut ws, -1000.0);
    let v = solve(&mut ws);
    assert!((v.max_von_mises - 5.0).abs() < 1e-3, "{v:?}");
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
}
