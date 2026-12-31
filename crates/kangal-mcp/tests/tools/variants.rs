// SPDX-License-Identifier: AGPL-3.0-or-later
//! `try_variants`: many sets of values, the same questions for each.

use super::*;

#[test]
fn variants_answer_in_order_and_leave_the_part_as_it_was() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    let before = a.volume();
    let length = "Pad.1\\FirstLimit\\Length";
    let r = a.call(
        "try_variants",
        json!({
            "variants": [{}, {length: 25}, {"Nothing": 1}, {length: 30}],
            "calls": [{"tool": "list_parameters", "arguments": {"filter": length}},
                      {"tool": "no_such_tool"}],
        }),
    );
    let all = r["variants"].as_array().expect("variants");
    let lengths: Vec<&Value> = all
        .iter()
        .map(|v| &v["results"][0]["result"]["parameters"][0]["value"])
        .collect();
    assert_eq!(lengths[0], &json!(20.0), "{r}");
    assert_eq!(lengths[1], &json!(25.0), "{r}");
    assert_eq!(lengths[3], &json!(30.0), "{r}");
    assert!(all[2]["error"].as_str().unwrap().contains("Nothing"), "{r}");
    assert!(all[0]["results"][1]["error"].is_string(), "{r}");
    assert!(close(a.volume(), before));
    let within = a.try_call(
        "try_variants",
        json!({"variants": [{}], "calls": [{"tool": "try_variants"}]}),
    );
    assert!(within.is_error);
}
