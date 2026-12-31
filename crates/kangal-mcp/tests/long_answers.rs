// SPDX-License-Identifier: AGPL-3.0-or-later
//! No reading tool answers more than a client can read at once
//! (docs/design/mcp.md, "Long answers"), on parts, products and analyses
//! that are large.

use kangal_mcp::answers::LIMIT;
use kangal_mcp::storage::MemoryStorage;
use kangal_mcp::Server;
use serde_json::{json, Value};

kangal_commands::install_for_tests!();

fn ask(s: &mut Server, tool: &str, args: Value) -> Value {
    let m = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": tool, "arguments": args}});
    let r: Value = serde_json::from_str(&s.handle(&m.to_string()).unwrap()).unwrap();
    assert!(r["error"].is_null(), "{tool}: {r}");
    r["result"].clone()
}

/// The text of an answer that is short enough and told once.
fn short(s: &mut Server, tool: &str, args: Value) -> String {
    let r = ask(s, tool, args.clone());
    let text = r["content"][0]["text"].as_str().unwrap_or_default();
    assert!(text.len() <= LIMIT, "{tool} {args}: {}", text.len());
    assert!(r["structuredContent"].is_null(), "{tool}: told twice");
    text.to_owned()
}

const SAMPLES: [&str; 5] = [
    include_str!("../../kangal-core/tests/fixtures/heat_sink.kpart"),
    include_str!("../../kangal-core/tests/fixtures/gearbox_housing.kpart"),
    include_str!("../../kangal-core/tests/samples/imported_spline.kpart"),
    include_str!("../../kangal-core/tests/samples/product.kproduct"),
    include_str!("../../kangal-core/tests/samples/analysis.kanalysis"),
];

#[test]
fn every_reading_tool_answers_in_a_length_that_can_be_read() {
    let mut s = Server::with_storage(Box::new(MemoryStorage::default()));
    let reading: Vec<(&str, Value)> = vec![
        ("list_commands", json!({})),
        ("list_commands", json!({"workbench": "part_design"})),
        ("list_commands", json!({"aim": "part"})),
        ("list_commands", json!({"query": "a", "full": true})),
        ("list_commands", json!({"full": true})),
        ("get_tool_help", json!({})),
        ("get_tool_help", json!({"section": ""})),
        ("get_shortcuts", json!({})),
        ("get_settings", json!({})),
        ("export_settings", json!({})),
        ("export_shortcuts", json!({})),
        ("interface_settings", json!({})),
        ("tool_sets", json!({})),
        ("tool_sets", json!({"on": "all"})),
        ("get_format_spec", json!({})),
        ("get_format_spec", json!({"part": "schema"})),
        ("ready_graphs", json!({})),
        ("list_documents", json!({})),
        ("get_state", json!({})),
        ("list_parameters", json!({})),
        ("list_components", json!({})),
        ("list_constraints", json!({})),
        ("list_subs", json!({"feature": "PartBody"})),
        ("find_subs", json!({})),
        ("study_map", json!({"kinds": true})),
        ("artisan_read", json!({})),
        ("graph_read", json!({})),
        ("get_document_text", json!({})),
        ("get_journal", json!({})),
        ("render", json!({})),
        ("vault_status", json!({})),
        ("vault_search", json!({})),
        ("vault_changes", json!({})),
        ("vault_baselines", json!({})),
    ];
    for sample in SAMPLES {
        short(&mut s, "load_document_text", json!({"text": sample}));
        for (tool, args) in &reading {
            short(&mut s, tool, args.clone());
        }
    }
}

#[test]
fn what_was_left_out_is_read_on_as_the_answer_says() {
    let mut s = Server::new();
    let text = short(&mut s, "load_document_text", json!({"text": SAMPLES[0]}));
    assert!(!text.contains("\"failed\""), "{text}");
    let faces = json!({"feature": "PartBody"});
    let first: Value = serde_json::from_str(&short(&mut s, "list_subs", faces.clone())).unwrap();
    let left = &first["left_out"];
    let places = left["places"].as_array().unwrap();
    let place = places.iter().find(|p| p["at"] == "/faces").unwrap();
    let mut all = first["faces"].as_array().unwrap().clone();
    let mut from = Some(place["from"].clone());
    while let Some(next) = from {
        let args = json!({"answer": left["answer"], "at": "/faces", "from": next});
        let page: Value = serde_json::from_str(&short(&mut s, "read_more", args)).unwrap();
        all.extend(page["part"].as_array().unwrap().clone());
        let places = page["left_out"]["places"].as_array();
        let on = places.into_iter().flatten().find(|p| p["at"] == "/faces");
        from = on.map(|p| p["from"].clone());
    }
    assert_eq!(place["of"], all.len());
    s.handler.answers.limit_to(0);
    let whole = ask(&mut s, "list_subs", faces);
    let whole: Value = serde_json::from_str(whole["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(whole["faces"], json!(all));
    let gone = ask(&mut s, "read_more", json!({"answer": "a999"}));
    assert_eq!(gone["isError"], true);
}
