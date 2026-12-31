// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs in slices, line by line, and with a host that must wait.

use crate::test_host::{machine, Notes};
use crate::{State, Value};

#[test]
fn a_run_pauses_before_every_line() {
    let mut m = machine("let a = 1;\nnote(a);\nnote(a + 1);").expect("compiles");
    let mut host = Notes::default();
    m.set_by_line(true);
    assert_eq!(m.run(&mut host, 1000), State::Paused(1));
    assert_eq!(m.run(&mut host, 1000), State::Paused(2));
    assert!(host.calls.is_empty());
    assert_eq!(m.run(&mut host, 1000), State::Paused(3));
    assert_eq!(host.calls, ["1"]);
    m.set_by_line(false);
    assert_eq!(m.run(&mut host, 1000), State::Done(Value::Nil));
    assert_eq!(host.calls, ["1", "2"]);
}

#[test]
fn slices_give_the_same_as_one_run() {
    let mut m = machine("let n = 0; for i in 0..100 { n += i; } n").expect("compiles");
    let mut host = Notes::default();
    let mut rounds = 0;
    let end = loop {
        match m.run(&mut host, 7) {
            State::Running => rounds += 1,
            end => break end,
        }
    };
    assert_eq!(end, State::Done(Value::Number(4950.0)));
    assert!(rounds > 50, "{rounds}");
}

#[test]
fn a_question_waits_for_its_answer() {
    let mut m = machine("note(1); let d = ask(\"Diameter\"); note(d * 2);").expect("compiles");
    let mut host = Notes::default();
    assert_eq!(m.run(&mut host, 1000), State::Waiting);
    assert_eq!(m.run(&mut host, 1000), State::Waiting);
    host.answer = Some(Value::Number(4.0));
    assert_eq!(m.run(&mut host, 1000), State::Done(Value::Nil));
    assert_eq!(host.calls, ["1", "8"]);
}

#[test]
fn a_function_is_called_after_the_script() {
    let mut m = machine("const K = 3; fn times(x) { x * K }").expect("compiles");
    let mut host = Notes::default();
    assert!(!m.call("times", vec![Value::Number(2.0)]), "not run yet");
    assert_eq!(m.run(&mut host, 1000), State::Done(Value::Nil));
    assert!(!m.call("other", Vec::new()));
    assert!(m.call("times", vec![Value::Number(2.0)]));
    assert_eq!(m.run(&mut host, 1000), State::Done(Value::Number(6.0)));
}

#[test]
fn a_stopped_run_stays_stopped() {
    let mut m = machine("loop { }").expect("compiles");
    let mut host = Notes::default();
    assert_eq!(m.run(&mut host, 100), State::Running);
    m.stop("stopped by the user");
    assert!(matches!(m.run(&mut host, 100), State::Failed(e) if e.message.contains("user")));
}
