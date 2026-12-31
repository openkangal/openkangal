// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tool library, the Profile drag and the ribbon's large buttons through
//! tool calls only.

use kangal_core::workbench::commands;
use kangal_mcp::Server;
use serde_json::{json, Value};

kangal_commands::install_for_tests!();

/// Calls tool `name`; returns (text parsed as JSON or Null, text, isError).
fn call(server: &mut Server, name: &str, args: Value) -> (Value, String, bool) {
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                     "params": {"name": name, "arguments": args}});
    let reply: Value = serde_json::from_str(&server.handle(&msg.to_string()).unwrap()).unwrap();
    assert!(reply["error"].is_null(), "{name}: {reply}");
    let text = reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    let value = serde_json::from_str(&text).unwrap_or(Value::Null);
    (value, text, reply["result"]["isError"].as_bool().unwrap())
}

fn server() -> Server {
    let mut s = Server::new();
    s.handler.answers.limit_to(0);
    s.handle(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#);
    s
}

#[test]
fn get_tool_help_returns_every_entry_in_the_language_of_the_session_with_the_code_part() {
    let mut s = server();
    let (index, _, err) = call(&mut s, "get_tool_help", json!({}));
    assert!(!err);
    let mut listed = Vec::new();
    for told in index["sections"].as_array().unwrap() {
        let args = json!({"section": told["section"]});
        let (own, _, err) = call(&mut s, "get_tool_help", args);
        assert!(!err, "{told}");
        for sec in own["sections"].as_array().unwrap() {
            let tools = sec["tools"].as_array().unwrap();
            assert_eq!(told["count"], tools.len(), "{told}");
            listed.extend(tools.iter().map(|t| t["command"].to_string()));
        }
    }
    assert_eq!(listed.len(), commands().len());
    for c in commands() {
        let (e, text, err) = call(&mut s, "get_tool_help", json!({"command": c.id}));
        assert!(!err, "{}: {text}", c.id);
        assert_eq!(e["command"], c.id);
        assert!(!e["summary"].as_str().unwrap().is_empty(), "{}", c.id);
        assert!(e["steps"].as_array().is_some_and(|s| !s.is_empty()));
        assert!(e["developer"]["code"].is_string());
    }
    let (profile, _, _) = call(&mut s, "get_tool_help", json!({"command": "profile"}));
    assert_eq!(profile["name"], "Profile");
    assert!(profile["developer"]["files"]
        .as_array()
        .unwrap()
        .contains(&json!("crates/kangal-cmd-sketch/src/commands/profile.rs")));
    call(&mut s, "set_language", json!({"language": "tr"}));
    let (profile, _, _) = call(&mut s, "get_tool_help", json!({"command": "profile"}));
    assert_eq!(profile["name"], "Profil");
    let (_, text, err) = call(&mut s, "get_tool_help", json!({"command": "no_such_tool"}));
    assert!(err && text.contains("no tool library entry"));
}

#[test]
fn sketch_drag_draws_a_tangent_arc_in_profile() {
    let mut s = server();
    call(&mut s, "run_command", json!({"command": "sketch"}));
    call(&mut s, "click_feature", json!({"feature": "xy plane"}));
    let (_, text, err) = call(
        &mut s,
        "sketch_drag",
        json!({"from": {"x": 0, "y": 0}, "to": {"x": 5, "y": 5}}),
    );
    assert!(err && text.contains("no command"), "{text}");
    call(&mut s, "run_command", json!({"command": "profile"}));
    call(&mut s, "sketch_point", json!({"x": 0, "y": 0}));
    call(&mut s, "sketch_point", json!({"x": 30, "y": 0}));
    let (_, text, err) = call(
        &mut s,
        "sketch_drag",
        json!({"from": {"x": 30, "y": 0}, "to": {"x": 30, "y": 10}, "tolerance": 0.5}),
    );
    assert!(!err, "{text}");
    let (state, _, _) = call(&mut s, "get_state", json!({}));
    let elements = state["sketch"]["elements"].as_array().unwrap();
    assert_eq!(elements.len(), 2, "{state}");
    assert_eq!(state["active_command"]["id"], "profile");
    // A drag that does not start on the end of the chain is refused.
    let (_, text, err) = call(
        &mut s,
        "sketch_drag",
        json!({"from": {"x": -9, "y": -9}, "to": {"x": -20, "y": -9}}),
    );
    assert!(err && text.contains("does not take this drag"), "{text}");
}

#[test]
fn set_ribbon_pin_changes_and_list_commands_reports_the_large_buttons() {
    let mut s = server();
    let pinned = |s: &mut Server, id: &str| -> Value { entry(s, id)["pinned"].clone() };
    assert_eq!(pinned(&mut s, "point"), json!(false));
    assert_eq!(pinned(&mut s, "line"), json!(true));
    assert_eq!(pinned(&mut s, "undo"), Value::Null, "not in a ribbon group");
    let size = |s: &mut Server, id: &str| -> Value { entry(s, id)["ribbon_size"].clone() };
    // The large row is full (four items): a fifth large one is refused with a
    // reason; a plain pin gives it a small button instead (T13-a).
    let (_, text, err) = call(
        &mut s,
        "set_ribbon_pin",
        json!({"command": "point", "size": "large"}),
    );
    assert!(err && text.contains("at most 4"), "{text}");
    assert_eq!(pinned(&mut s, "point"), json!(false));
    let (r, _, err) = call(&mut s, "set_ribbon_pin", json!({"command": "point"}));
    assert!(!err);
    assert_eq!(r["small"], json!(["fam_point"]), "{r}");
    assert_eq!(size(&mut s, "point"), json!("small"));
    assert_eq!(pinned(&mut s, "point"), json!(false), "small, not large");
    call(
        &mut s,
        "set_ribbon_pin",
        json!({"command": "point", "pinned": false}),
    );
    assert_eq!(size(&mut s, "point"), json!("menu"));
    // Unpin one, then it fits as a large button.
    call(
        &mut s,
        "set_ribbon_pin",
        json!({"command": "line", "pinned": false}),
    );
    assert_eq!(pinned(&mut s, "line"), json!(false));
    let (r, _, err) = call(&mut s, "set_ribbon_pin", json!({"command": "point"}));
    assert!(!err);
    assert_eq!(r["group"], "tb_profile");
    assert_eq!(pinned(&mut s, "point"), json!(true));
    call(
        &mut s,
        "set_ribbon_pin",
        json!({"command": "line", "reset": true}),
    );
    assert_eq!(pinned(&mut s, "line"), json!(true));
    assert_eq!(pinned(&mut s, "point"), json!(false));
    let (_, text, err) = call(&mut s, "set_ribbon_pin", json!({"command": "undo"}));
    assert!(err && text.contains("not in a ribbon group"));
}

/// The entry of command `id` in list_commands.
fn entry(s: &mut Server, id: &str) -> Value {
    let (list, _, _) = call(s, "list_commands", json!({"full": true}));
    list["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap()
        .clone()
}

#[test]
fn families_are_reported_and_their_current_command_follows_use() {
    let mut s = server();
    let arc = entry(&mut s, "arc_3pt");
    assert_eq!(arc["family"], "fam_arc");
    assert_eq!(arc["family_current"], "arc");
    assert_eq!(arc["pinned"], json!(false));
    assert_eq!(entry(&mut s, "line")["family"], Value::Null);
    // Pinning any command of the family pins the family; the key works too.
    call(
        &mut s,
        "set_ribbon_pin",
        json!({"command": "line", "pinned": false}),
    );
    let (r, _, err) = call(
        &mut s,
        "set_ribbon_pin",
        json!({"command": "arc_3pt_limits"}),
    );
    assert!(!err);
    assert!(r["pinned"].as_array().unwrap().contains(&json!("fam_arc")));
    let (_, _, err) = call(
        &mut s,
        "set_ribbon_pin",
        json!({"command": "fam_arc", "pinned": false}),
    );
    assert!(!err);
    // Running a member makes it the family's current command.
    call(&mut s, "run_command", json!({"command": "sketch"}));
    call(&mut s, "click_feature", json!({"feature": "xy plane"}));
    call(&mut s, "run_command", json!({"command": "arc_3pt"}));
    let arc = entry(&mut s, "arc");
    assert_eq!(arc["family_current"], "arc_3pt");
}

fn group_state(s: &mut Server, group: &str) -> Value {
    let (state, _, _) = call(s, "get_state", json!({}));
    state["ribbon"]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["group"] == group)
        .unwrap_or_else(|| panic!("no group {group}"))
        .clone()
}

/// The toolbars of `dock` in `state` (get_state) or in a set_toolbar_layout reply.
fn dock_names(state: &Value, dock: &str) -> Vec<String> {
    state.get("toolbars").unwrap_or(state)["docks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["dock"] == dock)
        .unwrap_or_else(|| panic!("no dock {dock}"))["toolbars"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["toolbar"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn set_toolbar_layout_moves_hides_and_resets_and_get_state_reports_it() {
    let mut s = server();
    call(&mut s, "run_command", json!({"command": "sketch"}));
    call(&mut s, "click_feature", json!({"feature": "xy plane"}));
    let (state, _, _) = call(&mut s, "get_state", json!({}));
    let document = state["document"].clone();
    assert_eq!(
        dock_names(&state, "bottom"),
        ["tb_select", "tb_selection_filter", "tb_data", "tb_view"]
    );
    assert!(dock_names(&state, "ribbon").contains(&"tb_modify".to_owned()));
    // Move MODIFY to the right edge, CONSTRAINTS floating, FILTER first in the ribbon.
    let (r, _, err) = call(
        &mut s,
        "set_toolbar_layout",
        json!({"toolbar": "tb_modify", "dock": "right"}),
    );
    assert!(!err, "{r}");
    assert_eq!(dock_names(&r, "right"), ["tb_modify"]);
    let (r, _, err) = call(
        &mut s,
        "set_toolbar_layout",
        json!({"toolbar": "tb_constraint", "dock": "floating", "x": 200, "y": 50}),
    );
    assert!(!err);
    let floating = &r["docks"].as_array().unwrap()[4]["toolbars"][0];
    assert_eq!(
        (floating["x"].as_i64(), floating["y"].as_i64()),
        (Some(200), Some(50))
    );
    let (r, _, _) = call(
        &mut s,
        "set_toolbar_layout",
        json!({"toolbar": "tb_selection_filter", "dock": "ribbon", "index": 0}),
    );
    assert_eq!(dock_names(&r, "ribbon")[0], "tb_selection_filter");
    // Hide a toolbar and the bottom bar; the ribbon cannot be hidden.
    let (r, _, err) = call(
        &mut s,
        "set_toolbar_layout",
        json!({"toolbar": "tb_view", "shown": false}),
    );
    assert!(!err);
    let bottom = &r["docks"].as_array().unwrap()[1];
    let bars = bottom["toolbars"].as_array().unwrap();
    let view = bars.iter().find(|t| t["toolbar"] == "tb_view");
    assert_eq!(view.expect("the view toolbar")["shown"], false);
    let (r, _, err) = call(
        &mut s,
        "set_toolbar_layout",
        json!({"dock": "bottom", "shown": false}),
    );
    assert!(!err);
    assert_eq!(r["docks"][1]["shown"], false);
    let (_, _, err) = call(
        &mut s,
        "set_toolbar_layout",
        json!({"dock": "ribbon", "shown": false}),
    );
    assert!(err);
    // Errors: unknown toolbar, unknown dock, nothing to do.
    for args in [
        json!({"toolbar": "tb_nope", "dock": "left"}),
        json!({"toolbar": "tb_modify", "dock": "middle"}),
        json!({}),
    ] {
        let (_, _, err) = call(&mut s, "set_toolbar_layout", args);
        assert!(err);
    }
    // Not a document step: the document is as it was.
    let (state, _, _) = call(&mut s, "get_state", json!({}));
    assert_eq!(state["document"], document);
    // Reset.
    let (r, _, err) = call(&mut s, "set_toolbar_layout", json!({"reset": true}));
    assert!(!err);
    assert_eq!(
        dock_names(&r, "bottom"),
        ["tb_select", "tb_selection_filter", "tb_data", "tb_view"]
    );
    assert!(dock_names(&r, "right").is_empty());
}

#[test]
fn set_ribbon_visibility_hides_a_group_or_family_and_get_state_reports_it() {
    let mut s = server();
    call(&mut s, "run_command", json!({"command": "sketch"}));
    call(&mut s, "click_feature", json!({"feature": "xy plane"}));
    assert_eq!(group_state(&mut s, "tb_selection_filter")["shown"], true);
    let (_, _, err) = call(
        &mut s,
        "set_ribbon_visibility",
        json!({"name": "tb_selection_filter", "shown": false}),
    );
    assert!(!err);
    assert_eq!(group_state(&mut s, "tb_selection_filter")["shown"], false);
    // A family, by its key.
    let (r, _, err) = call(
        &mut s,
        "set_ribbon_visibility",
        json!({"name": "fam_circle", "shown": false}),
    );
    assert!(!err);
    let profile = r["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["group"] == "tb_profile")
        .unwrap();
    let circle = profile["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["family"] == "fam_circle")
        .unwrap();
    assert_eq!(circle["shown"], false);
    // Hidden tools still run.
    let (_, _, err) = call(&mut s, "run_command", json!({"command": "circle"}));
    assert!(!err);
    // Unknown names are an error; reset restores everything.
    let (_, _, err) = call(&mut s, "set_ribbon_visibility", json!({"name": "tb_nope"}));
    assert!(err);
    let (_, _, err) = call(&mut s, "set_ribbon_visibility", json!({"reset": true}));
    assert!(!err);
    assert_eq!(group_state(&mut s, "tb_selection_filter")["shown"], true);
}

/// An agent shows the FREEFORM and SHEET METAL tabs (audit X1: nothing
/// could choose them) by their Start menu rows or by tab key, and reads the
/// tab shown in get_state; leaving the Sketcher this way finishes the
/// sketch, and an unknown name lists the choices.
#[test]
fn switch_workbench_shows_every_tab_and_get_state_names_it() {
    let mut s = server();
    let (state, _, _) = call(&mut s, "get_state", json!({}));
    assert_eq!(state["workbench"], "part_design");
    assert_eq!(state["ribbon_tab"], "tab_solid");
    assert_eq!(state["start_row"], "wb_part_design");
    let tabs: Vec<&str> = state["ribbon_tabs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(tabs.contains(&"tab_freeform") && tabs.contains(&"tab_sheet_metal"));
    let rows: Vec<&str> = state["start_rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["name"].as_str())
        .collect();
    for tab in &tabs {
        assert!(
            state["start_rows"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["tab"] == *tab),
            "no row for {tab} in {rows:?}"
        );
    }
    // By its row.
    let (r, _, err) = call(&mut s, "switch_workbench", json!({"name": "tab_freeform"}));
    assert!(!err, "{r}");
    assert_eq!(r["ribbon_tab"], "tab_freeform");
    let (state, _, _) = call(&mut s, "get_state", json!({}));
    assert_eq!(state["ribbon_tab"], "tab_freeform");
    assert_eq!(state["start_row"], "tab_freeform");
    // By tab key of the current workbench.
    let (_, _, err) = call(
        &mut s,
        "switch_workbench",
        json!({"name": "tab_sheet_metal"}),
    );
    assert!(!err);
    let (state, _, _) = call(&mut s, "get_state", json!({}));
    assert_eq!(state["ribbon_tab"], "tab_sheet_metal");
    // From the Sketcher: the sketch is finished, the tab shown.
    call(&mut s, "run_command", json!({"command": "sketch"}));
    call(&mut s, "click_feature", json!({"feature": "xy plane"}));
    let (state, _, _) = call(&mut s, "get_state", json!({}));
    assert_eq!(state["workbench"], "sketcher");
    assert!(state["start_row"].is_null());
    let (_, _, err) = call(
        &mut s,
        "switch_workbench",
        json!({"name": "wb_generative_shape_design"}),
    );
    assert!(!err);
    let (state, _, _) = call(&mut s, "get_state", json!({}));
    assert_eq!(state["workbench"], "part_design");
    assert_eq!(state["ribbon_tab"], "tab_surface");
    // An unknown name changes nothing and lists the rows.
    let (_, text, err) = call(&mut s, "switch_workbench", json!({"name": "tab_nope"}));
    assert!(err);
    assert!(text.contains("tab_freeform"), "{text}");
    let (state, _, _) = call(&mut s, "get_state", json!({}));
    assert_eq!(state["ribbon_tab"], "tab_surface");
}
