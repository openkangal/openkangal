// SPDX-License-Identifier: AGPL-3.0-or-later
//! The canvas of a graph as an agent finds it open: it can be closed and
//! fitted from any tab (docs/design/artisan-core.md §16).

use super::*;

/// A part with one graph, its canvas open beside the Part Design tab.
fn open_canvas() -> (Agent, Value) {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "artisan_create"}));
    let s = &mut a.server.workspace;
    let id = s.take_graph_to_open().unwrap();
    s.begin_artisan_edits(id);
    assert!(!s.in_artisan());
    (a, json!(id.0))
}

#[test]
fn an_open_canvas_is_left_after_an_agent_edited_its_graph() {
    let (mut a, id) = open_canvas();
    let block = json!({"edit": "add_node", "type": "input.slider@1"});
    a.call("artisan_edit", json!({"feature": id, "edits": [block]}));
    assert!(a.server.workspace.graph_in_edit().is_some());
    a.call("run_command", json!({"command": "fit_graph"}));
    assert!(a.server.workspace.take_graph_fit());
    // Beside an open sketch too.
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("run_command", json!({"command": "artisan_leave"}));
    assert!(a.server.workspace.take_graph_left());
}

#[test]
fn without_a_canvas_the_answer_says_that_no_graph_is_open() {
    let mut a = Agent::new();
    for id in ["artisan_leave", "fit_graph"] {
        let r = a.try_call("run_command", json!({"command": id}));
        assert!(
            r.is_error && r.text.contains("No graph is open"),
            "{}",
            r.text
        );
    }
}

#[test]
fn a_design_graph_is_fitted() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "new_design_graph"}));
    a.call("run_command", json!({"command": "fit_graph"}));
    assert!(a.server.workspace.take_graph_fit());
}

#[test]
fn the_canvas_is_whole_split_or_a_strip_as_an_agent_asks() {
    use kangal_core::interface::program_window::{CanvasFill, GraphCanvas};
    let mut a = Agent::new();
    let to = |fill: &str| json!({"action": "canvas", "fill": fill});
    let r = a.try_call("program_window", to("whole"));
    assert!(
        r.is_error && r.text.contains("no graph canvas"),
        "{}",
        r.text
    );
    assert!(a.state()["graph_canvas"].is_null());
    let note = |a: &mut Agent, fill, alone| {
        let canvas = Some(GraphCanvas { fill, alone });
        a.server.workspace.interface_mut().note_graph_canvas(canvas);
    };
    note(&mut a, CanvasFill::Split, false);
    for fill in CanvasFill::ALL {
        a.call("program_window", to(fill.key()));
        let order = a.server.workspace.interface_mut().take_canvas_order();
        assert_eq!(order, Some(fill));
        note(&mut a, fill, false);
        assert_eq!(a.state()["graph_canvas"]["fill"], fill.key());
        let window = a.call("program_window", json!({}));
        assert_eq!(window["canvas"]["fill"], fill.key());
    }
    assert!(a.try_call("program_window", to("half")).is_error);
    // Beside a design graph is no view.
    note(&mut a, CanvasFill::Whole, true);
    assert!(a.try_call("program_window", to("strip")).is_error);
}
