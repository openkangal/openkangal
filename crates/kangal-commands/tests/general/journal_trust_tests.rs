// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whose journal is replayed (docs/design/journal.md, "What a replay does not
//! reach"): somebody else's gets no further than a macro, the user's own does
//! what the user did.

use crate::command::FieldValue;
use crate::journal::{Journal, Step};
use crate::session::Answer;
use crate::workspace::Workspace;

fn run(command: &str) -> Step {
    Step::Run {
        command: command.into(),
        sticky: false,
    }
}

fn keeps() -> Step {
    Step::KeepMacro {
        name: "Start".into(),
        text: Some("// openkangal macro 1\nrun(\"sketch\");\n".into()),
    }
}

fn text(steps: Vec<Step>) -> String {
    Journal { start: None, steps }.text()
}

#[test]
fn a_journal_of_others_gets_no_further_than_a_macro() {
    for step in [
        run("send_to_directory"),
        run("vault_check_in"),
        run("know_design_table"),
        run("import"),
        run("new_from"),
        run("asm_insert_at"),
        run("materials"),
        run("a_command_of_tomorrow"),
        Step::SwitchMode {
            command: "import".into(),
        },
        keeps(),
    ] {
        for kind in ["new", "new_product"] {
            let mut ws = Workspace::new();
            ws.run(kind);
            while ws.take_file_request().is_some() {}
            let done = ws.run_journal_of_others(&text(vec![step.clone()]));
            let why = done.expect("a journal").failure.expect("refused");
            assert_eq!(why.step, 1, "{step:?}");
            assert!(!why.reason.contains("journal_why"), "{}", why.reason);
            assert_eq!(ws.active_id(), None, "{step:?}");
            assert!(ws.take_file_request().is_none(), "{step:?}");
            assert!(!ws.cx.doc.is_modified(), "{step:?}");
        }
    }
}

/// The dialog the user has open is not filled by somebody else.
#[test]
fn a_journal_of_others_does_not_press_the_buttons_of_an_open_dialog() {
    let mut ws = Workspace::new();
    assert!(ws.run("options"));
    let done = ws.run_journal_of_others(&text(vec![Step::Ok]));
    assert!(!done.expect("a journal").is_ok());
    assert_eq!(ws.active_id(), None);
}

/// Sketch, pad: a journal like most, whoever wrote it.
fn plate() -> (String, usize) {
    let mut ws = Workspace::new();
    assert!(ws.run("sketch"));
    let xy = ws.cx.doc.state.features[0].id;
    ws.click(xy, false);
    assert!(ws.run("rectangle"));
    ws.point(glam::DVec2::ZERO, 0.0);
    ws.point(glam::DVec2::new(40.0, 20.0), 0.0);
    assert!(ws.run("exit_sketch"));
    assert!(ws.run("pad"));
    ws.set_field("f_length", FieldValue::Length(5.0));
    ws.ok();
    assert_eq!(ws.error, None);
    (ws.journal().text(), ws.cx.doc.state.features.len())
}

#[test]
fn a_chosen_file_runs_at_once_when_a_macro_could_do_the_same() {
    let (journal, features) = plate();
    let mut ws = Workspace::new();
    ws.run_journal_file(&journal);
    assert_eq!(ws.question(), None);
    assert_eq!(ws.cx.doc.state.features.len(), features);
    assert!(ws.macro_message().expect("it says how it went").1);
    // What is no journal is told as before.
    ws.run_journal_file("x");
    assert_eq!(ws.question(), None);
    assert!(!ws.macro_message().expect("a message").1);
}

#[test]
fn a_chosen_file_with_more_in_it_asks_whose_it_is() {
    let journal = text(vec![keeps(), run("import"), Step::Cancel, run("import")]);
    let ask = || {
        let mut ws = Workspace::new();
        ws.run_journal_file(&journal);
        let (_, question) = ws.question().expect("it asks");
        assert_eq!(question.matches("Import").count(), 1, "{question}");
        assert!(ws.asks_the_person());
        assert!(
            ws.cx.doc.state.macros.is_empty(),
            "nothing before the answer"
        );
        ws
    };
    for answer in [Answer::No, Answer::Cancel] {
        let mut ws = ask();
        ws.answer(answer);
        assert_eq!(ws.question(), None);
        assert!(ws.cx.doc.state.macros.is_empty());
        assert_eq!(ws.take_file_request(), None, "nor is anything saved");
    }
    // The user's own does what the user did, but for the files.
    let mut ws = ask();
    ws.answer(Answer::Yes);
    assert_eq!(ws.question(), None);
    assert_eq!(ws.cx.doc.state.macros.len(), 1);
    assert_eq!(ws.take_file_request(), None);
    // Nobody is asked about what a recording never holds: it stops there.
    let mut ws = Workspace::new();
    ws.run_journal_file(&text(vec![run("save")]));
    assert_eq!(ws.question(), None);
    assert_eq!(ws.take_file_request(), None);
}
