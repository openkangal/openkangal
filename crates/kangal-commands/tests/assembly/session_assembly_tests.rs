// SPDX-License-Identifier: AGPL-3.0-or-later
//! Products (docs/design/assembly.md): a gearbox-like product of a
//! bracket, a shaft and a bolt used twice, made by both flows (New Part in
//! the product, Existing Component of saved parts), its tree, picking,
//! Delete, Rename, Undo / Redo, Save with its parts, Close and Open with
//! the parts found by id, missing files, cycles and wrong files.

use crate::command::{FileRequest, SelItem};
use crate::common::products::{
    bolt, bounds, bracket, insert, instances, near, new_in, pad, rectangle, saved_parts, shaft,
    Disk,
};
use crate::naming::SubRef;
use crate::product::{self, component_of, view_id, Placement};
use crate::session::Session;
use crate::workbench::WorkbenchId;
use crate::workspace::assembly::{RowKind, Status};
use crate::workspace::{DocumentKind, Workspace};
use glam::{DVec2, DVec3};

#[test]
fn a_product_of_a_bracket_a_shaft_and_two_bolts_shows_every_instance_placed() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    let parts_volume: f64 = ws
        .documents()
        .iter()
        .map(|d| ws.document(d.id).unwrap().cx.build.shapes[0].mesh.volume())
        .sum();
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    assert!(ws.is_product());
    assert_eq!(ws.cx.workbench, WorkbenchId::Assembly);
    assert_eq!(ws.cx.doc.state.name, "Product1");
    let n = insert(
        &mut ws,
        &disk,
        &[
            "/work/parts/Bracket.kpart",
            "/work/parts/Shaft.kpart",
            "/work/parts/Bolt.kpart",
            "/work/parts/Bolt.kpart",
        ],
    );
    assert_eq!(n, 4);
    assert_eq!(
        instances(&ws, p),
        ["Bracket.1", "Shaft.1", "Bolt.1", "Bolt.2"]
    );
    assert_eq!(
        ws.documents().len(),
        4,
        "the open parts are used, not opened again"
    );
    assert_eq!(ws.active_document(), Some(p), "the product stays active");
    // Every instance is drawn, at the origin, where it is placed.
    let shown = ws.visible();
    assert_eq!(shown.solids.len(), 4);
    let bolt_volume = ws.document(3).unwrap().cx.build.shapes[0].mesh.volume();
    let total: f64 = ws.cx.build.shapes.iter().map(|s| s.mesh.volume()).sum();
    assert!((total - (parts_volume + bolt_volume)).abs() < 1e-6);
    // Moved bolts (as the compass will do) are drawn where they are.
    let bolts: Vec<_> = ws
        .components(p)
        .into_iter()
        .filter(|c| c.reference == "Bolt")
        .map(|c| c.id)
        .collect();
    for (k, c) in bolts.iter().enumerate() {
        let x = if k == 0 { 20.0 } else { 40.0 };
        let comp = ws.cx.doc.product_mut().unwrap().component_mut(*c).unwrap();
        comp.placement = Placement::translation(DVec3::new(x, 20.0, 8.0));
    }
    ws.sync_products();
    let bolt2 = ws.cx.build.shape(view_id(bolts[1], 0)).unwrap();
    let (lo, hi) = bolt2.mesh.bounds().unwrap();
    near(lo, DVec3::new(32.0, 12.0, 8.0));
    near(hi, DVec3::new(48.0, 28.0, 44.0));
    // Fit All covers every instance.
    let (lo, hi) = bounds(&ws.cx.build.shapes);
    assert!(lo.x <= -8.0 + 1e-6 && hi.x >= 60.0 - 1e-6 && hi.z >= 85.0 - 1e-6);
    // Picking a face of an instance selects the component, with the face.
    let face = SubRef::Face(0);
    ws.click_sub(view_id(bolts[1], 0), face, false);
    assert_eq!(ws.selected_components(), vec![bolts[1]]);
    assert!(matches!(
        &ws.cx.selection[0],
        SelItem::Sub { feature, .. } if component_of(*feature) == bolts[1]
    ));
    // The tree: Product1 > Bolt (Bolt.2) > the bolt's own tree, read-only.
    let rows = ws.product_tree();
    assert_eq!(rows[0].text, "Product1");
    let bolt_row = rows.iter().position(|r| r.text == "Bolt (Bolt.2)").unwrap();
    assert_eq!(rows[bolt_row].kind, RowKind::Part);
    assert_eq!(rows[bolt_row].component, Some(bolts[1]));
    assert!(matches!(rows[bolt_row + 1].kind, RowKind::Feature { .. }));
    assert!(rows.iter().any(|r| r.text == "PartBody" && r.depth == 2));
    // Measure between faces of two instances: the shapes are in place.
    ws.click_empty();
    assert!(ws.run("measure_between"));
    let top = |ws: &Workspace, c| {
        let shape = ws.cx.build.shape(view_id(c, 0)).unwrap();
        let i = shape
            .solid
            .faces
            .iter()
            .position(|f| f.plane().is_some_and(|p| (p.origin.z - 44.0).abs() < 1e-9))
            .expect("the top of the shank");
        (shape.feature, i)
    };
    let (a, fa) = top(&ws, bolts[0]);
    let (b, fb) = top(&ws, bolts[1]);
    ws.click_sub(a, SubRef::Face(fa), false);
    ws.click_sub(b, SubRef::Face(fb), false);
    let d = crate::common::plates::exact_reading(&ws, "f_m_distance");
    assert!((d - 12.0).abs() < 1e-9, "{d}");
}

#[test]
fn new_part_new_product_and_new_component_build_the_tree_and_undo() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    // Nothing selected: the command waits for the product; the
    // top row of the tree is picked.
    assert!(ws.run("asm_new_part"));
    assert_eq!(ws.active_id(), Some("asm_new_part"));
    assert!(ws.prompt().starts_with("Select the product"));
    assert!(instances(&ws, top).is_empty());
    let root = crate::product::root_item();
    ws.click(root, false);
    assert_eq!(ws.take_file_request(), None);
    assert_eq!(instances(&ws, top), ["Part1.1"]);
    assert_eq!(ws.active_id(), None);
    let part1 = ws.components(top)[0].document.unwrap();
    assert_eq!(ws.document(part1).unwrap().cx.doc.state.name, "Part1");
    assert_eq!(ws.active_document(), Some(top));
    // The product stays selected: the next part goes there too.
    assert!(ws.run("asm_new_part"));
    assert_eq!(instances(&ws, top), ["Part1.1", "Part2.1"]);
    // A part selected is refused; picked while waiting, the
    // prompt says so and it goes on waiting.
    let first = ws.components(top)[0].id;
    ws.click(view_id(first, 0), false);
    assert!(!ws.run("asm_new_part"));
    assert_eq!(ws.error, Some("err_asm_target_part"));
    ws.error = None;
    ws.click_empty();
    assert!(ws.run("asm_new_part"));
    ws.click(view_id(first, 0), false);
    assert!(ws.prompt().starts_with("A part cannot"));
    ws.cancel();
    assert_eq!(ws.take_file_request(), None);
    assert_eq!(instances(&ws, top).len(), 2, "cancelled: nothing inserted");
    // New Component: a sub-product of the product's own; New Part goes
    // below it once it is selected.
    ws.click(root, false);
    assert!(ws.run("asm_new_component"));
    let sub = *ws
        .components(top)
        .iter()
        .map(|c| &c.id)
        .next_back()
        .unwrap();
    ws.click(view_id(sub, 0), false);
    assert!(ws.run("asm_new_part"));
    let infos = ws.components(top);
    let part3 = infos.iter().find(|c| c.instance == "Part3.1").unwrap();
    assert_eq!(part3.parent, Some(sub));
    assert_eq!(
        infos.iter().find(|c| c.id == sub).unwrap().kind,
        "component"
    );
    // New Product: a product document of its own, its instance selected;
    // New Part goes into that document.
    ws.click(root, false);
    assert!(ws.run("asm_new_product"));
    let made = ws.components(top).last().unwrap().clone();
    let sub_doc = made.document.unwrap();
    assert_eq!(ws.document(sub_doc).unwrap().cx.doc.state.name, "Product3");
    ws.click(view_id(made.id, 0), false);
    assert!(ws.run("asm_new_part"));
    assert_eq!(instances(&ws, sub_doc), ["Part4.1"]);
    let rows: Vec<(usize, String)> = ws
        .product_tree()
        .into_iter()
        .filter(|r| !matches!(r.kind, RowKind::Feature { .. }))
        .map(|r| (r.depth, r.text))
        .collect();
    assert_eq!(
        rows,
        [
            (0, "Product1".to_owned()),
            (1, "Part1 (Part1.1)".to_owned()),
            (1, "Part2 (Part2.1)".to_owned()),
            (1, "Product2 (Product2.1)".to_owned()),
            (2, "Part3 (Part3.1)".to_owned()),
            (1, "Product3 (Product3.1)".to_owned()),
            (2, "Part4 (Part4.1)".to_owned()),
        ]
    );
    // Each structure command is one undo step of the product it ran in;
    // the part put into Product3 goes from that document with it.
    assert!(ws.run("undo"));
    assert_eq!(instances(&ws, sub_doc), [""; 0]);
    assert_eq!(instances(&ws, top).len(), 5);
    assert!(ws.run("undo"));
    assert_eq!(
        instances(&ws, top).len(),
        4,
        "the sub-product was taken back"
    );
    assert!(ws.run("undo"));
    assert_eq!(instances(&ws, top), ["Part1.1", "Part2.1", "Product2.1"]);
    assert!(ws.run("undo"));
    assert_eq!(instances(&ws, top), ["Part1.1", "Part2.1"]);
    assert!(ws.run("redo"));
    assert!(ws.run("redo"));
    assert_eq!(instances(&ws, top).len(), 4);
    // Double-click on a part instance makes its document active.
    let c = ws.components(top)[0].id;
    assert!(ws.open_component(c));
    assert_eq!(ws.active_document(), Some(part1));
    assert_eq!(ws.cx.workbench, WorkbenchId::PartDesign);
    let kinds: Vec<DocumentKind> = ws.documents().iter().map(|d| d.kind).collect();
    assert_eq!(
        kinds
            .iter()
            .filter(|k| **k == DocumentKind::Product)
            .count(),
        2
    );
}

#[test]
fn a_part_edited_after_insertion_updates_the_product() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    new_in(&mut ws, "asm_new_part");
    assert!(ws.cx.build.shapes.is_empty(), "a new part has no solid");
    let c = ws.components(top)[0].id;
    assert!(ws.open_component(c));
    bracket(&mut ws);
    ws.activate_document(top);
    ws.sync_products();
    let first: f64 = ws.cx.build.shapes.iter().map(|s| s.mesh.volume()).sum();
    assert!((first - 28800.0).abs() < 1e-6, "{first}");
    // Model more in the part: the product follows.
    assert!(ws.open_component(c));
    pad(
        &mut ws,
        true,
        rectangle(DVec2::ZERO, DVec2::new(8.0, 10.0)),
        5.0,
    );
    let generation = ws.document(top).unwrap().generation;
    ws.activate_document(top);
    ws.take_file_request();
    let now: f64 = ws.cx.build.shapes.iter().map(|s| s.mesh.volume()).sum();
    assert!((now - 29200.0).abs() < 1e-6, "{now}");
    assert!(ws.generation > generation, "the view draws again");
    // Nothing changed: nothing is resolved again.
    let generation = ws.generation;
    ws.sync_products();
    assert_eq!(ws.generation, generation);
}

#[test]
fn delete_and_rename_of_components_undo_and_redo() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    insert(
        &mut ws,
        &disk,
        &["/work/parts/Bolt.kpart", "/work/parts/Bolt.kpart"],
    );
    let ids: Vec<_> = ws.components(p).iter().map(|c| c.id).collect();
    // Rename: the dialog opens on the selected component.
    ws.click(view_id(ids[0], 0), false);
    assert!(ws.run("asm_rename"));
    assert_eq!(ws.field_text("f_instance_name"), "Bolt.1");
    ws.set_field_text("f_instance_name", "Bolt.2");
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_rename_taken"));
    ws.set_field_text("f_instance_name", "  ");
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_rename_empty"));
    ws.set_field_text("f_instance_name", "Bolt.Left");
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(instances(&ws, p), ["Bolt.Left", "Bolt.2"]);
    assert!(ws
        .product_tree()
        .iter()
        .any(|r| r.text == "Bolt (Bolt.Left)"));
    // Without a selection the dialog opens empty; OK says what is missing.
    ws.click_empty();
    assert!(ws.run("asm_rename"));
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_rename_none"));
    ws.cancel();
    // Delete of the second instance, picked in the view.
    ws.click_sub(view_id(ids[1], 0), SubRef::Face(1), false);
    assert!(ws.enabled("delete"));
    assert!(ws.run("delete"));
    assert_eq!(instances(&ws, p), ["Bolt.Left"]);
    assert_eq!(ws.visible().solids.len(), 1);
    assert!(ws.run("undo"));
    assert_eq!(instances(&ws, p), ["Bolt.Left", "Bolt.2"]);
    assert_eq!(ws.visible().solids.len(), 2);
    assert!(ws.run("undo"));
    assert_eq!(instances(&ws, p), ["Bolt.1", "Bolt.2"]);
    assert!(ws.run("redo"));
    assert!(ws.run("redo"));
    assert_eq!(instances(&ws, p), ["Bolt.Left"]);
    // Nothing selected: Delete is not available; part tools never are.
    ws.click_empty();
    assert!(!ws.enabled("delete"));
    assert!(!ws.enabled("pad"));
    assert!(!ws.enabled("copy"));
    assert!(!ws.run("sketch"));
}

#[test]
fn existing_component_inserts_saved_parts_and_refuses_cycles_and_other_files() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    new_in(&mut ws, "asm_new_product");
    let sub = ws.components(top)[0].document.unwrap();
    disk.save_as.push("/work/asm/Top.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    assert!(disk.files.contains_key("/work/asm/Product2.kproduct"));
    // The product cannot go into itself, nor into the product it holds.
    let text = disk.files["/work/asm/Top.kproduct"].clone();
    for target in [None, Some(ws.components(top)[0].id)] {
        ws.click_empty();
        match target {
            Some(c) => ws.click(view_id(c, 0), false),
            None => ws.click(product::root_item(), false),
        }
        assert!(ws.run("asm_existing_component"));
        assert_eq!(ws.take_file_request(), Some(FileRequest::OpenComponents));
        let n = ws.component_files(vec![(text.clone(), Some("/work/asm/Top.kproduct".into()))]);
        assert_eq!(n, 0);
        assert_eq!(ws.notice, Some("err_asm_cycle"));
        ws.dismiss_notice();
    }
    assert!(instances(&ws, sub).is_empty());
    // Files that are no documents are refused; the good one still goes in.
    ws.click(product::root_item(), false);
    assert!(ws.run("asm_existing_component"));
    ws.take_file_request();
    let n = ws.component_files(vec![
        (
            "{\"steps\": []}".into(),
            Some("/work/macro.kjournal".into()),
        ),
        ("not json".into(), None),
        (
            "{\"format\": \"kpart\", \"version\": 1}".into(),
            Some("/work/broken.kpart".into()),
        ),
        (
            disk.files["/work/parts/Shaft.kpart"].clone(),
            Some("/work/parts/Shaft.kpart".into()),
        ),
    ]);
    assert_eq!(n, 1);
    assert!(ws.notice.is_some());
    assert_eq!(instances(&ws, top), ["Product2.1", "Shaft.1"]);
    // Cancel of the file dialog inserts nothing.
    ws.dismiss_notice();
    assert!(ws.run("asm_existing_component"));
    ws.take_file_request();
    ws.file_cancelled();
    assert_eq!(ws.component_files(vec![(text, None)]), 0);
    assert_eq!(ws.notice, None);
}

#[test]
fn save_close_and_reopen_finds_parts_by_id_when_moved_or_renamed() {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    for make in [bracket as fn(&mut Session), shaft, bolt] {
        ws.click_empty();
        let c = new_in(&mut ws, "asm_new_part");
        assert!(ws.open_component(c));
        make(&mut ws);
        ws.activate_document(top);
    }
    ws.click_empty();
    let bolt = ws.components(top)[2].document.unwrap();
    // A second instance of the bolt: the part document already open.
    let bolt_text = ws.document(bolt).unwrap().document_text();
    ws.click(product::root_item(), false);
    assert!(ws.run("asm_existing_component"));
    ws.take_file_request();
    assert_eq!(ws.component_files(vec![(bolt_text, None)]), 1);
    assert_eq!(
        instances(&ws, top),
        ["Part1.1", "Part2.1", "Part3.1", "Part3.2"]
    );
    let shown = ws.visible().solids.len();
    assert_eq!(shown, 4);
    // Save: the product is asked where; then the new parts are saved next
    // to it and the product again, with their paths.
    disk.save_as.push("/work/asm/Gearbox.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    for f in [
        "/work/asm/Gearbox.kproduct",
        "/work/asm/Part1.kpart",
        "/work/asm/Part2.kpart",
        "/work/asm/Part3.kpart",
    ] {
        assert!(disk.files.contains_key(f), "{f} was not saved");
    }
    assert!(ws.documents().iter().all(|d| !d.modified));
    let file: serde_json::Value =
        serde_json::from_str(&disk.files["/work/asm/Gearbox.kproduct"]).unwrap();
    let paths: Vec<&str> = file["document"]["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["Part1.kpart", "Part2.kpart", "Part3.kpart"]);
    // A change in a part, then Save on the product saves the part too.
    let part1 = ws.components(top)[0].document.unwrap();
    ws.activate_document(part1);
    pad(
        &mut ws,
        true,
        rectangle(DVec2::ZERO, DVec2::new(8.0, 10.0)),
        5.0,
    );
    let part1_text = ws.document_text();
    ws.activate_document(top);
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    assert!(!ws.document(part1).unwrap().cx.doc.is_modified());
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&disk.files["/work/asm/Part1.kpart"]).unwrap()
            ["document"],
        serde_json::from_str::<serde_json::Value>(&part1_text).unwrap()["document"]
    );

    // Closing the product closes the parts it made with it (unchanged,
    // used by no other product). The shaft is renamed and moved into a
    // folder below, the bracket out of the product's folder, the bolt
    // deleted.
    assert_eq!(ws.documents().len(), 4);
    ws.close_document(top, false).unwrap();
    assert!(!ws.has_document());
    let shaft = disk.files.remove("/work/asm/Part2.kpart").unwrap();
    (disk.files).insert("/work/asm/turned/2026/Shaft.kpart".into(), shaft);
    let bracket = disk.files.remove("/work/asm/Part1.kpart").unwrap();
    disk.files.insert("/work/old/Part1.kpart".into(), bracket);
    disk.files.remove("/work/asm/Part3.kpart");

    let text = disk.files["/work/asm/Gearbox.kproduct"].clone();
    assert!(ws.opened(&text, Some("/work/asm/Gearbox.kproduct".into())));
    let p = ws.active_document().unwrap();
    assert!(ws.is_product());
    disk.serve(&mut ws);
    let infos = ws.components(p);
    let status: Vec<&Status> = infos.iter().map(|c| &c.status).collect();
    // The shaft is found by id in the folders below the product's.
    assert_eq!(status[1], &Status::Loaded);
    assert_eq!(
        ws.document(infos[1].document.unwrap())
            .unwrap()
            .location
            .as_deref(),
        Some("/work/asm/turned/2026/Shaft.kpart")
    );
    // The bracket is outside: missing, marked, with where it was looked for; so is the deleted bolt (both instances).
    for i in [0, 2, 3] {
        assert!(
            matches!(status[i], Status::Missing(_)),
            "{i}: {:?}",
            status[i]
        );
    }
    let problem = ws.component_problem(infos[2].id).unwrap();
    assert!(problem.contains("Part3.kpart"), "{problem}");
    assert_eq!(ws.visible().solids.len(), 1, "only the shaft is shown");
    let rows = ws.product_tree();
    assert!(rows.iter().filter(|r| r.problem.is_some()).count() == 3);
    // Opening the moved bracket by hand: the product finds it by id.
    let moved = disk.files["/work/old/Part1.kpart"].clone();
    assert!(ws.opened(&moved, Some("/work/old/Part1.kpart".into())));
    ws.activate_document(p);
    ws.sync_products();
    assert_eq!(ws.components(p)[0].status, Status::Loaded);
    assert_eq!(ws.visible().solids.len(), 2);
    // Saving now records the new paths.
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    let file: serde_json::Value =
        serde_json::from_str(&disk.files["/work/asm/Gearbox.kproduct"]).unwrap();
    let paths: Vec<Option<&str>> = file["document"]["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["path"].as_str())
        .collect();
    assert_eq!(
        paths,
        [
            Some("../old/Part1.kpart"),
            Some("turned/2026/Shaft.kpart"),
            Some("Part3.kpart")
        ]
    );
}

#[test]
fn a_new_part_saved_next_to_its_product_never_replaces_a_file_of_the_same_name() {
    let mut disk = Disk::new();
    // Files already in the folder: a part called Part1 and its next name.
    disk.files
        .insert("/work/asm/Part1.kpart".into(), "an older part".into());
    disk.files
        .insert("/work/asm/Part1-2.kpart".into(), "another one".into());
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    let c = new_in(&mut ws, "asm_new_part");
    assert!(ws.open_component(c));
    shaft(&mut ws);
    assert_eq!(ws.cx.doc.state.name, "Part1");
    ws.activate_document(top);
    disk.save_as.push("/work/asm/Top.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    // The files that were there are untouched; the new part took the first
    // free name, and the product points to it.
    assert_eq!(disk.files["/work/asm/Part1.kpart"], "an older part");
    assert_eq!(disk.files["/work/asm/Part1-2.kpart"], "another one");
    let part = ws.components(top)[0].document.unwrap();
    assert_eq!(
        ws.document(part).unwrap().location.as_deref(),
        Some("/work/asm/Part1-3.kpart")
    );
    let file: serde_json::Value =
        serde_json::from_str(&disk.files["/work/asm/Top.kproduct"]).unwrap();
    assert_eq!(file["document"]["documents"][0]["path"], "Part1-3.kpart");
    // Reopened, the product finds its part there.
    ws.close_document(top, false).unwrap();
    assert!(!ws.has_document());
    let text = disk.files["/work/asm/Top.kproduct"].clone();
    assert!(ws.opened(&text, Some("/work/asm/Top.kproduct".into())));
    let p = ws.active_document().unwrap();
    disk.serve(&mut ws);
    assert_eq!(ws.components(p)[0].status, Status::Loaded);
}

/// What was found once is looked for again when it was closed: by the
/// product opened a second time, and by one that is open meanwhile.
#[test]
fn a_product_opened_a_second_time_loads_its_parts_again() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let paths = ["/work/parts/Bracket.kpart", "/work/parts/Shaft.kpart"];
    insert(&mut ws, &disk, &paths);
    disk.save_as.push("/work/parts/Top.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    for _ in 0..3 {
        for d in ws.documents() {
            let _ = ws.close_document(d.id, true);
        }
        assert!(!ws.has_document());
        let text = disk.files["/work/parts/Top.kproduct"].clone();
        assert!(ws.opened(&text, Some("/work/parts/Top.kproduct".into())));
        disk.serve(&mut ws);
        let p = ws.active_document().unwrap();
        let parts = ws.components(p);
        assert!(parts.iter().all(|c| c.status == Status::Loaded));
        assert_eq!(ws.visible().solids.len(), 2);
    }
    // Closed below the open product: read again as its file has it.
    let p = ws.active_document().unwrap();
    let shaft = ws.components(p)[1].document.unwrap();
    ws.close_document(shaft, true).unwrap();
    ws.sync_products();
    disk.serve(&mut ws);
    assert_eq!(ws.components(p)[1].status, Status::Loaded);
    // Gone from the disk as well: said, not looked for without end.
    let shaft = ws.components(p)[1].document.unwrap();
    ws.close_document(shaft, true).unwrap();
    disk.files.remove("/work/parts/Shaft.kpart");
    ws.sync_products();
    disk.serve(&mut ws);
    assert!(matches!(ws.components(p)[1].status, Status::Missing(_)));
    assert_eq!(ws.take_file_request(), None);
}

#[test]
fn free_locations_count_up_beside_the_taken_file() {
    let taken = ["a/P.kpart", "a/P-2.kpart"];
    let exists = |l: &str| taken.contains(&l);
    assert_eq!(product::free_location("a/Q.kpart", exists), "a/Q.kpart");
    assert_eq!(product::free_location("a/P.kpart", exists), "a/P-3.kpart");
    assert_eq!(product::free_location("P", |l| l == "P"), "P-2");
}

#[test]
fn a_product_that_was_never_saved_marks_unknown_documents_without_asking() {
    // A product file whose documents are open nowhere and that has no
    // folder (text loaded without a location): nothing to look in.
    let text = include_str!("../../../kangal-core/tests/samples/never_saved.kproduct");
    let mut ws = Workspace::empty();
    assert!(ws.opened(text, None));
    let p = ws.active_document().unwrap();
    assert_eq!(ws.take_file_request(), None);
    let infos = ws.components(p);
    assert_eq!(infos.len(), 5);
    assert!(infos
        .iter()
        .filter(|c| c.kind == "part")
        .all(|c| matches!(c.status, Status::Missing(_))));
    assert_eq!(infos[2].status, Status::Loaded, "a component of its own");
    assert!(ws.visible().solids.is_empty());
    assert_eq!(ws.product_tree().len(), 6);
}
