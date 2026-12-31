// SPDX-License-Identifier: AGPL-3.0-or-later
//! `openkangal-run` as a script starts it. The analysis is made by the agent
//! interface: a bar of steel, 60 by `Width` by 10, held at one end and pulled
//! by 1000 N at the other.

use kangal_core::analysis::Values;
use kangal_mcp::storage::FileSystem;
use kangal_mcp::Server;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

kangal_commands::install_for_tests!();

struct Agent(Server);

impl Agent {
    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        let params = json!({"name": tool, "arguments": arguments});
        let message = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params});
        let reply = self.0.handle(&message.to_string()).unwrap();
        let reply: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(reply["result"]["isError"], false, "{tool}: {reply}");
        let text = reply["result"]["content"][0]["text"].as_str().unwrap();
        serde_json::from_str(text).unwrap_or_default()
    }

    fn run(&mut self, command: &str) {
        self.call("run_command", json!({"command": command}));
    }

    fn set(&mut self, key: &str, value: Value) {
        self.call("set_field", json!({"key": key, "value": value}));
    }

    fn ok(&mut self) {
        self.call("ok", json!({}));
    }

    fn face(&mut self, solid: &str, normal: [f64; 3]) {
        let subs = self.call("list_subs", json!({"feature": solid}));
        let along = |f: &&Value| {
            let n = &f["surface"]["normal"];
            (0..3).all(|i| (n[i].as_f64().unwrap_or(9.0) - normal[i]).abs() < 1e-9)
        };
        let face = subs["faces"].as_array().unwrap().iter().find(along);
        let index = &face.expect("a flat face")["index"];
        let face = json!({"feature": solid, "kind": "face", "index": index});
        self.call("click_sub", face);
    }
}

/// The folder of a test, with `bar.kanalysis` in it.
fn folder(test: &str) -> (PathBuf, Agent) {
    let name = format!("openkangal-run-test-{}-{test}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let path = |file: &str| json!({"path": dir.join(file).to_str().unwrap()});
    let mut a = Agent(Server::with_storage(Box::new(FileSystem::default())));
    // Whole answers: the list of materials would be cut.
    a.0.handler.answers.limit_to(0);
    a.run("sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.run("rectangle");
    a.call("sketch_point", json!({"x": 0, "y": 0}));
    a.call("sketch_point", json!({"x": 60, "y": 20}));
    a.run("exit_sketch");
    a.run("pad");
    a.set("f_length", json!(10));
    a.ok();
    a.call("click_empty", json!({}));
    let made = json!({"name": "Height", "kind": "Length", "value": 10});
    a.call("add_parameter", made);
    let height = json!({"parameter": "Pad.1\\FirstLimit\\Length", "value": "Height"});
    a.call("set_parameter", height);
    a.run("apply_material");
    let state = a.call("get_state", json!({}));
    let fields = state["dialog"]["fields"].as_array().unwrap();
    let list = fields.iter().find(|f| f["key"] == "f_mat_list").unwrap();
    let rows = list["rows"].as_array().unwrap();
    let steel = rows.iter().position(|r| r == "Steel").unwrap();
    a.set("f_mat_list", json!(steel));
    a.ok();
    a.call("save_file", path("bar.kpart"));

    a.call("new_document", json!({"kind": "analysis"}));
    a.ok();
    let solid = a.call("get_state", json!({}))["solids"][0]["feature"].clone();
    let solid = solid.as_str().unwrap().to_owned();
    let study = |a: &mut Agent, name: &str| {
        let add = json!({"edit": "add", "kind": "ana_case_static"});
        a.call("study_map_edit", add);
        let all = json!({"edit": "connect", "source": "all", "to": name});
        a.call("study_map_edit", all);
    };
    study(&mut a, "Static.1");
    a.run("ana_mesh");
    a.set("f_ana_size", json!(8));
    a.ok();
    a.run("ana_clamp");
    a.face(&solid, [-1.0, 0.0, 0.0]);
    a.ok();
    a.run("ana_force");
    a.face(&solid, [1.0, 0.0, 0.0]);
    a.set("f_ana_force_x", json!(1000));
    a.set("f_ana_force_z", json!(0));
    a.ok();
    // This one has nothing that holds it.
    study(&mut a, "Static.2");
    a.call("save_file", path("bar.kanalysis"));
    (dir, a)
}

fn start(dir: &Path, arguments: &[&str]) -> Output {
    let mut program = Command::new(env!("CARGO_BIN_EXE_openkangal-run"));
    program
        .current_dir(dir)
        .env("OPENKANGAL_GEOMETRY_DIR", dir.join("geometry"))
        .env("OPENKANGAL_RECOVERY_DIR", dir.join("recovery"))
        .args(arguments);
    program.output().expect("the program starts")
}

fn answer(out: &Output) -> Value {
    let text = String::from_utf8_lossy(&out.stdout);
    let said = String::from_utf8_lossy(&out.stderr);
    serde_json::from_str(&text).unwrap_or_else(|_| panic!("{text}\n{said}"))
}

/// The value `id` of the only study told.
fn value(answer: &Value, id: &str) -> f64 {
    let values = answer["studies"][0]["values"].as_array().unwrap();
    let found = values.iter().find(|v| v["id"] == id);
    found.unwrap_or_else(|| panic!("no {id}: {answer}"))["value"]
        .as_f64()
        .unwrap()
}

/// What the program tells is what Compute gives in the window, to the last
/// digit, also for a changed input; the files stay as they were.
#[test]
fn a_file_is_computed_with_an_input_changed() {
    let (dir, mut a) = folder("changed");
    let before = std::fs::read(dir.join("bar.kanalysis")).unwrap();
    let one = ["bar.kanalysis", "--study", "Static.1", "--json", "--quiet"];
    let out = start(&dir, &one);
    assert_eq!(out.status.code(), Some(0), "{}", answer(&out));
    assert!(out.stderr.is_empty());
    let largest = |a: &mut Agent| {
        a.run("ana_compute");
        a.ok();
        a.call("cancel", json!({}));
        let analysis = a.0.workspace.cx.doc.analysis().unwrap();
        match &analysis.studies[0].solution.as_ref().unwrap().values {
            Values::Static(v) => v.max_displacement,
            other => panic!("{other:?}"),
        }
    };
    let told = value(&answer(&out), "max_displacement");
    assert_eq!(told, largest(&mut a));
    // N l / E A, but for the clamped end, which cannot grow thinner.
    let want = 1000.0 * 60.0 / (210_000.0 * 20.0 * 10.0);
    assert!((told / want - 1.0).abs() < 0.03, "{told} for {want}");

    let mut changed = one.to_vec();
    changed.extend(["--set", "Height=20 mm", "--table", "out.csv"]);
    changed.extend(["--report", "out.html"]);
    let out = start(&dir, &changed);
    let said = answer(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert_eq!(said["inputs"][0]["name"], "Height");
    let analysis = a.0.workspace.active_document().unwrap();
    // Both files are called bar: the part is found by its kind.
    let listed = a.call("list_documents", json!({}));
    let mut documents = listed["documents"].as_array().unwrap().iter();
    let part = documents.find(|d| d["kind"] == "part").expect("the part");
    a.call("activate_document", json!({"document": part["id"]}));
    a.call("set_parameter", json!({"parameter": "Height", "value": 20}));
    a.0.workspace.activate_document(analysis);
    let told = value(&said, "max_displacement");
    assert_eq!(told, largest(&mut a));
    let table = std::fs::read_to_string(dir.join("out.csv")).unwrap();
    assert!(table.starts_with("Study,Value,Number,Unit\nStatic.1,"));
    assert!(table.contains(&told.to_string()), "{table}");
    let page = std::fs::read_to_string(dir.join("out.html")).unwrap();
    assert!(page.contains("Static.1"));
    assert_eq!(std::fs::read(dir.join("bar.kanalysis")).unwrap(), before);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Saved, it is up to date the next time and nothing is computed.
#[test]
fn what_was_saved_is_not_computed_again() {
    let (dir, _) = folder("saved");
    let one = ["bar.kanalysis", "--study=Static.1", "--json"];
    let mut save = one.to_vec();
    save.extend(["--set", "Height=12", "--save"]);
    let out = start(&dir, &save);
    assert_eq!(out.status.code(), Some(0), "{}", answer(&out));
    assert!(dir.join("bar.kresults").exists());
    let first = value(&answer(&out), "max_displacement");
    let again = answer(&start(&dir, &one));
    assert_eq!(again["studies"][0]["state"], "up_to_date", "{again}");
    assert_eq!(value(&again, "max_displacement"), first);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each kind of refusal has its code and its reason.
#[test]
fn a_refusal_says_why() {
    let (dir, _) = folder("refused");
    let ends = |arguments: &[&str], code: i32, why: &str| {
        let out = start(&dir, arguments);
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(code), "{arguments:?}: {said}");
        assert!(said.contains(why), "{arguments:?}: {said}");
    };
    let file = "bar.kanalysis";
    ends(&[file], 1, "Static.2: not computed: ");
    ends(&[file, "--fast"], 2, "--fast is not known");
    ends(&[file, "--study", "Heat.7"], 2, "there are: Static.1");
    ends(&["none.kanalysis"], 3, "none.kanalysis");
    ends(&["bar.kpart"], 3, "is no analysis");
    ends(&[file, "--set", "Depth=3"], 3, "no input is called Depth");
    ends(&[file, "--set", "Height=-5"], 3, "Height");
    let lost = ["--study", "Static.1", "--table", "no/such/folder.csv"];
    ends(&[&[file][..], &lost].concat(), 4, "folder.csv");
    ends(&["--help"], 0, "--set NAME=VALUE");
    let _ = std::fs::remove_dir_all(&dir);
}
