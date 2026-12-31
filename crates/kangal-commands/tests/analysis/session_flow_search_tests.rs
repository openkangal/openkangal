// SPDX-License-Identifier: AGPL-3.0-or-later
//! Goal Search along the changes of a flow (docs/design/design-loop.md,
//! "Slopes"): the bore of a block opens until the oil passes with little loss
//! and the block still has its mass.

use super::design_graph_tests::{add, give, own, set, text, wire};
use super::flow_tests::{oil, put};
use super::static_case_tests::plane_at;
use crate::command::FieldValue;
use crate::common::plates::pad_of;
use crate::common::studies::{begin_study, begin_with_static_case};
use crate::design_loop::engine::{REQUIREMENT, SEARCH, VARIABLE};
use crate::design_loop::{NUMBER, RESULT, STUDY};
use crate::naming::SubRef;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_artisan::Value;

/// A block of 20 by 20 by 60 with a hole of 8 through it.
fn bored() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad_of(&mut ws, 20.0, 20.0, 60.0, None);
    assert!(ws.run("hole"));
    let at = DVec3::new(10.0, 10.0, 60.0);
    let (f, face) = plane_at(&ws, at, DVec3::Z);
    ws.click_sub_at(f, SubRef::Face(face), at, false);
    ws.set_field("f_hole_diameter", FieldValue::Length(8.0));
    ws.set_field("f_hole_depth", FieldValue::Length(60.0));
    ws.ok();
    accepted(&ws);
    crate::bolted_joint::steel(&mut ws);
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 1.0)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    ws
}

#[test]
fn a_bore_opens_until_the_loss_is_low_and_the_mass_is_kept() {
    let mut ws = bored();
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap().name.clone();
    assert!(ws.run("new_design_graph"));
    let all = ws.cx.graph.dimensions();
    let is_bore = |d: &&crate::graph_source::Dimension| d.row.name.ends_with("Diameter");
    let bore = all.iter().find(is_bore).expect("the hole").name();
    let variable = add(&mut ws, VARIABLE);
    set(&mut ws, variable, "of", text(&bore));
    set(&mut ws, variable, "low", Value::Number(6.0));
    set(&mut ws, variable, "high", Value::Number(16.0));
    let search = add(&mut ws, SEARCH);
    set(&mut ws, search, "most", Value::Integer(10));
    set(&mut ws, search, "steps", Value::Bool(true));
    let found = ["pressure_loss", "mass"].map(|of| {
        let node = add(&mut ws, RESULT);
        set(&mut ws, node, STUDY, text(&study));
        set(&mut ws, node, NUMBER, text(of));
        node
    });
    wire(&mut ws, (found[0], "value"), (search, "least"));
    let held = add(&mut ws, REQUIREMENT);
    wire(&mut ws, (found[1], "value"), (held, "value"));
    set(&mut ws, held, "at_least", Value::Bool(true));
    // A bore of 12 leaves this, kg.
    let kept = 7.86e-6 * 60.0 * (400.0 - std::f64::consts::PI * 36.0);
    give(&mut ws, held, "limit", kept);
    wire(&mut ws, (held, "use"), (search, "limits"));
    assert!(ws.run("graph_run"), "{:?}", ws.status_text);
    let history = &own(&ws).history;
    for r in &history.rounds {
        println!("{:?} {:?} {:?}", r.design, r.slopes, r.troubles);
    }
    let best = history.best.as_ref().unwrap();
    let round = &history.series()[best.rounds[0]];
    assert!(best.allowed);
    assert!((round.design[0].1 - 12.0).abs() < 0.3, "{:?}", round.design);
}
