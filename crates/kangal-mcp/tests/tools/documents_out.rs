// SPDX-License-Identifier: AGPL-3.0-or-later
//! Documents that are no models written out by an agent (docs/design/mcp.md,
//! "Files out"): a drawing, the report of an analysis, the parts of a product.

use super::analysis::{bar, ok, run, set, static_case};
use super::*;

fn with_files() -> (Agent, SharedStorage) {
    let files = SharedStorage::default();
    let a = Agent::with(Server::with_storage(Box::new(files.clone())));
    (a, files)
}

/// The bar and a drawing of it (active) with its front view.
fn bar_drawing(a: &mut Agent) {
    bar(a);
    a.call("new_document", json!({"kind": "drawing"}));
    ok(a);
    run(a, "drw_front_view");
    ok(a);
}

fn refused(a: &mut Agent, args: Value) -> String {
    let r = a.try_call("export_file", args.clone());
    assert!(r.is_error, "{args}: {}", r.text);
    r.text
}

#[test]
fn a_drawing_is_written_in_its_own_formats() {
    let (mut a, files) = with_files();
    bar_drawing(&mut a);
    for (path, begins) in [
        ("out/bar.pdf", "%PDF"),
        ("out/bar.svg", "<svg"),
        ("out/bar.DXF", ""),
    ] {
        let r = a.call("export_file", json!({ "path": path }));
        let note = r["notes"][0].as_str().unwrap();
        assert!(note.starts_with(&format!("exported {path}")), "{r}");
        let bytes = files.0.borrow()[path].clone();
        assert!(bytes.starts_with(begins.as_bytes()), "{path}");
    }
    let dxf = String::from_utf8(files.0.borrow()["out/bar.DXF"].clone()).unwrap();
    assert!(dxf.contains("SECTION") && dxf.contains("EOF"));
    // By name, without a path: in the notes.
    let r = a.call("export_file", json!({"format": "svg"}));
    assert!(r["notes"][0].as_str().unwrap().contains("base64: "), "{r}");
    // What it does not have is refused with what it has.
    for args in [
        json!({"path": "bar.stp"}),
        json!({"path": "bar.xyz"}),
        json!({}),
    ] {
        let text = refused(&mut a, args);
        assert!(text.contains("pdf, svg, dxf"), "{text}");
    }
    assert!(!files.0.borrow().contains_key("bar.stp"));
}

#[test]
fn the_sheet_of_a_drawing_is_shown() {
    let (mut a, _) = with_files();
    bar_drawing(&mut a);
    let svg = a.try_call("render", json!({}));
    assert!(
        !svg.is_error && svg.text.starts_with("<svg"),
        "{}",
        svg.text
    );
    let r = a.rpc(
        "tools/call",
        json!({"name": "render_shaded", "arguments": {"size": 420}}),
    );
    let s = &r["result"]["structuredContent"];
    let sides = [&s["width"], &s["height"]].map(|v| v.as_u64().unwrap());
    assert_eq!(sides.iter().max(), Some(&420));
    assert_ne!(sides[0], sides[1], "a sheet is not square");
}

/// The lines of an ordinary part at full size on A3: a picture with hidden
/// lines and axis lines once walked on the spot along one of them for ever.
#[test]
fn a_picture_of_dashed_lines_ends() {
    let mut a = Agent::new();
    padded_rectangle(&mut a);
    for (x, y) in [(10.1, 10.0), (20.3, 7.7), (30.0 + 1.0 / 3.0, 12.9)] {
        super::round_pocket(&mut a, x, y);
    }
    a.call("new_document", json!({"kind": "drawing"}));
    let paper = dialog_field(&a.state(), "f_drw_paper");
    let mut papers = paper["options"].as_array().unwrap().iter();
    let a3 = papers.position(|p| p.as_str().is_some_and(|p| p.contains("A3")));
    set(&mut a, "f_drw_paper", json!(a3.expect("A3 is listed")));
    set(&mut a, "f_drw_scale", json!("1:1"));
    ok(&mut a);
    run(&mut a, "drw_front_view");
    for key in ["f_drw_hidden_lines", "f_drw_axes", "f_drw_center_marks"] {
        set(&mut a, key, json!(true));
    }
    ok(&mut a);
    let mut picture = |size: u32| {
        let args = json!({"name": "render_shaded", "arguments": {"size": size}});
        let r = a.rpc("tools/call", args);
        assert_eq!(r["result"]["isError"], false, "{r}");
        r["result"]["structuredContent"]["width"].as_u64()
    };
    assert_eq!(picture(1400), Some(1400));
    assert_eq!(picture(333), Some(333));
}

#[test]
fn an_analysis_gives_its_report() {
    let (mut a, files) = with_files();
    bar(&mut a);
    a.call("new_document", json!({"kind": "analysis"}));
    ok(&mut a);
    static_case(&mut a);
    a.call("export_file", json!({"path": "bar.html"}));
    let html = String::from_utf8(files.0.borrow()["bar.html"].clone()).unwrap();
    assert!(html.contains("<html") && html.contains("Static.1"));
    assert_eq!(a.state()["active_command"], Value::Null);
    let text = refused(&mut a, json!({"path": "bar.pdf"}));
    assert!(text.contains("html"), "{text}");
}

#[test]
fn a_product_gives_its_parts_and_a_dialog_its_table() {
    let (mut a, files) = with_files();
    bar(&mut a);
    a.call("new_document", json!({"kind": "product"}));
    for x in [0, 80] {
        let bars = json!({"paths": ["asm/Bar.kpart"], "at": [x, 0, 0]});
        a.call("insert_components", bars);
    }
    a.call("export_file", json!({"path": "parts.csv"}));
    let table = files.0.borrow()["parts.csv"].clone();
    assert!(String::from_utf8_lossy(&table).lines().count() > 1);
    assert_eq!(a.state()["active_command"], Value::Null);
    let text = refused(&mut a, json!({"path": "asm.igs"}));
    assert!(
        text.contains("3mf, step, step_ap242, glb, page, csv"),
        "{text}"
    );
    // As one mesh file, two bars of twelve triangles; or a file for each part
    // and the list of them beside it; or a page.
    a.call("export_file", json!({"path": "out/asm.stl"}));
    let stl = files.0.borrow()["out/asm.stl"].clone();
    assert_eq!(stl.len(), 84 + 50 * 24);
    let each = json!({"path": "out/first.stl", "each_part": true});
    a.call("export_file", each);
    assert_eq!(files.0.borrow()["out/first.stl"].len(), 84 + 50 * 12);
    let list = files.0.borrow().iter().find_map(|(name, bytes)| {
        name.ends_with(" parts.csv")
            .then(|| String::from_utf8_lossy(bytes).into_owned())
    });
    assert!(list.unwrap().lines().nth(1).unwrap().ends_with(",2"));
    refused(&mut a, json!({"path": "asm.glb", "each_part": true}));
    a.call("export_file", json!({"path": "out/asm.html"}));
    assert!(files.0.borrow()["out/asm.html"].starts_with(b"<!DOCTYPE html>"));

    // The same table from the button of its dialog, to a named place; a
    // call that writes nothing says so.
    run(&mut a, "asm_bill");
    let press = json!({"key": "f_bom_save", "value": true, "path": "again.csv"});
    a.call("set_field", press);
    assert_eq!(files.0.borrow()["again.csv"], table);
    let r = a.call("ok", json!({"path": "none.csv"}));
    assert!(r["notes"].to_string().contains("none.csv"), "{r}");
    assert!(!files.0.borrow().contains_key("none.csv"));
}

#[test]
fn a_part_that_is_no_sheet_has_no_flat_pattern() {
    let (mut a, files) = with_files();
    bar(&mut a);
    refused(&mut a, json!({"path": "bar.dxf"}));
    assert!(!files.0.borrow().contains_key("bar.dxf"));
    assert_eq!(a.state()["active_command"], Value::Null);
    set_nothing_left(&mut a);
}

/// The next file goes nowhere the refused call named.
fn set_nothing_left(a: &mut Agent) {
    run(a, "export");
    set(a, "f_format", json!(2));
    let r = a.call("ok", json!({}));
    assert!(r["notes"][0].as_str().unwrap().contains("base64: "), "{r}");
}

/// A board without the file of its parts: it is open, and what the program
/// remarks on is no failure. What cannot be read is one.
#[test]
fn a_remark_on_an_opened_file_is_no_failure() {
    const BOARD: &str = ".HEADER\nBOARD_FILE 3.0 \"x\" 2026/12/26.10:00:00 1\n\"b\" MM\n\
        .END_HEADER\n.BOARD_OUTLINE MCAD\n1.6\n0 0 0 0\n0 100 0 0\n0 100 50 0\n0 0 50 0\n\
        0 0 0 0\n.END_BOARD_OUTLINE\n.PLACEMENT\nso8 \"amp\" U1\n50 25 0 0 TOP PLACED\n\
        .END_PLACEMENT\n";
    let (mut a, files) = with_files();
    for (name, text) in [("b.emn", BOARD), ("broken.emn", "nothing of a board")] {
        files
            .0
            .borrow_mut()
            .insert(name.to_owned(), text.as_bytes().to_vec());
    }
    let r = a.call("open_file", json!({"path": "b.emn"}));
    let text = r["notice"].as_str().expect("what is missing is told");
    assert!(text.contains("parts: 1"), "{text}");
    assert_eq!(a.state()["solids"].as_array().unwrap().len(), 1);
    a.call("dismiss_notice", json!({}));
    let r = a.try_call("open_file", json!({"path": "broken.emn"}));
    assert!(r.is_error, "{}", r.text);
}

#[test]
fn a_drawing_file_goes_into_the_sketch_and_the_face_out_again() {
    let (mut a, files) = with_files();
    let svg =
        "<svg width='40mm' height='20mm' viewBox='0 0 40 20'><rect width='40' height='20'/></svg>";
    let put = |path: &str, bytes: &[u8]| {
        files.0.borrow_mut().insert(path.into(), bytes.to_vec());
    };
    put("in/plate.svg", svg.as_bytes());
    // A document in inches: the numbers of the interface stay mm.
    a.call("new_document", json!({"kind": "part", "units": "in"}));
    assert_eq!(a.state()["units"]["document"], "in");
    run(&mut a, "sketch");
    a.call("click_feature", json!({"feature": "xy plane"}));
    a.call("import_file", json!({"path": "in/plate.svg"}));
    ok(&mut a);
    run(&mut a, "exit_sketch");
    a.call("click_feature", json!({"feature": "Sketch.1"}));
    a.call("export_file", json!({"path": "out/plate.dxf"}));
    let dxf = files.0.borrow()["out/plate.dxf"].clone();
    let text = String::from_utf8(dxf.clone()).unwrap();
    assert!(text.contains("OUTLINE"));
    run(&mut a, "pad");
    ok(&mut a);
    assert!((a.volume() - 800.0 * 20.0).abs() < 1e-6);
    // The same file into a drawing: Insert DXF starts and takes it.
    put("in/plate.dxf", &dxf);
    a.call("new_document", json!({"kind": "drawing"}));
    ok(&mut a);
    a.call("import_file", json!({"path": "in/plate.dxf"}));
    ok(&mut a);
    let r = a.try_call("import_file", json!({"path": "in/plate.svg"}));
    assert!(r.is_error, "{}", r.text);
}
