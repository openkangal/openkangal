// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a plugin made is changed with its own dialog, in place
//! (docs/design/plugin-results.md).

use kangal_core::command::FieldValue;
use kangal_core::doc::{FeatureId, FeatureKind};
use kangal_core::naming::SubRef;
use kangal_core::plugin_script::{ERR_BY_HAND, REPLACE_ROW};
use kangal_core::session::Session;
use kangal_core::workspace::Workspace;
use kangal_plugin::{Files, Found};

kangal_commands::install_for_tests!();

const FLANGE: &str = "plugin_flange__flange";
const PEG: &str = "plugin_pegs__peg";

macro_rules! example {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../../docs/examples/plugins/flange/", $name)),
        )
    };
}

/// A round peg on a face the user picks.
const PEGS: &str = r#"{
  "openkangal_plugin": 1, "id": "pegs", "name": "Pegs", "version": "2.0",
  "may": ["change_document"],
  "commands": [{"id": "peg", "name": "Peg", "help": "A peg.", "script": "s.txt",
    "rows": [{"key": "on", "label": "Face", "kind": "pick", "takes": "face"},
             {"key": "high", "label": "Height", "kind": "length", "value": 5},
             {"key": "aside", "label": "Beside the middle", "kind": "check"},
             {"key": "by", "label": "By", "kind": "length", "value": 3, "least": 1,
              "when": {"aside": true}}]}]
}"#;
const PEGS_SCRIPT: &str = r#"
let on = value("on");
let by = value("by");
if by == nil { by = 0; }
run("sketch");
click_sub(on.feature, on.name);
run("circle");
point(by, 0);
point(by + 2, 0);
run("exit_sketch");
run("pad");
set("f_length", value("high"));
ok();
"#;

fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let found = |folder: &str, files: &[(&str, &str)]| Found {
            folder: folder.into(),
            files: (files.iter())
                .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
                .collect::<Files>(),
            ..Found::default()
        };
        let flange = [
            example!("plugin.json"),
            example!("screws.csv"),
            example!("circle.txt"),
            example!("flange.txt"),
            example!("on_circle.txt"),
        ];
        let pegs = [("plugin.json", PEGS), ("s.txt", PEGS_SCRIPT)];
        let idle = PEGS.replace("\"pegs\"", "\"idle\"");
        let idle = [("plugin.json", idle.as_str()), ("s.txt", PEGS_SCRIPT)];
        let list = vec![
            found("flange", &flange),
            found("pegs", &pegs),
            found("idle", &idle),
        ];
        let on = r#"{"flange": ["change_document"], "pegs": ["change_document"]}"#;
        assert!(kangal_plugin::start(list, Some(on)));
    });
}

fn run(ws: &mut Workspace) -> String {
    ws.ok();
    assert_eq!(ws.error, None);
    let call = ws.cx.script.take().expect("a script to run");
    kangal_macro::run_plugin(ws, &call)
}

fn row(key: &str) -> String {
    format!("{FLANGE}__{key}")
}

fn volume(s: &Session, id: FeatureId) -> f64 {
    let shape = s.cx.build.shape(id).expect("a solid");
    let p = kangal_core::measure::solid_properties(&shape.solid);
    p.expect("a volume").volume
}

fn ids(s: &Session) -> Vec<FeatureId> {
    s.cx.doc.state.features.iter().map(|f| f.id).collect()
}

/// The highest face looking up of the solid `id` is in.
fn top(s: &Session, id: FeatureId) -> (FeatureId, SubRef) {
    let shape = s.cx.build.shape(id).expect("a solid");
    let up = shape.solid.faces.iter().enumerate().filter_map(|(i, f)| {
        let p = f.plane()?;
        (p.x.cross(p.y).z > 0.99).then_some((i, p.origin.z))
    });
    let best = up.max_by(|a, b| a.1.total_cmp(&b.1)).expect("a face up");
    (shape.feature, SubRef::Face(best.0))
}

/// A flange 4 mm thick and the pad of it.
fn flange() -> (Workspace, FeatureId) {
    start();
    let mut ws = Workspace::new();
    assert!(ws.run(FLANGE));
    ws.set_field(&row("thickness"), FieldValue::Length(4.0));
    assert_eq!(run(&mut ws), "Flange...: done");
    let pad = ws.cx.doc.state.features.last().expect("the pad").id;
    (ws, pad)
}

/// A pad of the user's own on the top face of what `on` is of.
fn own_pad(ws: &mut Workspace, on: FeatureId) -> FeatureId {
    let (feature, face) = top(ws, on);
    assert!(ws.run("sketch"));
    ws.click_sub(feature, face, false);
    assert!(ws.run("circle"));
    ws.point(glam::DVec2::ZERO, 0.0);
    ws.point(glam::DVec2::new(5.0, 0.0), 0.0);
    assert!(ws.run("exit_sketch"));
    assert!(ws.run("pad"));
    ws.set_field("f_length", FieldValue::Length(10.0));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.cx.doc.state.features.last().expect("a pad").id
}

#[test]
fn other_values_change_the_result_in_place() {
    let (mut ws, pad) = flange();
    let own = own_pad(&mut ws, pad);
    let (before, thin) = (ids(&ws), volume(&ws, pad));
    let depth = ws.cx.doc.undo_depth();
    // Any feature of it opens the dialog, on the values it was given.
    let sketch = ws.cx.doc.state.plugin_results[0].made[0].feature;
    ws.activate(sketch);
    assert_eq!(ws.active_id(), Some(FLANGE));
    let shown = ws.field_now(&row("thickness"));
    assert_eq!(shown, Some(FieldValue::Length(4.0)));
    ws.set_field(&row("thickness"), FieldValue::Length(8.0));
    assert_eq!(run(&mut ws), "Flange...: done");
    assert_eq!(ids(&ws), before);
    assert!(volume(&ws, pad) > thin * 1.5);
    // The user's pad stands on the face, which is higher now.
    assert_eq!(ws.cx.build.errors, vec![]);
    let (_, face) = top(&ws, own);
    let SubRef::Face(i) = face else {
        unreachable!()
    };
    let shape = ws.cx.build.shape(own).unwrap();
    let height = shape.solid.faces[i].plane().unwrap().origin.z;
    assert!((height - 18.0).abs() < 1e-6, "{height}");
    // One undo step; and again from what is remembered now.
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    ws.activate(pad);
    let shown = ws.field_now(&row("thickness"));
    assert_eq!(shown, Some(FieldValue::Length(8.0)));
    ws.cancel();
    // The journal needs no plugin.
    let journal = ws.journal();
    let mut other = Session::new();
    let done = other.replay(&journal);
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(other.cx.doc.state.features, ws.cx.doc.state.features);
    assert_eq!(
        other.cx.doc.state.plugin_results,
        ws.cx.doc.state.plugin_results
    );
    assert!(ws.run("undo"));
    assert!((volume(&ws, pad) - thin).abs() < 1e-6);
}

#[test]
fn values_that_do_not_work_leave_the_part_as_it_was() {
    let (mut ws, pad) = flange();
    let state = ws.cx.doc.state.clone();
    ws.activate(pad);
    ws.set_field(&row("outside"), FieldValue::Length(20.0));
    // The preview knows, and the dialog stays with its values.
    let why = ws.field_text("f_plugin_problem");
    assert!(why.contains("do not fit"), "{why}");
    ws.ok();
    assert_eq!(ws.error, Some("err_plugin_values"));
    assert_eq!(ws.active_id(), Some(FLANGE));
    ws.set_field(&row("outside"), FieldValue::Length(80.0));
    assert_eq!(ws.field_text("f_plugin_problem"), "");
    ws.ok();
    // The run itself finds it too, and touches nothing.
    let mut wrong = ws.cx.script.take().expect("a script to run");
    wrong.values.insert("outside".into(), 20.0.into());
    let said = kangal_macro::run_plugin(&mut ws, &wrong);
    assert!(said.contains("do not fit"), "{said}");
    assert_eq!(ws.cx.doc.state, state);
}

#[test]
fn the_dialog_shows_what_will_be_made() {
    let (mut ws, pad) = flange();
    let state = ws.cx.doc.state.clone();
    let depth = ws.cx.doc.undo_depth();
    let height = |ws: &Workspace| {
        let mesh = ws.preview.as_ref().expect("a preview");
        let (low, high) = mesh.bounds().expect("something to see");
        high.z - low.z
    };
    // Made again: drawn instead of the one there is.
    ws.activate(pad);
    ws.set_field(&row("thickness"), FieldValue::Length(8.0));
    assert!((height(&ws) - 8.0).abs() < 1e-6);
    assert!(ws.preview_replaces().is_some());
    ws.set_field(&row("thickness"), FieldValue::Length(9.0));
    assert!((height(&ws) - 9.0).abs() < 1e-6);
    ws.cancel();
    assert!(ws.preview.is_none());
    // Nothing of it was done to the part.
    assert_eq!(ws.cx.doc.state, state);
    assert_eq!(ws.cx.doc.undo_depth(), depth);
    // Without live preview it waits for the button.
    let mut options = ws.cx.options.clone();
    options.live_preview = false;
    ws.set_options(options);
    ws.activate(pad);
    ws.set_field(&row("thickness"), FieldValue::Length(8.0));
    assert!(ws.preview.is_none());
    assert!(ws.preview_waiting());
    ws.preview_now();
    assert!((height(&ws) - 8.0).abs() < 1e-6);
}

#[test]
fn a_part_opens_without_the_plugin_and_says_so() {
    let (ws, pad) = flange();
    let text = ws.document_text();
    let mut same = Workspace::empty();
    assert!(same.opened(&text, None));
    assert_eq!(same.notice, None);
    // Another version: said, and its dialog still opens and says so too.
    let own = serde_json::json!(ws.cx.doc.state.plugin_results[0].version).to_string();
    let result = text.find("\"plugin_results\"").expect("remembered");
    let (head, tail) = text.split_at(result);
    let older = format!("{head}{}", tail.replacen(&own, "\"0.9\"", 1));
    let mut other = Workspace::empty();
    assert!(other.opened(&older, None));
    assert_eq!(other.notice, Some("note_plugin_other"));
    other.activate(pad);
    assert_eq!(other.active_id(), Some(FLANGE));
    let version = other.field_text("f_plugin_other_version");
    assert!(version.contains("0.9"), "{version}");
    other.cancel();
    // Not here: the shape is there, and the pad opens as a pad.
    let gone = format!("{head}{}", tail.replacen("\"flange\"", "\"gone\"", 1));
    let mut without = Workspace::empty();
    assert!(without.opened(&gone, None));
    assert_eq!(without.notice, Some("note_plugin_missing"));
    assert!((volume(&without, pad) - volume(&ws, pad)).abs() < 1e-6);
    without.activate(pad);
    assert_eq!(without.active_id(), Some("pad"));
    without.set_field("f_length", FieldValue::Length(6.0));
    without.ok();
    assert_eq!(without.error, None);
}

#[test]
fn a_feature_can_be_edited_alone_and_released() {
    let (mut ws, pad) = flange();
    ws.click(pad, false);
    assert!(ws.run("result_alone"));
    assert_eq!(ws.active_id(), Some("pad"));
    ws.cancel();
    ws.click(pad, false);
    assert!(ws.run("result_release"));
    assert!(ws.cx.doc.state.plugin_results.is_empty());
    ws.click(pad, false);
    assert!(!ws.enabled("result_alone"));
    ws.activate(pad);
    assert_eq!(ws.active_id(), Some("pad"));
    ws.cancel();
    assert!(ws.run("undo"));
    assert_eq!(ws.cx.doc.state.plugin_results.len(), 1);
}

#[test]
fn a_result_is_not_made_from_itself() {
    let (mut ws, flange) = flange();
    let (feature, face) = top(&ws, flange);
    assert!(ws.run(PEG));
    ws.click_sub(feature, face, false);
    assert_eq!(run(&mut ws), "Peg: done");
    let peg = ws.cx.doc.state.features.last().expect("the peg").id;
    let high = volume(&ws, peg);
    ws.activate(peg);
    assert_eq!(ws.active_id(), Some(PEG));
    let on = format!("{PEG}__on");
    let filled = |ws: &Workspace| match ws.field_now(&on) {
        Some(FieldValue::Slot { filled, .. }) => filled,
        other => panic!("{other:?}"),
    };
    let was = filled(&ws);
    assert!(was.is_some(), "the face it stands on");
    // Its own top face is refused, the box keeps what it has.
    ws.set_field(
        &on,
        FieldValue::Slot {
            filled: was,
            active: true,
        },
    );
    let (feature, face) = top(&ws, peg);
    ws.click_sub(feature, face, false);
    assert_eq!(filled(&ws), was);
    ws.set_field(&format!("{PEG}__high"), FieldValue::Length(9.0));
    assert_eq!(run(&mut ws), "Peg: done");
    assert!(volume(&ws, peg) > high);
    assert!(matches!(
        ws.cx.doc.feature(peg).unwrap().kind,
        FeatureKind::Pad(_)
    ));
}

#[test]
fn off_is_said_and_the_feature_opens_by_itself() {
    let (mut ws, flange) = flange();
    let (feature, face) = top(&ws, flange);
    assert!(ws.run(PEG));
    ws.click_sub(feature, face, false);
    assert_eq!(run(&mut ws), "Peg: done");
    let peg = ws.cx.doc.state.features.last().expect("the peg").id;
    // The same command of a plugin that is here and off.
    let text = ws.document_text().replace("\"pegs\"", "\"idle\"");
    let mut other = Workspace::empty();
    assert!(other.opened(&text, None));
    assert_eq!(other.notice, Some("note_plugin_off"));
    other.activate(peg);
    assert_eq!(other.active_id(), Some("pad"));
}

#[test]
fn a_row_waits_for_the_one_it_belongs_to() {
    let (mut ws, flange) = flange();
    let (feature, face) = top(&ws, flange);
    assert!(ws.run(PEG));
    ws.click_sub(feature, face, false);
    let by = format!("{PEG}__by");
    assert_eq!(ws.field_now(&by), None);
    // The script gets nil for a row that is not there.
    let middle = {
        ws.ok();
        let call = ws.cx.script.take().expect("a script to run");
        assert!(call.values["by"].is_null());
        call
    };
    assert_eq!(kangal_macro::run_plugin(&mut ws, &middle), "Peg: done");
    let peg = ws.cx.doc.state.features.last().expect("the peg").id;
    ws.activate(peg);
    ws.set_field(&format!("{PEG}__aside"), FieldValue::Bool(true));
    assert_eq!(ws.field_now(&by), Some(FieldValue::Length(3.0)));
    ws.set_field(&by, FieldValue::Length(4.0));
    assert_eq!(run(&mut ws), "Peg: done");
    ws.activate(peg);
    assert_eq!(ws.field_now(&by), Some(FieldValue::Length(4.0)));
    ws.cancel();
}

#[test]
fn changes_made_by_hand_are_replaced_only_when_the_user_says_so() {
    let (mut ws, pad) = flange();
    ws.activate(pad);
    assert_eq!(ws.field_now(REPLACE_ROW), None, "nothing was changed");
    ws.cancel();
    // By hand: another length, and a name, which is kept.
    ws.click(pad, false);
    assert!(ws.run("result_alone"));
    ws.set_field("f_length", FieldValue::Length(12.0));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.cx.doc.feature_mut(pad).unwrap().name = "Mine".into();
    let by_hand = volume(&ws, pad);
    ws.activate(pad);
    let named = ws.field_text("f_plugin_by_hand");
    assert!(named.starts_with("Mine:"), "{named}");
    assert_eq!(ws.field_now(REPLACE_ROW), Some(FieldValue::Bool(false)));
    ws.ok();
    assert_eq!(ws.error, Some(ERR_BY_HAND));
    assert_eq!(ws.active_id(), Some(FLANGE));
    assert!(ws.cx.script.is_none());
    ws.set_field(REPLACE_ROW, FieldValue::Bool(true));
    ws.ok();
    let call = ws.cx.script.take().expect("a script to run");
    // A run without that word does nothing, whoever starts it.
    let mut silent = call.clone();
    silent.replace = false;
    let state = ws.cx.doc.state.clone();
    let said = kangal_macro::run_plugin(&mut ws, &silent);
    assert!(said.contains("Mine changed by hand"), "{said}");
    assert_eq!(ws.cx.doc.state, state);
    assert_eq!(kangal_macro::run_plugin(&mut ws, &call), "Flange...: done");
    assert!(volume(&ws, pad) < by_hand / 2.0);
    assert_eq!(ws.cx.doc.feature(pad).unwrap().name, "Mine");
    ws.activate(pad);
    assert_eq!(ws.field_now(REPLACE_ROW), None);
    ws.cancel();
    assert!(ws.run("undo"));
    assert!((volume(&ws, pad) - by_hand).abs() < 1e-6);
}
