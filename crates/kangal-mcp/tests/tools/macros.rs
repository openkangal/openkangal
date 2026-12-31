// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts of macros by tool calls (docs/design/macros.md): the user's
//! own, and those kept in a part, which wait for the person at the window.

use super::*;

const TEXT: &str = "// openkangal macro 1\nprint(1);\n";

#[test]
fn an_agent_reads_and_changes_the_text_of_a_macro() {
    let mut a = Agent::new();
    let add = json!({"action": "add_macro", "title": "Count", "text": TEXT});
    a.call("customize_layout", add);
    let read = a.call("macros", json!({"macro": "Count"}));
    assert_eq!(read["text"], TEXT);
    assert_eq!(read["macros"][0]["command"], "user_macro_1");
    assert!(read["macros"][0]["problem"].is_null());
    let two = "// openkangal macro 1\nprint(2);\n";
    let set = json!({"action": "set_text", "macro": "user_macro_1", "text": two});
    assert_eq!(a.call("macros", set)["text_before"], TEXT);
    let ran = a.call("run_macro", json!({"macro": "Count"}));
    assert!(ran.to_string().contains("printed: 2"), "{ran}");
    // A mistake is kept and told, as in the window.
    let wrong = "// openkangal macro 1\nrnu(1);\n";
    let set = json!({"action": "set_text", "macro": "Count", "text": wrong});
    let said = a.call("macros", set);
    let problem = said["macros"][0]["problem"].as_str().unwrap();
    assert!(problem.contains("rnu"), "{problem}");
    let none = a.try_call("macros", json!({"macro": "Nobody"}));
    assert!(none.is_error && none.text.contains("Count"));
}

#[test]
fn a_macro_of_the_part_runs_once_the_person_agreed() {
    let mut a = Agent::new();
    let keep = json!({"action": "keep_in_part", "title": "Hello", "text": TEXT});
    let kept = a.call("macros", keep);
    assert_eq!(kept["in_part"][0]["title"], "Hello");
    assert_eq!(kept["in_part"][0]["agreed"], false);
    for (tool, args) in [
        ("run_macro", json!({"kept": "Hello"})),
        ("macros", json!({"action": "copy_to_mine", "kept": "Hello"})),
    ] {
        let refused = a.try_call(tool, args);
        assert!(refused.is_error && refused.text.contains("print(1);"));
    }
    // What the button of the window does.
    a.server.workspace.interface_mut().trust_macro(TEXT);
    let ran = a.call("run_macro", json!({"kept": "Hello"}));
    assert!(ran.to_string().contains("printed: 1"), "{ran}");
    let copy = json!({"action": "copy_to_mine", "kept": "Hello"});
    assert_eq!(a.call("macros", copy)["added"], "user_macro_1");
    let out = json!({"action": "take_out", "kept": "Hello"});
    assert_eq!(a.call("macros", out)["in_part"], json!([]));
    // Each is a step of the part.
    a.call("run_command", json!({"command": "undo"}));
    let back = a.call("macros", json!({}));
    assert_eq!(back["in_part"][0]["title"], "Hello");
}
