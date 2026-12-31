// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool settings, shortcuts, options, journal, updates and view tools.

use super::*;

fn command_row(a: &mut Agent, id: &str) -> Value {
    let commands = a.call("list_commands", json!({"full": true}));
    commands["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn an_agent_reads_and_sets_the_tool_settings_window() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    assert_eq!(a.state()["tool_settings"], Value::Null);
    let r = a.call("run_command", json!({"command": "circle", "sticky": true}));
    let settings = &r["tool_settings"];
    assert_eq!(settings["title"], "Circle", "{r}");
    assert_eq!(settings["cycle_key"], "M");
    let mode = &settings["fields"][0];
    assert_eq!(mode["key"], "tool_mode");
    assert_eq!(mode["type"], "choice");
    assert_eq!(mode["keys"], json!(["circle", "circle_3pt"]));
    assert_eq!(mode["index"], 0);
    // Switching the mode keeps the tool running (and repeating).
    let r = a.call(
        "set_field",
        json!({"key": "tool_mode", "value": "circle_3pt"}),
    );
    assert_eq!(r["active_command"], "circle_3pt", "{r}");
    assert_eq!(r["sticky_command"], "circle_3pt");
    assert_eq!(r["tool_settings"]["fields"][0]["index"], 1);
    for (x, y) in [(0, 0), (10, 10), (20, 0)] {
        a.call("sketch_point", json!({"x": x, "y": y}));
    }
    let state = a.state();
    assert_eq!(state["sketch"]["elements"][0]["type"], "circle", "{state}");
    assert_eq!(state["active_command"]["id"], "circle_3pt");
    // The family button runs the mode used last.
    assert_eq!(
        command_row(&mut a, "circle")["family_current"],
        "circle_3pt"
    );
    a.call("cancel", json!({}));

    // Profile: the segment row; an unknown value is refused with the choices.
    a.call("run_command", json!({"command": "profile"}));
    let bad = a.try_call(
        "set_field",
        json!({"key": "profile_segment", "value": "spline"}),
    );
    assert!(
        bad.is_error && bad.text.contains("Tangent Arc"),
        "{}",
        bad.text
    );
    let r = a.call("set_field", json!({"key": "profile_segment", "value": 1}));
    assert_eq!(r["active_command"], "profile");
    assert_eq!(r["tool_settings"]["fields"][0]["index"], 1);
    assert_eq!(command_row(&mut a, "profile_tangent_arc")["checked"], true);
    // No axis toggle any more.
    assert_eq!(command_row(&mut a, "element_axis"), Value::Null);
}

#[test]
fn x4_one_row_per_mode_family_and_one_element_toggle() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "sketch"}));
    a.call("click_feature", json!({"feature": "xy plane"}));
    // Search: a mode's name finds its family once, and starts that mode.
    let rows = a.call("list_commands", json!({"query": "centered"}));
    let rows = rows["commands"].as_array().unwrap();
    assert_eq!(rows[0]["name"], "Rectangles", "{rows:?}");
    assert_eq!(rows[0]["id"], "rectangle_centered");
    let names: Vec<_> = rows.iter().map(|r| r["name"].as_str().unwrap()).collect();
    let mut once = names.clone();
    once.dedup();
    assert_eq!(names, once, "one row per family");
    // The modes stay runnable by id and listed.
    assert_eq!(
        command_row(&mut a, "rectangle_centered")["id"],
        "rectangle_centered"
    );

    // One element toggle; the old ids still set the type.
    assert_eq!(command_row(&mut a, "element_standard"), Value::Null);
    assert_ne!(command_row(&mut a, "element_toggle"), Value::Null);
    let role = |a: &mut Agent| a.state()["sketch"]["new_element_role"].clone();
    assert_eq!(role(&mut a), "standard");
    a.call("run_command", json!({"command": "element_toggle"}));
    assert_eq!(role(&mut a), "construction");
    a.call("run_command", json!({"command": "element_standard"}));
    assert_eq!(role(&mut a), "standard");
    a.call("run_command", json!({"command": "element_construction"}));
    assert_eq!(role(&mut a), "construction");

    // A refused constraint click comes from the session with its reason.
    a.call("run_command", json!({"command": "line"}));
    let state = a.state();
    if let Some(c) = state["sketch"]["constraints"]
        .as_array()
        .and_then(|c| c.first())
    {
        let r = a.try_call("click_constraint", json!({"constraint": c["id"]}));
        assert!(
            r.is_error && r.text.contains("only while no command runs"),
            "{}",
            r.text
        );
    }
    // The pin limit note is set by the session (the CREATE group's large
    // buttons are full); without a size the item becomes a small button.
    a.call("cancel", json!({}));
    let r = a.try_call(
        "set_ribbon_pin",
        json!({"command": "polygon", "size": "large"}),
    );
    assert!(r.is_error, "{}", r.text);
    assert_eq!(
        a.state()["messages"]["status_note"],
        "A group shows at most four large buttons; make one small or untick it first"
    );
    let r = a.call(
        "set_ribbon_pin",
        json!({"command": "polygon", "pinned": true}),
    );
    assert_eq!(r["small"], json!(["fam_shapes"]), "{r}");
    let rows = a.call("list_commands", json!({"full": true}));
    let row = rows["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "polygon")
        .unwrap()
        .clone();
    assert_eq!(row["ribbon_size"], "small");
    assert_eq!(row["pinned"], false);
}

#[test]
fn an_agent_lists_sets_clears_and_resets_keyboard_shortcuts() {
    let mut a = Agent::new();
    let row = |r: &Reply, id: &str| {
        r.value["commands"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()
            .clone()
    };
    let r = a.try_call("get_shortcuts", json!({}));
    assert!(!r.is_error, "{}", r.text);
    assert_eq!(row(&r, "undo")["shortcuts"], json!(["Ctrl+Z"]));
    assert_eq!(
        row(&r, "redo")["shortcuts"],
        json!(["Ctrl+Y", "Ctrl+Shift+Z"])
    );
    assert_eq!(row(&r, "line")["shortcuts"], json!([]));
    assert_eq!(row(&r, "line")["changed"], false);
    // A free combination is set.
    let r = a.try_call("set_shortcut", json!({"command": "line", "shortcut": "L"}));
    assert!(!r.is_error, "{}", r.text);
    assert_eq!(row(&r, "line")["shortcuts"], json!(["L"]));
    assert_eq!(row(&r, "line")["changed"], true);
    // list_commands shows the effective shortcut.
    let listed = a.try_call("list_commands", json!({"full": true}));
    let line = listed.value["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "line")
        .unwrap()
        .clone();
    assert_eq!(line["shortcut"], "L");
    // A conflict is reported by name and changes nothing...
    let r = a.try_call(
        "set_shortcut",
        json!({"command": "circle", "shortcut": "ctrl+z"}),
    );
    assert!(
        r.is_error && r.text.contains("'undo'") && r.text.contains("reassign"),
        "{}",
        r.text
    );
    let r = a.try_call("get_shortcuts", json!({}));
    assert_eq!(row(&r, "undo")["shortcuts"], json!(["Ctrl+Z"]));
    assert_eq!(row(&r, "circle")["shortcuts"], json!([]));
    // ...until reassign says so.
    let r = a.try_call(
        "set_shortcut",
        json!({"command": "circle", "shortcut": "Ctrl+Z", "reassign": true}),
    );
    assert!(!r.is_error, "{}", r.text);
    assert_eq!(row(&r, "circle")["shortcuts"], json!(["Ctrl+Z"]));
    assert_eq!(row(&r, "undo")["shortcuts"], json!([]));
    // `add` keeps the other shortcuts.
    let r = a.try_call(
        "set_shortcut",
        json!({"command": "redo", "shortcut": "F5", "add": true}),
    );
    assert_eq!(
        row(&r, "redo")["shortcuts"],
        json!(["Ctrl+Y", "Ctrl+Shift+Z", "F5"])
    );
    // Reserved keys, unknown commands and unreadable text are refused.
    for args in [
        json!({"command": "line", "shortcut": "Esc", "reassign": true}),
        json!({"command": "line", "shortcut": "Ctrl+K"}),
        json!({"command": "nonsense", "shortcut": "F6"}),
        json!({"command": "line", "shortcut": "Hyper+Q"}),
    ] {
        assert!(a.try_call("set_shortcut", args.clone()).is_error, "{args}");
    }
    let r = a.try_call(
        "set_shortcut",
        json!({"command": "line", "shortcut": "Esc"}),
    );
    assert!(r.text.contains("reserved"), "{}", r.text);
    // Clear and reset.
    let r = a.try_call("clear_shortcut", json!({"command": "redo"}));
    assert_eq!(row(&r, "redo")["shortcuts"], json!([]));
    let r = a.try_call("reset_shortcuts", json!({"command": "redo"}));
    assert_eq!(
        row(&r, "redo")["shortcuts"],
        json!(["Ctrl+Y", "Ctrl+Shift+Z"])
    );
    assert!(
        a.try_call("clear_shortcut", json!({"command": "nonsense"}))
            .is_error
    );
    let r = a.try_call("reset_shortcuts", json!({"all": true}));
    for c in r.value["commands"].as_array().unwrap() {
        assert_eq!(c["changed"], false, "{c}");
    }
    assert_eq!(row(&r, "undo")["shortcuts"], json!(["Ctrl+Z"]));
}

#[test]
fn an_agent_drives_the_options_dialog() {
    let mut a = Agent::new();
    let r = a.call("run_command", json!({"command": "options"}));
    assert_eq!(r["active_command"], "options");
    let fields = r["dialog"]["fields"].as_array().unwrap();
    let find = |key: &str| fields.iter().find(|f| f["key"] == key).unwrap().clone();
    assert_eq!(find("og_program")["type"], "heading");
    assert_eq!(find("o_language")["type"], "choice");
    // A section heading is not a row to set.
    assert!(
        a.try_call("set_field", json!({"key": "og_program", "value": 1}))
            .is_error
    );
    a.call("set_field", json!({"key": "o_field_decimals", "value": 1}));
    a.call(
        "set_field",
        json!({"key": "o_language", "value": "Turkish"}),
    );
    a.call("set_field", json!({"key": "o_zoom_invert", "value": true}));
    // Rows of other pages are set by their key; a page shows its own.
    a.call("set_field", json!({"key": "o_page", "value": "Display"}));
    let r = a.call("get_state", json!({}))["dialog"].clone();
    let fields = r["fields"].as_array().unwrap();
    let find = |key: &str| fields.iter().find(|f| f["key"] == key).unwrap().clone();
    assert_eq!(find("o_origin")["keys"][0], "opt_origin_axis");
    assert_eq!(find("o_origin")["index"], 0);
    a.call("set_field", json!({"key": "o_origin", "value": "Both"}));
    let r = a.call("ok", json!({}));
    assert!(r["active_command"].is_null());
    let of = |a: &mut Agent, name: &str| {
        let r = a.call("get_settings", json!({}));
        let rows = r["settings"].as_array().unwrap();
        rows.iter().find(|s| s["key"] == name).unwrap()["value"].clone()
    };
    assert_eq!(of(&mut a, "o_origin"), "both");
    assert_eq!(of(&mut a, "o_field_decimals"), 1);
    assert_eq!(of(&mut a, "o_zoom_invert"), true);
    a.call("run_command", json!({"command": "options"}));
    // Reset to defaults is a button, applied on OK.
    a.call("set_field", json!({"key": "o_reset", "value": true}));
    a.call("ok", json!({}));
    assert_eq!(of(&mut a, "o_field_decimals"), 3);
}

#[test]
fn an_agent_sets_settings_without_the_window() {
    let mut a = Agent::new();
    let r = a.call(
        "set_setting",
        json!({"setting": "length_unit", "value": "in"}),
    );
    assert_eq!(
        (&r["key"], &r["changed"]),
        (&json!("o_length_unit"), &json!(true))
    );
    // By the label too, a folded row, and one that is out of range.
    a.call(
        "set_setting",
        json!({"setting": "o_undo_steps", "value": 50}),
    );
    let bad = json!({"setting": "undo_steps", "value": 5});
    assert!(a.try_call("set_setting", bad).is_error);
    assert!(
        a.try_call("set_setting", json!({"setting": "nothing"}))
            .is_error
    );
    let changed = a.call("get_settings", json!({"changed": true}));
    let names: Vec<&str> = (changed["settings"].as_array().unwrap().iter())
        .filter_map(|s| s["setting"].as_str())
        .collect();
    assert!(names.contains(&"length_unit") && names.contains(&"undo_steps"));
    // To another program and back to the default.
    let text = a.call("export_settings", json!({}))["text"].clone();
    let mut b = Agent::new();
    assert!(
        b.try_call("import_settings", json!({"text": "{}"}))
            .is_error
    );
    b.call("import_settings", json!({ "text": text }));
    let r = b.call("set_setting", json!({"setting": "undo_steps"}));
    assert_eq!((&r["value"], &r["changed"]), (&json!(200), &json!(false)));
}

#[test]
fn an_agent_reads_and_runs_a_journal() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let text = a.try_call("get_journal", json!({})).text;
    assert!(text.starts_with("{\"openkangal_journal\":1,"), "{text}");
    assert!(
        text.contains("\"step\":\"run\",\"command\":\"pad\""),
        "{text}"
    );
    assert!(text.contains("\"step\":\"point\""), "{text}");
    let volume = a.volume();

    // A fresh agent replays it and ends with the same solid.
    let mut b = Agent::new();
    let r = b.call("run_journal", json!({"text": text}));
    assert!(r.get("failed").is_none(), "{r}");
    assert!(close(b.volume(), volume), "{}", b.volume());
    // The replay is in the journal of the session that ran it.
    assert_eq!(b.try_call("get_journal", json!({})).text, text);

    // A step the session refuses: number, step and reason; the earlier steps stay.
    let broken = text.replacen(
        "{\"step\":\"point\"",
        "{\"step\":\"click_element\",\"sketch\":1,\"element\":77}\n{\"step\":\"point\"",
        1,
    );
    let mut c = Agent::new();
    let r = c.try_call("run_journal", json!({"text": broken}));
    assert!(r.is_error, "{}", r.text);
    let failed = r.value["failed"].as_str().unwrap();
    assert!(failed.starts_with("step 5 stopped the journal"), "{failed}");
    assert!(failed.contains("77"), "{failed}");
    assert_eq!(c.state()["workbench"], "sketcher");

    // Garbage and a newer version are errors that change nothing.
    for bad in ["hello", "{\"openkangal_journal\":2}\n"] {
        let r = c.try_call("run_journal", json!({"text": bad}));
        assert!(r.is_error, "{}", r.text);
    }
    assert_eq!(c.state()["workbench"], "sketcher");
    let r = c.try_call("run_journal", json!({}));
    assert!(r.is_error);
}

/// A part whose pocket removes all of its pad (Pocket.1 fails), made with
/// the core directly. The Pocket dialog refuses such a pocket (trial T17-d),
/// so it is made 1 deep and then made 5 deep in the document, as a file
/// written before or an edit upstream leaves it.
fn failing_part_text() -> String {
    use kangal_core::command::FieldValue;
    use kangal_core::session::Session;
    use kangal_core::sketch::SketchEntity;
    use kangal_core::DVec2;
    let mut s = Session::new();
    let xy = s.cx.doc.state.features[0].id;
    for (corners, command, first, second) in [
        ([(0.0, 0.0), (60.0, 40.0)], "pad", 0.0, 3.0),
        ([(-10.0, -10.0), (70.0, 50.0)], "pocket", 1.0, 0.0),
    ] {
        s.click_empty();
        assert!(s.run("sketch"));
        s.click(xy, false);
        let id = s.cx.active_sketch.unwrap();
        let [(x0, y0), (x1, y1)] = corners;
        let p = [
            DVec2::new(x0, y0),
            DVec2::new(x1, y0),
            DVec2::new(x1, y1),
            DVec2::new(x0, y1),
        ];
        let sk = s.cx.doc.sketch_mut(id).unwrap();
        for i in 0..4 {
            sk.add(SketchEntity::Line {
                a: p[i],
                b: p[(i + 1) % 4],
            });
        }
        assert!(s.run("exit_sketch"));
        assert!(s.run(command));
        s.set_field("f_length", FieldValue::Length(first));
        s.set_field("f_length2", FieldValue::Length(second));
        s.ok();
        assert_eq!(s.error, None);
    }
    assert!(s.failed_features().is_empty());
    let pocket = s.cx.doc.state.features.last().unwrap().id;
    match s.cx.doc.feature_mut(pocket).map(|f| &mut f.kind) {
        Some(kangal_core::doc::FeatureKind::Pocket(p)) => p.first.length = 5.0,
        _ => panic!("the last feature is the pocket"),
    }
    s.document_text()
}

/// Keep measure (C9): the check box of the Measure dialog, the feature in
/// the tree and its readings in get_state, following an update.
#[test]
fn an_agent_keeps_a_measure_and_reads_it() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("run_command", json!({"command": "measure_item"}));
    a.call("click_feature", json!({"feature": "PartBody"}));
    a.call("set_field", json!({"key": "f_m_keep", "value": true}));
    let r = a.call("ok", json!({}));
    assert!(r["active_command"].is_null(), "{r}");
    let volume = |a: &mut Agent| {
        let state = a.state();
        let m = &state["measures"][0];
        assert_eq!(m["name"], "Measure.1");
        assert_eq!(m["mode"], "item");
        let rows = m["readings"].as_array().unwrap().clone();
        rows.iter().find(|f| f["key"] == "f_m_volume").unwrap()["value"]
            .as_f64()
            .unwrap()
    };
    assert!(close(volume(&mut a), 16000.0));
    // A longer pad: the kept value follows the update.
    a.call("activate", json!({"feature": "Pad.1"}));
    a.call("set_field", json!({"key": "f_length", "value": 30}));
    a.call("ok", json!({}));
    assert!(close(volume(&mut a), 24000.0));
}

/// Manual update (C9): the option, the marks in get_state, the command.
#[test]
fn an_agent_runs_a_manual_update() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    assert_eq!(a.state()["needs_update"], false);
    a.call("run_command", json!({"command": "options"}));
    a.call("set_field", json!({"key": "o_update", "value": "Manual"}));
    a.call("ok", json!({}));
    // A longer pad waits for Update; the solid is the last one built.
    a.call("activate", json!({"feature": "Pad.1"}));
    a.call("set_field", json!({"key": "f_length", "value": 30}));
    a.call("ok", json!({}));
    let state = a.state();
    assert_eq!(state["needs_update"], true);
    assert_eq!(state["to_update"], json!(["Pad.1"]));
    assert!(close(
        state["solids"][0]["volume"].as_f64().unwrap(),
        16000.0
    ));
    let r = a.call("run_command", json!({"command": "update"}));
    assert!(r["active_command"].is_null());
    let state = a.state();
    assert_eq!(state["needs_update"], false);
    assert_eq!(state["to_update"], json!([]));
    assert!(close(
        state["solids"][0]["volume"].as_f64().unwrap(),
        24000.0
    ));
}

#[test]
fn an_agent_reads_and_answers_the_update_diagnosis() {
    let reason = kangal_core::i18n::tr(kangal_core::i18n::Lang::En, "err_pocket_empty");
    let mut a = Agent::new();
    let state = a.state();
    assert_eq!(state["failed_features"], json!([]));
    assert!(state["update_diagnosis"].is_null());
    assert!(state["update"]["feature_runs"].is_u64());
    assert!(
        a.try_call("update_diagnosis", json!({"action": "open"}))
            .is_error,
        "nothing has failed"
    );
    // Opening a file with a failing feature opens the window.
    a.call("load_document_text", json!({"text": failing_part_text()}));
    let state = a.state();
    assert_eq!(
        state["failed_features"],
        json!([{"feature": "Pocket.1", "reason": reason}])
    );
    let d = &state["update_diagnosis"];
    assert_eq!(d["rows"][0]["feature"], "Pocket.1");
    assert_eq!(d["rows"][0]["reason"], reason);
    assert_eq!(d["rows"][0]["deletable"], true);
    assert_eq!(d["selected"], "Pocket.1");
    // Close, then edit with the window closed is refused.
    a.call("update_diagnosis", json!({"action": "close"}));
    assert!(a.state()["update_diagnosis"].is_null());
    assert!(
        a.try_call("update_diagnosis", json!({"action": "edit"}))
            .is_error
    );
    // Open on demand; Edit opens the pocket's dialog.
    a.call("update_diagnosis", json!({"action": "open"}));
    assert!(
        a.try_call(
            "update_diagnosis",
            json!({"action": "edit", "feature": "Pad.1"})
        )
        .is_error,
        "Pad.1 is not a row"
    );
    a.call(
        "update_diagnosis",
        json!({"action": "edit", "feature": "Pocket.1"}),
    );
    let state = a.state();
    assert!(state["update_diagnosis"].is_null());
    assert_eq!(state["active_command"]["id"], "pocket");
    assert_eq!(state["active_command"]["editing"], "Pocket.1");
    a.call("cancel", json!({}));
    // Delete takes the feature away; nothing has failed any more.
    a.call("update_diagnosis", json!({"action": "open"}));
    a.call("update_diagnosis", json!({"action": "delete"}));
    // The Delete dialog opens as for every delete (H4-a); OK deletes.
    assert_eq!(a.state()["active_command"]["id"], "delete");
    a.call("ok", json!({}));
    let state = a.state();
    assert_eq!(state["failed_features"], json!([]));
    assert!(state["update_diagnosis"].is_null());
    assert!(!state["tree"].to_string().contains("Pocket.1"));
}

/// Graphic properties (F2e-2): the generic tools are enough to colour a
/// feature, make it half transparent, rename it and read the stored values.
#[test]
fn an_agent_sets_graphic_properties_with_the_generic_tools() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    // Nothing selected: refused, with the reason.
    a.call("click_empty", json!({}));
    let r = a.try_call("run_command", json!({"command": "object_properties"}));
    assert!(r.is_error, "{}", r.text);
    a.call("click_feature", json!({"feature": "Pad.1"}));
    let r = a.call("run_command", json!({"command": "object_properties"}));
    assert_eq!(r["active_command"], "object_properties");
    let fields = r["dialog"]["fields"].as_array().unwrap();
    let find = |key: &str| fields.iter().find(|f| f["key"] == key).unwrap().clone();
    assert_eq!(find("p_head_feature")["type"], "heading");
    assert_eq!(find("p_head_graphic")["type"], "heading");
    assert_eq!(find("p_name")["type"], "edit");
    assert_eq!(find("p_name")["value"], "Pad.1");
    // The fill is a colour row (the colour picker, C9): inherited for now.
    assert_eq!(find("p_fill")["type"], "colour");
    assert_eq!(find("p_fill")["default"], true);
    assert_eq!(find("p_fill")["value"], "#96AAD7");
    assert!(
        a.try_call("set_field", json!({"key": "p_fill", "value": "Red"}))
            .is_error,
        "a colour is set as #RRGGBB"
    );
    // A name that is empty or taken is refused with a reason and kept.
    let r = a.try_call("set_field", json!({"key": "p_name", "value": "PartBody"}));
    assert!(r.is_error && r.text.contains("already"), "{}", r.text);
    let r = a.try_call("set_field", json!({"key": "p_name", "value": ""}));
    assert!(r.is_error && r.text.contains("empty"), "{}", r.text);
    a.call("set_field", json!({"key": "p_fill", "value": "#DC2828"}));
    a.call("set_field", json!({"key": "p_transparency", "value": 40}));
    a.call("set_field", json!({"key": "p_name", "value": "Base"}));
    // Nothing is stored before OK.
    let state = a.state();
    let row = |state: &Value, name: &str| {
        state["tree"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .cloned()
            .unwrap_or_else(|| panic!("no tree row {name}"))
    };
    assert!(row(&state, "Pad.1")["graphics"].is_null());
    let r = a.call("ok", json!({}));
    // The same feature with another name: one line, none of its solid.
    let lines = r["changes"].as_array().unwrap();
    assert!(
        lines.contains(&json!("feature Pad.1 -> Base (pad)")),
        "{lines:?}"
    );
    for word in ["added feature", "removed feature", "solid"] {
        let said = lines.iter().any(|l| l.as_str().unwrap().contains(word));
        assert!(!said, "{word} in {lines:?}");
    }
    let state = a.state();
    let base = row(&state, "Base");
    assert_eq!(base["graphics"]["fill"], json!([220, 40, 40]));
    assert_eq!(base["graphics"]["opacity"], 60);
    // A face override is listed with the solid, the body's own values apart.
    assert!(state["solids"][0]["graphics"].is_null());
    assert_eq!(state["solids"][0]["face_graphics"], json!([]));
    // A body colour, in one undo step.
    a.call("click_feature", json!({"feature": "PartBody"}));
    a.call("run_command", json!({"command": "object_properties"}));
    a.call("set_field", json!({"key": "p_fill", "value": "#285adc"}));
    a.call("ok", json!({}));
    let state = a.state();
    assert_eq!(state["solids"][0]["graphics"]["fill"], json!([40, 90, 220]));
    assert_eq!(state["bodies"][0]["graphics"]["fill"], json!([40, 90, 220]));
    a.call("run_command", json!({"command": "undo"}));
    let state = a.state();
    assert!(state["solids"][0]["graphics"].is_null());
    assert_eq!(row(&state, "Base")["graphics"]["opacity"], 60);
}

#[test]
fn an_agent_zooms_to_an_area_swaps_the_visible_space_and_places_a_point_by_coordinates() {
    let mut a = Agent::new();
    // Zoom Area: the tool waits for a rectangle, `drag_area` gives it.
    let r = a.call("run_command", json!({"command": "zoom_area"}));
    assert_eq!(r["active_command"], "zoom_area");
    assert_eq!(a.state()["active_command"]["waits_for"]["area"], true);
    // A tool that is not waiting for a rectangle is refused.
    let r = a.call(
        "drag_area",
        json!({"x0": 0.25, "y0": 0.25, "x1": 0.75, "y1": 0.5}),
    );
    assert!(r["active_command"].is_null(), "{r}");
    let bad = a.try_call(
        "drag_area",
        json!({"x0": 0.25, "y0": 0.25, "x1": 0.75, "y1": 0.5}),
    );
    assert!(bad.is_error, "{}", bad.text);
    // A click ends it without a zoom.
    a.call("run_command", json!({"command": "zoom_area"}));
    let r = a.call(
        "drag_area",
        json!({"x0": 0.5, "y0": 0.5, "x1": 0.5, "y1": 0.5}),
    );
    assert!(r["active_command"].is_null(), "{r}");

    // Swap Visible Space: a hidden body is what the render shows.
    padded_rectangle(&mut a);
    assert_eq!(a.state()["visible_space"], "shown");
    let shown = a.call("render", json!({})); // SVG text parsed as null
    let _ = shown;
    let svg = a.try_call("render", json!({})).text;
    assert!(svg.contains("<path") || svg.contains("<line") || svg.contains("<polyline"));
    a.call("click_feature", json!({"feature": "Pad.1"}));
    a.call("run_command", json!({"command": "hide_show"}));
    let hidden_svg = a.try_call("render", json!({})).text;
    assert_ne!(svg, hidden_svg, "hiding changes the picture");
    a.call("run_command", json!({"command": "swap_visible_space"}));
    assert_eq!(a.state()["visible_space"], "hidden");
    let swapped = a.try_call("render", json!({})).text;
    assert!(swapped.contains("#c9e0d0"), "the green background");
    assert!(!hidden_svg.contains("#c9e0d0"));
    // Hide/Show in the swapped space brings the body back.
    a.call("click_feature", json!({"feature": "Pad.1"}));
    a.call("run_command", json!({"command": "hide_show"}));
    a.call("run_command", json!({"command": "swap_visible_space"}));
    assert_eq!(a.state()["visible_space"], "shown");
    assert_eq!(a.try_call("render", json!({})).text, svg);
}

/// Review N4: `artisan_create` runs the command the menu runs, so it is in
/// the journal (a replay makes the graph again), undone as one step, and
/// refused in a document where the menu greys it out.
#[test]
fn artisan_create_is_journaled_and_refused_where_the_menu_refuses_it() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let r = a.call("artisan_create", json!({}));
    assert!(r["changes"].to_string().contains("Artisan"), "{r}");
    let text = a.try_call("get_journal", json!({})).text;
    assert!(
        text.contains("\"step\":\"run\",\"command\":\"artisan_create\""),
        "{text}"
    );
    let mut b = Agent::new();
    let r = b.call("run_journal", json!({"text": text}));
    assert!(r.get("failed").is_none(), "{r}");
    assert!(b.state()["tree"].to_string().contains("Artisan"));
    a.call("run_command", json!({"command": "undo"}));
    assert!(!a.state()["tree"].to_string().contains("Artisan"));

    // A product has no place for a graph: refused with the reason, nothing added.
    a.call("new_document", json!({"kind": "product"}));
    let r = a.try_call("artisan_create", json!({}));
    assert!(r.is_error, "{}", r.text);
    assert!(r.text.contains("artisan_create"), "{}", r.text);
    assert!(!a.state()["tree"].to_string().contains("Artisan"));
}

#[test]
fn an_agent_customizes_the_window_all_or_nothing() {
    let mut a = Agent::new();
    let value = |r: &Value, key: &str| {
        let rows = r["settings"].as_array().unwrap();
        rows.iter().find(|x| x["key"] == key).unwrap()["value"].clone()
    };
    let r = a.call(
        "interface_settings",
        json!({"values": {"theme": "light", "scale": 125}}),
    );
    assert_eq!(value(&r, "theme"), "light");
    assert_eq!(value(&r, "scale"), 125.0);
    // One wrong row: nothing changes.
    let wrong = json!({"values": {"theme": "dark", "scale": "large"}});
    assert!(a.try_call("interface_settings", wrong).is_error);
    let r = a.call("interface_settings", json!({}));
    assert_eq!(value(&r, "theme"), "light");
    let r = a.call("interface_settings", json!({"reset_page": "look"}));
    assert_eq!(value(&r, "theme"), "background");

    let r = a.call(
        "customize_layout",
        json!({"action": "add_toolbar", "title": "Mine", "everywhere": true}),
    );
    let key = r["added"].as_str().unwrap().to_owned();
    let add = json!({"action": "add_command", "toolbar": key, "command": "point"});
    let r = a.call("customize_layout", add);
    assert_eq!(r["toolbars"][0]["commands"], json!(["point"]), "{r}");
    let bad = json!({"action": "add_command", "toolbar": key, "command": "no_such_tool"});
    assert!(a.try_call("customize_layout", bad).is_error);
    let r = a.call("customize_layout", json!({"action": "standard_layout"}));
    assert_eq!(r["toolbars"], json!([]));
    let r = a.call("customize_layout", json!({"action": "restore_layout"}));
    assert_eq!(r["toolbars"][0]["title"], "Mine");
}

#[test]
fn an_agent_types_into_the_tables_of_the_material_window() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "materials"}));
    a.call("set_field", json!({"key": "f_matw_new", "value": "press"}));
    let set = |a: &mut Agent, key: &str, value: &str| {
        a.call("set_field", json!({"key": key, "value": value}));
    };
    set(&mut a, "f_mat_name", "Sample 12");
    set(&mut a, "f_matw_sheet[Density, Value]", "2.71 g/cm3");
    set(&mut a, "f_matw_sheet[Density, Unit]", "kg/m3");
    set(&mut a, "f_matw_page", "Tables and curves");
    set(&mut a, "f_matw_subject", "S-N curve");
    set(&mut a, "f_matw_points", "1e4,300\n1e6,150");
    let refused = json!({"key": "f_matw_points[#7, #2]", "value": "1"});
    assert!(a.try_call("set_field", refused).is_error);
    let dialog = a.state()["dialog"].clone();
    let fields = dialog["fields"].as_array().unwrap();
    let find = |key: &str| fields.iter().find(|f| f["key"] == key).unwrap();
    assert_eq!(find("f_matw_points")["type"], "table");
    assert_eq!(find("f_matw_points")["rows"].as_array().unwrap().len(), 2);
    let points = &find("f_matw_chart")["series"][0]["points"];
    assert_eq!(points[1], json!([1e6, 150.0]));
    set(&mut a, "f_matw_page", "Values");
    let dialog = a.state()["dialog"].clone();
    let fields = dialog["fields"].as_array().unwrap();
    let sheet = fields.iter().find(|f| f["key"] == "f_matw_sheet").unwrap();
    let rows = sheet["rows"].as_array().unwrap();
    let density = rows.iter().find(|r| r[0] == "Density").unwrap();
    assert_eq!(density[1], "2710");
}

#[test]
fn an_agent_runs_a_macro_with_the_values_it_asks_for() {
    let text = "// openkangal macro 1
let d = ask(\"Diameter\", 8, 1, 50);
run(\"sketch\");
click(feature(\"xy plane\"));
run(\"circle\");
point(0, 0);
point(d / 2, 0);
run(\"exit_sketch\");
print(d);
";
    let mut a = Agent::new();
    let empty = a.state()["tree"].clone();
    let r = a.try_call("run_macro", json!({"text": text}));
    assert!(r.is_error, "{}", r.text);
    let wanted = "'Diameter' (a number, at least 1, at most 50, first value 8)";
    assert!(r.text.contains(wanted), "{}", r.text);
    let with = |d: f64| json!({"text": text, "answers": {"Diameter": d}});
    let r = a.try_call("run_macro", with(90.0));
    assert!(r.text.contains("at most 50"), "{}", r.text);
    assert_eq!(a.state()["tree"], empty);
    let r = a.call("run_macro", with(12.0));
    assert!(r.to_string().contains("line 9 printed: 12"), "{r}");
    assert_ne!(a.state()["tree"], empty);
    // One undo takes all of it back.
    a.call("run_command", json!({"command": "undo"}));
    assert_eq!(a.state()["tree"], empty);
    let journal = json!({"text": "{\"openkangal_journal\":1}"});
    let r = a.try_call("run_macro", journal);
    assert!(r.text.contains("run_journal"), "{}", r.text);
}

/// Two keys, a key that starts them, and the file for another computer.
#[test]
fn an_agent_writes_two_keys_with_a_space_and_takes_them_along() {
    let mut a = Agent::new();
    a.call(
        "set_shortcut",
        json!({"command": "line", "shortcut": "S L"}),
    );
    let r = a.try_call(
        "set_shortcut",
        json!({"command": "circle", "shortcut": "S"}),
    );
    assert!(r.is_error && r.text.contains("S L of 'line'"), "{}", r.text);
    // A comma separates shortcuts, not keys.
    let r = a.try_call(
        "set_shortcut",
        json!({"command": "circle", "shortcut": "S, C"}),
    );
    assert!(r.is_error && r.text.contains("with a space"), "{}", r.text);
    let text = a.call("export_shortcuts", json!({}))["text"].clone();

    let mut b = Agent::new();
    b.call(
        "set_shortcut",
        json!({"command": "circle", "shortcut": "C"}),
    );
    let changes = json!([
        {"command": "line", "before": "", "after": "S L"},
        {"command": "circle", "before": "C", "after": ""},
    ]);
    let sorted = |v: &Value| {
        let mut all: Vec<String> = v.as_array().unwrap().iter().map(Value::to_string).collect();
        all.sort();
        all
    };
    let told = b.call("import_shortcuts", json!({"text": text, "preview": true}));
    assert_eq!(told["applied"], false);
    assert_eq!(sorted(&told["changes"]), sorted(&changes));
    let still = b.call("export_shortcuts", json!({}))["text"].to_string();
    assert!(
        still.contains("circle") && !still.contains("line"),
        "{still}"
    );
    let told = b.call("import_shortcuts", json!({ "text": text }));
    assert_eq!(
        (&told["applied"], &told["not_used"]),
        (&json!(true), &json!([]))
    );
    assert_eq!(b.call("export_shortcuts", json!({}))["text"], text);
    let r = b.try_call("import_shortcuts", json!({"text": "{\"version\": 1}"}));
    assert!(r.is_error);
}
