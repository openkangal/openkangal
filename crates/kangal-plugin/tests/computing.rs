// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plugin that computes and makes no feature (docs/design/
//! plugin-computations.md): what it shows, varied values, and what the part
//! keeps of it.

use kangal_core::command::{FieldValue, FileRequest};
use kangal_core::session::Session;
use kangal_core::workspace::Workspace;
use kangal_plugin::{Files, Found};

kangal_commands::install_for_tests!();

const PIPE: &str = "plugin_pipes__loss";

/// The loss of pressure of a slow liquid in a round pipe.
const PIPES: &str = r#"{
  "openkangal_plugin": 1, "id": "pipes", "name": "Pipes", "version": "1.0",
  "may": ["change_document"],
  "commands": [{"id": "loss", "name": "Pipe Loss...", "help": "A pipe.",
    "script": "s.txt", "computes": true,
    "rows": [{"key": "bore", "label": "Bore", "kind": "length", "value": 10, "least": 1},
             {"key": "long", "label": "Length", "kind": "length", "value": 1000, "least": 1},
             {"key": "speed", "label": "Speed", "kind": "number", "quantity": "speed",
              "value": 100, "least": 0},
             {"key": "how", "label": "How", "kind": "choice", "options": ["count", "draw", "loop", "bends"]},
             {"key": "bends", "label": "Bends", "kind": "whole", "value": 2, "least": 0,
              "when": {"how": "bends"}}]}]
}"#;
const SCRIPT: &str = r#"
let bore = value("bore");
let speed = value("speed");
if value("how") == "draw" { run("sketch"); }
if value("how") == "loop" { loop { } }
let thick = 0.001;
fn loss(bore, long, speed, thick) { 32 * thick * 0.000001 * long * speed / bore ** 2 }
show_result("Loss", loss(bore, value("long"), speed, thick), "pressure");
show_result("Bore used", bore, "length");
let points = [];
for i in 0..=4 { points.push([i * speed / 4, loss(bore, value("long"), i * speed / 4, thick)]); }
show_table("Course", [["Speed", "speed"], ["Loss", "pressure"], "Note"],
           [[0, 0, "still"], [speed, points[4][1], "now"]]);
show_chart("Loss over the speed", ["Speed", "speed"], ["Loss", "pressure"], [["this bore", points]]);
"#;

fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let files = [("plugin.json", PIPES), ("s.txt", SCRIPT)];
        let pipes = Found {
            folder: "pipes".into(),
            files: (files.iter())
                .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
                .collect::<Files>(),
            ..Found::default()
        };
        let on = r#"{"pipes": ["change_document"]}"#;
        assert!(kangal_plugin::start(vec![pipes], Some(on)));
        assert_eq!(kangal_plugin::all()[0].problem, None);
    });
}

fn opened() -> Workspace {
    start();
    let mut ws = Workspace::new();
    assert!(ws.run(PIPE));
    ws
}

fn own(key: &str) -> String {
    format!("{PIPE}__{key}")
}

fn cells(ws: &Workspace, key: &str) -> Vec<Vec<String>> {
    let rows = ws.list_rows(key).into_iter();
    let cells = |t: String| t.split('\t').map(str::to_owned).collect();
    rows.map(|r| cells(r.text.unwrap())).collect()
}

fn choose(ws: &mut Workspace, key: &str, selected: usize) {
    let Some(FieldValue::Choice { options, .. }) = ws.field_now(key) else {
        panic!("no choice {key}");
    };
    ws.set_field(key, FieldValue::Choice { options, selected });
}

fn pick(ws: &mut Workspace, key: &str, row: usize) {
    let selected = Some(row);
    ws.set_field(key, FieldValue::List { rows: 0, selected });
}

fn done(ws: &mut Workspace) -> String {
    ws.ok();
    assert_eq!(ws.error, None);
    let call = ws.cx.script.take().expect("a script to run");
    kangal_macro::run_plugin(ws, &call)
}

fn number(ws: &Workspace, name: &str) -> f64 {
    let p = ws.resolve_param(name).expect(name);
    ws.cx.doc.param_value(&p).unwrap().0
}

/// MPa, by hand: 32 · 0.001 Pa·s · 1 m · 0.1 m/s / (10 mm)² = 32 Pa.
const LOSS: f64 = 32e-6;

#[test]
fn numbers_tables_and_charts_follow_the_values() {
    let mut ws = opened();
    let row = ws.dialog().unwrap();
    let speed = row.iter().find(|f| f.key == own("speed")).unwrap();
    let quantity = ws.field_quantity(speed).unwrap();
    assert_eq!(quantity.key(), "speed");
    let results = cells(&ws, "f_plugin_results");
    assert_eq!(results.len(), 2, "{results:?}");
    assert_eq!(results[1], ["Bore used", "10 mm"]);
    assert_eq!(ws.list_columns("f_plugin_table_1")[2], "Note");
    assert_eq!(cells(&ws, "f_plugin_table_1")[1][2], "now");
    assert_eq!(
        ws.field_text("f_plugin_chart_name_1"),
        "Loss over the speed"
    );
    let before = ws.chart("f_plugin_chart_1").series[0].points[4];
    ws.set_field(&own("speed"), FieldValue::Number(200.0));
    let after = ws.chart("f_plugin_chart_1").series[0].points[4];
    assert!((after[0] - 2.0 * before[0]).abs() < 1e-12);
    assert!((after[1] - 2.0 * before[1]).abs() < 1e-12);
    ws.press("f_plugin_save");
    let Some(FileRequest::Export {
        bytes, extension, ..
    }) = ws.take_file_request()
    else {
        panic!("no file");
    };
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(extension, "csv");
    for part in [
        "Result,Value,Unit",
        "Course",
        "Loss over the speed",
        "still",
    ] {
        assert!(text.contains(part), "{text}");
    }
    assert!(ws.active_id().is_some(), "it stays open");
}

#[test]
fn a_value_is_varied() {
    let mut ws = opened();
    // Nothing, bore, length, speed: the choice between ways is no number.
    let Some(FieldValue::Choice { options, .. }) = ws.field_now("f_plugin_vary") else {
        panic!("nothing to vary");
    };
    assert_eq!(options.len(), 4);
    choose(&mut ws, "f_plugin_vary", 1);
    ws.set_field("f_plugin_from", FieldValue::Length(0.0));
    ws.set_field("f_plugin_to", FieldValue::Length(20.0));
    let (value, min, max) = (3, 2, 21);
    ws.set_field("f_plugin_count", FieldValue::Integer { value, min, max });
    // 0 mm is less than the row takes.
    let swept = cells(&ws, "f_plugin_swept");
    assert_eq!(swept.len(), 2, "{swept:?}");
    assert_eq!((swept[0][0].as_str(), swept[1][0].as_str()), ("10", "20"));
    let line = |ws: &Workspace| ws.chart("f_plugin_swept_chart").series[0].points.clone();
    let points = line(&ws);
    assert!(
        (points[0][1] / points[1][1] - 4.0).abs() < 1e-9,
        "{points:?}"
    );
    pick(&mut ws, "f_plugin_results", 1);
    assert_eq!(line(&ws), [[10.0, 10.0], [20.0, 20.0]]);
}

/// A row that a choice hides is not offered; one that was varied waits.
#[test]
fn only_a_row_that_is_there_is_varied() {
    let now = |ws: &Workspace| match ws.field_now("f_plugin_vary") {
        Some(FieldValue::Choice { options, selected }) => (options.len(), selected),
        other => panic!("{other:?}"),
    };
    let mut ws = opened();
    assert_eq!(now(&ws), (4, 0));
    choose(&mut ws, &own("how"), 3);
    assert_eq!(now(&ws), (5, 0));
    choose(&mut ws, "f_plugin_vary", 4);
    let swept = cells(&ws, "f_plugin_swept");
    assert_eq!(swept.first().map(|r| r[0].as_str()), Some("1"), "{swept:?}");
    choose(&mut ws, &own("how"), 0);
    assert_eq!(now(&ws), (4, 0));
    assert!(ws.field_now("f_plugin_from").is_none());
    assert!(ws.field_now("f_plugin_swept").is_none());
    choose(&mut ws, &own("how"), 3);
    assert_eq!(now(&ws), (5, 4));
}

#[test]
fn the_part_keeps_it_and_the_dialog_opens_on_it() {
    let mut ws = opened();
    let before = ws.cx.doc.undo_depth();
    let features = ws.cx.doc.state.features.len();
    assert_eq!(ws.field_text("f_plugin_name"), "Pipe Loss");
    ws.set_field_text("f_plugin_name", "Feed");
    let said = done(&mut ws);
    assert!(said.contains("Bore used: 10 mm"), "{said}");
    assert_eq!(ws.cx.doc.undo_depth(), before + 1);
    assert_eq!(ws.cx.doc.state.features.len(), features);
    assert!((number(&ws, "Feed Loss") - LOSS).abs() < 1e-15);

    // Again, with another speed: the same one, the same parameters.
    let id = ws.resolve_param("Feed Loss");
    assert!(ws.run(PIPE));
    assert_eq!(cells(&ws, "f_plugin_kept").len(), 2);
    assert_ne!(ws.field_text("f_plugin_name"), "Feed");
    pick(&mut ws, "f_plugin_kept", 1);
    assert_eq!(ws.field_text("f_plugin_name"), "Feed");
    ws.set_field(&own("speed"), FieldValue::Number(200.0));
    done(&mut ws);
    assert_eq!(ws.cx.doc.state.computations.len(), 1);
    assert_eq!(ws.resolve_param("Feed Loss"), id);
    assert!((number(&ws, "Feed Loss") - 2.0 * LOSS).abs() < 1e-15);

    // The journal needs no plugin, and a file has it all.
    let journal = ws.journal();
    assert!(!journal.text().contains(PIPE));
    let mut other = Session::new();
    let replayed = other.replay(&journal);
    assert!(replayed.is_ok(), "{replayed:?}");
    let kept = |s: &Session| s.cx.doc.state.computations.clone();
    assert_eq!(kept(&other), kept(&ws));
    let text = ws.document_text();
    let read = kangal_core::doc::Document::from_json(&text).unwrap();
    assert_eq!(read.state.computations, kept(&ws));

    // It goes with its parameters, and comes back with one Undo.
    assert!(ws.run(PIPE));
    pick(&mut ws, "f_plugin_kept", 1);
    ws.press("f_plugin_forget");
    let call = ws.cx.script.take().expect("what takes it out");
    kangal_macro::run_plugin(&mut ws, &call);
    assert!(ws.cx.doc.state.computations.is_empty());
    assert!(ws.resolve_param("Feed Loss").is_none());
    ws.run("undo");
    assert_eq!(ws.cx.doc.state.computations.len(), 1);
}

#[test]
fn what_is_not_kept_leaves_the_part_alone() {
    let mut ws = opened();
    let before = ws.cx.doc.state.clone();
    ws.set_field("f_plugin_keep", FieldValue::Bool(false));
    assert!(ws.field_now("f_plugin_name").is_none());
    done(&mut ws);
    assert_eq!(ws.cx.doc.state, before);
}

/// It stands in the workbench of analyses, so it has to run there. Only a part
/// keeps it.
#[test]
fn an_analysis_computes_too() {
    start();
    let mut ws = Workspace::new();
    assert!(ws.run("new_analysis"));
    ws.ok();
    assert!(!ws.cx.doc.is_part());
    assert!(ws.enabled(PIPE));
    assert!(ws.run(PIPE));
    assert_eq!(cells(&ws, "f_plugin_results").len(), 2);
    assert!(ws.field_now("f_plugin_keep").is_none());
    let before = ws.cx.doc.undo_depth();
    let said = done(&mut ws);
    assert!(said.contains("Bore used: 10 mm"), "{said}");
    assert_eq!(ws.cx.doc.undo_depth(), before);
}

#[test]
fn a_computation_draws_nothing_and_an_endless_one_ends() {
    let mut ws = opened();
    choose(&mut ws, &own("how"), 1);
    let why = ws.field_text("f_plugin_problem");
    assert!(why.contains("may not change"), "{why}");
    choose(&mut ws, &own("how"), 2);
    let why = ws.field_text("f_plugin_problem");
    assert!(why.contains("work"), "{why}");
    ws.ok();
    assert_eq!(ws.error, Some("err_plugin_values"));
}
