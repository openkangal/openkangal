// SPDX-License-Identifier: AGPL-3.0-or-later
//! An agent builds a product (docs/design/assembly.md): parts saved to
//! storage, a new product, Existing Component of them (the pin twice), New
//! Part, the components listed with their documents and placements, the
//! product saved with its new part, closed, and opened again with the parts
//! found by id although one file was renamed and another deleted.

use kangal_mcp::storage::Storage;
use kangal_mcp::Server;
use serde_json::{json, Value};
use std::collections::BTreeMap;

kangal_commands::install_for_tests!();

/// Files in memory that the test can change behind the server's back.
#[derive(Clone, Default)]
struct Shared(kangal_core::held::Shared<BTreeMap<String, String>>);

impl Storage for Shared {
    fn read(&mut self, location: &str) -> Result<String, String> {
        self.0
            .borrow()
            .get(location)
            .cloned()
            .ok_or_else(|| format!("{location}: no such file"))
    }

    fn write(&mut self, location: &str, text: &str) -> Result<(), String> {
        self.0.borrow_mut().insert(location.into(), text.into());
        Ok(())
    }

    fn write_bytes(&mut self, _location: &str, _bytes: &[u8]) -> Result<(), String> {
        Ok(())
    }

    fn list(&mut self, folder: &str) -> Vec<String> {
        self.0
            .borrow()
            .keys()
            .filter(|k| kangal_core::product::folder_of(k) == Some(folder))
            .cloned()
            .collect()
    }
}

struct Agent {
    server: Server,
    next_id: i64,
}

impl Agent {
    fn new(files: &Shared) -> Agent {
        let mut a = Agent {
            server: Server::with_storage(Box::new(files.clone())),
            next_id: 0,
        };
        a.server.handler.answers.limit_to(0);
        a.rpc("initialize", json!({"protocolVersion": "2025-06-18"}));
        a
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let msg = json!({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params});
        serde_json::from_str(&self.server.handle(&msg.to_string()).unwrap()).unwrap()
    }

    fn try_call(&mut self, name: &str, args: Value) -> (Value, String, bool) {
        let r = self.rpc("tools/call", json!({"name": name, "arguments": args}));
        assert!(r["error"].is_null(), "{name}: protocol error {r}");
        let text = r["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned();
        let value = serde_json::from_str(&text).unwrap_or(Value::Null);
        (value, text, r["result"]["isError"].as_bool().unwrap())
    }

    fn call(&mut self, name: &str, args: Value) -> Value {
        let (value, text, error) = self.try_call(name, args.clone());
        assert!(!error, "{name} {args} failed: {text}");
        value
    }

    /// A sketch on the xy plane with a rectangle or a circle (`points`),
    /// padded `length`.
    fn pad(&mut self, tool: &str, points: &[(f64, f64)], length: f64) {
        self.call("run_command", json!({"command": "sketch"}));
        self.call("click_feature", json!({"feature": "xy plane"}));
        self.call("run_command", json!({"command": tool}));
        for (x, y) in points {
            self.call("sketch_point", json!({"x": x, "y": y}));
        }
        self.call("run_command", json!({"command": "exit_sketch"}));
        self.call("run_command", json!({"command": "pad"}));
        self.call("set_field", json!({"key": "f_length", "value": length}));
        self.call("ok", json!({}));
    }

    fn components(&mut self) -> Vec<Value> {
        self.call("list_components", json!({}))["components"]
            .as_array()
            .unwrap()
            .clone()
    }

    fn statuses(&mut self) -> Vec<String> {
        self.components()
            .iter()
            .map(|c| c["status"].as_str().unwrap().to_owned())
            .collect()
    }
}

#[test]
fn an_agent_builds_a_product_of_saved_parts_and_opens_it_again() {
    let files = Shared::default();
    let mut a = Agent::new(&files);
    // A plate next to the product, a pin in another folder.
    a.pad("rectangle", &[(0.0, 0.0), (60.0, 40.0)], 8.0);
    a.call("save_file", json!({"path": "asm/Plate.kpart"}));
    a.call("new_document", json!({}));
    a.pad("circle", &[(0.0, 0.0), (4.0, 0.0)], 30.0);
    a.call("save_file", json!({"path": "parts/Pin.kpart"}));

    let r = a.call("new_document", json!({"kind": "product"}));
    assert!(r["changes"].to_string().contains("Product1"), "{r}");
    let docs = a.call("list_documents", json!({}));
    assert_eq!(docs["documents"][2]["kind"], "product");
    assert_eq!(
        a.call("get_state", json!({}))["workbench"],
        "assembly_design"
    );
    // A drawing can be made of it too (D2): it opens on its setup dialog.
    // Not needed here, so it is cancelled and closed again.
    let r = a.call("new_document", json!({"kind": "drawing"}));
    assert_eq!(r["active_command"], "drw_new_drawing", "{r}");
    a.call("cancel", json!({}));
    let docs = a.call("list_documents", json!({}))["documents"].clone();
    let id_of = |name: &str| {
        docs.as_array()
            .unwrap()
            .iter()
            .find(|d| d["name"] == name)
            .unwrap_or_else(|| panic!("no {name} in {docs}"))["id"]
            .clone()
    };
    let (drawing, product) = (id_of("Drawing1"), id_of("Product1"));
    a.call(
        "close_document",
        json!({"document": drawing, "discard": true}),
    );
    a.call("activate_document", json!({"document": product}));
    assert_eq!(
        a.call("get_state", json!({}))["workbench"],
        "assembly_design"
    );

    let r = a.call(
        "insert_components",
        json!({"paths": ["asm/Plate.kpart", "parts/Pin.kpart", "parts/Pin.kpart"]}),
    );
    assert!(
        r["notes"].to_string().contains("inserted 3 component(s)"),
        "{r}"
    );
    // New Part waits for the product: its name picks the tree's top row.
    a.call("run_command", json!({"command": "asm_new_part"}));
    let name = a.call("get_state", json!({}))["document"]["name"]
        .as_str()
        .map(str::to_owned);
    a.call(
        "click_feature",
        json!({"feature": name.unwrap_or_else(|| "Product1".into())}),
    );
    let comps = a.components();
    let instances: Vec<&str> = comps
        .iter()
        .map(|c| c["instance"].as_str().unwrap())
        .collect();
    assert_eq!(instances, ["Plate.1", "Pin.1", "Pin.2", "Part3.1"]);
    assert_eq!(comps[1]["document_id"], comps[2]["document_id"]);
    assert_eq!(comps[1]["kind"], "part");
    assert_eq!(comps[0]["status"], "loaded");
    assert_eq!(comps[1]["placement"]["translation"], json!([0.0, 0.0, 0.0]));
    // The view shows the three solids (the new part has none yet).
    assert_eq!(
        a.call("get_state", json!({}))["solids"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    // A part is no product.
    let (_, text, error) = a.try_call("list_components", json!({"document": 1}));
    assert!(error && text.contains("not a product"), "{text}");

    // Save As: the product, then the new part next to it, then the
    // product again with every path.
    let r = a.call("save_file", json!({"path": "asm/Top.kproduct"}));
    assert!(r["notes"].to_string().contains("asm/Part3.kpart"), "{r}");
    let file: Value = serde_json::from_str(&files.0.borrow()["asm/Top.kproduct"]).unwrap();
    let paths: Vec<&str> = file["document"]["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["Plate.kpart", "../parts/Pin.kpart", "Part3.kpart"]);
    // The product cannot go into itself.
    let (r, _, _) = a.try_call("insert_components", json!({"paths": ["asm/Top.kproduct"]}));
    assert!(r.to_string().contains("cannot contain itself"), "{r}");
    a.call("dismiss_notice", json!({}));

    // Closing the product closes the document it made (Part3) with it;
    // the plate and the pin, opened by the agent, stay. Then the pin
    // moves next to the product under another name, the new part's file
    // is lost.
    let names = |a: &mut Agent| -> Vec<(Value, String)> {
        a.call("list_documents", json!({}))["documents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| (d["id"].clone(), d["name"].as_str().unwrap().to_owned()))
            .collect()
    };
    let docs = names(&mut a);
    let top = docs.iter().find(|d| d.1 == "Top").unwrap().0.clone();
    a.call("close_document", json!({"document": top, "discard": true}));
    let docs = names(&mut a);
    let left: Vec<&str> = docs.iter().map(|d| d.1.as_str()).collect();
    assert_eq!(left, ["Plate", "Pin"]);
    for (id, _) in docs {
        a.call("close_document", json!({"document": id, "discard": true}));
    }
    {
        let mut f = files.0.borrow_mut();
        let pin = f.remove("parts/Pin.kpart").unwrap();
        f.insert("asm/Dowel.kpart".into(), pin);
        f.remove("asm/Part3.kpart");
    }
    let r = a.call("open_file", json!({"path": "asm/Top.kproduct"}));
    // Said on opening, and by get_state for as long as it is so.
    let away = &r["not_loaded"]["components"];
    assert_eq!(away.as_array().map(Vec::len), Some(1), "{r}");
    assert_eq!(away[0]["instance"], "Part3.1", "{r}");
    assert_eq!(away[0]["reason"], "no file", "{r}");
    let state = a.call("get_state", json!({}));
    assert_eq!(&state["not_loaded"]["components"], away);
    assert_eq!(a.statuses(), ["loaded", "loaded", "loaded", "missing"]);
    let comps = a.components();
    assert!(
        comps[3]["problem"]
            .as_str()
            .unwrap()
            .contains("Part3.kpart"),
        "{comps:?}"
    );
    let docs = a.call("list_documents", json!({}));
    assert!(docs.to_string().contains("asm/Dowel.kpart"), "{docs}");
    assert_eq!(
        a.call("get_state", json!({}))["solids"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

/// Moves (docs/design/assembly.md "Moving components"): an agent fixes the
/// plate, puts the pin on it with the compass dialog (an exact position,
/// then a quarter turn), moves the fixed plate away and sees Update put it
/// back (a Fix in space), and finds both after saving and opening
/// the product again.
#[test]
fn an_agent_fixes_a_part_and_moves_another_with_the_compass_dialog() {
    let files = Shared::default();
    let mut a = Agent::new(&files);
    a.pad("rectangle", &[(0.0, 0.0), (60.0, 40.0)], 8.0);
    a.call("save_file", json!({"path": "asm/Plate.kpart"}));
    a.call("new_document", json!({}));
    a.pad("circle", &[(0.0, 0.0), (4.0, 0.0)], 30.0);
    a.call("save_file", json!({"path": "asm/Pin.kpart"}));
    a.call("new_document", json!({"kind": "product"}));
    a.call(
        "insert_components",
        json!({"paths": ["asm/Plate.kpart", "asm/Pin.kpart"]}),
    );
    a.call("click_empty", json!({}));

    // Fix Component with nothing selected: its dialog takes the plate.
    a.call("run_command", json!({"command": "asm_fix"}));
    a.call("click_feature", json!({"feature": "Plate.1"}));
    a.call("ok", json!({}));
    let comps = a.components();
    assert_eq!(comps[0]["fixed"], true);
    assert_eq!(comps[1]["fixed"], false);
    assert_eq!(comps[0]["dof"], 0);
    assert_eq!(comps[1]["dof"], 6);

    // Manipulation: "With respect to constraints" is offered (Q6).
    a.call("run_command", json!({"command": "asm_manipulation"}));
    let state = a.call("get_state", json!({}));
    let row = state["dialog"]["fields"]
        .as_array()
        .and_then(|rows| {
            rows.iter()
                .find(|r| r["key"] == "f_with_constraints")
                .cloned()
        })
        .unwrap_or(Value::Null);
    assert_eq!(row["value"], false, "{state}");
    assert_ne!(row["enabled"], false, "{state}");
    a.call("cancel", json!({}));

    // The compass dialog on the pin: to (20, 10, 8), then a quarter turn
    // about U (x): the pin lies along -y.
    a.call("run_command", json!({"command": "compass_edit"}));
    a.call("click_feature", json!({"feature": "Pin.1"}));
    for (key, v) in [
        ("f_compass_x", 20.0),
        ("f_compass_y", 10.0),
        ("f_compass_z", 8.0),
    ] {
        a.call("set_field", json!({"key": key, "value": v}));
    }
    a.call(
        "set_field",
        json!({"key": "f_compass_apply", "value": true}),
    );
    a.call(
        "set_field",
        json!({"key": "f_compass_angle", "value": 90.0}),
    );
    a.call(
        "set_field",
        json!({"key": "f_compass_turn_plus", "value": true}),
    );
    a.call("ok", json!({}));
    let comps = a.components();
    let pin = &comps[1]["placement"];
    let t: Vec<f64> = pin["translation"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert_eq!(t, [20.0, 10.0, 8.0]);
    let rows: Vec<Vec<f64>> = pin["rotation"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            r.as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect()
        })
        .collect();
    let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(
        close(rows[1][2], -1.0) && close(rows[2][1], 1.0),
        "{rows:?}"
    );
    assert_eq!(comps[0]["placement"]["translation"], json!([0.0, 0.0, 0.0]));
    // One undo step per press.
    a.call("run_command", json!({"command": "undo"}));
    assert_eq!(a.components()[1]["placement"]["rotation"][1][2], 0.0);
    a.call("run_command", json!({"command": "redo"}));

    // The fixed plate moves too; Update puts it back where it was fixed.
    a.call("run_command", json!({"command": "compass_edit"}));
    a.call("click_feature", json!({"feature": "Plate.1"}));
    a.call("set_field", json!({"key": "f_compass_plus", "value": true}));
    a.call("ok", json!({}));
    assert_ne!(
        a.components()[0]["placement"]["translation"],
        json!([0.0, 0.0, 0.0])
    );
    a.call("run_command", json!({"command": "asm_update"}));
    assert_eq!(
        a.components()[0]["placement"]["translation"],
        json!([0.0, 0.0, 0.0])
    );

    // Saved and opened again: the fix and the placement are kept.
    a.call("save_file", json!({"path": "asm/Moved.kproduct"}));
    let file: Value = serde_json::from_str(&files.0.borrow()["asm/Moved.kproduct"]).unwrap();
    assert_eq!(file["version"], kangal_core::product::FORMAT_VERSION);
    for d in a.call("list_documents", json!({}))["documents"]
        .as_array()
        .unwrap()
        .clone()
        .iter()
        .rev()
    {
        let _ = a.try_call(
            "close_document",
            json!({"document": d["id"], "discard": true}),
        );
    }
    a.call("open_file", json!({"path": "asm/Moved.kproduct"}));
    let comps = a.components();
    assert_eq!(comps[0]["fixed"], true);
    assert_eq!(
        comps[1]["placement"]["translation"],
        json!([20.0, 10.0, 8.0])
    );
}

impl Agent {
    /// The index of the planar face of `component` whose outward normal
    /// is `normal` and whose origin's z is `z` (list_subs).
    fn plane_face(&mut self, component: &str, normal: [f64; 3], z: f64) -> u64 {
        let subs = self.call("list_subs", json!({"feature": component}));
        subs["faces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| {
                let s = &f["surface"];
                s["type"] == "plane"
                    && (0..3).all(|k| (s["normal"][k].as_f64().unwrap() - normal[k]).abs() < 1e-9)
                    && (s["origin"][2].as_f64().unwrap() - z).abs() < 1e-9
            })
            .unwrap_or_else(|| panic!("no such face on {component}: {subs}"))["index"]
            .as_u64()
            .unwrap()
    }

    fn constraints(&mut self) -> Value {
        self.call("list_constraints", json!({}))
    }
}

/// Constraints (docs/design/assembly.md "Constraints"): an agent fixes the
/// plate, stands the pin on it (Contact) and sets its top 30 above the
/// plate (Offset) by picks of faces; reads the states and the freedom left;
/// Update; an offset edited so that it conflicts, named by Update; the
/// offset deactivated; Manipulation with respect to constraints enabled.
#[test]
fn an_agent_constrains_a_pin_on_a_plate_and_updates() {
    let files = Shared::default();
    let mut a = Agent::new(&files);
    a.pad("rectangle", &[(0.0, 0.0), (60.0, 40.0)], 8.0);
    a.call("save_file", json!({"path": "asm/Plate.kpart"}));
    a.call("new_document", json!({}));
    a.pad("circle", &[(0.0, 0.0), (4.0, 0.0)], 30.0);
    a.call("save_file", json!({"path": "asm/Pin.kpart"}));
    a.call("new_document", json!({"kind": "product"}));
    a.call(
        "insert_components",
        json!({"paths": ["asm/Plate.kpart", "asm/Pin.kpart"]}),
    );
    a.call("click_feature", json!({"feature": "Plate.1"}));
    a.call("run_command", json!({"command": "asm_fix"}));
    a.call("click_empty", json!({}));

    // Contact: the pin's bottom on the plate's top.
    let bottom = a.plane_face("Pin.1", [0.0, 0.0, -1.0], 0.0);
    let top = a.plane_face("Plate.1", [0.0, 0.0, 1.0], 8.0);
    a.call("run_command", json!({"command": "asm_contact"}));
    let state = a.call("get_state", json!({}));
    assert_eq!(
        state["dialog"]["fields"][0]["key"], "f_asm_first",
        "{state}"
    );
    a.call(
        "click_sub",
        json!({"feature": "Pin.1", "kind": "face", "index": bottom}),
    );
    a.call(
        "click_sub",
        json!({"feature": "Plate.1", "kind": "face", "index": top}),
    );
    a.call("ok", json!({}));
    // Offset: the pin's top 30 above the plate's top.
    let pin_top = a.plane_face("Pin.1", [0.0, 0.0, 1.0], 30.0);
    // The first plane's normal is the positive side: the plate's top first.
    a.call("run_command", json!({"command": "asm_offset"}));
    a.call(
        "click_sub",
        json!({"feature": "Plate.1", "kind": "face", "index": top}),
    );
    a.call(
        "click_sub",
        json!({"feature": "Pin.1", "kind": "face", "index": pin_top}),
    );
    a.call("set_field", json!({"key": "f_asm_offset", "value": 30.0}));
    a.call("ok", json!({}));
    let k = a.constraints();
    let names: Vec<&str> = k["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Fix.1", "Contact.1", "Offset.1"]);
    assert_eq!(k["constraints"][1]["state"], "not_satisfied");
    assert_eq!(
        k["constraints"][1]["components"],
        json!(["Pin.1", "Plate.1"])
    );
    assert_eq!(k["needs_update"], true);
    assert!(
        k["constraints"][1]["elements"][0]["name"]["Face"].is_object(),
        "{k}"
    );

    // Update: the pin stands on the plate. The offset repeats the contact
    // along z, so the pin keeps 3 degrees of freedom.
    a.call("run_command", json!({"command": "asm_update"}));
    let k = a.constraints();
    assert!(
        k["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["state"] == "satisfied"),
        "{k}"
    );
    assert_eq!(k["needs_update"], false);
    let comps = a.components();
    let z = comps[1]["placement"]["translation"][2].as_f64().unwrap();
    assert!((z - 8.0).abs() < 1e-9, "{z}");
    assert_eq!(comps[1]["dof"], 3);
    assert_eq!(comps[0]["dof"], 0);

    // Offset 35 disagrees with the contact: Update names both.
    a.call("click_feature", json!({"feature": "Offset.1"}));
    a.call("run_command", json!({"command": "asm_constraint_edit"}));
    a.call("set_field", json!({"key": "f_asm_offset", "value": 35.0}));
    a.call("ok", json!({}));
    let (_, text, _) = a.try_call("run_command", json!({"command": "asm_update"}));
    assert!(text.contains("cannot all hold"), "{text}");
    let k = a.constraints();
    assert_eq!(k["constraints"][1]["state"], "conflicting", "{k}");
    assert_eq!(k["constraints"][2]["state"], "conflicting", "{k}");
    let comps = a.components();
    let z = comps[1]["placement"]["translation"][2].as_f64().unwrap();
    assert!((z - 8.0).abs() < 1e-9, "{z}");
    // Deactivated, the offset is kept.
    a.call("click_feature", json!({"feature": "Offset.1"}));
    a.call("run_command", json!({"command": "asm_constraint_toggle"}));
    let k = a.constraints();
    assert_eq!(k["constraints"][2]["state"], "inactive");
    assert_eq!(k["constraints"][2]["active"], false);
    assert_eq!(k["constraints"][1]["state"], "satisfied");

    // Manipulation: "With respect to constraints" can be switched on.
    a.call("run_command", json!({"command": "asm_manipulation"}));
    a.call(
        "set_field",
        json!({"key": "f_with_constraints", "value": true}),
    );
    a.call("cancel", json!({}));
}

/// Insert at a Position by an agent: in one call, and with its dialog
/// open, where naming the files takes the place of OK.
#[test]
fn an_agent_inserts_components_at_a_position() {
    let files = Shared::default();
    let mut a = Agent::new(&files);
    a.pad("rectangle", &[(0.0, 0.0), (60.0, 40.0)], 8.0);
    a.call("save_file", json!({"path": "asm/Plate.kpart"}));
    a.call("new_document", json!({"kind": "product"}));
    let paths = json!(["asm/Plate.kpart"]);
    let r = a.call(
        "insert_components",
        json!({"paths": paths, "at": [100, 0, 5.5]}),
    );
    assert!(r["notes"].to_string().contains("inserted 1"), "{r}");
    let place = |c: &Value| c["placement"]["translation"].clone();
    assert_eq!(place(&a.components()[0]), json!([100.0, 0.0, 5.5]));
    // The dialog: two of them.
    a.call("run_command", json!({"command": "asm_insert_at"}));
    a.call("set_field", json!({"key": "f_asm_ins_each", "value": 2}));
    a.call("insert_components", json!({"paths": paths}));
    assert_eq!(a.components().len(), 3);
    // OK without files says how to name them, and nothing stays pending.
    a.call("run_command", json!({"command": "asm_insert_at"}));
    a.call("set_field", json!({"key": "f_asm_ins_x", "value": 70}));
    let r = a.call("ok", json!({}));
    assert!(r["notes"].to_string().contains("insert_components"), "{r}");
    a.call("click_empty", json!({}));
    a.call("insert_components", json!({"paths": paths}));
    assert_eq!(place(&a.components()[3]), json!([0.0, 0.0, 0.0]));
    let (_, text, error) = a.try_call("insert_components", json!({"paths": paths, "at": [1, 2]}));
    assert!(error && text.contains("[x, y, z]"), "{text}");
}

/// The planes of a part are picked by name, as in the tree of the window;
/// a component is put away while the constraint waits.
#[test]
fn an_agent_picks_planes_of_parts_by_name() {
    let files = Shared::default();
    let mut a = Agent::new(&files);
    a.pad("rectangle", &[(0.0, 0.0), (60.0, 40.0)], 8.0);
    a.call("save_file", json!({"path": "asm/Plate.kpart"}));
    a.call("new_document", json!({"kind": "product"}));
    let paths = json!(["asm/Plate.kpart", "asm/Plate.kpart"]);
    a.call("insert_components", json!({ "paths": paths }));
    let names = a.call("list_components", json!({"elements_of": "Plate.2"}));
    let names = names["elements"].as_array().unwrap().clone();
    assert!(names.contains(&json!("Plate.2\\yz plane")), "{names:?}");
    assert!(names
        .iter()
        .all(|n| n.as_str().unwrap().starts_with("Plate.2\\")));
    a.call("click_empty", json!({}));
    a.call("run_command", json!({"command": "asm_offset"}));
    a.call("click_feature", json!({"feature": "Plate.1\\yz plane"}));
    let on = json!({"command": "hide_show", "on": ["Plate.1"]});
    a.call("run_command", on.clone());
    let state = a.call("get_state", json!({}));
    assert_eq!(state["dialog"]["command"], "asm_offset", "it goes on");
    a.call("run_command", on);
    let second = json!({"key": "f_asm_second", "value": "Plate.2\\yz plane"});
    a.call("set_field", second);
    a.call("set_field", json!({"key": "f_asm_offset", "value": 70.0}));
    a.call("ok", json!({}));
    let k = a.constraints();
    let made = &k["constraints"][0];
    assert_eq!(made["components"], json!(["Plate.1", "Plate.2"]), "{k}");
    let wrong = json!({"feature": "Plate.1\\no plane"});
    assert!(a.try_call("click_feature", wrong).2);
}
