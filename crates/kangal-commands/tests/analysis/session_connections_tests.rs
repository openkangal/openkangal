// SPDX-License-Identifier: AGPL-3.0-or-later
//! Connections and face groups (docs/design/analysis-bodies.md) as a user
//! sets them: changed, all bolts at once, made by hand, found again.

use crate::analysis::{item, Analysis, Behaviour, BoltValues, FillRule, Origin};
use crate::analysis_state::{structure_warnings, Warning};
use crate::bodies_tests::click_row;
use crate::bolted_joint::{bolted_analysis, click_at};
use crate::command::FieldValue;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec3;

fn analysis(ws: &Workspace) -> &Analysis {
    ws.cx.doc.analysis().unwrap()
}

/// Opens the connection `pick` chooses.
fn edit(ws: &mut Workspace, pick: impl Fn(&crate::analysis::Connection) -> bool) {
    let c = analysis(ws).connections.iter().find(|c| pick(c));
    let id = item(c.expect("a connection").id);
    ws.click_empty();
    ws.click(id, false);
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.active_id(), Some("ana_connection"));
}

fn choose(ws: &mut Workspace, key: &str, options: &'static [&'static str], selected: usize) {
    ws.set_field(key, FieldValue::Choice { options, selected });
}

#[test]
fn connections_are_changed_made_and_found_again() {
    let mut ws = bolted_analysis();
    // Friction between the bracket and the flange.
    edit(&mut ws, |c| c.bolt.is_none() && c.name.contains("Bracket"));
    choose(&mut ws, "f_ana_behaviour", Behaviour::KEYS, 3);
    ws.set_field("f_ana_friction", FieldValue::Number(0.2));
    ws.ok();
    accepted(&ws);
    let a = analysis(&ws);
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let told = structure_warnings(a, &a.studies[0], source);
    let friction = told.iter().filter(|w| matches!(w, Warning::Friction(_)));
    assert_eq!(friction.count(), 1);
    // All four bolts tightened from one.
    edit(&mut ws, |c| c.bolt.is_some());
    ws.set_field("f_ana_preload", FieldValue::Number(12_000.0));
    ws.set_field("f_ana_alike", FieldValue::Bool(true));
    ws.ok();
    accepted(&ws);
    let a = analysis(&ws);
    let tight = Behaviour::Bolt(BoltValues {
        preload: Some(12_000.0),
        ..Default::default()
    });
    assert_eq!(
        a.connections
            .iter()
            .filter(|c| c.behaviour == tight)
            .count(),
        4
    );
    let before = a.connections.clone();

    // Finding again adds nothing and keeps what was set.
    assert!(ws.run("ana_find"));
    ws.set_field("f_ana_find", FieldValue::Button { enabled: true });
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(&ws);
    let after = &analysis(&ws).connections;
    assert_eq!(after.len(), before.len());
    for (b, n) in before.iter().zip(after) {
        assert_eq!((b.id, b.behaviour, b.origin), (n.id, n.behaviour, n.origin));
    }
    let changed = after.iter().filter(|c| c.origin == Origin::Changed);
    assert_eq!(changed.count(), 5);

    // The connection of the bracket is deleted and made by hand.
    let found = after
        .iter()
        .find(|c| c.name.contains("Bracket") && c.bolt.is_none());
    let id = item(found.unwrap().id);
    ws.click_empty();
    ws.click(id, false);
    assert!(ws.run("delete"));
    assert_eq!(analysis(&ws).connections.len(), before.len() - 1);
    assert!(ws.run("ana_connection"));
    click_at(&mut ws, DVec3::new(0.0, 0.0, 24.0), -DVec3::Z);
    ws.set_field(
        "f_ana_side_second",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    click_at(&mut ws, DVec3::new(0.0, 0.0, 24.0), DVec3::Z);
    ws.ok();
    accepted(&ws);
    let made = analysis(&ws).connections.last().unwrap();
    assert_eq!(made.origin, Origin::User);
    assert_eq!(made.behaviour, Behaviour::Bonded);
    assert!(made.name.contains("Bracket"), "{}", made.name);
}

#[test]
fn bolts_are_joined_as_solids() {
    let mut ws = bolted_analysis();
    assert!(ws.run("ana_find"));
    let options = &["ana_bolts_beams", "ana_bolts_solids"];
    choose(&mut ws, "f_ana_find_bolts", options, 1);
    ws.ok();
    accepted(&ws);
    let a = analysis(&ws);
    assert!(a.connections.iter().all(|c| c.bolt.is_none()));
    // Each bolt under its head and in its thread, and the two contacts.
    assert_eq!(a.connections.len(), 2 + 4 * 2);
}

#[test]
fn a_connection_joins_two_bodies() {
    let mut ws = bolted_analysis();
    assert!(ws.run("ana_connection"));
    click_at(&mut ws, DVec3::new(0.0, 0.0, 0.0), -DVec3::Z);
    ws.set_field(
        "f_ana_side_second",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    click_at(&mut ws, DVec3::new(-50.0, 0.0, 6.0), -DVec3::X);
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_same_body"));
}

#[test]
fn a_group_takes_the_faces_of_the_same_radius() {
    let mut ws = bolted_analysis();
    assert!(ws.run("ana_face_group"));
    ws.set_field_text("f_ana_group_name", "Holes");
    let shapes = &ws.cx.build.shapes;
    let hole = shapes.iter().find_map(|s| {
        let of = |f: &kangal_kernel::brep::Face| match &f.surface {
            kangal_kernel::surface::Surface::Cylinder(c) => (c.radius - 4.5).abs() < 1e-6,
            _ => false,
        };
        Some((s.feature, s.solid.faces.iter().position(of)?))
    });
    let (f, face) = hole.expect("a hole of the lower flange");
    ws.click_sub(f, crate::naming::SubRef::Face(face), false);
    choose(&mut ws, "f_ana_fill", FillRule::KEYS, 2);
    ws.ok();
    accepted(&ws);
    let group = analysis(&ws).groups[0].clone();
    assert_eq!(group.name, "Holes");
    assert!(group.faces().count() >= 4, "{}", group.faces().count());

    // A clamp on the group stands on all of them.
    assert!(ws.run("ana_clamp"));
    click_row(&mut ws, "f_ana_groups", "Holes");
    ws.ok();
    accepted(&ws);
    let a = analysis(&ws);
    let clamp = &a.studies[0].restraints[0];
    assert_eq!(clamp.groups, [group.id]);
    assert!(clamp.supports.is_empty());
    // It is in use: Delete leaves it.
    ws.click_empty();
    ws.click(item(group.id), false);
    ws.run("delete");
    assert_eq!(analysis(&ws).groups.len(), 1);
}
