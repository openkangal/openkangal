// SPDX-License-Identifier: AGPL-3.0-or-later
//! A script cannot hang or fill the machine, whatever it does.

use crate::test_host::{machine, result};

fn stopped(text: &str, part: &str) {
    let e = result(text).expect_err(text);
    assert!(e.message.contains(part), "{text}: {e}");
}

#[test]
fn an_endless_loop_is_stopped() {
    stopped("loop { }", "too much work");
    stopped("let n = 0; while true { n += 1; }", "too much work");
}

#[test]
fn functions_without_an_end_are_stopped() {
    stopped("fn f(n) { f(n + 1) } f(0)", "without end");
}

#[test]
fn memory_is_bounded() {
    stopped("let t = \"ab\"; loop { t += t; }", "longer than");
    stopped("let l = [1, 2]; loop { l = l + l; }", "larger than");
    stopped("let l = []; loop { l = [l]; }", "deep");
    // Every list small enough, all of them together not.
    stopped(
        "let all = []; let part = list(0..900000); let a = part; a[0] = 1; let b = part;
         b[0] = 2; let c = part; c[0] = 3; let d = part; d[0] = 4; loop { all = [c]; all = []; }",
        "too many values",
    );
}

#[test]
fn deep_texts_are_refused_and_not_run_into_the_ground() {
    let open = "(".repeat(10_000);
    assert!(machine(&open).is_err());
    let long = vec!["1"; 10_000].join(" + ");
    assert!(machine(&long).is_err());
    let blocks = "{".repeat(10_000);
    assert!(machine(&blocks).is_err());
}

#[test]
fn the_keys_of_a_map_count() {
    let grow = "let m = #{}; let k = \"abcdefgh\"; for i in 0..18 { k += k; }";
    // Each key is two million bytes, each value a small number.
    stopped(
        &format!("{grow} for i in 0..100 {{ m[k + i] = i; }}"),
        "larger than",
    );
    let fine = "let m = #{}; for i in 0..100 { m[`k${i}`] = i; } m.remove(\"k5\"); m.len()";
    assert_eq!(result(fine), Ok("99".to_owned()));
}

#[test]
fn what_is_printed_is_bounded() {
    let grow = "let t = \"abcdefgh\"; for i in 0..17 { t += t; }";
    stopped(&format!("{grow} loop {{ print(t); }}"), "prints too much");
    // Shared texts in a list are written once each.
    stopped(&format!("{grow} print([t, t, t, t, t, t])"), "longer than");
}

/// How much work a script takes, by the least limit it runs under.
fn runs_with(text: &str, work: u64) -> bool {
    use crate::{Limits, Machine, Program, State};
    let program = std::sync::Arc::new(Program::compile(text, &[]).expect(text));
    let limits = Limits {
        work,
        ..Limits::default()
    };
    let mut host = crate::test_host::Notes::default();
    let end = Machine::new(program, limits).run(&mut host, u64::MAX);
    matches!(end, State::Done(_))
}

#[test]
fn copies_and_sorts_are_paid_for() {
    let make = "let a = list(0..100000);";
    assert!(runs_with(make, 40_000));
    let copy = format!("{make} for i in 0..10 {{ let b = a; b[0] = i; }}");
    assert!(!runs_with(&copy, 200_000));
    let copy = format!("{make} for i in 0..10 {{ let b = a; b.push(i); }}");
    assert!(!runs_with(&copy, 200_000));
    let sort = format!("{make} a.sort();");
    assert!(!runs_with(&sort, 150_000));
    assert!(runs_with(&sort, 500_000));
}

#[test]
fn texts_do_not_grow_past_their_limit() {
    // A wide character for each missing place.
    stopped("pad(\"\", 2000000, \"\u{1F600}\")", "longer than");
    let program = crate::Program::compile(&"// long\n".repeat(200_000), &[]);
    assert!(program.is_err_and(|e| e.message.contains("longer than")));
}
