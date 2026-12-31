// SPDX-License-Identifier: AGPL-3.0-or-later
//! An analysis of a product (docs/design/analysis-bodies.md) through the
//! workspace, from the product to the solution: a bolted joint
//! (`bolted_joint.rs`), its bodies, what holds and loads them, what goes
//! out of date, and the file.

use crate::analysis::{Behaviour, Origin};
use crate::analysis_bodies::taking;
use crate::analysis_state::{current, Status};
use crate::bolted_joint::{bolted_analysis, click_at, hold_and_load, BOLTS};
use crate::command::FieldValue;
use crate::static_case_tests::{accepted, tree_row};
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_analysis::structure::{JointKind, Load};
use kangal_commands::analysis_body_meshes::plan;
use kangal_commands::analysis_structure::case_of;

fn row_of(ws: &Workspace, key: &str, text: &str) -> usize {
    let rows = ws.list_rows(key);
    let found = (rows.iter()).position(|r| r.text.as_deref().is_some_and(|t| t.contains(text)));
    found.unwrap_or_else(|| panic!("no row {text}"))
}

/// Clicks the row of the list `key` that has `text`.
pub(super) fn click_row(ws: &mut Workspace, key: &str, text: &str) {
    let i = row_of(ws, key, text);
    let rows = ws.list_rows(key).len();
    ws.set_field(
        key,
        FieldValue::List {
            rows,
            selected: Some(i),
        },
    );
}

#[test]
fn a_bolted_joint_is_set_up_from_its_product() {
    let mut ws = bolted_analysis();
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.bodies.len(), 7);
    assert!(a.bodies.iter().all(|b| b.on));
    let bolts: Vec<_> = a.connections.iter().filter(|c| c.bolt.is_some()).collect();
    let faces = a.connections.iter().filter(|c| c.bolt.is_none());
    assert_eq!(bolts.len(), 4);
    // The flanges on each other, the bracket on the upper one.
    assert_eq!(faces.count(), 2);
    assert!(a.connections.iter().all(|c| c.origin == Origin::Found));
    // The four bolts stand together.
    assert_eq!(a.alike_to(bolts[2].id).len(), 4);

    hold_and_load(&mut ws);
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let study = current(a, &ws.cx.analysis).unwrap();
    let case = case_of(a, study, source, &plan(a, study, source).unwrap()).unwrap();
    // The bolts are beams, not bodies.
    let names: Vec<&str> = (case.structure.bodies.iter())
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert_eq!(case.structure.joints.len(), 6);
    let mut axes: Vec<(f64, f64)> = Vec::new();
    for j in &case.structure.joints {
        if let JointKind::Bolt(b) = &j.kind {
            assert!((b.diameter - 8.0).abs() < 1e-6);
            // The rim of the head of 16, and the threaded hole of 8.
            assert!((b.bearing[0] - 8.0).abs() < 1e-6, "{:?}", b.bearing);
            assert!((b.bearing[1] - 4.0).abs() < 1e-6, "{:?}", b.bearing);
            let along = (b.axis[1] - b.axis[0]).normalize();
            assert!(along.cross(DVec3::Z).length() < 1e-9);
            axes.push((b.axis[0].x, b.axis[0].y));
        }
    }
    for (x, y) in BOLTS {
        let near = |p: &(f64, f64)| (p.0 - x).abs() < 1e-6 && (p.1 - y).abs() < 1e-6;
        assert_eq!(axes.iter().filter(|p| near(p)).count(), 1);
    }
    assert_eq!(case.structure.restraints.len(), 1);
    let [Load::Faces { faces, .. }] = case.loads.as_slice() else {
        panic!("one load on faces");
    };
    // The force is on the bracket, the last of the three.
    assert_eq!(names[faces[0].body], names[2]);
}

#[test]
fn bodies_are_left_out_and_given_sizes_together() {
    let mut ws = bolted_analysis();
    hold_and_load(&mut ws);
    assert!(ws.run("ana_bodies"));
    click_row(&mut ws, "f_ana_bodies", "Lower");
    click_row(&mut ws, "f_ana_bodies", "Upper");
    ws.set_field("f_ana_body_own_size", FieldValue::Bool(true));
    ws.set_field("f_ana_body_size", FieldValue::Length(6.0));
    ws.ok();
    accepted(&ws);
    let sizes = |ws: &Workspace| -> Vec<Option<f64>> {
        let a = ws.cx.doc.analysis().unwrap();
        a.bodies.iter().map(|b| b.size).collect()
    };
    let given = sizes(&ws);
    assert_eq!(given.iter().filter(|s| **s == Some(6.0)).count(), 2);
    assert_eq!(given.iter().filter(|s| s.is_none()).count(), 5);

    // Without the bracket the force has nothing to stand on.
    assert!(ws.run("ana_bodies"));
    click_row(&mut ws, "f_ana_bodies", "Bracket");
    ws.set_field("f_ana_body_on", FieldValue::Bool(false));
    ws.ok();
    accepted(&ws);
    assert!(tree_row(&ws, "Bracket").text.contains("left out"));
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    assert_eq!(taking(a, source).len(), 2);
    assert!(ws.run("undo"));
    assert_eq!(
        ws.analysis_status(),
        Some(Status::OutOfDate { computed: false })
    );
    assert!(ws.run("undo"));
    assert!(sizes(&ws).iter().all(Option::is_none));
}

#[test]
fn a_loose_body_is_named_before_computing() {
    let mut ws = bolted_analysis();
    hold_and_load(&mut ws);
    let mut next = ws.cx.doc.analysis().unwrap().clone();
    // Only the bracket's connection is not a bolt's neighbour: turn both
    // face connections off, the bolts still hold the flanges.
    for c in next.connections.iter_mut().filter(|c| c.bolt.is_none()) {
        c.on = false;
    }
    *ws.cx.doc.analysis_mut().unwrap() = next;
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let on = taking(a, source);
    let study = current(a, &ws.cx.analysis).unwrap();
    let loose = crate::analysis_bodies::loose_bodies(a, study, &on);
    assert_eq!(loose.len(), 1);
    assert!(loose[0].contains("Bracket"));
}

#[test]
fn an_analysis_of_a_product_is_saved_and_opened() {
    let mut ws = bolted_analysis();
    hold_and_load(&mut ws);
    let before = ws.cx.doc.analysis().unwrap().clone();
    let text = ws.document_text();
    ws.open_document(&text, None).expect("it opens");
    assert_eq!(ws.cx.doc.analysis(), Some(&before));
    ws.sync_products();
    assert_eq!(
        ws.analysis_status(),
        Some(Status::OutOfDate { computed: false })
    );
}

#[test]
fn a_behaviour_puts_the_study_out_of_date_and_a_name_does_not() {
    let mut ws = bolted_analysis();
    hold_and_load(&mut ws);
    let stamp = |ws: &Workspace| {
        let a = ws.cx.doc.analysis().unwrap();
        let source = ws.cx.analysis.source.as_ref().unwrap();
        crate::analysis_state::stamp(a, current(a, &ws.cx.analysis).unwrap(), source)
    };
    let before = stamp(&ws);
    // A name says nothing about the values.
    let edit = |ws: &mut Workspace, f: &dyn Fn(&mut crate::analysis::Analysis)| {
        f(ws.cx.doc.analysis_mut().unwrap());
    };
    edit(&mut ws, &|a| a.connections[0].name = "Other".to_owned());
    assert_eq!(stamp(&ws), before);
    let faces = |a: &crate::analysis::Analysis| {
        a.connections.iter().position(|c| c.bolt.is_none()).unwrap()
    };
    edit(&mut ws, &|a| {
        let i = faces(a);
        a.connections[i].behaviour = Behaviour::Rough;
    });
    assert_ne!(stamp(&ws), before);
}

#[test]
fn a_bolted_joint_is_computed() {
    let mut ws = bolted_analysis();
    hold_and_load(&mut ws);
    let values = crate::static_case_tests::solve(&mut ws);
    // What holds it carries the whole force.
    let sum: DVec3 = (values.reactions.iter())
        .map(|r| DVec3::from(r.force))
        .sum();
    assert!(
        (sum - DVec3::new(-1000.0, 0.0, 0.0)).length() < 1.0,
        "{sum}"
    );
    let a = ws.cx.doc.analysis().unwrap();
    let study = current(a, &ws.cx.analysis).unwrap();
    let solution = study.solution.as_ref().unwrap();
    assert_eq!(solution.bodies.len(), 3);
    assert_eq!(solution.joints.len(), 6);
    // What joins the bracket carries it too.
    let bracket = (a.connections.iter())
        .find(|c| c.bolt.is_none() && c.name.contains("Bracket"))
        .unwrap();
    let joint = (solution.joints.iter())
        .find(|j| j.connection == bracket.id)
        .unwrap();
    assert!(
        (joint.force[0].abs() - 1000.0).abs() < 1.0,
        "{:?}",
        joint.force
    );
}

#[test]
fn a_restraint_takes_faces_of_several_bodies() {
    let mut ws = bolted_analysis();
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(-50.0, 0.0, 6.0), -DVec3::X);
    click_at(&mut ws, DVec3::new(-50.0, 0.0, 18.0), -DVec3::X);
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let on = &a.studies[0].restraints[0].supports;
    assert_eq!(on.len(), 2);
    assert_ne!(on[0].component, on[1].component);
}

#[test]
fn a_body_gets_a_material_found_by_search_at_the_temperature_of_the_analysis() {
    let mut ws = bolted_analysis();
    assert!(ws.run("ana_material"));
    ws.set_field("f_ana_material_temperature", FieldValue::Number(400.0));
    ws.ok();
    accepted(&ws);

    assert!(ws.run("ana_bodies"));
    click_row(&mut ws, "f_ana_bodies", "Lower");
    ws.set_field_text("f_mat_search", "s355, 20 to 600");
    let rows = ws.list_rows("f_mat_list").len();
    assert_eq!(rows, 2, "as in the part, and the one that is found");
    click_row(&mut ws, "f_mat_list", "Steel S355, 20 to 600");
    assert_eq!(ws.field_text("f_mat_young"), "147000 MPa");
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let young = |i: usize| {
        let body = &a.bodies[i];
        let own = crate::analysis_bodies::material_of_body(a, &a.studies[0], source, body);
        own.unwrap().young_modulus
    };
    assert_eq!(young(0), 147_000.0);
    assert_ne!(young(1), 147_000.0, "the others keep that of their part");
}
