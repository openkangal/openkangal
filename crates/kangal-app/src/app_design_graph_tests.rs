// SPDX-License-Identifier: AGPL-3.0-or-later
//! A design graph in the window (docs/design/design-loop.md): it fills the
//! window, takes blocks from the finder, and offers a wire that closes a
//! circle as a feedback wire.

use super::artisan_canvas_tests::{big, drag};
use super::canvas_wires_tests::longest;
use super::harness_parts_tests::{double_click, key, type_keys, H};
use eframe::egui::{self, Key, Modifiers, Pos2};
use kangal_core::artisan::engine::{NodeId, PortRef, Value};
use kangal_core::artisan::ArtisanEdit;
use kangal_core::design_loop::engine::{DesignGraph, VARIABLE};
use kangal_core::design_loop::LoopEdit;

fn graph(h: &H) -> &DesignGraph {
    &h.state().session.design_graph().unwrap().graph
}

/// Adds the block the finder has for `text` at a point of the canvas.
fn add(h: &mut H, at: [f32; 2], text: &str) -> NodeId {
    let p = h.state().artisan_canvas.rect().min + egui::vec2(at[0], at[1]);
    let before = graph(h).graph().nodes.len();
    double_click(h, p);
    type_keys(h, text);
    key(h, Key::Enter);
    h.run_steps(3);
    let nodes = &graph(h).graph().nodes;
    assert_eq!(nodes.len(), before + 1, "'{text}' made no block");
    nodes.last().unwrap().id
}

fn port(h: &H, node: NodeId, name: &str, output: bool) -> Pos2 {
    let canvas = &h.state().artisan_canvas;
    canvas.port_screen(node, name, output).unwrap()
}

fn wire(h: &mut H, from: (NodeId, &str), to: (NodeId, &str)) {
    let (a, b) = (port(h, from.0, from.1, true), port(h, to.0, to.1, false));
    drag(h, a, b, Modifiers::default());
}

#[test]
fn a_wire_that_closes_a_circle_becomes_a_feedback_wire() {
    let mut h = big();
    assert!(h.state_mut().session.run("new_design_graph"));
    h.run_steps(4);
    let canvas = h.state().artisan_canvas.rect();
    assert!(canvas.width() > 1800.0, "it fills the window: {canvas:?}");

    let variable = add(&mut h, [300.0, 300.0], "design variable");
    assert_eq!(graph(&h).graph().nodes[0].ty, VARIABLE);
    let next = add(&mut h, [700.0, 300.0], "multiply");
    wire(&mut h, (variable, "value"), (next, "a"));
    assert_eq!(graph(&h).graph().wires.len(), 1);

    // Back to the variable: not refused, but offered over the rounds.
    wire(&mut h, (next, "result"), (variable, "value"));
    assert!(graph(&h).feedback.is_empty());
    type_keys(&mut h, "5");
    key(&mut h, Key::Enter);
    h.run_steps(3);
    let back = &graph(&h).feedback;
    assert_eq!(back.len(), 1, "{:?}", h.state().artisan_canvas.message());
    assert_eq!(back[0].start[0].as_number(), Some(5.0));

    // Pulled off its input, it is gone.
    let from = port(&h, variable, "value", false);
    let away = from + egui::vec2(-120.0, 160.0);
    drag(&mut h, from, away, Modifiers::default());
    assert!(graph(&h).feedback.is_empty());
    assert_eq!(graph(&h).graph().wires.len(), 1);
}

/// Each wire is an undo step of its own, a branch off another one too.
#[test]
fn a_branch_off_a_wire_is_undone_alone() {
    let mut h = big();
    assert!(h.state_mut().session.run("new_design_graph"));
    h.run_steps(4);
    let variable = add(&mut h, [300.0, 300.0], "design variable");
    let first = add(&mut h, [700.0, 200.0], "multiply");
    let second = add(&mut h, [700.0, 500.0], "multiply");
    wire(&mut h, (variable, "value"), (first, "a"));
    let from = PortRef::new(variable, "value");
    let canvas = &h.state().artisan_canvas;
    let way = canvas.wire_screen(&from, &PortRef::new(first, "a"));
    let grip = longest(&way.expect("the wire is drawn"));
    let to = port(&h, second, "a", false);
    drag(&mut h, grip, to, Modifiers::default());
    let wires = |h: &H| graph(h).graph().wires.clone();
    assert_eq!(wires(&h).len(), 2);
    assert!(wires(&h).iter().all(|w| w.from == from));
    assert!(h.state_mut().session.run("undo"));
    h.run_steps(3);
    let left = wires(&h);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].to, PortRef::new(first, "a"));
}

/// What Goal Search changes is led to by a way of its own, which is no wire
/// and cannot be cut.
#[test]
fn the_way_back_from_a_search_is_drawn() {
    let mut h = big();
    assert!(h.state_mut().session.run("new_design_graph"));
    h.run_steps(4);
    let variable = add(&mut h, [300.0, 300.0], "design variable");
    let search = add(&mut h, [900.0, 300.0], "goal search");
    assert!(h.state().artisan_canvas.ways_screen().is_empty());
    for (name, value) in [("low", 2.0), ("high", 9.0)] {
        let change = ArtisanEdit::SetOption {
            node: variable,
            name: name.into(),
            value: Value::Number(value),
        };
        let edit = LoopEdit::Blocks { change };
        h.state_mut().session.graph_edit(&edit).unwrap();
    }
    h.run_steps(3);
    let ways = h.state().artisan_canvas.ways_screen();
    assert_eq!(ways.len(), 1);
    let (from, to) = (ways[0][0], *ways[0].last().unwrap());
    let block = |n| h.state().artisan_canvas.node_screen(n).unwrap();
    assert!((from.x - block(search).right()).abs() < 1.0);
    assert!((to.x - block(variable).left()).abs() < 1.0);
    assert!(graph(&h).graph().wires.is_empty());
}
