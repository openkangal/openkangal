// SPDX-License-Identifier: AGPL-3.0-or-later
//! The meshing tools on several bodies (docs/design/analysis-bodies.md,
//! "Meshes"): all of them or one, and the same element size on both sides
//! of a connection.

use crate::analysis::{Behaviour, WeldForm};
use crate::bars::{analysis_of, clamp, push_down, Made};
use crate::bodies_tests::click_row;
use crate::command::FieldValue;
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use kangal_commands::analysis_body_meshes::plan;

/// The elements the open window tells of.
fn elements(ws: &Workspace) -> usize {
    let text = ws.field_text("f_ana_elements");
    let first = text.split(' ').next().unwrap();
    first.parse().unwrap_or_else(|_| panic!("{text}"))
}

fn body_names(ws: &Workspace) -> Vec<String> {
    let a = ws.cx.doc.analysis().unwrap();
    a.bodies.iter().map(|b| b.name.clone()).collect()
}

#[test]
fn make_mesh_makes_and_shows_all_bodies_or_one() {
    let mut ws = analysis_of(Made::TwoComponents);
    let names = body_names(&ws);
    assert!(ws.run("ana_quality"));
    click_row(&mut ws, "f_ana_mesh_body", &names[1]);
    ws.ok();
    assert_eq!(ws.error, None);
    // Only that one was made, and it is in the window that opened.
    assert_eq!(ws.cx.analysis.body_meshes.len(), 1);
    ws.cancel();

    ws.click_empty();
    assert!(ws.run("ana_make_mesh"));
    assert_eq!(ws.error, None);
    let kept = ws.cx.analysis.body_meshes.clone();
    assert_eq!(kept.len(), 2);
    let all = elements(&ws);
    assert_eq!(all, kept.values().map(|m| m.elements()).sum::<usize>());
    assert!(ws.field_text("f_ana_quality").len() > 3);
    // Both bars give way to their elements; with one chosen only that one.
    assert_eq!(ws.visible().solids.len(), 0);
    click_row(&mut ws, "f_ana_mesh_body", &names[0]);
    assert!(elements(&ws) < all);
    assert_eq!(ws.visible().solids.len(), 1);
    ws.cancel();

    // The Mesh dialog tells about as many.
    assert!(ws.run("ana_mesh"));
    let told = ws.field_text("f_ana_estimate");
    let digits: String = told.chars().filter(char::is_ascii_digit).collect();
    let told: f64 = digits.parse().unwrap();
    assert!(
        (0.5..2.0).contains(&(told / all as f64)),
        "{told} for {all}"
    );
    ws.cancel();

    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    solve(&mut ws);
    for (stamp, mesh) in &kept {
        let now = &ws.cx.analysis.body_meshes[stamp];
        assert!(std::sync::Arc::ptr_eq(mesh, now), "not made again");
    }
}

/// The two bars are welded end on end: beside the seam both get two elements
/// over their thickness of 10, whatever the size of the mesh, until it is
/// switched off.
#[test]
fn a_weld_has_small_elements_beside_it() {
    let mut ws = analysis_of(Made::TwoComponents);
    let choice = |options, selected| FieldValue::Choice { options, selected };
    assert!(beside(&ws).is_empty());
    edit_connection(&mut ws, |ws| {
        ws.set_field("f_ana_behaviour", choice(Behaviour::KEYS, 7));
        ws.set_field("f_ana_weld_form", choice(WeldForm::KEYS, 1));
    });
    assert_eq!(beside(&ws), [5.0, 5.0]);
    set_connection(&mut ws, "f_ana_weld_fine", FieldValue::Bool(false));
    assert!(beside(&ws).is_empty());
}

/// The sizes in regions of both bars.
fn beside(ws: &Workspace) -> Vec<f64> {
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let plan = plan(a, &a.studies[0], source).unwrap();
    let regions = plan.iter().flat_map(|p| &p.spec.detail.influences);
    regions.map(|r| r.size).collect()
}

/// The sizes the first bar is given on its faces beside its own.
fn sizes_on_first(ws: &Workspace) -> Vec<f64> {
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let plan = plan(a, &a.studies[0], source).unwrap();
    plan[0].spec.local_sizes.iter().map(|s| s.1).collect()
}

fn set_connection(ws: &mut Workspace, key: &'static str, value: FieldValue) {
    edit_connection(ws, |ws| ws.set_field(key, value));
}

fn edit_connection(ws: &mut Workspace, set: impl FnOnce(&mut Workspace)) {
    let a = ws.cx.doc.analysis().unwrap();
    let item = crate::analysis::item(a.connections[0].id);
    ws.click_empty();
    ws.click(item, false);
    assert!(ws.run("ana_edit"));
    set(ws);
    ws.ok();
    accepted(ws);
}

#[test]
fn faces_that_can_part_get_the_smaller_size_of_both_sides() {
    let mut ws = analysis_of(Made::TwoComponents);
    let second = body_names(&ws)[1].clone();
    assert!(ws.run("ana_bodies"));
    click_row(&mut ws, "f_ana_bodies", &second);
    ws.set_field("f_ana_body_own_size", FieldValue::Bool(true));
    ws.set_field("f_ana_body_size", FieldValue::Length(4.0));
    ws.ok();
    accepted(&ws);
    // Bonded faces are joined well with unlike elements.
    assert!(sizes_on_first(&ws).is_empty());
    let same = "f_ana_same_size";
    set_connection(&mut ws, same, FieldValue::Bool(true));
    assert_eq!(sizes_on_first(&ws).len(), 1);
    set_connection(&mut ws, same, FieldValue::Bool(false));
    assert!(sizes_on_first(&ws).is_empty());
    let touching = FieldValue::Choice {
        options: Behaviour::KEYS,
        selected: 2,
    };
    set_connection(&mut ws, "f_ana_behaviour", touching);
    let sizes = sizes_on_first(&ws);
    assert_eq!(sizes.len(), 1);
    assert!((sizes[0] - 4.0).abs() < 0.4, "{sizes:?}");
    set_connection(&mut ws, same, FieldValue::Bool(false));
    assert!(sizes_on_first(&ws).is_empty());
}

/// The bars lie end on end with the same outline: asked for, both meshes are made at once
/// and have the same nodes on the shared faces; else each stands for itself.
#[test]
fn bonded_bars_can_have_the_same_elements_where_they_meet() {
    let mut ws = analysis_of(Made::TwoComponents);
    let set = FieldValue::Bool(true);
    set_connection(&mut ws, "f_ana_same_mesh", set);
    let a = ws.cx.doc.analysis().unwrap();
    assert!(a.connections[0].same_mesh);
    ws.click_empty();
    assert!(ws.run("ana_make_mesh"));
    assert_eq!(ws.error, None);
    ws.cancel();
    let kept: Vec<_> = ws.cx.analysis.body_meshes.values().cloned().collect();
    assert_eq!(kept.len(), 2);
    let near = |p: &glam::DVec3, all: &[glam::DVec3]| all.iter().any(|q| p.distance(*q) < 1e-6);
    let [first, second] = [kept[0].places(), kept[1].places()];
    let met = first.iter().filter(|p| near(p, &second)).count();
    let back = second.iter().filter(|p| near(p, &first)).count();
    assert!(met > 8 && met == back, "{met} and {back}");
    for m in &kept {
        assert!(!m.notes().iter().any(|n| n.contains("not meshed like")));
    }
}
