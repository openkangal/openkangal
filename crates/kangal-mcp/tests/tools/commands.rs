// SPDX-License-Identifier: AGPL-3.0-or-later
//! Running commands and what the state, failures and bug reports tell.

use super::*;

#[test]
fn every_command_can_be_run_in_every_state() {
    type Setup = fn(&mut Agent);
    let setups: [(&str, Setup); 4] = [
        ("new part", |_| {}),
        ("pad selected", |a| padded_rectangle(a)),
        ("in the sketcher", |a| {
            padded_rectangle(a);
            a.call("activate", json!({"feature": "Sketch.1"}));
            a.call("click_element", json!({"element": 1}));
        }),
        ("command running", |a| {
            a.call("run_command", json!({"command": "pad"}));
        }),
    ];
    for (name, setup) in setups {
        for c in commands() {
            let mut a = Agent::new();
            setup(&mut a);
            let r = a.try_call("run_command", json!({"command": c.id}));
            assert!(
                r.value["prompt"].is_string(),
                "{name}, {}: {}",
                c.id,
                r.text
            );
            if !r.is_error {
                assert!(r.value.get("failed").is_none(), "{name}, {}", c.id);
            }
            // The state stays readable and usable afterwards.
            a.try_call("answer", json!({"reply": "cancel"}));
            a.call("cancel", json!({}));
            let state = a.state();
            assert!(state["prompt"].is_string(), "{name}, {}", c.id);
            a.call("list_commands", json!({"full": true}));
        }
    }
    let mut a = Agent::new();
    let r = a.try_call("run_command", json!({"command": "no_such_command"}));
    assert!(r.is_error && r.text.contains("unknown command"));
}

#[test]
fn list_commands_reports_enabled_and_checked() {
    let mut a = Agent::new();
    let list = a.call("list_commands", json!({"full": true}));
    let find = |list: &Value, id: &str| {
        list["commands"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(list["count"], commands().len());
    let undo = find(&list, "undo");
    assert_eq!(undo["enabled"], false);
    assert_eq!(undo["name"], "Undo");
    let pad = find(&list, "pad");
    assert_eq!(pad["workbench"], "part_design");
    assert_eq!(pad["enabled"], true);
    assert_eq!(find(&list, "line")["enabled"], false);
    assert_eq!(find(&list, "view_wireframe")["checked"], false);
    assert_eq!(find(&list, "sketch")["checked"], Value::Null);
    a.call("run_command", json!({"command": "view_wireframe"}));
    let list = a.call("list_commands", json!({"full": true}));
    assert_eq!(find(&list, "view_wireframe")["checked"], true);
    a.call("set_language", json!({"language": "tr"}));
    assert_eq!(a.state()["prompt"], a.server.workspace.prompt());
    assert_ne!(a.state()["prompt"], "Select an object or a command");
}

#[test]
fn list_commands_with_a_query_is_the_tool_search() {
    let mut a = Agent::new();
    let rows = a.call("list_commands", json!({"query": "extrude", "full": true}));
    let rows = rows["commands"].as_array().unwrap();
    // The surface Extrude by its name, then Pad by its synonym.
    assert_eq!(rows[0]["id"], "gsd_extrude");
    assert_eq!(rows[0]["location"], "Surface Design \u{203A} SURFACES");
    let pad = rows.iter().find(|r| r["id"] == "pad").expect("pad");
    assert_eq!(pad["enabled"], true);
    assert_eq!(pad["why_not"], Value::Null);
    // Pad leads the Pads family (the Pads sub-toolbar).
    assert_eq!(pad["location"], "Part Design \u{203A} CREATE \u{203A} Pads");
    // Shown in the ribbon (C9): Pad is a large button of CREATE.
    assert_eq!(pad["pinned"], true);
    // A tool of the other workbench: found, disabled, with the reason.
    // ("circle": "circ" would find Circular Pattern first, which can start.)
    // The wireframe Circle of Part Design's SURFACE tab comes first.
    let rows = a.call("list_commands", json!({"query": "circle", "full": true}));
    let rows = rows["commands"].as_array().unwrap();
    assert_eq!(rows[0]["id"], "gsd_circle");
    assert_eq!(rows[0]["enabled"], true);
    let first = rows.iter().find(|r| r["id"] == "circle").unwrap();
    assert_eq!(first["enabled"], false);
    assert_eq!(first["why_not"], "Needs the Sketcher workbench");
    assert_eq!(first["pinned"], Value::Null, "not a tool of this ribbon");
    // Only what is needed to run it, unless all is asked for.
    let rows = a.call("list_commands", json!({"query": "extrude"}));
    assert_eq!(
        rows["commands"][0],
        json!({"id": "gsd_extrude", "name": "Extrude", "enabled": true})
    );
    let none = a.call("list_commands", json!({"query": ""}));
    assert_eq!(none, json!({"count": 0, "commands": []}));
}

/// Without a question the answer says how many there are and how to ask; a
/// workbench and an aim narrow each other.
#[test]
fn list_commands_tells_where_the_commands_are() {
    let mut a = Agent::new();
    let all = a.call("list_commands", json!({}));
    assert_eq!(all["count"], commands().len());
    let benches = all["workbenches"].as_array().unwrap();
    let of = |b: &Value| b["commands"].as_u64().unwrap() as usize;
    assert_eq!(benches.iter().map(of).sum::<usize>(), commands().len());
    let part = benches.iter().find(|b| b["workbench"] == "part_design");
    let listed = a.call("list_commands", json!({"workbench": "part_design"}));
    assert_eq!(listed["count"], part.unwrap()["commands"]);
    let both = a.call(
        "list_commands",
        json!({"workbench": "part_design", "aim": "sheet_metal"}),
    );
    assert!(both["count"].as_u64() < listed["count"].as_u64());
    for wrong in [json!({"workbench": "x"}), json!({"aim": "x"})] {
        assert!(a.try_call("list_commands", wrong).is_error);
    }
}

/// The version, its display name and the file format number are in get_state
/// and in the server info; the problem report is the text an agent files.
#[test]
fn the_state_names_the_version_and_carries_the_problem_report() {
    let mut a = Agent::new();
    let state = a.state();
    assert_eq!(state["version"], kangal_core::version::NUMBER);
    assert_eq!(state["version_name"], kangal_core::version::display_name());
    assert_eq!(state["file_format"], kangal_core::doc::FORMAT_VERSION);
    let report = state["problem_report"]["text"].as_str().unwrap();
    assert!(report.contains(&kangal_core::version::display_name()));
    assert!(report.contains(kangal_core::version::NUMBER));
    assert!(!report.contains('\\'));
    let page = state["problem_report"]["url"].as_str().unwrap();
    assert!(page.starts_with("https://openkangal.com/report?"), "{page}");
    let info = a.rpc("initialize", json!({"protocolVersion": "2025-06-18"}));
    let server = &info["result"]["serverInfo"];
    assert_eq!(server["version"], kangal_core::version::NUMBER);
    assert_eq!(server["version_name"], kangal_core::version::display_name());
    assert_eq!(server["file_format"], kangal_core::doc::FORMAT_VERSION);
    // AGPL-3.0 section 13: the source and the licence travel with the server.
    for v in [&server["license"], &state["license"]] {
        assert_eq!(v, "AGPL-3.0-or-later");
    }
    for v in [&server["source"], &state["source"]] {
        assert_eq!(v, kangal_mcp::SOURCE_URL);
        assert!(v.as_str().unwrap().starts_with("https://"));
    }
}

/// Every tool given a wrong argument name in place of a required one (a
/// typo an agent makes: "name" for "parameter") answers with a tool error,
/// isError true, that names the argument, never a normal reply (T14-q).
#[test]
fn a_wrong_argument_name_is_a_tool_error_for_every_tool() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.server.handler.list_all();
    let list = a.rpc("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap().clone();
    let mut checked = 0;
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let required = tool["inputSchema"]["required"].as_array().unwrap();
        if required.is_empty() {
            continue;
        }
        let r = a.try_call(name, json!({"wrong_argument_name": 1}));
        assert!(
            r.is_error,
            "{name} answered without its arguments: {}",
            r.text
        );
        let first = required[0].as_str().unwrap();
        assert!(
            r.text.contains(first)
                || required
                    .iter()
                    .any(|k| r.text.contains(k.as_str().unwrap())),
            "{name}: the error does not name a missing argument: {}",
            r.text
        );
        checked += 1;
    }
    assert!(checked > 20, "{checked}");
    // The trial's call: set_parameter with "name" instead of "parameter".
    let r = a.try_call(
        "set_parameter",
        json!({"name": "Pad.1\\FirstLimit\\Length", "value": 12}),
    );
    assert!(r.is_error, "{}", r.text);
    assert!(r.text.contains("takes: document, parameter,"), "{}", r.text);
}

/// T14-c: get_state counts the updates run so far, cumulatively, next to
/// the features they ran: an update whose features all came from the cache
/// (undo, redo) still shows.
#[test]
fn get_state_counts_updates_cumulatively() {
    let mut a = Agent::new();
    let updates = |a: &mut Agent| a.state()["update"]["updates"].as_u64().unwrap();
    let before = updates(&mut a);
    padded_rectangle(&mut a);
    let padded = updates(&mut a);
    assert!(padded > before, "{before} -> {padded}");
    let runs = a.state()["update"]["feature_runs"].as_u64().unwrap();
    a.call("run_command", json!({"command": "undo"}));
    a.call("run_command", json!({"command": "redo"}));
    assert!(updates(&mut a) > padded);
    assert_eq!(a.state()["update"]["feature_runs"].as_u64().unwrap(), runs);
    // Without a mailbox (stdio, this server) there is no activity block.
    assert!(a.state().get("activity").is_none());
}

/// Trial T16-i: a new command ends the one running, its dialog
/// and values with it. The reply says so, also when the dialog showed an
/// error, and when the same command starts again; a view command, which
/// leaves the running one, says nothing.
#[test]
fn run_command_says_when_it_cancels_the_running_command() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("click_empty", json!({}));
    let r = a.call("run_command", json!({"command": "pocket"}));
    assert_eq!(r["active_command"], "pocket");
    assert!(r["notes"].is_null(), "{r}");
    // OK without a profile: the dialog shows the error and stays.
    let r = a.try_call("ok", json!({}));
    assert_eq!(r.value["active_command"], "pocket", "{}", r.text);
    let r = a.call("run_command", json!({"command": "pad"}));
    assert_eq!(r["active_command"], "pad");
    let notes = r["notes"].to_string();
    assert!(
        notes.contains("'pocket' was cancelled"),
        "the reply names the cancelled command: {r}"
    );
    // A view command leaves it running: no note.
    let r = a.call("run_command", json!({"command": "fit_all"}));
    assert_eq!(r["active_command"], "pad");
    assert!(r["notes"].is_null(), "{r}");
    // The same command again starts a new one: the old values are gone.
    let r = a.call("run_command", json!({"command": "pad"}));
    assert!(
        r["notes"].to_string().contains("'pad' was cancelled"),
        "{r}"
    );
}

/// Diagnostics (docs/design/diagnostics.md): an agent sees how long the
/// last update took and which features were slowest, makes a fillet fail
/// by an upstream edit, and saves a bug report that holds the part, the
/// journal, the log and the failure, and reopens.
#[test]
fn an_agent_saves_a_bug_report_of_a_failing_part() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let subs = a.call("list_subs", json!({"feature": "Pad.1"}));
    let top = subs["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["surface"]["normal"] == json!([0.0, 0.0, 1.0]))
        .unwrap()["index"]
        .clone();
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "edge_fillet"}));
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "kind": "face", "index": top}),
    );
    a.call("set_field", json!({"key": "f_fillet_radius", "value": 2}));
    a.call("ok", json!({}));

    // The timings of the last update: the fillet ran, the rest came from
    // the cache; the slowest features are named with their kind.
    let update = a.state()["update"].clone();
    let last = &update["last"];
    assert!(last["total_ms"].as_f64().unwrap() > 0.0, "{update}");
    assert_eq!(last["features_run"], 1, "{update}");
    let slowest = last["slowest"].as_array().unwrap();
    assert!(!slowest.is_empty() && slowest.len() <= 5, "{update}");
    assert!(slowest
        .iter()
        .any(|f| f["feature"] == "EdgeFillet.1" && f["kind"] == "EdgeFillet" && f["ran"] == true));
    assert!(slowest
        .windows(2)
        .all(|w| w[0]["ms"].as_f64() >= w[1]["ms"].as_f64()));
    assert_eq!(update["file_open"], Value::Null);

    // A pad 1.5 high cannot carry fillets of 2: the update fails it.
    a.call("click_empty", json!({}));
    a.call("activate", json!({"feature": "Pad.1"}));
    a.call("set_field", json!({"key": "f_length", "value": 1.5}));
    a.call("ok", json!({}));
    let state = a.state();
    assert_eq!(state["failed_features"][0]["feature"], "EdgeFillet.1");

    // Without a path the zip comes back as base64.
    let r = a.call("save_bug_report", json!({}));
    let note = r["notes"][0].as_str().unwrap();
    assert!(note.starts_with("exported a .zip file of"), "{note}");
    let zip = kangal_mcp::base64::decode(note.rsplit("base64: ").next().unwrap()).unwrap();
    let files = kangal_core::diag::zip::read(&zip).unwrap();
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "README.txt",
            "Part1.kpart",
            "session.kjournal",
            "openkangal.log",
            "report.json"
        ],
        "{names:?}"
    );
    let text = |name: &str| {
        String::from_utf8(files.iter().find(|f| f.0 == name).unwrap().1.clone()).unwrap()
    };
    let report: Value = serde_json::from_str(&text("report.json")).unwrap();
    let failed = &report["failed_features"][0];
    assert_eq!(failed["feature"], "EdgeFillet.1");
    assert_eq!(failed["stage"], "dress_up");
    assert!(
        failed["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i == "Face(Pad.1:EndCap.1)"),
        "{failed}"
    );
    // The part reopens with the same failure; the journal replays to it.
    let mut b = Agent::new();
    b.call("load_document_text", json!({"text": text("Part1.kpart")}));
    assert_eq!(b.state()["failed_features"], state["failed_features"]);
    let mut c = Agent::new();
    c.call("run_journal", json!({"text": text("session.kjournal")}));
    assert_eq!(c.state()["failed_features"], state["failed_features"]);

    // With a path it is written there; the file open is timed.
    let mut d = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    d.call("load_document_text", json!({"text": text("Part1.kpart")}));
    let open = d.state()["update"]["file_open"].clone();
    assert!(open["parse_ms"].as_f64().unwrap() > 0.0, "{open}");
    assert!(open["rebuild_ms"].as_f64().unwrap() > 0.0, "{open}");
    let r = d.call("save_bug_report", json!({"path": "reports/fillet.zip"}));
    assert!(
        r["notes"][0]
            .as_str()
            .unwrap()
            .starts_with("exported reports/fillet.zip ("),
        "{r}"
    );
}

/// Trial F3: a warning is not a failure. An agent changes the count of the
/// Rebuild that feeds a Control Points feature with edits (the part of
/// trial F2): the edits no longer fit the net, the feature keeps its result
/// and is listed under warned_features, its tree row has update_warning and
/// no update_error, and failed_features stays empty.
#[test]
fn a_warning_is_listed_apart_from_the_failures() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../kangal-core/tests/samples/freeform.kpart"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut a = Agent::new();
    a.call("load_document_text", json!({"text": text}));
    let state = a.state();
    assert_eq!(state["warned_features"], json!([]), "{state}");
    let r = a.call(
        "set_parameter",
        json!({"parameter": "Rebuild.1\\Count\\U", "value": 7}),
    );
    assert!(
        r["changes"].to_string().contains("update warning"),
        "the change names the warning: {r}"
    );
    let state = a.state();
    assert_eq!(state["failed_features"], json!([]), "{state}");
    let warned = state["warned_features"].as_array().unwrap();
    assert_eq!(warned.len(), 1, "{state}");
    assert_eq!(warned[0]["feature"], "Control Points.1");
    assert!(warned[0]["reason"].is_string(), "{state}");
    let row = state["tree"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Control Points.1")
        .unwrap()
        .clone();
    assert!(row["update_error"].is_null(), "{row}");
    assert!(row["update_warning"].is_string(), "{row}");
}

/// A script that tries again is told again, and what stands there from
/// before is no failure of the next call.
#[test]
fn the_same_refusal_twice_is_an_error_twice() {
    let mut a = Agent::new();
    a.call("run_command", json!({"command": "insert_geometrical_set"}));
    a.call("ok", json!({}));
    let mut said = Vec::new();
    for _ in 0..2 {
        let r = a.try_call("run_command", json!({"command": "pad"}));
        assert!(r.is_error, "{}", r.text);
        said.push(r.value["notice"].clone());
    }
    assert!(said[0].is_string() && said[0] == said[1], "{said:?}");
    let r = a.call("click_empty", json!({}));
    assert_eq!(r["notice"], said[0], "it stands until it is dismissed");
}

/// A block of a graph is no command; the search names it and how it is placed.
#[test]
fn a_block_of_a_design_graph_is_found_by_its_name() {
    let mut a = Agent::new();
    let found = a.call("list_commands", json!({"query": "axial compressor"}));
    let block = found["blocks"][0].clone();
    assert_eq!(block["type"], "sizing.axial_compressor@1", "{found}");
    assert_eq!(block["in"], "design graph");
    let page = a.try_call("abilities", json!({"aim": "axial compressor"}));
    assert!(
        page.text.contains("- sizing.axial_compressor@1 ("),
        "{}",
        page.text
    );
    let own = a.try_call("abilities", json!({"at": "sizing.axial_compressor@1"}));
    assert!(own.text.contains("graph_edit") && own.text.contains("- pressure_ratio: "));

    // What it says can be done.
    a.call("new_document", json!({"kind": "graph"}));
    let how = block["how"].as_str().unwrap();
    let edits = &how[how.find('{').unwrap()..how.find("; needs").unwrap()];
    a.call("graph_edit", serde_json::from_str(edits).unwrap());
    let graph = a.call("graph_read", json!({}));
    assert!(graph.to_string().contains("sizing.axial_compressor@1"));
}

/// What a call told stays readable after the next one, once, and an agent takes
/// nothing out of the person's list.
#[test]
fn the_messages_of_the_run_are_read_like_the_person_reads_them() {
    let mut a = Agent::new();
    assert_eq!(a.call("messages", json!({}))["messages"], json!([]));
    a.server.workspace.opened("garbage", None);
    a.call("get_state", json!({}));
    a.call("dismiss_notice", json!({}));
    a.call("get_state", json!({}));
    let list = a.call("messages", json!({"kind": "error"}));
    let list = list["messages"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(
        (&list[0]["count"], &list[0]["read_by_person"]),
        (&json!(1), &json!(false))
    );
    let after = list[0]["number"].clone();
    let new = a.call("messages", json!({"after": after}));
    assert_eq!(new["messages"], json!([]));
    assert!(a.try_call("messages", json!({"kind": "bad"})).is_error);
}
