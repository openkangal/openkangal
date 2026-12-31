// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Artisan canvas (G2) driven like a user: Tools > Artisan Graph
//! opens it, nodes come from the finder (double-click, type, Enter), wires
//! are dragged from port to port, values are typed into the inspector,
//! and the part gets the published points.

use super::harness_parts_tests::{
    button, double_click, key, key_mod, pause, tree_row, type_keys, H,
};
use super::tests::{click_at, harness_sized, menu};
use crate::files::MemoryFiles;
use eframe::egui::{self, Key, Modifiers, Pos2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use kangal_core::artisan::engine::{NodeId, PortRef};
use kangal_core::doc::FeatureId;

pub(super) fn big() -> H {
    harness_sized(MemoryFiles::default(), egui::vec2(2000.0, 1100.0))
}

/// The graph open in the canvas.
fn open(h: &H) -> FeatureId {
    h.state()
        .artisan_canvas
        .feature()
        .expect("the canvas is open")
}

pub(super) fn graph(h: &H) -> kangal_core::artisan::engine::GraphDoc {
    let id = open(h);
    h.state().session.artisan(id).unwrap().graph.clone()
}

/// A point of the canvas, from its top left.
fn at(h: &H, x: f32, y: f32) -> Pos2 {
    h.state().artisan_canvas.rect().min + egui::vec2(x, y)
}

/// Double-clicks empty canvas at (x, y), types `text` into the finder and
/// presses Enter; returns the node made.
pub(super) fn add(h: &mut H, x: f32, y: f32, text: &str) -> NodeId {
    let before = graph(h).graph.nodes.len();
    let p = at(h, x, y);
    double_click(h, p);
    type_keys(h, text);
    key(h, Key::Enter);
    h.run_steps(3);
    let g = graph(h);
    assert_eq!(g.graph.nodes.len(), before + 1, "'{text}' made no node");
    let id = g.graph.nodes.last().unwrap().id;
    assert_eq!(
        h.state()
            .artisan_canvas
            .selected()
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [id],
        "the new node is selected"
    );
    id
}

pub(super) fn port(h: &H, node: NodeId, name: &str, output: bool) -> Pos2 {
    h.state()
        .artisan_canvas
        .port_screen(node, name, output)
        .unwrap_or_else(|| panic!("no port {node}.{name}"))
}

/// A primary-button drag from `from` to `to` in small steps.
pub(super) fn drag(h: &mut H, from: Pos2, to: Pos2, modifiers: Modifiers) {
    pause(h);
    let ev = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    };
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(2);
    h.event(ev(from, true));
    h.run_steps(1);
    for k in 1..=12 {
        h.event(egui::Event::PointerMoved(from.lerp(to, k as f32 / 12.0)));
        h.run_steps(1);
    }
    h.event(ev(to, false));
    h.run_steps(3);
}

/// Drags a wire from output `a.0`.`a.1` to input `b.0`.`b.1`.
pub(super) fn wire(h: &mut H, a: (NodeId, &str), b: (NodeId, &str)) {
    let (from, to) = (port(h, a.0, a.1, true), port(h, b.0, b.1, false));
    drag(h, from, to, Modifiers::default());
    let want = (PortRef::new(a.0, a.1), PortRef::new(b.0, b.1));
    assert!(
        graph(h)
            .graph
            .wires
            .iter()
            .any(|w| (w.from.clone(), w.to.clone()) == want),
        "no wire {}.{} -> {}.{}: {:?}",
        a.0,
        a.1,
        b.0,
        b.1,
        h.state().artisan_canvas.message()
    );
}

/// Selects `node` by a click on its header.
fn select(h: &mut H, node: NodeId) {
    let r = h.state().artisan_canvas.node_screen(node).unwrap();
    pause(h);
    click_at(h, r.left_top() + egui::vec2(30.0, 10.0));
    assert!(h.state().artisan_canvas.selected().contains(&node));
}

/// Types `text` into the inspector field labelled `label` and presses Enter.
fn type_cell(h: &mut H, label: &str, text: &str) {
    type_cell_then(h, label, text, Key::Enter);
}

/// Types `text` into the inspector field labelled `label` and presses `end`.
fn type_cell_then(h: &mut H, label: &str, text: &str, end: Key) {
    let canvas = h.state().artisan_canvas.rect();
    let pos = h
        .query_all_by_label(label)
        .filter(|n| n.accesskit_node().role() == egui::Role::TextInput)
        // Not an output's publish-name field, which holds the port's name.
        .filter(|n| n.accesskit_node().value().is_none_or(|v| v != label))
        .map(|n| n.rect())
        .find(|r| r.left() > canvas.right() - 5.0)
        .unwrap_or_else(|| panic!("no inspector field '{label}'"))
        .center();
    pause(h);
    click_at(h, pos);
    h.run_steps(1);
    assert!(
        h.ctx.memory(|m| m.focused().is_some()),
        "no focus after a click on the field '{label}' at {pos:?}, selected {:?}",
        h.state().artisan_canvas.selected()
    );
    key_mod(h, Modifiers::COMMAND, Key::A);
    type_keys(h, text);
    key(h, end);
    // A few frames more: the field must not hand anything over again once
    // the typing ended (egui reports the lost focus on two frames).
    h.run_steps(5);
}

fn points(h: &H, id: FeatureId) -> Vec<kangal_core::DVec3> {
    h.state().session.artisan_results(id).unwrap().all_points()
}

/// A flange's bolt circle built on the canvas: a slider for the hole
/// count, the angle step from a formula, a series of angles, x and y on a
/// 40 mm radius, a point, published; then the count is changed in the
/// inspector, the canvas closed, and one Undo takes the whole graph away.
#[test]
fn a_bolt_circle_is_built_on_the_canvas_and_follows_its_slider() {
    let mut h = big();
    menu(&mut h, "Tools", "Artisan Graph");
    h.run_steps(5);
    let id = open(&h);
    assert!(graph(&h).graph.nodes.is_empty());

    let n = add(&mut h, 10.0, 10.0, "0..6..12");
    let step = add(&mut h, 10.0, 100.0, "=360/a");
    let series = add(&mut h, 220.0, 10.0, "series");
    let x = add(&mut h, 400.0, 10.0, "=40*cos(a * 1deg)");
    let y = add(&mut h, 400.0, 140.0, "=40*sin(a * 1deg)");
    let point = add(&mut h, 220.0, 270.0, "construct point");
    {
        let g = graph(&h);
        let ty = |n: NodeId| g.graph.node(n).unwrap().ty.clone();
        assert_eq!(ty(n), "input.slider@1");
        assert_eq!(ty(series), "seq.series@1");
        assert_eq!(ty(point), "vector.point@1");
        assert_eq!(ty(step), kangal_core::artisan::EXPRESSION);
    }

    wire(&mut h, (n, "value"), (step, "a"));
    wire(&mut h, (step, "result"), (series, "step"));
    wire(&mut h, (n, "value"), (series, "count"));
    wire(&mut h, (series, "series"), (x, "a"));
    wire(&mut h, (series, "series"), (y, "a"));
    wire(&mut h, (x, "result"), (point, "x"));
    wire(&mut h, (y, "result"), (point, "y"));

    // Publish the points from the inspector of the point node.
    select(&mut h, point);
    super::tests::press(&mut h, "Publish as points");
    let g = graph(&h);
    assert_eq!(g.graph.outputs.len(), 1);
    assert_eq!(g.graph.outputs[0].from, PortRef::new(point, "point"));
    let p = points(&h, id);
    assert_eq!(
        p.len(),
        6,
        "six holes: {:?}",
        h.state().session.artisan_report(id, false)
    );
    assert!(p.iter().all(|p| (p.length() - 40.0).abs() < 1e-9));

    // Eight holes: the slider's value typed into the inspector.
    select(&mut h, n);
    type_cell(&mut h, "value", "8");
    let count = |h: &H| graph(h).graph.node(n).map(|x| x.constants.clone());
    assert_eq!(
        points(&h, id).len(),
        8,
        "eight holes after Enter in the slider's value field: constants {:?}, message {:?}",
        count(&h),
        h.state().artisan_canvas.message(),
    );
    // Esc drops what was typed.
    type_cell_then(&mut h, "value", "5", Key::Escape);
    assert_eq!(
        points(&h, id).len(),
        8,
        "Esc keeps the value: constants {:?}",
        count(&h)
    );
    // The positions were kept in the layout layer.
    assert_eq!(graph(&h).layout.positions.len(), 6);

    // Closing ends the edit group: one Undo takes the graph back to empty.
    let close = h
        .query_all_by_label("Close")
        .map(|n| n.rect())
        .find(|r| r.left() > h.state().artisan_canvas.rect().left())
        .expect("the canvas's Close button")
        .center();
    click_at(&mut h, close);
    assert!(h.state().artisan_canvas.feature().is_none());
    assert!(h.state().session.graph_in_edit().is_none());
    h.state_mut().session.run("undo");
    h.run_steps(3);
    let g = h.state().session.artisan(id).unwrap().graph.clone();
    assert!(
        g.graph.nodes.is_empty(),
        "one Undo for the whole canvas session"
    );
}

/// Wrong types are refused with a reason, a wire end dragged off unwires,
/// a box selects, Delete removes, nodes move with a drag.
#[test]
fn the_canvas_refuses_wrong_types_unwires_moves_and_deletes() {
    let mut h = big();
    menu(&mut h, "Tools", "Artisan Graph");
    h.run_steps(5);
    let count = add(&mut h, 10.0, 10.0, "5");
    let series = add(&mut h, 220.0, 10.0, "series");
    let point = add(&mut h, 10.0, 200.0, "1, 2, 3");
    assert_eq!(graph(&h).graph.node(point).unwrap().ty, "vector.point@1");

    // A point cannot be a count: refused, the reason shown, no wire.
    let (from, to) = (
        port(&h, point, "point", true),
        port(&h, series, "count", false),
    );
    drag(&mut h, from, to, Modifiers::default());
    assert!(graph(&h).graph.wires.is_empty());
    assert!(h
        .state()
        .artisan_canvas
        .message()
        .is_some_and(|m| m.contains("point")));

    // Wired, then the wire's end dragged off the input: unwired.
    wire(&mut h, (count, "value"), (series, "count"));
    let end = port(&h, series, "count", false);
    drag(
        &mut h,
        end,
        end + egui::vec2(0.0, 150.0),
        Modifiers::default(),
    );
    assert!(graph(&h).graph.wires.is_empty(), "the wire was taken off");

    // A drag on a node moves it; the layout keeps where.
    let before = graph(&h).layout.positions[&series];
    let r = h.state().artisan_canvas.node_screen(series).unwrap();
    let grab = r.left_top() + egui::vec2(40.0, 10.0);
    drag(
        &mut h,
        grab,
        grab + egui::vec2(60.0, 40.0),
        Modifiers::default(),
    );
    let after = graph(&h).layout.positions[&series];
    assert!((after[0] - before[0] - 60.0).abs() < 2.0 && (after[1] - before[1] - 40.0).abs() < 2.0);

    // A box around the two upper nodes selects them; Delete removes them.
    let a = at(&h, 2.0, 2.0);
    let b = h
        .state()
        .artisan_canvas
        .node_screen(series)
        .unwrap()
        .right_bottom()
        + egui::vec2(5.0, 5.0);
    drag(&mut h, a, b, Modifiers::default());
    assert_eq!(h.state().artisan_canvas.selected().len(), 2);
    key(&mut h, Key::Delete);
    let g = graph(&h);
    assert_eq!(g.graph.nodes.len(), 1);
    assert_eq!(g.graph.nodes[0].id, point);
    // The part was not touched by the Delete key.
    assert!(h.state().session.artisan(open(&h)).is_ok());
}

/// Ctrl+C copies the selected nodes, Ctrl+V pastes them at the pointer
/// with their wire, selected.
#[test]
fn copied_nodes_paste_at_the_pointer_with_their_wire() {
    let mut h = big();
    menu(&mut h, "Tools", "Artisan Graph");
    h.run_steps(5);
    let count = add(&mut h, 10.0, 10.0, "5");
    let series = add(&mut h, 220.0, 10.0, "series");
    wire(&mut h, (count, "value"), (series, "count"));
    let a = at(&h, 2.0, 2.0);
    let b = h
        .state()
        .artisan_canvas
        .node_screen(series)
        .unwrap()
        .right_bottom()
        + egui::vec2(5.0, 5.0);
    drag(&mut h, a, b, Modifiers::default());
    assert_eq!(h.state().artisan_canvas.selected().len(), 2);
    key_mod(&mut h, Modifiers::COMMAND, Key::C);
    assert_eq!(
        h.state().artisan_canvas.clipboard().map(|f| f.nodes.len()),
        Some(2)
    );
    let target = at(&h, 40.0, 400.0);
    h.event(egui::Event::PointerMoved(target));
    h.run_steps(2);
    key_mod(&mut h, Modifiers::COMMAND, Key::V);
    let g = graph(&h);
    assert_eq!(g.graph.nodes.len(), 4);
    assert_eq!(g.graph.wires.len(), 2);
    let new: Vec<NodeId> = g.graph.nodes[2..].iter().map(|n| n.id).collect();
    assert_eq!(
        h.state()
            .artisan_canvas
            .selected()
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        new,
        "the pasted nodes are selected"
    );
    assert!(g
        .graph
        .wires
        .iter()
        .any(|w| w.from == PortRef::new(new[0], "value") && w.to == PortRef::new(new[1], "count")));
    // Pasted where the pointer was, below the originals.
    let y = g.layout.positions[&new[0]][1];
    assert!(y > g.layout.positions[&count][1] + 200.0, "{y}");
}

/// The tree opens a closed graph: a double-click on Artisan.1, and its
/// context menu's Edit Graph.
#[test]
fn the_tree_opens_the_graph_canvas() {
    let mut h = big();
    menu(&mut h, "Tools", "Artisan Graph");
    h.run_steps(5);
    let close = h
        .query_all_by_label("Close")
        .map(|n| n.rect())
        .find(|r| r.left() > h.state().artisan_canvas.rect().left())
        .unwrap()
        .center();
    click_at(&mut h, close);
    assert!(h.state().artisan_canvas.feature().is_none());

    let row = tree_row(&h, "Artisan.1");
    double_click(&mut h, row);
    assert!(
        h.state().artisan_canvas.feature().is_some(),
        "double-click opens it"
    );
    let close = h
        .query_all_by_label("Close")
        .map(|n| n.rect())
        .find(|r| r.left() > h.state().artisan_canvas.rect().left())
        .unwrap()
        .center();
    click_at(&mut h, close);

    let row = tree_row(&h, "Artisan.1");
    pause(&mut h);
    h.event(egui::Event::PointerMoved(row));
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(button(row, egui::PointerButton::Secondary, pressed));
        h.run_steps(1);
    }
    h.run_steps(3);
    super::tests::press(&mut h, "Edit Graph");
    h.run_steps(3);
    assert!(
        h.state().artisan_canvas.feature().is_some(),
        "Edit Graph opens it"
    );
}
