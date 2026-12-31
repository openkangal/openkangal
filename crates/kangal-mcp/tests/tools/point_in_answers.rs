// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every number an agent reads has a point, whatever sign the person chose
//! for the window (`Handler::handle`).

use super::*;

/// The texts in `v` where a comma stands between two digits.
fn with_a_comma(v: &Value, found: &mut Vec<String>) {
    match v {
        Value::String(s) => {
            let b = s.as_bytes();
            let is = |w: &[u8]| w[0].is_ascii_digit() && w[1] == b',' && w[2].is_ascii_digit();
            if b.windows(3).any(is) {
                found.push(s.clone());
            }
        }
        Value::Array(all) => all.iter().for_each(|v| with_a_comma(v, found)),
        Value::Object(all) => all.values().for_each(|v| with_a_comma(v, found)),
        _ => {}
    }
}

fn is_plain(v: &Value) {
    let mut found = Vec::new();
    with_a_comma(v, &mut found);
    assert!(found.is_empty(), "{found:?}");
}

/// The volume measured, as the window of the person shows it.
fn label(a: &Agent) -> String {
    a.server.workspace.overlay().labels[0].1.clone()
}

#[test]
fn the_comma_of_the_person_is_in_no_answer() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    a.server.workspace.choose_decimal_sign(1);
    let length = "Pad.1\\FirstLimit\\Length";
    a.call(
        "set_parameter",
        json!({"parameter": length, "value": 12.6253}),
    );
    is_plain(&a.call("list_parameters", json!({})));
    // A dialog the person has open, with what it wrote before the agent asked.
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "measure_item"}));
    a.call("click_feature", json!({"feature": "Pad.1"}));
    assert!(label(&a).contains("10100,24"), "{}", label(&a));
    let state = a.state();
    is_plain(&state);
    let read = state["overlay"]["labels"][0]["text"].as_str().unwrap();
    assert!(read.contains("10100.24"), "{read}");
    // The person has the comma again.
    assert!(label(&a).contains("10100,24"), "{}", label(&a));
    a.call("cancel", json!({}));
    a.call("activate", json!({"feature": "Pad.1"}));
    let state = a.state();
    is_plain(&state);
    let row = dialog_field(&state, "f_length");
    assert!(row["text"].as_str().unwrap().contains("12.625"), "{row}");
}

/// What an agent types means the same on every computer too.
#[test]
fn a_number_of_an_agent_is_read_with_a_point() {
    for sign in [0, 1] {
        let mut a = Agent::new();
        padded_rectangle(&mut a);
        a.server.workspace.choose_decimal_sign(sign);
        a.call("activate", json!({"feature": "Pad.1"}));
        a.call(
            "set_field",
            json!({"key": "f_length", "value": "1,250.5 mm"}),
        );
        a.call("ok", json!({}));
        assert!(close(a.volume(), 40.0 * 20.0 * 1250.5), "{sign}");
        a.call("activate", json!({"feature": "Pad.1"}));
        a.call("set_field", json!({"key": "f_length", "value": "1,250"}));
        a.call("ok", json!({}));
        assert!(close(a.volume(), 40.0 * 20.0 * 1250.0), "{sign}");
    }
}
