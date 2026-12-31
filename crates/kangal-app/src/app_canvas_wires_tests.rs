// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wires of the Artisan canvas in the window (docs/design/canvas-wires.md):
//! one output forks to several inputs, off its dot and off a wire, no wire
//! goes behind a block, and a branch is cut alone.

use super::artisan_canvas_tests::{add, big, drag, graph, port, wire};
use super::harness_parts_tests::{right_click, H};
use super::tests::{menu, press};
use eframe::egui::{Modifiers, Pos2};
use kangal_core::artisan::engine::{NodeId, PortRef};

/// The middle of the longest piece of a wire.
pub(super) fn longest(way: &[Pos2]) -> Pos2 {
    let far = |p: &[Pos2]| p[0].distance(p[1]);
    let piece = way.windows(2).max_by(|a, b| far(a).total_cmp(&far(b)));
    let piece = piece.expect("a wire has two ends");
    piece[0].lerp(piece[1], 0.5)
}

fn way(h: &H, from: &PortRef, to: NodeId) -> Vec<Pos2> {
    let way = (h.state().artisan_canvas).wire_screen(from, &PortRef::new(to, "count"));
    way.unwrap_or_else(|| panic!("no wire into {to}"))
}

fn is_clear(h: &H, way: &[Pos2]) -> bool {
    graph(h).graph.nodes.iter().all(|n| {
        let block = h.state().artisan_canvas.node_screen(n.id).unwrap();
        let block = block.shrink(1.0);
        let inside =
            |p: &[Pos2]| (0..=30).any(|i| block.contains(p[0].lerp(p[1], i as f32 / 30.0)));
        !way.windows(2).any(inside)
    })
}

#[test]
fn one_output_forks_and_a_branch_is_cut_alone() {
    let mut h = big();
    menu(&mut h, "Tools", "Artisan Graph");
    h.run_steps(5);
    let count = add(&mut h, 250.0, 100.0, "5");
    let first = add(&mut h, 520.0, 30.0, "series");
    let second = add(&mut h, 520.0, 220.0, "series");
    // Left of what feeds it: its wire has to run back.
    let third = add(&mut h, 20.0, 400.0, "series");
    wire(&mut h, (count, "value"), (first, "count"));
    let from = PortRef::new(count, "value");
    // Off the wire, and once more off the dot.
    let grip = longest(&way(&h, &from, first));
    let to = port(&h, second, "count", false);
    drag(&mut h, grip, to, Modifiers::default());
    assert_eq!(graph(&h).graph.wires.len(), 2);
    wire(&mut h, (count, "value"), (third, "count"));
    let wires = graph(&h).graph.wires;
    assert_eq!(wires.len(), 3);
    assert!(wires.iter().all(|w| w.from == from));
    for to in [first, second, third] {
        assert!(is_clear(&h, &way(&h, &from, to)), "into {to}");
    }

    // The last piece of a way belongs to its branch alone.
    let end = way(&h, &from, second);
    let on = end[end.len() - 2].lerp(end[end.len() - 1], 0.4);
    right_click(&mut h, on);
    press(&mut h, "Disconnect");
    h.run_steps(3);
    let left: Vec<NodeId> = graph(&h).graph.wires.iter().map(|w| w.to.node).collect();
    assert_eq!(left, [first, third]);
}
