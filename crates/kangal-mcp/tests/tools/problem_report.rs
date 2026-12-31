// SPDX-License-Identifier: AGPL-3.0-or-later
//! The report of a problem by tool calls (docs/design/site.md): written and
//! kept by an agent, sent by the person only.

use super::*;

fn parts(said: &Value) -> Vec<&str> {
    let parts = said["report"]["parts"].as_array().unwrap();
    parts.iter().map(|p| p["part"].as_str().unwrap()).collect()
}

#[test]
fn an_agent_writes_a_report_and_keeps_it() {
    let mut a = Agent::new();
    let none = a.call("problem_report", json!({}));
    assert!(none["report"].is_null());
    assert_eq!(none["site"]["live"], true);
    assert_eq!(none["site"]["signed_in"], false);
    let support = none["site"]["pages"]["support"].as_str().unwrap();
    assert!(support.starts_with("https://openkangal.com/support?lang=en&v="));
    let early = a.try_call("problem_report", json!({"action": "set", "message": "x"}));
    assert!(early.is_error && early.text.contains("open"));

    let begun = a.call("problem_report", json!({"action": "open"}));
    assert_eq!(parts(&begun), ["message", "report", "language"]);
    assert!(begun["report"]["missing"].is_string());
    assert!(begun["support"].is_null(), "nothing is written yet");
    // A picture needs something to see.
    padded_rectangle(&mut a);
    let set = json!({"action": "set", "message": "The hole is gone.", "include_picture": true});
    let set = a.call("problem_report", set);
    assert_eq!(parts(&set), ["message", "report", "language", "screenshot"]);
    assert!(set["report"]["missing"].is_null(), "{set}");
    assert_eq!(set["report"]["state"], "writing");
    // Beside a report that is ready, and not when the person hid it.
    let page = set["support"]["page"].as_str().unwrap();
    assert!(page.starts_with("https://openkangal.com/support"));
    a.call(
        "set_setting",
        json!({"setting": "o_site_support", "value": false}),
    );
    assert!(a.call("problem_report", json!({}))["support"].is_null());
    let whole = a.call("problem_report", json!({"part": "report"}));
    let text = whole["report"]["parts"][1]["text"].as_str().unwrap();
    let facts: Value = serde_json::from_str(text).unwrap();
    assert_eq!(facts["openkangal_bug_report"], 1);

    let saved = a.try_call("problem_report", json!({"action": "save"}));
    assert!(!saved.is_error, "{}", saved.text);
    for own in ["send", "sign_in", "sign_out"] {
        let own = a.try_call("problem_report", json!({"action": own}));
        assert!(own.is_error, "that is for the person");
    }
    let closed = a.call("problem_report", json!({"action": "close"}));
    assert!(closed["report"].is_null());
}
