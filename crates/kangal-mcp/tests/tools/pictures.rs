// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures without a window, picking a point of one, and the documents as
//! resources (docs/design/mcp.md §4).

use super::*;

#[test]
fn a_shaded_picture_is_a_png_of_the_size_asked_for() {
    let mut a = Agent::new();
    let empty = a.try_call("render_shaded", json!({"view": "nowhere"}));
    assert!(empty.is_error);
    padded_rectangle(&mut a);
    let r = a.rpc(
        "tools/call",
        json!({"name": "render_shaded", "arguments": {"view": "iso", "size": 128}}),
    );
    let r = &r["result"];
    assert_eq!(r["isError"], false);
    assert_eq!(r["content"][0]["type"], "image");
    assert_eq!(r["content"][0]["mimeType"], "image/png");
    assert!(r["content"][0]["data"]
        .as_str()
        .unwrap()
        .starts_with("iVBORw0KGgo"));
    let s = &r["structuredContent"];
    assert_eq!((&s["width"], &s["height"]), (&json!(128), &json!(128)));
}

#[test]
fn a_point_of_the_picture_names_the_face_it_shows_and_clicks_it() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    // The pad just made is still selected; looking changes nothing of it.
    let before = a.state()["selection"].clone();
    // The middle of the top view is the middle of the top face; the line of
    // sight leaves through the bottom.
    let r = a.call(
        "pick_point",
        json!({"view": "top", "size": 400, "x": 200, "y": 200}),
    );
    assert_eq!(r["count"], 2, "{r}");
    assert_eq!(r["hits"][0]["kind"], "face");
    let top = r["hits"][0]["point"][2].as_f64().unwrap();
    let bottom = r["hits"][1]["point"][2].as_f64().unwrap();
    assert!(top > bottom);
    assert_eq!(a.state()["selection"], before);
    // The same line, given in the model, and a click.
    let at = |i: usize| r["hits"][0]["point"][i].as_f64().unwrap();
    let ray = json!({"origin": [at(0), at(1), 100.0], "direction": [0, 0, -1], "click": true});
    let c = a.call("pick_point", ray);
    assert_eq!(c["clicked"]["name"], r["hits"][0]["name"]);
    let after = a.state()["selection"].clone();
    assert_eq!(after.as_array().unwrap().len(), 1);
    assert_ne!(after, before);
    // The corner of the picture shows nothing; a click there is an error.
    let none = json!({"view": "top", "size": 400, "x": 1, "y": 1});
    assert_eq!(a.call("pick_point", none)["count"], 0);
    let click = json!({"view": "top", "size": 400, "x": 1, "y": 1, "click": true});
    assert!(a.try_call("pick_point", click).is_error);
    assert!(a.try_call("pick_point", json!({"x": 3})).is_error);
}

#[test]
fn an_edge_is_picked_beside_the_point_and_not_through_the_part() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    // The part fills the middle 90 % of the longer side.
    let r = a.call(
        "pick_point",
        json!({"view": "top", "size": 400, "x": 21, "y": 200, "kind": "edge"}),
    );
    let hits = r["hits"].as_array().unwrap();
    assert!(!hits.is_empty(), "{r}");
    assert!(hits.iter().all(|h| h["kind"] == "edge"));
    let z: Vec<f64> = hits
        .iter()
        .map(|h| h["point"][2].as_f64().unwrap())
        .collect();
    assert!(
        z.iter().all(|v| (v - z[0]).abs() < 1.0),
        "only the upper: {z:?}"
    );
}

#[test]
fn open_documents_are_resources() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let list = a.rpc("resources/list", json!({}))["result"]["resources"].clone();
    let uris: Vec<String> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uri"].as_str().unwrap().to_owned())
        .collect();
    assert!(uris.contains(&"openkangal://format".to_owned()));
    assert!(uris.contains(&"openkangal://guide".to_owned()));
    assert!(uris.contains(&"openkangal://abilities".to_owned()));
    assert_eq!(uris.len(), 8);
    for uri in &uris {
        let r = a.rpc("resources/read", json!({ "uri": uri }));
        let c = &r["result"]["contents"][0];
        assert_eq!(c["uri"], **uri, "{r}");
        assert!(c["text"].is_string() != c["blob"].is_string(), "{uri}");
    }
    let state = uris.iter().find(|u| u.ends_with("/state")).unwrap();
    let r = a.rpc("resources/read", json!({ "uri": state }));
    let text = r["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(text.contains("Pad.1"));
    for bad in [
        "openkangal://document/99/state",
        "openkangal://document/1/x",
        "openkangal://guide/x",
        "file:///x",
    ] {
        let r = a.rpc("resources/read", json!({ "uri": bad }));
        assert_eq!(r["error"]["code"], -32002, "{bad}");
    }
}

/// A part whose only body failed: the answer names the feature.
#[test]
fn a_picture_of_nothing_names_the_feature_that_failed() {
    let mut a = Agent::new();
    a.call("artisan_create", json!({}));
    let edits = json!([
        {"edit": "add_node", "type": "solid.box@1"},
        {"edit": "add_node", "type": "part.output@1"},
        {"edit": "set_constant", "node": 1, "port": "x", "values": [{"Number": -1}]},
        {"edit": "connect", "from": {"node": 1, "port": "body"},
         "to": {"node": 2, "port": "geometry"}},
    ]);
    a.call(
        "artisan_edit",
        json!({"feature": "Artisan.1", "edits": edits}),
    );
    let r = a.try_call("render_shaded", json!({"view": "iso", "size": 128}));
    assert!(r.is_error);
    assert!(r.text.contains("nothing to show"), "{}", r.text);
    assert!(r.text.contains("Artisan.1: "), "{}", r.text);
}

/// Any side, one feature, nearer, and into a file.
#[test]
fn a_picture_looks_from_any_side_at_one_feature_and_goes_into_a_file() {
    let files = SharedStorage::default();
    let mut a = Agent::with(Server::with_storage(Box::new(files.clone())));
    padded_rectangle(&mut a);
    let from_above = json!({"from": [0, 0, 5], "size": 200, "path": "look/top.png"});
    let r = a.call("render_shaded", from_above);
    assert_eq!(r["wrote"], "look/top.png");
    let bytes = files.0.borrow()["look/top.png"].clone();
    assert!(bytes.starts_with(b"\x89PNG"));
    assert_eq!(r["bytes"], bytes.len());
    // Straight down is the top view: the same pixel, the same place.
    let middle = |a: &mut Agent, mut look: Value| {
        look["size"] = json!(200);
        look["x"] = json!(130);
        look["y"] = json!(100);
        a.call("pick_point", look)["hits"][0]["point"].clone()
    };
    let top = middle(&mut a, json!({"view": "top"}));
    assert_eq!(middle(&mut a, json!({"from": [0, 0, 1]})), top);
    assert_eq!(middle(&mut a, json!({"view": "top", "on": "Pad.1"})), top);
    // Twice as near, the pixel is half as far from the middle (20, 10).
    let near = middle(&mut a, json!({"view": "top", "zoom": 2}));
    let x = |p: &Value| p[0].as_f64().unwrap();
    assert!((x(&near) - 20.0 - (x(&top) - 20.0) / 2.0).abs() < 1e-6);
    let side = a.try_call("render", json!({"from": [1, -2, 0.5]}));
    assert!(side.text.contains("[1, -2, 0.5] view"), "{}", side.text);
    for bad in [
        json!({"from": [0, 0, 0]}),
        json!({"from": [1, 2]}),
        json!({"zoom": 0}),
        json!({"on": "Pad.9"}),
        json!({"on": "xy plane"}),
    ] {
        assert!(a.try_call("render_shaded", bad.clone()).is_error, "{bad}");
    }
}

/// The picture is cut open by the section that is on, and a click does not
/// go through the filled cut.
#[test]
fn a_picture_follows_the_section_and_shows_the_whole_when_asked() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let picture = |a: &mut Agent, whole: bool| {
        let look = json!({"view": "front", "size": 128, "whole": whole});
        let call = json!({"name": "render_shaded", "arguments": look});
        let r = a.rpc("tools/call", call);
        r["result"]["content"][0]["data"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let before = picture(&mut a, false);
    // The plane stands across x, in the middle.
    a.call("run_command", json!({"command": "view_section"}));
    a.call("ok", json!({}));
    assert_ne!(picture(&mut a, false), before);
    assert_eq!(picture(&mut a, true), before);

    let middle =
        |whole: bool| json!({"view": "front", "size": 128, "x": 64, "y": 64, "whole": whole});
    let cut = a.call("pick_point", middle(false));
    let whole = a.call("pick_point", middle(true));
    assert_eq!((&cut["count"], &whole["count"]), (&json!(1), &json!(2)));
    assert_eq!(cut["filled_cut"], true);
    assert_eq!(whole["filled_cut"], Value::Null);
    let mut click = middle(false);
    click["click"] = json!(true);
    let r = a.try_call("pick_point", click);
    assert!(r.is_error && r.text.contains("filled cut"), "{}", r.text);
}
