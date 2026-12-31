// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Save All, and File > Export to STEP of parts and products
//! (docs/design/step-export.md).

use crate::command::{FieldValue, FileRequest};
use crate::common::products::{bolt, bracket, insert, saved_parts, shaft, Disk};
use crate::export::Format;
use crate::graphics::Graphics;
use crate::import::step;
use crate::product::{self, Placement};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use kangal_kernel::measure::solid_properties;

fn set_format(ws: &mut Workspace, format: Format) {
    let index = Format::ALL.iter().position(|f| *f == format).unwrap();
    ws.set_field(
        "f_format",
        FieldValue::Choice {
            selected: index,
            options: &[],
        },
    );
}

fn export_step(ws: &mut Workspace, format: Format) -> (String, Vec<u8>) {
    assert!(ws.run("export"));
    set_format(ws, format);
    ws.ok();
    assert_eq!(ws.error, None);
    match ws.take_file_request() {
        Some(FileRequest::Export {
            name,
            extension,
            bytes,
        }) => {
            assert_eq!(extension, format.extension());
            (name, bytes)
        }
        other => panic!("no export: {other:?}"),
    }
}

fn volume(s: &kangal_kernel::brep::Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

#[test]
fn save_all_stores_every_changed_document_and_names_the_never_saved() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    let docs = ws.documents();
    // Change the bracket and the bolt; the shaft stays as saved.
    for d in [&docs[0], &docs[2]] {
        ws.activate_document(d.id);
        crate::common::products::pad(
            &mut ws,
            true,
            crate::common::products::rectangle(DVec2::ZERO, DVec2::new(2.0, 2.0)),
            1.0,
        );
    }
    // A new part, never saved.
    ws.new_document();
    bolt(&mut ws);
    let new = ws.active_document().unwrap();
    let shaft_before = disk.files["/work/parts/Shaft.kpart"].clone();
    assert!(ws.enabled("save_all"));
    assert!(ws.run("save_all"));
    disk.serve(&mut ws);
    for d in [&docs[0], &docs[2]] {
        let s = ws.document(d.id).unwrap();
        assert!(!s.cx.doc.is_modified(), "{} saved", d.name);
        let at = s.location.clone().unwrap();
        assert_eq!(disk.files[&at], s.document_text());
    }
    assert_eq!(disk.files["/work/parts/Shaft.kpart"], shaft_before);
    assert!(ws.document(new).unwrap().cx.doc.is_modified());
    let note = ws.document(new).unwrap().status_text.clone().unwrap();
    assert!(
        note.contains("Part4") || note.contains(&ws.document(new).unwrap().cx.doc.state.name),
        "{note}"
    );
    // Again: nothing left but the new part.
    assert!(ws.run("save_all"));
    assert_eq!(ws.take_file_request(), None);
}

#[test]
fn save_all_saves_a_product_with_its_new_parts_once_each() {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    disk.save_as.push("/work/asm/Assy.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    ws.click(product::root_item(), false);
    let c = crate::common::products::new_in(&mut ws, "asm_new_part");
    assert!(ws.open_component(c));
    shaft(&mut ws);
    let part = ws.active_document().unwrap();
    ws.activate_document(top);
    assert!(ws.document(top).unwrap().cx.doc.is_modified());
    assert!(ws.run("save_all"));
    let mut asked = Vec::new();
    for _ in 0..16 {
        match ws.take_file_request() {
            None => break,
            Some(FileRequest::Save { location: Some(l) })
            | Some(FileRequest::SaveNew { location: l }) => {
                let text = ws.file_session().document_text();
                disk.files.insert(l.clone(), text);
                asked.push(l.clone());
                ws.saved(l);
            }
            Some(other) => panic!("{other:?}"),
        }
    }
    assert_eq!(
        asked,
        ["/work/asm/Part1.kpart", "/work/asm/Assy.kproduct"],
        "the new part next to its product, each once"
    );
    assert!(!ws.document(part).unwrap().cx.doc.is_modified());
    assert!(!ws.document(top).unwrap().cx.doc.is_modified());
}

#[test]
fn a_part_exports_to_step_with_part_number_and_colours() {
    let mut ws = Workspace::empty();
    ws.new_document();
    bracket(&mut ws);
    let body = ws.cx.build.shapes[0].feature;
    let face = ws.cx.build.shapes[0].faces[1];
    let want = volume(&ws.cx.build.shapes[0].solid);
    let s: &mut crate::session::Session = &mut ws;
    s.cx.doc.state.properties.part_number = Some("BRK-001".into());
    s.cx.doc.state.graphics.set(
        body,
        Graphics {
            fill: Some([200, 40, 30]),
            ..Graphics::default()
        },
    );
    s.cx.doc.state.graphics.set_face(
        face,
        Graphics {
            fill: Some([20, 40, 230]),
            ..Graphics::default()
        },
    );
    for format in [Format::Step, Format::StepAp242] {
        let (_, bytes) = export_step(&mut ws, format);
        let text = String::from_utf8(bytes.clone()).unwrap();
        crate::test_support::check_part21(&text).unwrap();
        let m = step::read(&bytes, "x.stp").unwrap();
        assert_eq!(m.name, "BRK-001");
        assert_eq!(m.parts.len(), 1);
        let got = volume(&m.parts[0].solid);
        assert!((got - want).abs() < 1e-6 * want, "{got} {want}");
        assert_eq!(m.parts[0].look.body, Some([200, 40, 30]));
        assert_eq!(m.parts[0].look.faces, vec![(1, [20, 40, 230])]);
    }
}

#[test]
fn a_product_exports_as_one_step_assembly() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    let volumes: Vec<f64> = ws
        .documents()
        .iter()
        .map(|d| volume(&ws.document(d.id).unwrap().cx.build.shapes[0].solid))
        .collect();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    assert_eq!(
        insert(
            &mut ws,
            &disk,
            &[
                "/work/parts/Bracket.kpart",
                "/work/parts/Bolt.kpart",
                "/work/parts/Bolt.kpart",
            ],
        ),
        3
    );
    // Move the second bolt.
    let bolt2 = ws.components(top)[2].id;
    let mut p = Placement::IDENTITY;
    p.translation = [40.0, 20.0, 8.0];
    ws.cx
        .doc
        .product_mut()
        .unwrap()
        .component_mut(bolt2)
        .unwrap()
        .placement = p;
    ws.sync_products();
    assert!(ws.enabled("export"));
    let (name, bytes) = export_step(&mut ws, Format::Step);
    assert_eq!(name, ws.cx.doc.state.name);
    let text = String::from_utf8(bytes.clone()).unwrap();
    crate::test_support::check_part21(&text).unwrap();
    assert_eq!(text.matches("NEXT_ASSEMBLY_USAGE_OCCURRENCE(").count(), 3);
    let m = step::read(&bytes, "assy.stp").unwrap();
    assert_eq!(m.parts.len(), 2, "each part once");
    assert_eq!(m.instances.len(), 3);
    let by_name = |n: &str| m.parts.iter().position(|p| p.name == n).unwrap();
    let (b, k) = (by_name("Bracket"), by_name("Bolt"));
    assert!((volume(&m.parts[b].solid) - volumes[0]).abs() < 1e-6 * volumes[0]);
    assert!((volume(&m.parts[k].solid) - volumes[2]).abs() < 1e-6 * volumes[2]);
    let moved = m
        .instances
        .iter()
        .filter(|i| i.part == k)
        .map(|i| i.placement.point(DVec3::ZERO))
        .collect::<Vec<_>>();
    assert!(
        moved
            .iter()
            .any(|p| p.distance(DVec3::new(40.0, 20.0, 8.0)) < 1e-9),
        "{moved:?}"
    );
    assert!(moved.iter().any(|p| p.length() < 1e-9), "{moved:?}");

    // The light copy: the same tree, each part once, the bolt in metres.
    let (_, bytes) = export_step(&mut ws, Format::Glb);
    let size = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let head: serde_json::Value = serde_json::from_slice(&bytes[20..20 + size]).unwrap();
    assert_eq!(
        head["meshes"].as_array().unwrap().len(),
        2,
        "each part once"
    );
    let nodes = head["nodes"].as_array().unwrap();
    let placed: Vec<_> = nodes.iter().filter(|n| n["mesh"].is_u64()).collect();
    assert_eq!(placed.len(), 3);
    let far = placed.iter().filter_map(|n| n["matrix"].as_array());
    let far: Vec<f64> = far.flatten().map(|v| v.as_f64().unwrap()).collect();
    assert_eq!(far[12..15], [0.04, 0.02, 0.008]);

    // 3MF: an object for each part and one that puts the three together.
    let (_, bytes) = export_step(&mut ws, Format::ThreeMf);
    let entries = crate::export::zip::read_stored(&bytes).unwrap();
    let model = String::from_utf8(entries[2].data.clone()).unwrap();
    assert_eq!(model.matches("<object ").count(), 3);
    assert_eq!(model.matches("<component ").count(), 3);
    assert!(model.contains("transform=\"1 0 0 0 1 0 0 0 1 40 20 8\""));

    // A mesh file for each part, and how many there are.
    assert!(ws.run("export"));
    set_format(&mut ws, Format::StlBinary);
    let each = FieldValue::Choice {
        selected: 1,
        options: &[],
    };
    ws.set_field("f_export_files", each);
    ws.ok();
    let Some(FileRequest::ExportFiles { files }) = ws.take_file_request() else {
        panic!("a file for each part");
    };
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names[..2], ["Bracket.stl", "Bolt.stl"]);
    assert!(names[2].ends_with(" parts.csv"));
    let list = String::from_utf8(files[2].1.clone()).unwrap();
    let rows: Vec<&str> = list.lines().skip(1).collect();
    assert_eq!(rows, ["Bracket,Bracket.stl,1", "Bolt,Bolt.stl,2"]);

    // What is hidden stays out and is named.
    let product = ws.cx.doc.product_mut().unwrap();
    product.component_mut(bolt2).unwrap().hidden = true;
    ws.sync_products();
    let (_, bytes) = export_step(&mut ws, Format::Step);
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text.matches("NEXT_ASSEMBLY_USAGE_OCCURRENCE(").count(), 2);
    let note = ws.status_text.clone().unwrap_or_default();
    assert!(note.contains(": hidden"), "{note}");

    // IGES has no product: the dialog says so and stays.
    assert!(ws.run("export"));
    set_format(&mut ws, Format::Iges);
    ws.ok();
    assert_eq!(ws.error, Some("err_export_iges_product"));
    ws.cancel();
}
