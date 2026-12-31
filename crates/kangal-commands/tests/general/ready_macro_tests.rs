// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ready macros of docs/examples/macros, each run on a part of two bodies
//! with a hole and its result looked at (docs/guide/macros.md).

use crate::command::FileRequest;
use crate::workspace::Workspace;
use kangal_macro::{Progress, Run};
use kangal_script::Value;

/// A bracket with a wall, a boss and a hole, and a plate of its own.
const BRACKET: &str = r#"
settings(#{snap: false, snap_3d: false});
fn rect(x0, y0, x1, y1) { run("rectangle"); point(x0, y0); point(x1, y1); }
run("sketch"); click(feature("xy plane")); rect(0, 0, 80, 50); run("exit_sketch");
run("pad"); set("f_length", 10); ok();
let base = made("Pad", 1);
click_empty(); run("sketch"); click(feature("xy plane")); rect(0, 0, 12, 50); run("exit_sketch");
run("pad"); set("f_length", 60); ok();
click_empty(); run("sketch"); click(feature("xy plane")); run("circle"); point(55, 25); point(61, 25); run("exit_sketch");
run("pad"); set("f_length", 18); ok();
click_empty(); run("hole"); click_sub(base, face(base, "EndCap.1")); ok();
click_empty(); run("insert_body"); 
run("sketch"); click(feature("xy plane")); rect(120, 0, 160, 30); run("exit_sketch");
run("pad"); set("f_length", 8); ok();
"#;

macro_rules! ready {
    ($name:literal) => {
        include_str!(concat!("../../../../docs/examples/macros/", $name, ".txt"))
    };
}

/// Runs a macro with answers; what it printed, or why it stopped.
fn run(ws: &mut Workspace, text: &str, answers: &[(&str, Value)]) -> Result<Vec<String>, String> {
    let mut run = Run::new(ws, "Test", text).map_err(|e| e.message)?;
    for (question, answer) in answers {
        run.answer(question, answer.clone());
    }
    loop {
        match run.advance(ws, u64::MAX) {
            Progress::Running | Progress::Paused(_) => {}
            Progress::Asking => run.answer_with_first_values(),
            Progress::Done => break,
            Progress::Failed(e) => return Err(e.message),
        }
    }
    Ok(run.printed().iter().map(|(_, t)| t.clone()).collect())
}

fn bracket() -> Workspace {
    let mut ws = Workspace::new();
    assert_eq!(run(&mut ws, BRACKET, &[]), Ok(Vec::new()));
    assert!(ws.cx.build.errors.is_empty(), "{:?}", ws.cx.build.errors);
    ws
}

/// The table the run has offered as a file.
fn table(ws: &mut Workspace, name: &str) -> Vec<Vec<String>> {
    match ws.take_file_request() {
        Some(FileRequest::Export {
            name: n,
            extension,
            bytes,
        }) => {
            assert_eq!((n.as_str(), extension), (name, "csv"));
            let text = String::from_utf8(bytes).expect("a text");
            let cells = |l: &str| l.split(',').map(str::to_owned).collect();
            text.lines().map(cells).collect()
        }
        other => panic!("no table: {other:?}"),
    }
}

fn volumes(ws: &Workspace) -> Vec<f64> {
    let solids = ws.cx.build.shapes.iter().map(|s| &s.solid);
    let volume = |s| crate::measure::solid_properties(s).expect("a solid").volume;
    solids.map(volume).collect()
}

fn number(cell: &str) -> f64 {
    cell.parse()
        .unwrap_or_else(|_| panic!("{cell} is no number"))
}

#[test]
fn bodies_and_holes_become_tables() {
    let mut ws = bracket();
    run(&mut ws, ready!("bodies_to_file"), &[]).expect("it runs");
    let bodies = table(&mut ws, "bodies");
    assert_eq!(bodies.len(), 3);
    assert_eq!(bodies[1][..4], ["PartBody", "80.000", "50.000", "60.000"]);
    assert_eq!(bodies[2][1..5], ["40.000", "30.000", "8.000", "9600.00"]);
    let whole: f64 = volumes(&ws).iter().sum();
    let told = number(&bodies[1][4]) + number(&bodies[2][4]);
    assert!((told - whole).abs() < 0.02, "{told} {whole}");

    run(&mut ws, ready!("holes_to_file"), &[]).expect("it runs");
    let holes = table(&mut ws, "holes");
    assert_eq!(
        holes[1..],
        [[
            "Hole.1",
            "Simple",
            "10.000",
            "Blind",
            "10.000",
            "None (typed values)",
            "no"
        ]]
    );
    assert!(ws.active_id().is_none());
}

/// A threaded and a tapered hole have other rows than a plain one.
#[test]
fn every_kind_of_hole_stands_in_the_table() {
    let mut ws = bracket();
    let more = r#"
let base = feature("Pad.1");
for kind in ["thread", "Tapered", "Counterbored"] {
    click_empty(); run("hole"); click_sub(base, face(base, "EndCap.1"));
    // A new hole begins with the values of the last one.
    set("f_hole_threaded", kind == "thread");
    if kind != "thread" { set("f_hole_type", kind); }
    ok();
}
"#;
    run(&mut ws, more, &[]).expect("three holes more");
    run(&mut ws, ready!("holes_to_file"), &[]).expect("it runs");
    let holes = table(&mut ws, "holes");
    let of = |i: usize| (holes[i][1].as_str(), holes[i][5].as_str(), &*holes[i][6]);
    assert_eq!(holes.len(), 5);
    assert_eq!(of(2), ("Simple", "", "yes"));
    assert_eq!((of(3).0, of(3).1, of(3).2), ("Tapered", "", "no"));
    assert_eq!((of(4).0, of(4).2), ("Counterbored", "no"));
}

/// A body added to another one is a part of that one: it is not counted twice,
/// and has its material.
#[test]
fn a_body_that_was_added_is_not_counted_twice() {
    let mut ws = bracket();
    let add = r#"click_empty(); click(feature("Body.2")); run("boolean_add"); ok();"#;
    run(&mut ws, add, &[]).expect("the plate is added");
    let whole: f64 = volumes(&ws).iter().sum();
    run(&mut ws, ready!("bodies_to_file"), &[]).expect("it runs");
    let bodies = table(&mut ws, "bodies");
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    assert!((number(&bodies[1][4]) - whole).abs() < 0.02);
    let said = run(&mut ws, ready!("release_check"), &[]).expect("it runs");
    assert_eq!(said, ["PartBody has no material", "1 things to look at"]);
}

#[test]
fn a_parameter_is_swept_and_gets_its_value_back() {
    let mut ws = bracket();
    let before = volumes(&ws);
    let answers = [
        ("Parameter", Value::from("Pad.2\\FirstLimit\\Length")),
        ("From", Value::Number(40.0)),
        ("To", Value::Number(60.0)),
        ("Values", Value::Number(3.0)),
    ];
    run(&mut ws, ready!("sweep_parameter"), &answers).expect("it runs");
    let rows = table(&mut ws, "Pad.2_FirstLimit_Length sweep");
    let of = |i: usize| (number(&rows[i][0]), number(&rows[i][1]));
    // The wall is 12 x 50.
    assert_eq!((of(1).0, of(2).0, of(3).0), (40.0, 50.0, 60.0));
    assert!((of(2).1 - of(1).1 - 6000.0).abs() < 0.01);
    assert!((of(3).1 - of(2).1 - 6000.0).abs() < 0.01);
    assert_eq!(volumes(&ws), before);
}

#[test]
fn several_parameters_are_set_and_all_are_listed() {
    let mut ws = bracket();
    let values = "Pad.2\\FirstLimit\\Length = 40; Pad.4\\FirstLimit\\Length=5";
    let said = run(
        &mut ws,
        ready!("set_parameters"),
        &[("Values", Value::from(values))],
    );
    assert_eq!(
        said.expect("it runs").last().map(String::as_str),
        Some("2 parameters set")
    );
    assert!(volumes(&ws).iter().any(|v| (v - 6000.0).abs() < 1e-6));
    run(&mut ws, ready!("parameters_to_file"), &[]).expect("it runs");
    let rows = table(&mut ws, "parameters");
    let of = |name: &str| rows.iter().find(|r| r[0] == name).map(|r| r[1].clone());
    assert_eq!(of("\"Pad.2\\FirstLimit\\Length\""), Some("40".into()));
    let wrong = [("Values", Value::from("Width 50"))];
    let why = run(&mut ws, ready!("set_parameters"), &wrong);
    assert_eq!(why, Err("write \"Width 50\" as Name = value".into()));
}

#[test]
fn names_are_replaced_and_the_part_is_looked_over() {
    let mut ws = bracket();
    let said = run(&mut ws, ready!("replace_in_names"), &[]).expect("it runs");
    assert_eq!(said.last().map(String::as_str), Some("4 features renamed"));
    let names = ws.cx.doc.state.features.iter().map(|f| f.name.as_str());
    let bosses: Vec<&str> = names.filter(|n| n.starts_with("Boss")).collect();
    assert_eq!(bosses, ["Boss.1", "Boss.2", "Boss.3", "Boss.4"]);
    let same = [
        ("Word to find", "Boss".into()),
        ("Put in its place", "Boss".into()),
    ];
    assert!(run(&mut ws, ready!("replace_in_names"), &same).is_err());
    let said = run(&mut ws, ready!("release_check"), &[]).expect("it runs");
    assert_eq!(
        said,
        [
            "PartBody has no material",
            "Body.2 has no material",
            "2 things to look at"
        ]
    );
}

#[test]
fn the_stock_of_a_part_is_found() {
    let mut ws = bracket();
    // Nothing selected: the first body.
    ws.click_empty();
    let said = run(&mut ws, ready!("stock_block"), &[]).expect("it runs");
    // 80 x 50 x 60 with 2 mm on each side, up to the next 5 mm.
    assert_eq!(said[0], "block 85 x 55 x 65 mm for PartBody");
    let chips = 100.0 * (1.0 - volumes(&ws)[0] / (85.0 * 55.0 * 65.0));
    assert!(
        said[1].ends_with(&format!("{chips:.0} % becomes chips")),
        "{}",
        said[1]
    );
}
