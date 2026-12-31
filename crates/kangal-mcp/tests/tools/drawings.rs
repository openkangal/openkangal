// SPDX-License-Identifier: AGPL-3.0-or-later
//! A drawing made by tool calls alone (docs/design/drafting.md, "17. A
//! drawing by its things"): views, lines of them by name, places on the
//! sheet, drags, and what is refused.

use super::analysis::{bar, ok, run, set};
use super::*;

/// The bar with a blind hole from above, a product with one of it, and a
/// drawing (active) without views.
fn bar_with_a_hole(a: &mut Agent) {
    bar(a);
    let hole = [("circle", [15.0, 10.0]), ("", [21.0, 10.0])];
    pocket_on_top(a, &hole, &[("f_length", json!(5))]);
    a.call("save_file", json!({}));
    a.call("new_document", json!({"kind": "product"}));
    let one = json!({"paths": ["asm/Bar.kpart"], "at": [0, 0, 0]});
    a.call("insert_components", one);
    a.call("new_document", json!({"kind": "drawing"}));
    ok(a);
}

/// A front view on the XY plane of the document whose row in the list of
/// sources `is` it.
fn front_view(a: &mut Agent, is: impl Fn(&str) -> bool) {
    run(a, "drw_front_view");
    let list = dialog_field(&a.state(), "f_drw_source");
    let mut rows = list["rows"].as_array().unwrap().iter();
    let row = rows.position(|r| is(r.as_str().unwrap()));
    set(a, "f_drw_source", json!(row.expect("it is listed")));
    set(a, "f_drw_plane", json!("XY plane"));
    set(a, "f_drw_hidden_lines", json!(true));
    ok(a);
}

fn drawing_of_the_bar() -> Agent {
    let mut a = Agent::with(Server::with_storage(Box::new(MemoryStorage::default())));
    bar_with_a_hole(&mut a);
    front_view(&mut a, |row| !row.contains("Product"));
    a
}

fn sheet(a: &mut Agent) -> Value {
    a.state()["drawing"]["sheets"][0].clone()
}

fn view(a: &mut Agent, name: &str) -> Value {
    let sheet = sheet(a);
    let mut views = sheet["views"].as_array().unwrap().iter();
    let found = views.find(|v| v["name"] == name);
    found.unwrap_or_else(|| panic!("{name}: {sheet}")).clone()
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("{v} is a number"))
}

/// The name of a visible line of `view` that is `long`.
fn line(a: &mut Agent, view: &str, long: f64) -> String {
    let found = a.call("find_subs", json!({"feature": view, "type": "line"}));
    let mut rows = found["matches"].as_array().unwrap().iter();
    let row = rows.find(|r| r["visible"] == true && close(number(&r["length"]), long));
    let row = row.unwrap_or_else(|| panic!("a line of {long}: {found}"));
    row["name"].as_str().unwrap().to_owned()
}

/// The hole in the front view.
fn circle(a: &mut Agent) -> Value {
    let args = json!({"feature": "Front view", "type": "circle", "radius": 6});
    let found = a.call("find_subs", args);
    let mut rows = found["matches"].as_array().unwrap().iter();
    let seen = rows.find(|r| r["visible"] == true);
    seen.expect("the hole is seen from above").clone()
}

fn click(a: &mut Agent, view: &str, part: &str) -> Value {
    a.call("click_sub", json!({"feature": view, "name": part}))
}

/// A dimension on `parts` of `view`, where OK puts it.
fn dimension(a: &mut Agent, view: &str, parts: &[&str]) {
    run(a, "drw_dimension");
    for part in parts {
        click(a, view, part);
    }
    ok(a);
}

#[test]
fn an_agent_makes_a_whole_drawing() {
    let mut a = drawing_of_the_bar();
    // Two views from the first, picked by a field and by a click.
    run(&mut a, "drw_projection_view");
    set(&mut a, "f_drw_parent", json!("Front view"));
    set(&mut a, "f_drw_direction", json!("drw_dir_left"));
    ok(&mut a);
    a.call("click_empty", json!({}));
    run(&mut a, "drw_projection_view");
    let id = view(&mut a, "Front view")["id"].clone();
    a.call("click_feature", json!({ "feature": id }));
    set(&mut a, "f_drw_direction", json!("drw_dir_top"));
    ok(&mut a);
    let state = a.state();
    let kinds: Vec<&str> = (state["tree"].as_array().unwrap().iter())
        .map(|r| r["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["drawing", "sheet", "front", "projection", "projection"]
    );
    // A section with its cut line by two places, through the hole.
    let hole = circle(&mut a);
    let front = view(&mut a, "Front view");
    let (low, high) = (&front["box"]["min"], &front["box"]["max"]);
    a.call("click_empty", json!({}));
    run(&mut a, "drw_section_view");
    a.call("click_feature", json!({"feature": "Front view"}));
    let y = number(&hole["center"][1]);
    for x in [number(&low[0]) - 5.0, number(&high[0]) + 5.0] {
        a.call("sketch_point", json!({"at": [x, y]}));
    }
    let section = view(&mut a, "Section view A-A");
    assert_eq!(section["parent"], front["id"]);
    assert!(
        close(number(&section["cut_line"][0][1]), y),
        "{section}: at {y}"
    );
    // Five dimensions on picked lines and points.
    a.call("click_empty", json!({}));
    let long = line(&mut a, "Front view", 60.0);
    let wide = line(&mut a, "Front view", 20.0);
    let hole = hole["name"].as_str().unwrap().to_owned();
    dimension(&mut a, "Front view", &[&long]);
    dimension(&mut a, "Front view", &[&wide]);
    dimension(&mut a, "Front view", &[&hole]);
    let (from, to) = (format!("{wide}.start"), format!("{hole}.center"));
    dimension(&mut a, "Front view", &[&from, &to]);
    let thick = line(&mut a, "Left view", 10.0);
    run(&mut a, "drw_dimension");
    let said = click(&mut a, "Left view", &thick).to_string();
    assert!(said.contains("on the sheet"), "{said}");
    let free = &view(&mut a, "Left view")["box"]["max"];
    let at = json!([number(&free[0]) + 12.0, number(&free[1]) + 2.0]);
    a.call("sketch_point", json!({ "at": at }));
    let front = view(&mut a, "Front view");
    let dims = front["dimensions"].as_array().unwrap();
    assert_eq!(dims.len(), 4);
    assert!(close(number(&dims[0]["value"]), 60.0), "{}", dims[0]);
    assert!(close(number(&dims[1]["value"]), 20.0), "{}", dims[1]);
    assert_eq!(dims[0]["on"], json!([long]));
    // A corner belongs to two lines: either may be named.
    let on = |k: usize| dims[3]["on"][k].as_str().expect("it hangs on a point");
    assert!(on(0).starts_with("Edge.") && on(1).ends_with(".center"));
    let left = view(&mut a, "Left view");
    assert!(close(number(&left["dimensions"][0]["value"]), 10.0));
    // The view moves, and what is in line with it comes along.
    let by = json!([{"feature": "Front view", "by": [0, 7.5]}]);
    let said = a.call("drag", json!({ "targets": by })).to_string();
    assert!(said.contains("Front view"), "the change is told: {said}");
    let moved = |a: &mut Agent, before: &Value| {
        let name = before["name"].as_str().unwrap();
        number(&view(a, name)["at"][1]) - number(&before["at"][1])
    };
    assert!(close(moved(&mut a, &front), 7.5));
    assert!(close(moved(&mut a, &left), 7.5));
    let id = dims[0]["id"].clone();
    let by = json!([{"feature": id, "by": [0, 4]}]);
    a.call("drag", json!({ "targets": by }));
    // A text and a balloon.
    run(&mut a, "drw_text");
    set(&mut a, "f_drw_text", json!("Break sharp edges"));
    a.call("sketch_point", json!({"x": 60, "y": 60}));
    run(&mut a, "drw_balloon");
    click(&mut a, "Front view", &long);
    let top = &view(&mut a, "Front view")["box"]["max"];
    let at = json!([number(&top[0]) + 15.0, number(&top[1]) + 25.0]);
    a.call("sketch_point", json!({ "at": at }));
    let front = view(&mut a, "Front view");
    let balloon = &front["notes"][0];
    assert_eq!(
        (&balloon["kind"], &balloon["text"]),
        (&json!("balloon"), &json!("1"))
    );
    assert_eq!(balloon["on"], json!([long]));
    assert_eq!(sheet(&mut a)["notes"][0]["text"], "Break sharp edges");
    // The bill of material of a view of the product.
    a.call("click_empty", json!({}));
    front_view(&mut a, |row| row.contains("Product"));
    run(&mut a, "drw_bom");
    ok(&mut a);
    let table = &sheet(&mut a)["tables"][0];
    assert_eq!(table["name"], "Bill of Material");
    assert_eq!(table["rows"], 1);
    let r = a.call("export_file", json!({"path": "out/bar.pdf"}));
    assert!(r["notes"][0].as_str().unwrap().contains("out/bar.pdf"));
    // The journal holds the clicks and the drags.
    let journal = a.try_call("get_journal", json!({})).text;
    for step in ["sheet_point", "sheet_move"] {
        assert!(journal.contains(step), "{step}: {journal}");
    }
}

#[test]
fn a_view_tells_its_lines() {
    let mut a = drawing_of_the_bar();
    let all = a.call("list_subs", json!({"feature": "Front view"}));
    let edges = all["edges"].as_array().unwrap();
    let parts = &view(&mut a, "Front view")["parts"];
    assert_eq!(parts["edges"], edges.len());
    assert_eq!(edges[0]["name"], "Edge.1");
    // Those nearest to a place of the sheet come first.
    let hole = circle(&mut a);
    let near = json!({"near": hole["center"], "type": ["line", "circle"], "limit": 2});
    let found = a.call("find_subs", near);
    let rows = found["matches"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["type"], "circle");
    assert!(close(number(&rows[0]["distance"]), 6.0), "{}", rows[0]);
    let none = a.try_call("find_subs", json!({"normal": [0, 0, 1]}));
    assert!(none.is_error && none.text.contains("no filter"));
}

#[test]
fn what_a_drawing_refuses_is_said() {
    let mut a = drawing_of_the_bar();
    let refused = |a: &mut Agent, tool: &str, args: Value, says: &str| {
        let r = a.try_call(tool, args);
        assert!(r.is_error, "{tool}: {}", r.text);
        assert!(r.text.contains(says), "{tool}: {}", r.text);
    };
    let edge = json!({"feature": "Front view", "name": "Edge.1"});
    refused(&mut a, "click_sub", edge, "no tool waits");
    refused(
        &mut a,
        "sketch_hover",
        json!({"at": [5, 5]}),
        "no tool waits",
    );
    let nothing = json!({"feature": "Rear view"});
    refused(&mut a, "click_feature", nothing, "it has: sheet");
    refused(&mut a, "list_subs", json!({"feature": "Sheet.1"}), "a view");
    // Two notes that say the same are told apart by their ids.
    for x in [60, 90] {
        a.call("click_empty", json!({}));
        run(&mut a, "drw_text");
        set(&mut a, "f_drw_text", json!("Deburr"));
        a.call("sketch_point", json!({"x": x, "y": 60}));
    }
    refused(
        &mut a,
        "click_feature",
        json!({"feature": "Deburr"}),
        "give the id",
    );
    let id = sheet(&mut a)["notes"][1]["id"].clone();
    a.call("click_feature", json!({"feature": id.clone()}));
    assert_eq!(a.state()["selection"][0]["name"], "Deburr");
    // One target that cannot move keeps the others where they are.
    let before = sheet(&mut a)["notes"].clone();
    let by = json!([{"feature": id, "by": [5, 5]}, {"feature": "Sheet.1", "by": [5, 5]}]);
    refused(
        &mut a,
        "drag",
        json!({ "targets": by }),
        "nothing was moved",
    );
    assert_eq!(sheet(&mut a)["notes"], before);
    run(&mut a, "drw_dimension");
    let edge = json!({"feature": "Front view", "name": "Edge.9999"});
    refused(&mut a, "click_sub", edge, "no such part");
}
