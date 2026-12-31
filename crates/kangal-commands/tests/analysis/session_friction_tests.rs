// SPDX-License-Identifier: AGPL-3.0-or-later
//! Friction and rough faces through the commands
//! (docs/design/analysis-bodies.md): a bar lying on another one, pressed down
//! with 1000 N and pushed along.

use crate::analysis::{item, Behaviour, JointCondition, JointValue};
use crate::bars::{analyse, half, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::products::product_of;
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::DVec3;

const PRESS: f64 = 1_000.0;

/// The analysis with its loads: the lower bar held from below, the upper one
/// pushed along with `push` N, the faces between them as `behaviour`.
fn lying(behaviour: Behaviour, push: f64) -> Workspace {
    let file = "/work/parts/Half.kpart";
    let (mut ws, _) = product_of(
        &[("Half", half)],
        &[file, file],
        &[DVec3::ZERO, DVec3::Z * 10.0],
    );
    analyse(&mut ws);
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.connections.len(), 1, "the faces between the bars");
    let id = item(a.connections[0].id);
    ws.click_empty();
    ws.click(id, false);
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.active_id(), Some("ana_connection"));
    ws.set_field(
        "f_ana_behaviour",
        FieldValue::Choice {
            options: Behaviour::KEYS,
            selected: behaviour.index(),
        },
    );
    if let Behaviour::Friction(f) = behaviour {
        ws.set_field("f_ana_friction", FieldValue::Number(f));
    }
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.connections[0].behaviour, behaviour);

    let middle = DVec3::new(LENGTH / 4.0, 10.0, 0.0);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, middle, -DVec3::Z);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_force"));
    click_at(&mut ws, middle + DVec3::Z * 20.0, DVec3::Z);
    ws.set_field("f_ana_force_x", FieldValue::Number(push));
    ws.set_field("f_ana_force_z", FieldValue::Number(-PRESS));
    ws.ok();
    accepted(&ws);
    ws
}

fn joint(ws: &mut Workspace) -> JointValue {
    solve(ws);
    let a = ws.cx.doc.analysis().unwrap();
    a.studies[0].solution.as_ref().unwrap().joints[0].clone()
}

/// The faces carry the push up to the friction times the pressure.
#[test]
fn friction_holds_a_push_below_its_limit() {
    let j = joint(&mut lying(Behaviour::Friction(0.3), 200.0));
    println!("{j:?}");
    assert!((j.force[0].abs() - 200.0).abs() < 0.5, "{:?}", j.force);
    assert!((j.force[2].abs() - PRESS).abs() < 0.5, "{:?}", j.force);
    assert_ne!(j.state, JointCondition::Open);
}

/// Beyond it nothing holds the upper bar, which is said instead of a result.
#[test]
fn a_push_beyond_the_friction_is_refused() {
    let mut ws = lying(Behaviour::Friction(0.3), 400.0);
    assert!(ws.run("ana_compute"));
    ws.ok();
    let said = format!("{:?}", ws.error);
    println!("{said}");
    assert!(ws.error.is_some(), "a bar that slides away was computed");
    let a = ws.cx.doc.analysis().unwrap();
    assert!(a.studies[0].solution.is_none());
}

/// Rough faces do not slide, whatever pushes along, as long as they touch.
#[test]
fn rough_faces_hold_the_same_push() {
    let j = joint(&mut lying(Behaviour::Rough, 400.0));
    println!("{j:?}");
    assert!((j.force[0].abs() - 400.0).abs() < 1.0, "{:?}", j.force);
    assert!(j.area > 0.0 && j.pressure > 0.0);
}
