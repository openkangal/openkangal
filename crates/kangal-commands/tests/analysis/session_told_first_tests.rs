// SPDX-License-Identifier: AGPL-3.0-or-later
//! What shells refuse is told all at once and before any mesh, and why a
//! computation failed stands first (docs/design/told-before.md, "Refused before
//! the mesh").

use crate::analysis::{Behaviour, Origin};
use crate::bars::{analyse, analysis_of, clamp, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::naming::SubRef;
use crate::plies_in_study_tests::{strip, WIDE};
use crate::static_case_tests::accepted;
use crate::steps::choice;
use crate::workspace::Workspace;
use glam::DVec3;

fn thin_part(ws: &mut Workspace) {
    assert!(begin_study(ws, "ana_case_thin_part"));
    ws.ok();
    accepted(ws);
}

fn has_row(ws: &Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

/// The rows of notes in Compute.
fn notes(ws: &Workspace) -> Vec<String> {
    let rows = ws.list_rows("f_ana_notes").into_iter();
    rows.filter_map(|r| r.text).collect()
}

/// A connection that slides, and a force from a point on both bodies.
fn two_that_are_refused() -> Workspace {
    let mut ws = analysis_of(Made::TwoBodies);
    thin_part(&mut ws);
    clamp(&mut ws);
    let c = &mut ws.cx.doc.analysis_mut().unwrap().connections[0];
    (c.behaviour, c.name) = (Behaviour::Sliding, "Joint".into());
    assert!(ws.run("ana_remote"));
    click_at(&mut ws, DVec3::new(20.0, 10.0, 10.0), DVec3::Z);
    click_at(&mut ws, DVec3::new(LENGTH - 20.0, 10.0, 10.0), DVec3::Z);
    ws.set_field("f_ana_force_z", FieldValue::Number(-100.0));
    ws.ok();
    accepted(&ws);
    ws
}

#[test]
fn all_that_is_refused_is_told_at_once() {
    let mut ws = two_that_are_refused();
    let study = ws.current_study().unwrap();
    let load = ws.cx.doc.analysis().unwrap().study(study).unwrap().loads[0]
        .name
        .clone();
    let both = |t: &str| {
        t.contains("Joint: shells and beams can only be bonded")
            && t.contains(&format!("{load} is on several bodies"))
    };
    // Before it is computed.
    assert!(ws.compute_studies(Some(study)));
    let before = notes(&ws).join("\n");
    assert!(both(&before), "{before}");
    // And as the reason, without a mesh.
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_failed"));
    let failed = &ws.cx.analysis.failed[&study].1;
    assert!(both(failed), "{failed}");
    assert!(ws.field_text("f_ana_status").contains(failed));
}

#[test]
fn what_only_touches_is_bonded_by_one_press() {
    let mut ws = two_that_are_refused();
    let study = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(study)));
    assert!(has_row(&ws, "f_ana_bond_all"));
    ws.press("f_ana_bond_all");
    assert_eq!(ws.error, None);
    let c = &ws.cx.doc.analysis().unwrap().connections[0];
    assert_eq!(
        (c.behaviour, c.origin),
        (Behaviour::Bonded, Origin::Changed)
    );
    assert_eq!(ws.active_id(), Some("ana_compute"));
    assert!(!has_row(&ws, "f_ana_bond_all"));
}

/// A second ply on a circle only: its small rim is neither a side nor an end. So
/// thin a sheet is also told to move far, before it is computed.
#[test]
fn the_step_of_a_ply_is_named_before_the_mesh() {
    let (mut ws, _) = strip(&[]);
    let mut layups = ws.cx.doc.state.features.iter();
    let layup = layups.find(|f| matches!(f.kind, crate::doc::FeatureKind::Layup(_)));
    let layup = layup.unwrap().id;
    ws.activate(layup);
    ws.set_field_text("f_layup_laminate", "[0/0]");
    ws.set_field(
        "f_layup_plies",
        FieldValue::List {
            rows: 2,
            selected: Some(1),
        },
    );
    ws.set_field_text("f_layup_rule", "tube(100,0,50; 0,1,0; 30)");
    ws.ok();
    assert_eq!(ws.error, None);
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_thin_part"));
    ws.set_field("f_ana_thin_made_of", choice(1));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_clamp"));
    let found = ws.cx.build.shapes.iter().find_map(|s| {
        let faces = &s.solid.faces;
        // On a flat skin the circle is laid in straight pieces, each a small
        // plane 30 from its axis; the ends of the strip are further away.
        let step = faces.iter().position(|f| {
            f.plane().is_some_and(|q| {
                let n = q.x.cross(q.y);
                let off = (DVec3::new(100.0, 0.0, 50.0) - q.origin).dot(n).abs();
                n.y.abs() < 1e-6 && (off - 30.0).abs() < 1.0
            })
        });
        let end = |x: f64| {
            faces.iter().position(|f| {
                let at = |z: f64| DVec3::new(x, 0.0, z * WIDE);
                let on = |p: DVec3| (f.surface.eval(f.surface.project(p)) - p).length() < 1e-6;
                on(at(0.2)) && on(at(0.8)) && on(at(0.5) + DVec3::Y)
            })
        };
        Some((s.feature, step?, end(0.0)?))
    });
    let (body, step, end) = found.expect("the step and the end");
    for face in [step, end] {
        ws.click_sub(body, SubRef::Face(face), false);
    }
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_pressure"));
    let large = |s: &crate::build::Shape| {
        let faces = 0..s.solid.faces.len();
        faces.max_by(|a, b| {
            let area = |f: &usize| kangal_kernel::detail::area_of(&s.solid, &[*f]);
            area(a).total_cmp(&area(b))
        })
    };
    let large = ws.cx.build.shape(body).and_then(large).unwrap();
    ws.click_sub(body, SubRef::Face(large), false);
    ws.set_field("f_ana_pressure", FieldValue::Number(0.001));
    ws.ok();
    accepted(&ws);
    let study = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let clamp = &a.study(study).unwrap().restraints[0];
    let label = |i: usize| clamp.supports[i].label.clone();
    let (step, end) = (label(0), label(1));
    assert!(ws.compute_studies(Some(study)));
    let told = notes(&ws).join("\n");
    let line = format!("{step} is neither a side nor an end of a thin wall");
    assert!(told.contains(&line), "{told}");
    assert!(!told.contains(&format!("{end} is neither")), "{told}");
    assert!(told.contains("switch on Bends Far"), "{told}");
}
