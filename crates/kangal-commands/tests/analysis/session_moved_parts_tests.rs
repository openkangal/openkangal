// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moved Part in a flow over time in the window (docs/design/flow-structure.md): a round
//! piston draws oil into a bore.

use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::plates::pad_of;
use crate::common::products::{circle, pad};
use crate::common::studies::{begin_study, begin_with_static_case};
use crate::flow_tests::{choose, computed, number, oil};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

const LENGTH: f64 = 60.0;
const PISTON: f64 = 40.0;
const WAY: f64 = 15.0;
const TIME: f64 = 0.1;

#[test]
fn a_piston_draws_oil_into_a_bore() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let middle = DVec2::new(10.0, 10.0);
    pad_of(&mut ws, 20.0, 20.0, LENGTH, Some((middle, 5.0)));
    ws.click_empty();
    assert!(ws.run("insert_body"));
    pad(&mut ws, false, circle(middle, 5.0), PISTON);
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    choose(&mut ws, "f_ana_flow_cells", 0);
    ws.set_field("f_ana_flow_over_time", FieldValue::Bool(true));
    number(&mut ws, "f_ana_flow_runs", TIME);
    let steps = FieldValue::Integer {
        value: 30,
        min: 2,
        max: 100_000,
    };
    ws.set_field("f_ana_flow_steps", steps);
    ws.set_field("f_ana_flow_from_rest", FieldValue::Bool(true));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_open_end"));
    click_at(&mut ws, DVec3::new(1.0, 1.0, LENGTH), DVec3::Z);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_moved_part"));
    click_at(&mut ws, DVec3::new(10.0, 10.0, 0.0), DVec3::NEG_Z);
    choose(&mut ws, "f_ana_moved_along", 2);
    ws.set_field_text("f_ana_moved_ways", &format!("0 0; {TIME} {}", -WAY));
    ws.ok();
    accepted(&ws);
    let v = computed(&mut ws);
    let course = v.course.unwrap();
    // Step by step: the inertia of the column, and the friction of a laminar flow in a round
    // pipe that starts from rest with this mean speed, computed apart in 200 rings. The
    // friction of what comes in new at the open end is somewhat higher.
    let friction = [
        (3, 0.00463),
        (9, 0.00782),
        (15, 0.00865),
        (21, 0.00608),
        (27, -0.00086),
        (30, -0.00586),
    ];
    println!("{:?}", course.history);
    let inertia = |s: f64| {
        let far = WAY * s * s * (3.0 - 2.0 * s);
        let mass = 870.0 * PI / 4.0 * 1e-4 * 1e-3 * (LENGTH - PISTON + far);
        let speed = 6.0 * s * (1.0 - s) * 1e-3 * WAY / TIME;
        // What comes in was at rest outside: the pressure at the end is lower by its speed.
        let draws = 0.5 * 870.0 * PI / 4.0 * 1e-4 * speed * speed;
        mass * (6.0 - 12.0 * s) * 1e-3 * WAY / (TIME * TIME) + draws
    };
    // The pressure behind it is lower at first: it is pulled up.
    for (step, rubs) in friction {
        let [at, .., push, _] = course.history[step - 1];
        let hand = inertia(at / TIME) + rubs;
        println!("{at}: {push} N for {hand}");
        assert!(
            (push - hand).abs() < 0.2 * 0.0274,
            "{at}: {push} for {hand}"
        );
    }
    assert!(ws.preview.is_some());
    ws.cancel();
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    let notes = &study.solution.as_ref().unwrap().notes;
    println!("{notes:?}");
    assert!(notes.iter().any(|n| n.contains("Moved Part.1")));
    assert!(notes.iter().any(|n| n.contains("sweep")));
}
