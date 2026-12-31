// SPDX-License-Identifier: AGPL-3.0-or-later
//! The example plugin and some that are wrong, as the program meets them.
//! One test program: plugins are read once in a run.

use kangal_core::command::FieldValue;
use kangal_core::workspace::Workspace;
use kangal_plugin::{all, set_on, Files, Found};

kangal_commands::install_for_tests!();

const FLANGE: &str = "plugin_flange__flange";
const BAD: &str = "plugin_faults__fail";

fn found(folder: &str, files: &[(&str, &str)]) -> Found {
    Found {
        folder: folder.into(),
        files: (files.iter())
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect::<Files>(),
        ..Found::default()
    }
}

macro_rules! example {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../../docs/examples/plugins/flange/", $name)),
        )
    };
}

/// Changes the part, then does what it may not (`value("how")`).
const FAULTS: &str = r#"{
  "openkangal_plugin": 1, "id": "faults", "name": "Faults", "version": "1",
  "may": ["change_document"],
  "commands": [{"id": "fail", "name": "Fail", "help": "Fails.", "script": "s.txt",
    "rows": [{"key": "how", "label": "How", "kind": "text", "value": "stop"},
             {"key": "size", "label": "Size", "kind": "length", "value": 5, "most": 9}]}]
}"#;
const FAULTS_SCRIPT: &str = r#"
run("sketch");
click(feature("xy plane"));
run("exit_sketch");
if value("how") == "loop" { loop { } }
if value("how") == "save" { save_file("a", "txt", "b"); }
fail("on purpose");
"#;

/// Reads the part and says what it finds; may change nothing.
const REPORT: &str = r#"{
  "openkangal_plugin": 1, "id": "report", "name": "Report", "version": "1",
  "commands": [{"id": "say", "name": "Say", "help": "Says.", "script": "s.txt",
    "rows": [{"key": "size", "label": "Size", "kind": "length", "value": 5}]}]
}"#;
const REPORT_SCRIPT: &str = r#"
if value("size") > 90 { fail("too large"); }
print(`twice ${2 * value("size")}`);
print(`${len(features("Plane"))} planes`);
"#;

fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let flange = [
            example!("plugin.json"),
            example!("screws.csv"),
            example!("circle.txt"),
            example!("flange.txt"),
            example!("on_circle.txt"),
        ];
        let faults = [("plugin.json", FAULTS), ("s.txt", FAULTS_SCRIPT)];
        let report = [("plugin.json", REPORT), ("s.txt", REPORT_SCRIPT)];
        let list = vec![
            found("flange", &flange),
            found("report", &report),
            found("faults", &faults),
            found("broken", &[("plugin.json", "{")]),
            found("twin", &faults),
            found("no-script", &faults[..1]),
        ];
        let on = r#"{"flange": ["change_document"], "faults": [], "report": []}"#;
        assert!(kangal_plugin::start(list, Some(on)));
    });
}

fn run(ws: &mut Workspace) -> String {
    ws.ok();
    assert_eq!(ws.error, None);
    let call = ws.cx.script.take().expect("a script to run");
    kangal_macro::run_plugin(ws, &call)
}

#[test]
fn a_command_of_a_plugin_makes_ordinary_features() {
    start();
    let mut ws = Workspace::new();
    let before = ws.cx.doc.undo_depth();
    assert!(ws.run(FLANGE));
    assert_eq!(ws.active_id(), Some(FLANGE));
    let row = |key: &str| format!("{FLANGE}__{key}");
    ws.set_field(&row("thickness"), FieldValue::Length(4.0));
    assert_eq!(run(&mut ws), "Flange...: done");
    let pad = ws.cx.doc.state.features.last().expect("the pad");
    assert_eq!((pad.kind.tag(), pad.name.as_str()), ("Pad", "Flange M6"));
    assert_eq!(ws.cx.doc.undo_depth(), before + 1);
    // The journal has the steps, not the plugin: it replays without it.
    let journal = ws.journal();
    assert!(!journal.text().contains(FLANGE));
    let mut other = kangal_core::session::Session::new();
    let done = other.replay(&journal);
    assert!(done.is_ok(), "{done:?}");
    let count = |s: &kangal_core::session::Session| s.cx.doc.state.features.len();
    assert_eq!(count(&other), count(&ws));
}

#[test]
fn a_plugin_that_fails_leaves_the_document_as_it_was() {
    start();
    let mut ws = Workspace::new();
    let before = ws.cx.doc.state.features.len();
    set_on("faults", true);
    // The preview finds the mistake first, and OK refuses.
    assert!(ws.run(BAD));
    ws.set_field_text(&format!("{BAD}__how"), "stop");
    assert_eq!(ws.field_text("f_plugin_problem"), "on purpose");
    ws.ok();
    assert_eq!(ws.error, Some("err_plugin_values"));
    assert!(ws.cx.script.is_none());
    ws.cancel();
    let mut options = ws.cx.options.clone();
    options.live_preview = false;
    ws.set_options(options);
    for (how, why) in [
        ("stop", "on purpose"),
        ("loop", "work"),
        ("save", "may not save files"),
    ] {
        assert!(ws.run(BAD));
        ws.set_field_text(&format!("{BAD}__how"), how);
        // Where nothing was tried before, OK runs it.
        let said = run(&mut ws);
        assert!(said.contains(why), "{said}");
        assert_eq!(ws.cx.doc.state.features.len(), before, "{how}");
        assert!(ws.active_id().is_none());
        assert!(ws.take_file_request().is_none());
    }
    // A value outside its limits does not leave the dialog.
    assert!(ws.run(BAD));
    ws.set_field(&format!("{BAD}__size"), FieldValue::Length(10.0));
    ws.ok();
    assert!(ws.error.is_some());
    assert!(ws.cx.script.is_none());
}

#[test]
fn the_report_of_a_plugin_stands_in_its_dialog_and_follows_the_values() {
    start();
    const SAY: &str = "plugin_report__say";
    const SAYS: &str = "f_plugin_says";
    let mut ws = Workspace::new();
    let steps = ws.cx.doc.undo_depth();
    let there = |ws: &Workspace| ws.field_now(SAYS).is_some();
    assert!(ws.run(SAY));
    ws.set_field(&format!("{SAY}__size"), FieldValue::Length(7.0));
    assert!(there(&ws));
    assert!(ws.field_multiline(SAYS));
    assert_eq!(ws.field_text(SAYS), "twice 14\n3 planes");
    // What does not work has a reason and no report.
    ws.set_field(&format!("{SAY}__size"), FieldValue::Length(91.0));
    assert!(!there(&ws));
    assert_eq!(ws.field_text("f_plugin_problem"), "too large");
    ws.set_field(&format!("{SAY}__size"), FieldValue::Length(8.0));
    assert_eq!(run(&mut ws), "Say: done\ntwice 16\n3 planes");
    assert_eq!(ws.cx.doc.undo_depth(), steps);
}

#[test]
fn what_cannot_be_used_says_why() {
    start();
    let problem = |folder: &str| {
        let p = all().iter().find(|p| p.folder == folder).expect("listed");
        p.problem.clone().unwrap_or_default()
    };
    assert_eq!(problem("flange"), "");
    assert!(!problem("broken").is_empty());
    assert!(problem("twin").contains("same id"));
    assert!(problem("no-script").contains("s.txt"));
    let problems = kangal_core::registry::registry().problems();
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_block_of_a_plugin_runs_in_artisan() {
    use kangal_artisan::{Call, CancelToken, Input, Output, Value};
    start();
    let all = kangal_core::artisan::registry();
    let def = all.get("plugin_flange.on_circle@1").expect("the block");
    let inputs = vec![
        Input::Item(Value::Number(10.0)),
        Input::Item(Value::Integer(4)),
    ];
    let (options, mut warnings) = (Default::default(), Vec::new());
    let cancel = CancelToken::default();
    let mut call = Call::new(def, inputs, &options, &mut warnings, &cancel);
    (def.run)(&mut call).expect("it runs");
    let outputs = call.into_outputs();
    let Output::List(points) = &outputs[0] else {
        panic!("{outputs:?}");
    };
    assert_eq!(points.len(), 4);
    assert_eq!(points[1], Value::Point(glam::DVec3::new(0.0, 10.0, 0.0)));
}
