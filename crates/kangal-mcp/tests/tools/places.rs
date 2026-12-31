// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a reply says of places: the axes of a sketch, what a hole is measured
//! from; and a row of a list chosen by its text.

use super::*;

#[test]
fn opening_a_sketch_says_which_way_its_axes_go() {
    for (plane, h, v, normal) in [
        ("xy plane", "+X", "+Y", "+Z"),
        ("yz plane", "+Y", "+Z", "+X"),
        ("zx plane", "+Z", "+X", "+Y"),
    ] {
        let mut a = Agent::new();
        a.call("run_command", json!({"command": "sketch"}));
        let r = a.call("click_feature", json!({"feature": plane}));
        let axes = &r["sketch_axes"];
        // What is told is what the state has.
        let state = a.state()["sketch"]["plane"].clone();
        let way = |d: &Value| {
            let at = d.as_array().unwrap().iter().position(|x| x != &json!(0.0));
            let at = at.unwrap();
            let sign = if d[at].as_f64().unwrap() > 0.0 {
                "+"
            } else {
                "-"
            };
            format!("{sign}{}", ["X", "Y", "Z"][at])
        };
        assert_eq!(axes["h"], way(&state["x"]), "{plane}: {r}");
        assert_eq!(axes["v"], way(&state["y"]), "{plane}: {r}");
        assert_eq!(axes["normal"], way(&state["normal"]), "{plane}: {r}");
        assert_eq!(
            (&axes["h"], &axes["v"], &axes["normal"]),
            (&json!(h), &json!(v), &json!(normal))
        );
        // Said once, not with every line.
        a.call("run_command", json!({"command": "line"}));
        let r = a.call("sketch_point", json!({"x": 0, "y": 10}));
        assert!(r["sketch_axes"].is_null(), "{r}");
    }
}

#[test]
fn a_hole_says_what_it_is_measured_from_and_that_it_moved() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "hole"}));
    a.call(
        "click_sub",
        json!({"feature": "Pad.1", "name": "Face(EndCap.1)", "at": [10, 10, 20]}),
    );
    a.call("set_field", json!({"key": "f_hole_diameter", "value": 6}));
    let r = a.call("ok", json!({}));
    let hole = &r["holes"][0];
    assert_eq!(hole["feature"], "Hole.1", "{r}");
    assert_eq!(hole["at"], json!([10.0, 10.0, 20.0]));
    let from = hole["measured_from"].as_str().unwrap();
    assert!(from.contains("origin") && from.contains("Pad.1"), "{from}");
    // Something else changes: nothing is said of the hole. The face it is on
    // moves: it is.
    let r = a.call("run_command", json!({"command": "fit_all"}));
    assert!(r["holes"].is_null(), "{r}");
    let r = a.call(
        "set_parameter",
        json!({"parameter": "Pad.1\\FirstLimit\\Length", "value": 30}),
    );
    assert_eq!(r["holes"][0]["at"], json!([10.0, 10.0, 30.0]), "{r}");
}

#[test]
fn a_row_of_a_list_is_chosen_by_its_text() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.call("run_command", json!({"command": "apply_material"}));
    a.call("set_field", json!({"key": "f_mat_search", "value": "S355"}));
    let row = |text: &str| json!({"key": "f_mat_list", "value": text, "verbose": true});
    let r = a.call("set_field", row("steel s355"));
    let list = dialog_field(&r, "f_mat_list");
    let chosen = list["selected"].as_u64().unwrap() as usize;
    assert_eq!(list["rows"][chosen], "Steel S355");
    // Two rows have it in them, none does: the rows are told.
    for text in ["S355", "Cheese"] {
        let r = a.try_call("set_field", row(text));
        assert!(
            r.is_error && r.text.contains(": Steel S355, "),
            "{}",
            r.text
        );
    }
}
