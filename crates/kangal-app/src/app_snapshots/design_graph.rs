// SPDX-License-Identifier: AGPL-3.0-or-later
//! A design graph (docs/design/design-loop.md): the ready example after its
//! rounds, and its designs side by side.

use super::study_map::{bent_beam, ok, run};
use super::*;
use kangal_core::artisan::engine::Value;
use kangal_core::artisan::ArtisanEdit;
use kangal_core::design_loop::engine::{End, VARIABLE};
use kangal_core::design_loop::LoopEdit;

/// The example on a beam 10 mm high, run until its requirement holds.
fn found() -> Harness<'static, App> {
    let mut h = harness_sized(egui::vec2(1400.0, 800.0));
    bent_beam(&mut h);
    run(&mut h, "new_design_graph");
    run(&mut h, "graph_example");
    let s = &mut h.state_mut().session;
    let all = s.cx.graph.dimensions();
    let height = all.iter().find(|d| d.row.value == 10.0);
    let height = height.expect("the height of the beam").key();
    let nodes = &s.design_graph().unwrap().graph.graph().nodes;
    let variable = nodes.iter().find(|n| n.ty == VARIABLE).unwrap().id;
    let change = ArtisanEdit::SetOption {
        node: variable,
        name: "of".into(),
        value: Value::Text(height),
    };
    s.graph_edit(&LoopEdit::Blocks { change }).unwrap();
    run(&mut h, "graph_run");
    let s = &h.state().session;
    let history = &s.design_graph().unwrap().history;
    assert_eq!(history.end, Some(End::Holds), "{:?}", s.status_text);
    h.state_mut().artisan_canvas.show_all();
    h
}

fn light(h: &mut Harness<'static, App>) {
    let interface = h.state_mut().session.interface_mut();
    assert!(interface.set("theme", &serde_json::json!("light")));
}

#[test]
fn the_example_after_its_rounds() {
    let _gpu = gpu();
    let mut h = found();
    h.run_steps(3);
    // Into the design from the height, and out to the stress.
    assert_eq!(h.state().artisan_canvas.ways_screen().len(), 2);
    snap(&mut h, "design_graph");
    light(&mut h);
    snap(&mut h, "design_graph_light");
}

#[test]
fn designs_side_by_side() {
    let _gpu = gpu();
    let mut h = found();
    run(&mut h, "graph_compare");
    snap(&mut h, "design_graph_compare");
    light(&mut h);
    snap(&mut h, "design_graph_compare_light");
    ok(&mut h);
}
