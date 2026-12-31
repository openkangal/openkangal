// SPDX-License-Identifier: AGPL-3.0-or-later
//! The answers of calls whose preview is computed after them, as a window
//! does it (docs/design/long-operations.md, "Previews"): they tell what the
//! dialog holds now, and never a result that is not there yet.

use super::*;

impl Agent {
    /// A call that only fills a dialog, as the window handles it.
    fn fill(&mut self, name: &str, args: Value) -> Value {
        self.server.workspace.set_previews_later(true);
        let reply = self.call(name, args);
        self.server.workspace.set_previews_later(false);
        reply
    }

    /// The state, as the window tells it: once the preview is there.
    fn settled(&mut self) -> Value {
        self.server.workspace.finish_preview();
        self.state()
    }
}

/// Box `key` holds `name` in the reply, which refuses nothing.
fn holds(reply: &Value, key: &str, name: &str) {
    assert!(reply["failed"].is_null(), "{reply}");
    assert_eq!(dialog_field(reply, key)["filled"], name, "{reply}");
}

#[test]
fn a_box_filled_by_name_is_told_as_filled() {
    let mut a = Agent::new();
    a.fill("run_command", json!({"command": "ref_point"}));
    a.fill("set_field", json!({"key": "f_pt_x", "value": -46}));
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));

    a.fill("run_command", json!({"command": "ref_line"}));
    let kind = json!({"key": "f_ln_type", "value": "Point-Direction"});
    a.fill("set_field", kind);
    let r = a.fill(
        "set_field",
        json!({"key": "f_ln_point", "value": "Point.1"}),
    );
    holds(&r, "f_ln_point", "Point.1");
    let r = a.fill(
        "set_field",
        json!({"key": "f_ln_direction", "value": "Z Axis"}),
    );
    assert_ne!(r["dialog"]["can_ok"], false, "{r}");
    a.call("ok", json!({}));
    a.call("click_empty", json!({}));

    a.fill("run_command", json!({"command": "ref_plane"}));
    let kind = json!({"key": "f_pl_type", "value": "Angle/Normal to plane"});
    a.fill("set_field", kind);
    let r = a.fill("set_field", json!({"key": "f_pl_axis", "value": "Line.1"}));
    holds(&r, "f_pl_axis", "Line.1");
    // What the box does not take is still refused.
    let axis = json!({"key": "f_pl_axis", "value": "Point.1"});
    a.server.workspace.set_previews_later(true);
    let r = a.try_call("set_field", axis);
    a.server.workspace.set_previews_later(false);
    assert!(r.is_error, "{}", r.text);
}

#[test]
fn an_answer_never_tells_a_result_that_is_not_there_yet() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("click_empty", json!({}));
    a.fill("run_command", json!({"command": "hole"}));
    let top = json!({"feature": "Pad.1", "name": "Face(EndCap.1)", "at": [10, 10, 20]});
    let mut replies = vec![a.fill("click_sub", top)];
    for (key, value) in [
        ("f_hole_extension", json!("Up to last")),
        ("f_hole_threaded", json!(true)),
    ] {
        replies.push(a.fill("set_field", json!({"key": key, "value": value})));
    }
    for r in &replies {
        let dialog = &r["dialog"];
        assert_ne!(dialog["can_ok"], false, "{r}");
        assert!(dialog["why_not"].is_null(), "{r}");
        assert_eq!(
            dialog["can_ok"].is_null(),
            dialog["computing"].is_string(),
            "without an answer it says that one comes: {r}"
        );
    }
    let state = a.settled();
    assert_eq!(state["dialog"]["can_ok"], true, "{state}");
    assert!(state["dialog"]["computing"].is_null());
    a.call("ok", json!({}));
}

#[test]
fn what_cannot_be_made_is_told_once_it_was_computed() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("click_empty", json!({}));
    a.fill("run_command", json!({"command": "hole"}));
    let top = json!({"feature": "Pad.1", "name": "Face(EndCap.1)", "at": [10, 10, 20]});
    a.fill("click_sub", top);
    a.fill("set_field", json!({"key": "f_hole_diameter", "value": 0}));
    let state = a.settled();
    assert_eq!(state["dialog"]["can_ok"], false, "{state}");
    assert!(state["dialog"]["why_not"].is_string());
}
