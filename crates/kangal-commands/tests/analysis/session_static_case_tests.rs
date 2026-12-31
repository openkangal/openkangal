// SPDX-License-Identifier: AGPL-3.0-or-later
//! Analysis (docs/design/analysis-document.md) through the
//! workspace, as a user works: an L bracket with a filleted corner and two
//! screw holes, New Analysis on it, the mesh, Clamp on the walls of the
//! holes, Pressure on the plate, Compute and Results; then the part
//! changes, a face is lost, values change and come back with Undo, and the
//! analysis is saved and opened. The displacement is held against beam
//! theory, as in the tests of `kangal-analysis`.

use crate::analysis_state::{Missing, Status};
use crate::command::{FieldValue, Pick};
use crate::common::products::{id_of, pad, rectangle};
use crate::common::studies::begin_with_static_case;
use crate::doc::{FeatureId, LimitType};
use crate::naming::SubRef;
use crate::session::Session;
use crate::study_map::{Step, StepState};
use crate::workbench::WorkbenchId;
use crate::workspace::{DocumentId, DocumentKind, Workspace};
use crate::{analysis, AnalysisRow, RowMark};
use glam::{DVec2, DVec3};
use kangal_kernel::surface::Surface;

/// The planar face of the body through `p` that looks along `n`.
pub(super) fn plane_at(s: &Session, p: DVec3, n: DVec3) -> (FeatureId, usize) {
    let shape = &s.cx.build.shapes[0];
    let found = shape.solid.faces.iter().position(|f| {
        f.plane().is_some_and(|q| {
            let own = q.x.cross(q.y);
            own.dot(n) > 0.999 && (p - q.origin).dot(own).abs() < 1e-6
        })
    });
    (shape.feature, found.expect("a plane there"))
}

/// The walls of the holes.
pub(super) fn hole_walls(s: &Session) -> Vec<(FeatureId, usize)> {
    let shape = &s.cx.build.shapes[0];
    let faces = shape.solid.faces.iter().enumerate();
    faces
        .filter(|(_, f)| match &f.surface {
            Surface::Cylinder(c) => (c.radius - 4.5).abs() < 1e-6,
            _ => false,
        })
        .map(|(i, _)| (shape.feature, i))
        .collect()
}

pub(super) fn accepted(s: &Session) {
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
}

/// The bracket: a plate 60 by 50 by 8, a wall 8 thick up to z = 80, the
/// inner edge filleted with 6 and two holes of diameter 9 through the wall
/// at z = 40; in steel when `steel`.
fn wall_bracket(ws: &mut Workspace, steel: bool) {
    pad(
        ws,
        false,
        rectangle(DVec2::ZERO, DVec2::new(60.0, 50.0)),
        8.0,
    );
    pad(
        ws,
        true,
        rectangle(DVec2::ZERO, DVec2::new(8.0, 50.0)),
        72.0,
    );
    ws.click_empty();
    assert!(ws.run("edge_fillet"));
    ws.set_field("f_fillet_radius", FieldValue::Length(6.0));
    let shape = &ws.cx.build.shapes[0];
    let inner = |v: usize| {
        let p = shape.solid.vertices[v];
        (p.x - 8.0).abs() < 1e-6 && (p.z - 8.0).abs() < 1e-6
    };
    let edge = shape.solid.edges.iter();
    let edge = edge.clone().position(|e| inner(e.start) && inner(e.end));
    let body = shape.feature;
    ws.click_sub(body, SubRef::Edge(edge.expect("the inner edge")), false);
    ws.ok();
    accepted(ws);
    for y in [12.5, 37.5] {
        ws.click_empty();
        assert!(ws.run("hole"));
        let at = DVec3::new(8.0, y, 40.0);
        let (f, face) = plane_at(ws, at, DVec3::X);
        ws.click_sub_at(f, SubRef::Face(face), at, false);
        let last = LimitType::ALL
            .iter()
            .position(|l| *l == LimitType::UpToLast);
        ws.set_field(
            "f_hole_extension",
            FieldValue::Choice {
                options: crate::commands::HOLE_EXTENSIONS,
                selected: last.unwrap(),
            },
        );
        ws.set_field("f_hole_diameter", FieldValue::Length(9.0));
        ws.ok();
        accepted(ws);
    }
    assert_eq!(hole_walls(ws).len() % 2, 0);
    if steel {
        ws.click_empty();
        assert!(ws.run("apply_material"));
        choose_steel(ws);
    }
}

pub(super) fn choose_steel(s: &mut Session) {
    choose_material(s, "Steel");
}

pub(super) fn choose_material(s: &mut Session, name: &str) {
    let wanted = crate::material::builtin(name).expect("built in");
    let family = FieldValue::Choice {
        options: crate::material::FAMILY_KEYS,
        selected: wanted.family.index(),
    };
    s.set_field("f_mat_family", family);
    let rows = s.list_rows("f_mat_list");
    let i = rows
        .iter()
        .position(|r| r.text.as_deref() == Some(&wanted.name));
    s.set_field(
        "f_mat_list",
        FieldValue::List {
            rows: rows.len(),
            selected: Some(i.expect("it is listed")),
        },
    );
    s.ok();
    accepted(s);
}

/// The bracket and an analysis of it (active), its part dialog closed.
pub(super) fn bracket_and_analysis(steel: bool) -> (Workspace, DocumentId, DocumentId) {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let part = ws.active_document().unwrap();
    wall_bracket(&mut ws, steel);
    assert!(ws.run("new_analysis"));
    let ana = ws.active_document().unwrap();
    assert_eq!(ws.active_id(), Some("ana_part"));
    assert_eq!(ws.list_rows("f_ana_part").len(), 1);
    begin_with_static_case(&mut ws);
    accepted(&ws);
    (ws, part, ana)
}

pub(super) fn click_faces(s: &mut Session, faces: &[(FeatureId, usize)]) {
    for &(f, face) in faces {
        s.click_sub(f, SubRef::Face(face), false);
    }
}

pub(super) fn plate_top(s: &Session) -> (FeatureId, usize) {
    plane_at(s, DVec3::new(40.0, 25.0, 8.0), DVec3::Z)
}

/// Mesh of 8 mm, Clamp on the holes, `p` MPa on the plate.
pub(super) fn set_up(ws: &mut Workspace, p: f64) {
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(8.0));
    ws.ok();
    accepted(ws);
    assert!(ws.run("ana_clamp"));
    // An empty box waits; it is no error.
    assert_eq!(ws.error, None);
    let walls = hole_walls(ws);
    click_faces(ws, &walls);
    ws.ok();
    accepted(ws);
    assert!(ws.run("ana_pressure"));
    let top = plate_top(ws);
    click_faces(ws, &[top]);
    ws.set_field("f_ana_pressure", FieldValue::Number(p));
    ws.ok();
    accepted(ws);
}

/// Compute, which opens Results; closes it.
pub(super) fn solve(ws: &mut Workspace) -> analysis::StaticValues {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.active_id(), Some("ana_results"));
    ws.cancel();
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    let solution = study.solution.as_ref().unwrap();
    solution.as_static().unwrap().clone()
}

pub(super) fn tree_row(ws: &Workspace, text: &str) -> AnalysisRow {
    let rows = ws.analysis_tree();
    let found = rows.iter().find(|r| r.text.starts_with(text));
    found.unwrap_or_else(|| panic!("no row {text}")).clone()
}

#[test]
fn a_bracket_is_analysed_from_the_commands() {
    let (mut ws, _part, ana) = bracket_and_analysis(true);
    assert!(ws.is_analysis());
    assert_eq!(ws.cx.workbench, WorkbenchId::Analysis);
    let entry = ws.documents().into_iter().find(|d| d.id == ana).unwrap();
    assert_eq!(entry.kind, DocumentKind::Analysis);
    // Nothing holds it yet: the tree and Compute say so, no value is shown.
    assert_eq!(
        ws.analysis_status(),
        Some(Status::Incomplete(vec![Missing::Restraint]))
    );
    assert!(!ws.enabled("ana_results"));
    assert_eq!(tree_row(&ws, "Restraints").mark, RowMark::Incomplete);
    set_up(&mut ws, 0.5);
    assert_eq!(
        ws.analysis_status(),
        Some(Status::OutOfDate { computed: false })
    );
    let s = solve(&mut ws);
    // Beam theory between its stiffest and softest reading, worked out in
    // `a_wall_bracket_bends_as_beam_theory_says` of kangal-analysis.
    assert!(0.0768 < s.max_displacement && s.max_displacement < 0.2550);
    assert!(s.max_displacement_at[0] > 59.9, "at the end of the plate");
    // 0.5 MPa on 46 by 50 mm, carried by the clamp.
    assert!((s.reaction[2] - 1150.0).abs() < 0.5);
    assert!(s.max_von_mises > 0.0 && s.energy.unwrap() > 0.0);
    // Results: the deformed part stands in for the part, in colours.
    assert!(ws.run("ana_results"));
    assert!(ws.preview.is_some());
    assert!(ws.preview_replaces().is_some());
    assert!(ws.field_text("f_ana_max_displacement").ends_with("mm"));
    ws.cancel();
    assert!(tree_row(&ws, "Largest von Mises").text.ends_with("MPa"));
}

fn solution_note(ws: &Workspace) -> String {
    let row = tree_row(ws, "Static Solution");
    row.note.expect("where the solution stands")
}

/// The steps of the first card of the map that say something changed.
fn changed_steps(ws: &Workspace) -> Vec<Step> {
    let map = ws.study_map();
    let steps = map.cards[0].steps.iter();
    let changed = steps.filter(|s| s.state == StepState::OutOfDate);
    changed.map(|s| s.step).collect()
}

#[test]
fn a_solution_is_current_only_for_what_it_was_computed_from() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let first = solve(&mut ws);
    // Definition of the pressure: twice as much.
    let row = tree_row(&ws, "Pressure.1");
    ws.click(row.item.unwrap(), false);
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.active_id(), Some("ana_pressure"));
    ws.set_field("f_ana_pressure", FieldValue::Number(1.0));
    ws.ok();
    accepted(&ws);
    assert_eq!(
        ws.analysis_status(),
        Some(Status::OutOfDate { computed: true })
    );
    assert!(!ws.enabled("ana_results"));
    // The tree and the map say what changed, at the step it came by.
    let note = solution_note(&ws);
    assert!(note.contains("Pressure.1 (was "), "{note}");
    assert!(
        !note.contains("Clamp.1") && !note.contains("Bracket"),
        "{note}"
    );
    assert_eq!(changed_steps(&ws), [Step::Loads, Step::Solution]);
    let shown = |ws: &Workspace| {
        let rows = ws.analysis_tree();
        let largest = |r: &AnalysisRow| r.text.starts_with("Largest") && r.text.contains(" : ");
        rows.iter().any(largest)
    };
    assert!(!shown(&ws), "no value of the old load is shown");
    // Undo brings back exactly what was computed.
    assert!(ws.run("undo"));
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    assert_eq!(changed_steps(&ws), []);
    assert!(shown(&ws));
    assert!(ws.run("redo"));
    let second = solve(&mut ws);
    let ratio = second.max_displacement / first.max_displacement;
    assert!((ratio - 2.0).abs() < 1e-6, "linear: {ratio}");
}

#[test]
fn an_edited_part_keeps_its_loads_or_names_the_lost_one() {
    let (mut ws, part, ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let before = solve(&mut ws);
    // A thicker plate: the supports stay, the solution is out of date.
    ws.activate_document(part);
    let plate = id_of(&ws, "Pad.1");
    ws.activate(plate);
    ws.set_field("f_length", FieldValue::Length(10.0));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.activate_document(ana);
    ws.sync_products();
    assert_eq!(
        ws.analysis_status(),
        Some(Status::OutOfDate { computed: true })
    );
    assert_eq!(changed_steps(&ws), [Step::Geometry, Step::Solution]);
    let after = solve(&mut ws);
    assert!(after.max_displacement < before.max_displacement);
    // Without the second hole the clamp lost a face, and says which.
    ws.activate_document(part);
    ws.click_empty();
    let hole = id_of(&ws, "Hole.2");
    ws.click(hole, false);
    assert!(ws.run("delete"));
    ws.ok();
    ws.activate_document(ana);
    ws.sync_products();
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(missing
        .iter()
        .all(|m| matches!(m, Missing::Face { item, .. } if item == "Clamp.1")));
    let row = tree_row(&ws, "Clamp.1");
    assert_eq!(row.mark, RowMark::Incomplete);
    assert!(row.note.unwrap().contains("Hole.2"));
}

#[test]
fn a_zero_load_warns_and_a_loose_part_is_refused() {
    let (mut ws, _part, _ana) = bracket_and_analysis(false);
    // No material: said, not guessed. The analysis takes its own.
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert_eq!(missing, [Missing::Material, Missing::Restraint]);
    assert!(ws.run("ana_material"));
    choose_steel(&mut ws);
    // A slider under the plate alone leaves it free to slide and turn.
    assert!(ws.run("ana_slider"));
    let under = plane_at(&ws, DVec3::ZERO, -DVec3::Z);
    click_faces(&mut ws, &[under]);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_force"));
    let top = plate_top(&ws);
    // A second click takes the face out, a third puts it back.
    click_faces(&mut ws, &[top, top]);
    assert!(ws
        .dialog()
        .unwrap()
        .iter()
        .any(|f| matches!(f.value, FieldValue::Slot { filled: None, .. })));
    click_faces(&mut ws, &[top]);
    assert!(ws.dialog().unwrap().iter().any(|f| matches!(
        f.value,
        FieldValue::Slot {
            filled: Some(Pick::FaceOn(..)),
            ..
        }
    )));
    ws.ok();
    accepted(&ws);
    assert!(tree_row(&ws, "Distributed Force.1").note.is_some());
    assert!(ws.run("ana_compute"));
    // Told before: that it is not held, and that the force is zero.
    let notes = ws.list_rows("f_ana_notes").into_iter();
    let notes: Vec<String> = notes.filter_map(|r| r.text).collect();
    assert!(notes[0].contains("free to move; ways left: 3"), "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("is zero")), "{notes:?}");
    ws.ok();
    assert!(ws.error.is_some());
    assert_eq!(ws.active_id(), Some("ana_compute"), "the reason stays");
    ws.cancel();
    let Some(Status::Failed(why)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    let ways = why.contains("along X, Y") && why.contains("about Z");
    assert!(ways, "{why}");
}

/// Wood is stiffer along its grain; a study of solids takes one stiffness for
/// all directions and says so before it is computed. Steel is alike.
#[test]
fn a_material_with_a_grain_is_said_to_be_taken_as_even() {
    let (mut ws, _part, _ana) = bracket_and_analysis(false);
    let notes = |ws: &mut Workspace| {
        assert!(ws.run("ana_compute"));
        let rows = ws.list_rows("f_ana_notes");
        ws.cancel();
        let of = |r: &crate::command::ListRow| r.text.clone().unwrap_or_default();
        rows.iter().map(of).collect::<Vec<_>>().join("; ")
    };
    for (name, told) in [("Oak", true), ("Steel", false)] {
        assert!(ws.run("ana_material"));
        choose_material(&mut ws, name);
        set_up(&mut ws, 1.0);
        let said = notes(&mut ws);
        assert_eq!(said.contains("along its grain"), told, "{name}: {said}");
    }
}

#[test]
fn an_analysis_is_saved_and_opened() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    solve(&mut ws);
    let text = ws.document_text();
    let back = crate::doc::Document::read(&text).unwrap();
    assert!(back.is_analysis());
    assert_eq!(back.analysis(), ws.cx.doc.analysis());
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["document"]["documents"].as_array().unwrap().len(), 1);
    // Opened from a text without a place, the values are still those of the
    // part; the picture needs its results file or another Compute.
    assert!(ws.run("close"));
    ws.open_document(&text, None).expect("it opens");
    ws.sync_products();
    // Opened and its map read, it is what was saved.
    assert_eq!(changed_steps(&ws), []);
    assert!(!ws.cx.doc.is_modified());
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    assert!(ws.run("ana_results"));
    let rows = ws.dialog().unwrap();
    assert!(!rows.iter().any(|f| f.key == "f_ana_show"));
    ws.cancel();
    // Delete removes the selected load; Undo brings it back.
    let item = tree_row(&ws, "Pressure.1").item.unwrap();
    ws.click(item, false);
    assert!(ws.run("delete"));
    assert!(ws.cx.doc.analysis().unwrap().studies[0].loads.is_empty());
    assert!(ws.run("undo"));
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
}
