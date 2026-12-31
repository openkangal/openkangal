// SPDX-License-Identifier: AGPL-3.0-or-later
//! A newer STEP file of a product taken over part by part (docs/design/
//! hand-over.md, "A new version of a product"), and parts chosen before a file
//! is read (docs/design/import.md, "Choosing before reading").

use crate::command::FieldValue;
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_core::export::step as out;
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::make_box;
use kangal_kernel::transform::Transform;

/// A block `name` of the size given.
fn block(name: &str, x: f64, y: f64, z: f64) -> out::Product {
    let solid = make_box(&Frame::WORLD, x, y, z).unwrap();
    out::Product {
        part_number: name.to_owned(),
        bodies: vec![out::Body::of(name, solid)],
        ..Default::default()
    }
}

/// A STEP file of product `Fixture` with `parts`, each with the places of its
/// instances.
fn file(parts: Vec<(out::Product, Vec<(&str, DVec3)>)>) -> Vec<u8> {
    let mut root = out::Product {
        part_number: "Fixture".to_owned(),
        ..Default::default()
    };
    let mut products = Vec::new();
    for (k, (part, places)) in parts.into_iter().enumerate() {
        for (name, at) in places {
            root.children.push(out::Occurrence {
                name: name.to_owned(),
                product: k + 1,
                placement: Transform::translation(at),
            });
        }
        products.push(part);
    }
    products.insert(0, root);
    let model = out::Model { products };
    let made = out::write(&model, &out::Options::default(), "fixture.stp");
    made.unwrap().bytes
}

fn at(x: f64) -> DVec3 {
    DVec3::new(x, 20.0, 10.0)
}

fn older() -> Vec<u8> {
    file(vec![
        (
            block("Plate", 100.0, 60.0, 10.0),
            vec![("Plate.1", DVec3::ZERO)],
        ),
        (
            block("Pin", 5.0, 5.0, 30.0),
            vec![("Pin.1", at(20.0)), ("Pin.2", at(70.0))],
        ),
        (block("Arm", 40.0, 10.0, 5.0), vec![("Arm.1", at(40.0))]),
    ])
}

/// The plate longer, the pin renamed and one of them moved, no arm, a clip.
fn newer() -> Vec<u8> {
    file(vec![
        (block("Clip", 3.0, 3.0, 3.0), vec![("Clip.1", at(90.0))]),
        (
            block("Pin-x", 5.0, 5.0, 30.0),
            vec![("Pin.1", at(20.0)), ("Pin.2", at(75.0))],
        ),
        (
            block("Plate", 104.0, 60.0, 10.0),
            vec![("Plate.1", DVec3::ZERO)],
        ),
    ])
}

fn press(ws: &mut Workspace, key: &str) {
    ws.press(key);
    ws.carry_out_orders();
}

fn lines(ws: &Workspace, key: &str) -> Vec<String> {
    let rows = ws.list_rows(key);
    rows.iter().map(|r| ws.list_row_text(r)).collect()
}

/// The instances of the product in front with where they are.
fn instances(ws: &Workspace) -> Vec<(String, f64)> {
    let p = ws.cx.doc.product().expect("a product");
    let of = |c: &&crate::product::Component| (c.instance.clone(), c.placement.translation[0]);
    let mut out: Vec<_> = p.all().iter().map(of).collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn volume(ws: &Workspace, name: &str) -> f64 {
    let id = ws.find(name).expect("open");
    let shapes = &ws.document(id).unwrap().cx.build.shapes;
    let of = |s: &crate::build::Shape| kangal_kernel::measure::solid_properties(&s.solid);
    shapes.iter().filter_map(of).map(|p| p.volume).sum()
}

#[test]
fn a_newer_file_changes_the_product_and_keeps_what_was_made_on_it() {
    let mut ws = Workspace::new();
    assert!(ws.open_foreign("fixture.stp", &older()));
    let plate = ws.find("Plate").unwrap();
    ws.document_mut(plate)
        .unwrap()
        .cx
        .doc
        .state
        .properties
        .description = Some("Ours".into());
    assert!((volume(&ws, "Plate") - 60000.0).abs() < 1e-6);
    assert!(ws.run("asm_new_version"));
    assert!(ws.takes_file("newer.stp"));
    assert!(ws.import_file("newer.stp", &newer()));
    let found = lines(&ws, "f_pnv_parts");
    let has = |old: &str, new: &str, what: &str| {
        let row = format!("{old}\t{new}\t{what}");
        assert!(found.iter().any(|f| f.ends_with(&row)), "{row}: {found:?}");
    };
    assert_eq!(found.len(), 4);
    has("Plate", "Plate", "Changed");
    has("Pin", "Pin-x", "The same shape, another name");
    has("Arm", "", "Not in the file");
    has("", "Clip", "New");
    press(&mut ws, "f_pnv_take");
    assert!(!lines(&ws, "f_pnv_done").is_empty());
    ws.ok();
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let want = [
        ("Clip.1", 90.0),
        ("Pin.1", 20.0),
        ("Pin.2", 75.0),
        ("Plate.1", 0.0),
    ];
    let want: Vec<_> = want.iter().map(|(n, x)| (n.to_string(), *x)).collect();
    assert_eq!(instances(&ws), want);
    // The same document with another solid: what was said of it is there.
    assert_eq!(ws.find("Plate"), Some(plate));
    let said = &ws.document(plate).unwrap().cx.doc.state.properties;
    assert_eq!(said.description.as_deref(), Some("Ours"));
    assert!((volume(&ws, "Plate") - 62400.0).abs() < 1e-6);
    // Undo in the product brings the plate back, then the places.
    assert!(ws.run("undo"));
    assert!((volume(&ws, "Plate") - 60000.0).abs() < 1e-6);
    assert!(ws.run("undo"));
    assert_eq!(instances(&ws).len(), 4);
    assert!(instances(&ws).iter().any(|i| i.0 == "Arm.1"));
}

#[test]
fn rows_that_are_left_out_stay_as_they_are() {
    let mut ws = Workspace::new();
    assert!(ws.open_foreign("fixture.stp", &older()));
    assert!(ws.run("asm_new_version"));
    assert!(ws.import_file("newer.stp", &newer()));
    let count = lines(&ws, "f_pnv_parts").len();
    for row in 0..count {
        let list = FieldValue::List {
            rows: count,
            selected: Some(row),
        };
        ws.set_field("f_pnv_parts", list);
    }
    press(&mut ws, "f_pnv_take");
    ws.ok();
    assert!((volume(&ws, "Plate") - 60000.0).abs() < 1e-6);
    assert!(ws.find("Clip").is_none());
    let names: Vec<String> = instances(&ws).into_iter().map(|i| i.0).collect();
    assert_eq!(names, ["Arm.1", "Pin.1", "Pin.2", "Plate.1"]);
    // The places are those of the file.
    assert!(instances(&ws).contains(&("Pin.2".into(), 75.0)));
}

#[test]
fn a_file_of_a_part_is_no_newer_product() {
    let mut ws = Workspace::new();
    assert!(ws.open_foreign("fixture.stp", &older()));
    assert!(ws.run("asm_new_version"));
    let model = out::Model {
        products: vec![block("Plate", 10.0, 10.0, 10.0)],
    };
    let part = out::write(&model, &out::Options::default(), "plate.stp").unwrap();
    assert!(!ws.import_file("plate.stp", &part.bytes));
    assert!(ws.list_rows("f_pnv_parts").is_empty());
    assert!(!ws.import_file("plate.igs", b"no"));
    assert_eq!(instances(&ws).len(), 4);
}

#[test]
fn parts_are_chosen_before_a_file_is_read() {
    let mut ws = Workspace::empty();
    assert!(ws.run("open_parts"));
    assert!(ws.import_file("fixture.stp", &older()));
    let rows = lines(&ws, "f_pf_products");
    assert_eq!(rows.len(), 4, "{rows:?}");
    assert!(rows[0].ends_with("Fixture"));
    let pin = rows.iter().position(|r| r.ends_with("Pin  x2")).unwrap();
    let list = |row| FieldValue::List {
        rows: 4,
        selected: Some(row),
    };
    // All out: nothing to open; then all in, without the pins.
    ws.set_field("f_pf_products", list(0));
    press(&mut ws, "f_pf_open");
    assert_eq!(ws.active_id(), Some("open_parts"));
    ws.set_field("f_pf_products", list(0));
    ws.set_field("f_pf_products", list(pin));
    press(&mut ws, "f_pf_open");
    assert!(ws.active_id().is_none());
    let names: Vec<String> = instances(&ws).into_iter().map(|i| i.0).collect();
    assert_eq!(names, ["Arm.1", "Plate.1"]);
    assert!(ws.find("Pin").is_none());
}
