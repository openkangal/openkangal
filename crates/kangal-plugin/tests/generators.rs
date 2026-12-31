// SPDX-License-Identifier: AGPL-3.0-or-later
//! Generators (docs/design/generators.md): the example, and one that does
//! what it is told, right and wrong. They need Python.

use kangal_core::command::{FieldValue, SelItem};
use kangal_core::doc::{FeatureId, FeatureKind};
use kangal_core::session::Session;
use kangal_core::workspace::Workspace;
use kangal_macro::{Progress, Run, Waits};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

kangal_commands::install_for_tests!();

const PLATE: &str = "plugin_ribbed_plate__plate";
const OBEYS: &str = "plugin_obeys__do";

const OBEYS_JSON: &str = r#"{
  "openkangal_plugin": 1, "id": "obeys", "name": "Obeys", "version": "2",
  "may": ["change_document", "run_program"],
  "commands": [{"id": "do", "name": "Do", "help": "Does.", "program": ["python", "obeys.py"],
    "rows": [{"key": "how", "label": "How", "kind": "text", "value": "solid"},
             {"key": "body", "label": "Body", "kind": "pick", "takes": "body", "optional": true},
             {"key": "face", "label": "Face", "kind": "pick", "takes": "face", "optional": true}]}]
}"#;

const OBEYS_PY: &str = r#"
import json, sys, time
m = json.loads(sys.stdin.readline())
v = m["values"]
def say(x): print(json.dumps(x), flush=True)
print("no message")
if v["how"] == "solid":
    say({"done": {"results": [{"kind": "solid", "name": "Copy", "file": v["body"]["step"]}]}})
elif v["how"] == "plane":
    say({"done": {"says": json.dumps(v["face"]["plane"]["normal"])}})
elif v["how"] == "failed":
    say({"failed": "on purpose"})
elif v["how"] == "breaks":
    raise ValueError("deep inside")
elif v["how"] == "outside":
    say({"done": {"results": [{"kind": "mesh", "file": "../x.stl"}]}})
elif v["how"] == "no solid":
    open(m["folder"] + "/a.step", "w").write("nothing")
    say({"done": {"results": [{"kind": "solid", "file": "a.step"}]}})
elif v["how"] == "waits":
    say({"progress": 0.5, "says": "half"})
    print(json.loads(sys.stdin.readline())["do"], file=open("told.txt", "w"), flush=True)
"#;

/// The folder of plugins of this run; one for all tests.
fn folder() -> PathBuf {
    let name = format!("openkangal-generators-{}", std::process::id());
    std::env::temp_dir().join(name)
}

fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let plate = folder().join("ribbed-plate");
        let obeys = folder().join("obeys");
        std::fs::create_dir_all(&plate).expect("a folder");
        std::fs::create_dir_all(&obeys).expect("a folder");
        let example =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/plugins/ribbed-plate");
        for file in ["plugin.json", "ribs.py"] {
            std::fs::copy(example.join(file), plate.join(file)).expect("copied");
        }
        std::fs::write(obeys.join("plugin.json"), OBEYS_JSON).expect("written");
        std::fs::write(obeys.join("obeys.py"), OBEYS_PY).expect("written");
        let found = kangal_plugin::folder::find(&folder());
        assert!(kangal_plugin::start(found, None));
        for p in kangal_plugin::all() {
            assert_eq!(p.problem, None);
        }
        // Off until a person agrees, and no tab before.
        let mut ws = Workspace::new();
        assert!(!ws.ribbon_tabs().contains(&"tab_generate"));
        ws.run(PLATE);
        assert_eq!(ws.active_id(), None);
        kangal_plugin::set_on("ribbed_plate", true);
        kangal_plugin::set_on("obeys", true);
        assert!(ws.ribbon_tabs().contains(&"tab_generate"));
    });
}

fn ok(ws: &mut Workspace) -> String {
    ws.ok();
    assert_eq!(ws.error, None);
    let call = ws.cx.script.take().expect("a program to run");
    kangal_macro::run_plugin(ws, &call)
}

fn row(command: &str, key: &str) -> String {
    format!("{command}__{key}")
}

fn choose(ws: &mut Workspace, form: &str) {
    let key = row(PLATE, "form");
    let options = ["steps", "mesh", "voxels", "expression"];
    let selected = options.iter().position(|o| *o == form).expect("a form");
    let Some(FieldValue::Choice { options, .. }) = ws.field_now(&key) else {
        panic!("no choice");
    };
    ws.set_field(&key, FieldValue::Choice { options, selected });
}

/// From where to where the shape of the last feature reaches.
fn reach(s: &Session) -> [f64; 3] {
    let last = s.cx.doc.state.features.last().expect("a feature").id;
    let shape = s.cx.build.shape(s.cx.build.home(last)).expect("a shape");
    let (lo, hi) = shape.extents().expect("a size");
    (hi - lo).to_array()
}

/// A block of 10 x 10 x 30 around the middle.
fn block(ws: &mut Workspace) -> FeatureId {
    let text = "run(\"sketch\"); click(feature(\"xy plane\")); run(\"rectangle\");
        point(-5, -5); point(5, 5); run(\"exit_sketch\");
        run(\"pad\"); set(\"f_length\", 30); ok();";
    assert_eq!(kangal_macro::run_to_end(ws, "Block", text), Some(true));
    ws.cx.doc.state.features.last().expect("the pad").id
}

#[test]
fn every_form_of_the_example_comes_into_the_part_as_one_step() {
    start();
    for form in ["steps", "mesh", "voxels", "expression"] {
        let mut ws = Workspace::new();
        let before = ws.cx.doc.undo_depth();
        assert!(ws.run(PLATE));
        choose(&mut ws, form);
        let said = ok(&mut ws);
        assert!(said.contains("3 ribs, 0 left out"), "{form}: {said}");
        assert_eq!(ws.cx.doc.undo_depth(), before + 1, "{form}");
        let size = reach(&ws);
        for (got, asked) in size.iter().zip([80.0, 60.0, 16.0]) {
            assert!((got - asked).abs() < 1.0, "{form}: {size:?}");
        }
        // The journal makes the same without the generator.
        let journal = ws.journal();
        let mut other = Session::new();
        let done = other.replay(&journal);
        assert!(done.is_ok(), "{form}: {done:?}");
        assert_eq!(reach(&other), size, "{form}");
        // And so does the file.
        let text = ws.document_text();
        assert!(text.contains("ribbed_plate"), "{form}");
        let mut opened = Session::new();
        assert!(opened.opened(&text, None), "{form}");
        assert_eq!(reach(&opened), size, "{form}");
    }
}

#[test]
fn a_result_is_generated_again_in_its_place() {
    start();
    let mut ws = Workspace::new();
    let keep = block(&mut ws);
    let body = ws.cx.doc.body_of(keep).expect("its body");
    assert!(ws.run(PLATE));
    choose(&mut ws, "mesh");
    ws.click(body, false);
    let said = ok(&mut ws);
    assert!(said.contains("2 ribs, 1 left out"), "{said}");
    let last = ws.cx.doc.state.features.last().expect("the mesh");
    let (id, name) = (last.id, last.name.clone());
    assert_eq!(name, "Ribbed Plate");
    ws.activate(id);
    assert_eq!(ws.active_id(), Some(PLATE));
    ws.set_field(&row(PLATE, "height"), FieldValue::Length(30.0));
    let said = ok(&mut ws);
    assert!(said.contains("2 ribs, 1 left out"), "{said}");
    let last = ws.cx.doc.state.features.last().expect("the mesh");
    assert_eq!((last.id, last.name.as_str()), (id, "Ribbed Plate"));
    assert!((reach(&ws)[2] - 34.0).abs() < 1e-3);
}

fn obey(ws: &mut Workspace, how: &str, pick: Option<&SelItem>) -> String {
    assert!(ws.run(OBEYS));
    ws.set_field_text(&row(OBEYS, "how"), how);
    match pick {
        Some(SelItem::Feature(f)) => ws.click(*f, false),
        Some(SelItem::Sub { feature, name }) => {
            let key = row(OBEYS, "face");
            ws.set_field(
                &key,
                FieldValue::Slot {
                    filled: None,
                    active: true,
                },
            );
            let shape = ws.cx.build.shape(*feature).expect("a shape");
            let sub = shape.resolve(name).expect("a face");
            ws.click_sub(*feature, sub, false);
        }
        _ => {}
    }
    ok(ws)
}

#[test]
fn it_gets_the_picked_geometry_and_gives_a_solid() {
    start();
    let mut ws = Workspace::new();
    let pad = block(&mut ws);
    let body = ws.cx.doc.body_of(pad).expect("its body");
    let said = obey(&mut ws, "solid", Some(&SelItem::Feature(body)));
    assert!(said.contains("done"), "{said}");
    let last = ws.cx.doc.state.features.last().expect("the copy");
    assert!(matches!(last.kind, FeatureKind::DatumSolid(_)));
    assert_eq!(last.name, "Copy");
    // A flat face is told with its way out.
    let shape = ws.cx.build.shape(ws.cx.build.home(pad)).expect("a shape");
    let feature = shape.feature;
    let faces = (0..shape.solid.faces.len()).map(kangal_core::naming::SubRef::Face);
    let names: Vec<_> = faces.map(|f| shape.name_of(f)).collect();
    for name in names {
        let said = obey(&mut ws, "plane", Some(&SelItem::Sub { feature, name }));
        let normal = said.lines().last().expect("a normal");
        let normal: [f64; 3] = serde_json::from_str(normal).expect(&said);
        assert!((normal.iter().map(|n| n.abs()).sum::<f64>() - 1.0).abs() < 1e-9);
    }
}

#[test]
fn what_goes_wrong_is_said_and_leaves_the_part_alone() {
    start();
    let mut ws = Workspace::new();
    let before = ws.cx.doc.state.features.len();
    for (how, why) in [
        ("failed", "on purpose"),
        ("breaks", "deep inside"),
        ("outside", "no name of a file"),
        ("no solid", "Do"),
        ("silent", "without a result"),
    ] {
        let said = obey(&mut ws, how, None);
        assert!(said.contains(why), "{how}: {said}");
        assert!(said.contains("as it was before"), "{how}: {said}");
        assert_eq!(ws.cx.doc.state.features.len(), before, "{how}");
    }
}

#[test]
fn it_is_told_to_stop_and_the_part_stays_usable_meanwhile() {
    start();
    let mut ws = Workspace::new();
    assert!(ws.run(OBEYS));
    ws.set_field_text(&row(OBEYS, "how"), "waits");
    ws.ok();
    let call = ws.cx.script.take().expect("a program to run");
    let mut run = Run::of_plugin(&ws, &call).expect("a run");
    run.be_polite();
    let end = Instant::now() + Duration::from_secs(60);
    while run.waits_for() != Some(Waits::Works("50 % half".into())) {
        assert_eq!(run.advance(&mut ws, 100), Progress::Running);
        assert!(Instant::now() < end, "{:?}", run.waits_for());
    }
    // The person goes on: these steps are their own.
    let depth = ws.cx.doc.undo_depth();
    block(&mut ws);
    assert!(ws.cx.doc.undo_depth() > depth);
    let features = ws.cx.doc.state.features.len();
    run.stop(&mut ws);
    assert!(run.ended());
    assert_eq!(ws.cx.doc.state.features.len(), features);
    let told = folder().join("obeys/told.txt");
    while !std::fs::read_to_string(&told).is_ok_and(|t| t.contains("stop")) {
        assert!(Instant::now() < end, "nobody told it");
        std::thread::sleep(Duration::from_millis(20));
    }
}
