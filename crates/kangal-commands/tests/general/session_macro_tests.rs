// SPDX-License-Identifier: AGPL-3.0-or-later
//! Macros (docs/design/macros.md): what is recorded does the same part
//! again, in one undo step, and stops where it is refused.

use crate::command::FieldValue;
use crate::naming::{FaceName, Role, SubName};
use crate::sketch::ElementId;
use crate::workspace::Workspace;
use glam::DVec2;
use kangal_macro::{Progress, Run};
use kangal_script::Value;

const MACRO: &str = "user_macro_1";

/// A plate of 40 x 20 x 10 with a hole of 6 through it and one edge broken.
fn plate(ws: &mut Workspace) {
    let xy = ws.cx.doc.state.features[0].id;
    assert!(ws.run("sketch"));
    ws.click(xy, false);
    assert!(ws.run("rectangle"));
    ws.point(DVec2::ZERO, 0.0);
    ws.set_live("lf_width", Some(FieldValue::Length(40.0)));
    ws.set_live("lf_height", Some(FieldValue::Length(20.0)));
    assert!(ws.run("circle"));
    ws.point(DVec2::new(10.0, 10.0), 0.0);
    ws.point(DVec2::new(13.0, 10.0), 0.0);
    assert!(ws.run("exit_sketch"));
    assert!(ws.run("pad"));
    ws.set_field("f_length", FieldValue::Length(10.0));
    ws.ok();
    assert_eq!(ws.error, None);
    let pad = ws.cx.doc.state.features.last().expect("the pad").id;
    ws.click_empty();
    assert!(ws.run("edge_chamfer"));
    let name = |role| FaceName::new(pad, role, ElementId(1), 0);
    let mut faces = vec![name(Role::EndCap), name(Role::Side)];
    faces.sort();
    let shape = &ws.cx.build.shapes[0];
    let edge = shape.resolve(&SubName::Edge(faces.into()));
    let (feature, edge) = (shape.feature, edge.expect("the edge"));
    ws.click_sub(feature, edge, false);
    ws.set_field("f_chamfer_length1", FieldValue::Length(1.0));
    ws.ok();
    assert_eq!(ws.error, None);
}

fn volume(ws: &Workspace) -> f64 {
    assert!(ws.cx.build.errors.is_empty(), "{:?}", ws.cx.build.errors);
    let solid = &ws.cx.build.shapes[0].solid;
    let p = crate::measure::solid_properties(solid);
    p.expect("a solid").volume
}

/// A workspace that recorded the plate as its first macro.
fn recorded() -> Workspace {
    let mut ws = Workspace::new();
    assert!(ws.run("macro_record"));
    plate(&mut ws);
    assert!(ws.run("macro_record"));
    ws
}

fn text(ws: &Workspace) -> String {
    ws.interface().macro_of(MACRO).expect("kept").text.clone()
}

#[test]
fn a_recorded_part_is_made_again_in_a_new_document() {
    let mut ws = recorded();
    let text = text(&ws);
    assert!(text.starts_with("// openkangal macro 1\n"), "{text}");
    for line in [
        "run(\"sketch\");",
        "click(feature(\"xy plane\"));",
        "live(\"lf_width\", 40);",
        "set(\"f_length\", 10);",
    ] {
        assert!(text.contains(line), "{line} in\n{text}");
    }
    assert!(
        text.contains("face(made(\"Pad\", 1), \"EndCap.1\")"),
        "{text}"
    );
    let first = volume(&ws);
    let names: Vec<String> = (ws.cx.doc.state.features.iter())
        .map(|f| f.name.clone())
        .collect();

    ws.new_document();
    let before = ws.cx.doc.undo_depth();
    let empty = ws.cx.doc.state.features.len();
    assert!(ws.run(MACRO), "{:?}", ws.macro_message());
    assert_eq!(ws.macro_message(), Some(("Macro 1: done".into(), true)));
    assert!((volume(&ws) - first).abs() < 1e-9);
    let again: Vec<String> = (ws.cx.doc.state.features.iter())
        .map(|f| f.name.clone())
        .collect();
    assert_eq!(again, names);

    // One undo takes all of it back, one redo makes it again.
    assert_eq!(ws.cx.doc.undo_depth(), before + 1);
    ws.run("undo");
    assert_eq!(ws.cx.doc.state.features.len(), empty);
    ws.run("redo");
    assert!((volume(&ws) - first).abs() < 1e-9);
}

#[test]
fn a_macro_runs_a_second_time_in_the_same_part() {
    let mut ws = Workspace::new();
    let xy = ws.cx.doc.state.features[0].id;
    ws.run("macro_record");
    ws.run("sketch");
    ws.click(xy, false);
    ws.run("circle");
    ws.point(DVec2::ZERO, 0.0);
    ws.point(DVec2::new(5.0, 0.0), 0.0);
    ws.run("exit_sketch");
    ws.run("pad");
    ws.set_field("f_length", FieldValue::Length(3.0));
    ws.ok();
    ws.run("macro_record");
    let pads = |ws: &Workspace| {
        let all = ws.cx.doc.state.features.iter();
        all.filter(|f| f.kind.tag() == "Pad").count()
    };
    assert_eq!(pads(&ws), 1);
    // The ids are others now; the sketch it pads is the one it makes.
    assert!(ws.run(MACRO), "{:?}", ws.macro_message());
    assert_eq!(pads(&ws), 2);
}

#[test]
fn a_macro_finds_its_objects_by_name_in_another_document() {
    let mut ws = Workspace::new();
    let xy = ws.cx.doc.state.features[0].id;
    let circle = |ws: &mut Workspace| {
        assert!(ws.run("sketch"));
        ws.click(xy, false);
        assert!(ws.run("circle"));
        ws.point(DVec2::ZERO, 0.0);
        ws.point(DVec2::new(5.0, 0.0), 0.0);
        assert!(ws.run("exit_sketch"));
        ws.click_empty();
    };
    circle(&mut ws);
    let named = |ws: &Workspace| {
        let mut all = ws.cx.doc.state.features.iter();
        all.find(|f| f.name == "Sketch.1").map(|f| f.id)
    };
    ws.run("macro_record");
    let sketch = named(&ws).expect("the sketch");
    ws.click(sketch, false);
    assert!(ws.run("hide_show"));
    ws.run("macro_record");
    let text = text(&ws);
    assert!(text.contains("feature(\"Sketch.1\")"), "{text}");
    // Without that sketch the run says its name, nothing is guessed.
    ws.new_document();
    assert!(!ws.run(MACRO));
    let (message, _) = ws.macro_message().expect("it says so");
    assert!(message.contains("Sketch.1"), "{message}");
    // With one that has another id, that one is hidden.
    ws.new_document();
    assert!(ws.run("ref_point"));
    ws.ok();
    circle(&mut ws);
    let other = named(&ws).expect("the sketch");
    assert_ne!(other, sketch);
    assert!(ws.run(MACRO), "{:?}", ws.macro_message());
    let hidden = ws.cx.doc.feature(other).map(|f| f.hidden);
    assert_eq!(hidden, Some(true));
}

#[test]
fn a_run_stops_at_the_refused_step_and_says_the_line() {
    let mut ws = recorded();
    let broken = text(&ws).replace("set(\"f_length\", 10);", "set(\"f_lenght\", 10);");
    let line = broken.lines().position(|l| l.contains("f_lenght"));
    let line = line.expect("the row is there") + 1;
    assert!(ws.interface_mut().set_macro_text(MACRO, &broken));
    ws.new_document();
    let before = ws.cx.doc.undo_depth();
    assert!(!ws.run(MACRO));
    let (message, ok) = ws.macro_message().expect("it says so");
    assert!(!ok);
    assert!(message.contains(&format!("line {line}")), "{message}");
    assert!(message.contains("no row f_lenght"), "{message}");
    // The sketch stays, no dialog is left open, one undo takes it back.
    assert_eq!(ws.active_id(), None);
    assert_eq!(ws.cx.doc.undo_depth(), before + 1);
    assert!(!ws.in_group());
}

#[test]
fn a_number_becomes_a_question() {
    let ask = kangal_macro::ask_instead;
    let text = "// openkangal macro 1\nset(\"no_text_for_this\", 10.5);\nok();\n";
    let asked =
        "// openkangal macro 1\nset(\"no_text_for_this\", ask(\"no_text_for_this\", 10.5));\nok();\n";
    assert_eq!(ask(text, 2).as_deref(), Some(asked));
    assert_eq!(ask(text, 3), None);
    assert_eq!(ask(text, 9), None);
    assert_eq!(ask(asked, 2), None, "asked for already");
}

#[test]
fn a_question_is_asked_before_the_run_and_its_answer_used() {
    let mut ws = recorded();
    let line = text(&ws).lines().position(|l| l.contains("f_length"));
    let line = line.expect("the length") as u32 + 1;
    let asking = kangal_macro::ask_instead(&text(&ws), line).expect("a number");
    ws.interface_mut().set_macro_text(MACRO, &asking);
    let first = volume(&ws);
    ws.new_document();
    // The command leaves it to the front end.
    assert!(ws.run(MACRO));
    assert_eq!(ws.interface_mut().take_macro_call(), Some(MACRO));
    let mut run = Run::new(&ws, "Plate", &asking).expect("compiles");
    let questions = run.open_questions();
    assert_eq!(questions.len(), 1);
    assert_eq!(questions[0].value, Value::Number(10.0));
    run.answer(&questions[0].text, Value::Number(20.0));
    assert_eq!(run.advance(&mut ws, u64::MAX), Progress::Done);
    // Twice as high; the broken edge at the top is the same.
    let slice = 40.0 * 20.0 * 10.0 - std::f64::consts::PI * 9.0 * 10.0;
    assert!((volume(&ws) - first - slice).abs() < 1e-6);
}

#[test]
fn a_run_goes_line_by_line_and_can_be_stopped() {
    let mut ws = recorded();
    let text = text(&ws);
    ws.new_document();
    let mut run = Run::new(&ws, "Plate", &text).expect("compiles");
    run.set_by_line(true);
    assert_eq!(run.advance(&mut ws, 1000), Progress::Paused(3));
    assert_eq!(run.advance(&mut ws, 1000), Progress::Paused(4));
    assert_eq!(ws.active_id(), None);
    assert_eq!(run.advance(&mut ws, 1000), Progress::Paused(5));
    assert_eq!(ws.active_id(), Some("sketch"));
    run.stop(&mut ws);
    assert!(run.ended());
    assert_eq!(ws.active_id(), None);
    assert!(!ws.in_group());
}

#[test]
fn a_script_makes_a_row_of_pads_and_names_them() {
    let mut ws = Workspace::new();
    let text = r#"
        for i in 0..3 {
            run("sketch");
            click(feature("xy plane"));
            run("circle");
            point(i * 20, 0);
            point(i * 20 + 5, 0);
            run("exit_sketch");
            run("pad");
            set("f_length", 10 + i);
            ok();
            rename(made("Pad", i + 1), `Peg ${i + 1}`);
        }
        for f in features("Pad") { if f.failed { fail(f.message); } print(f); }
        if len(features("Pad")) != 3 { fail("not three"); }
    "#;
    let mut run = Run::new(&ws, "Pegs", text).expect("compiles");
    assert_eq!(run.advance(&mut ws, u64::MAX), Progress::Done);
    let printed: Vec<&str> = run.printed().iter().map(|p| p.1.as_str()).collect();
    assert_eq!(printed, ["Peg 1", "Peg 2", "Peg 3"]);
}

#[test]
fn files_and_windows_are_not_reached() {
    let mut ws = Workspace::new();
    for id in ["save", "open", "options", MACRO] {
        let mut run = Run::new(&ws, "Out", &format!("run(\"{id}\");")).expect("compiles");
        let end = run.advance(&mut ws, u64::MAX);
        assert!(matches!(end, Progress::Failed(_)), "{id}: {end:?}");
    }
    assert!(ws.take_file_request().is_none());
}

#[test]
fn a_macro_runs_with_its_own_settings_and_gives_the_users_back() {
    let mut ws = Workspace::new();
    ws.cx.grid.snap = true;
    let text = "settings(#{snap: false});\nif true { fail(\"seen\"); }";
    let mut run = Run::new(&ws, "Settings", text).expect("compiles");
    run.set_by_line(true);
    assert_eq!(run.advance(&mut ws, 1000), Progress::Paused(1));
    assert_eq!(run.advance(&mut ws, 1000), Progress::Paused(2));
    assert!(!ws.cx.grid.snap);
    run.set_by_line(false);
    assert!(matches!(run.advance(&mut ws, u64::MAX), Progress::Failed(e) if e.line == 2));
    assert!(ws.cx.grid.snap);
}

#[test]
fn an_undo_in_a_run_does_not_join_older_work_to_it() {
    let mut ws = Workspace::new();
    plate(&mut ws);
    let before = ws.cx.doc.undo_depth();
    let mut run = Run::new(&ws, "Back", "run(\"undo\");").expect("compiles");
    assert_eq!(run.advance(&mut ws, u64::MAX), Progress::Done);
    assert_eq!(ws.cx.doc.undo_depth(), before - 1);
}

#[test]
fn an_endless_macro_is_stopped_and_a_newer_one_refused() {
    let mut ws = Workspace::new();
    let mut run = Run::new(&ws, "Loop", "loop { }").expect("compiles");
    assert!(matches!(run.advance(&mut ws, u64::MAX), Progress::Failed(e) if e.line == 1));
    let newer = Run::new(&ws, "Newer", "// openkangal macro 99\nok();");
    assert!(newer.is_err_and(|e| e.message.contains("99")));
}

/// A recovery replays the journal: the group must be in it.
#[test]
fn the_undo_step_of_a_run_is_in_the_journal() {
    let mut ws = recorded();
    ws.new_document();
    assert!(ws.run(MACRO));
    let journal = ws.journal();
    let mut other = crate::session::Session::new();
    let done = other.replay(&journal);
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(other.cx.doc.undo_depth(), ws.cx.doc.undo_depth());
}

#[test]
fn a_part_keeps_macros_and_does_not_run_them_when_it_is_opened() {
    let mut ws = Workspace::new();
    let text = "// openkangal macro 1\nrun(\"sketch\");\nclick(feature(\"xy plane\"));\n";
    assert!(ws.keep_macro(" ", Some(text)).is_err());
    ws.keep_macro("Start", Some(text)).expect("kept");
    let features = ws.cx.doc.state.features.len();
    let file = ws.document_text();
    ws.open_document(&file, None).expect("opens");
    let kept = &ws.cx.doc.state.macros;
    assert_eq!((kept.len(), kept[0].text.as_str()), (1, text));
    assert_eq!(ws.cx.doc.state.features.len(), features);
    assert_eq!(ws.active_id(), None);
    assert!(ws.interface_mut().take_macro_call().is_none());
    ws.keep_macro("Start", None).expect("taken out");
    assert!(ws.cx.doc.state.macros.is_empty());
    ws.run("undo");
    assert_eq!(ws.cx.doc.state.macros.len(), 1);
}

/// Runs `script` and gives what it printed.
fn printed(ws: &mut Workspace, script: &str) -> Vec<String> {
    let mut run = Run::new(ws, "Test", script).expect("a macro");
    loop {
        match run.advance(ws, u64::MAX) {
            Progress::Running | Progress::Paused(_) => {}
            Progress::Done => break,
            Progress::Asking => panic!("nothing is asked"),
            Progress::Failed(e) => panic!("{}", e.message),
        }
    }
    run.printed().iter().map(|(_, text)| text.clone()).collect()
}

#[test]
fn a_macro_reads_the_box_and_the_mass_of_a_body() {
    let mut ws = Workspace::new();
    plate(&mut ws);
    let read = "let m = measure(features(\"Pad\")[0]); print(m.low); print(m.high); print(m.mass);";
    assert_eq!(printed(&mut ws, read), ["[0, 0, 0]", "[40, 20, 10]", "()"]);
    let read = "print(features(\"Pad\")[0].solid.name); print(features(\"Plane\")[0].solid);";
    assert_eq!(printed(&mut ws, read), ["PartBody", "()"]);
    let steel = crate::material::Material {
        name: "Steel".into(),
        density: 8000.0,
        ..crate::material::Material::BLANK
    };
    crate::material::apply(
        &mut ws.cx.doc,
        &[crate::material::Target::Part],
        Some(&steel),
    );
    let mass = printed(&mut ws, "print(measure(features(\"Pad\")[0]).mass);");
    let mass: f64 = mass[0].parse().expect("a number");
    assert!((mass - volume(&ws) * 8e-6).abs() < 1e-12, "{mass}");
}

#[test]
fn a_macro_reads_a_row_in_full_and_sets_a_choice_as_it_is_shown() {
    let mut ws = Workspace::new();
    plate(&mut ws);
    let text = "activate(features(\"Pad\")[0]); set(\"f_length\", 1 / 3); print(row(\"f_length\"));
        set(\"f_type2\", \"Up to last\"); print(row(\"f_type2\")); print(row(\"f_mirrored\"));
        cancel();";
    let read = printed(&mut ws, text);
    assert_eq!(read[0].parse::<f64>(), Ok(1.0 / 3.0));
    assert_eq!(read[1..], ["Up to last", "false"]);
}

#[test]
fn a_macro_finds_a_free_name_and_is_told_what_it_made() {
    let mut ws = Workspace::new();
    plate(&mut ws);
    let text = "let p = features(\"Pad\")[0]; rename(p, free_name(\"Plate\"));
        print(free_name(\"Plate\")); print(free_name(\"Rib\"));";
    assert_eq!(printed(&mut ws, text), ["Plate (2)", "Rib"]);
    let text = "run(\"insert_body\"); made(\"Plane\", 1);";
    let mut run = Run::new(&ws, "Test", text).expect("a macro");
    let Progress::Failed(e) = run.advance(&mut ws, u64::MAX) else {
        panic!("it is no plane");
    };
    assert!(e.message.ends_with("it has made Body"), "{}", e.message);
}
