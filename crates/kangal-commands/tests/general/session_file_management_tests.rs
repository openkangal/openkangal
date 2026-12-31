// SPDX-License-Identifier: AGPL-3.0-or-later
//! File management of one document (docs/design/file-management.md): the
//! Product tab of File > Properties, Save As New Document, New From and
//! the read-only document.

use crate::command::{FieldValue, FileRequest};
use crate::common::plates::pad_of;
use crate::file_management::READ_ONLY_FILE;
use crate::product::SourceKind;
use crate::session::Session;
use crate::workspace::Workspace;
use serde_json::Value;

const HOUSING: &str = include_str!("../../../kangal-core/tests/fixtures/gearbox_housing.kpart");

fn id_in(text: &str) -> String {
    let file: Value = serde_json::from_str(text).unwrap();
    file["id"].as_str().unwrap().to_owned()
}

/// A part with a pad that has the Product tab filled in through the dialog.
fn described_part() -> Session {
    let mut s = Session::new();
    pad_of(&mut s, 30.0, 20.0, 8.0, None);
    assert!(s.run("properties"));
    s.set_field_text("f_prop_part_number", "BRK-001");
    s.set_field_text("f_prop_revision", "B");
    s.set_field_text("f_prop_definition", "Mounting bracket");
    s.set_field_text("f_prop_nomenclature", "Bracket");
    s.set_field_text("f_prop_description", "Holds the sensor");
    s.set_field(
        "f_prop_source",
        FieldValue::Choice {
            options: SourceKind::KEYS,
            selected: SourceKind::Made.index(),
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    s
}

#[test]
fn the_product_tab_of_a_part_keeps_definition_and_source_through_save_and_open() {
    let s = described_part();
    let p = &s.cx.doc.state.properties;
    assert_eq!(p.part_number.as_deref(), Some("BRK-001"));
    assert_eq!(p.revision.as_deref(), Some("B"));
    assert_eq!(p.definition.as_deref(), Some("Mounting bracket"));
    assert_eq!(p.nomenclature.as_deref(), Some("Bracket"));
    assert_eq!(p.source, SourceKind::Made);
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), Some("BRK-001.kpart".into())));
    assert_eq!(t.cx.doc.state.properties, s.cx.doc.state.properties);
    // The dialog shows what was saved.
    assert!(t.run("properties"));
    assert_eq!(t.field_text("f_prop_definition"), "Mounting bracket");
    // One undo step took the whole edit back.
    assert!(s.cx.doc.can_undo());
}

#[test]
fn a_file_written_before_format_87_reads_with_empty_definition_and_unknown_source() {
    let mut s = Session::new();
    assert!(s.opened(HOUSING, Some("Gearbox.kpart".into())));
    assert!(!s.cx.doc.is_modified());
    assert_eq!(s.cx.doc.state.properties.definition, None);
    assert_eq!(s.cx.doc.state.properties.source, SourceKind::Unknown);
    // Nothing of the new members is written until they are used.
    let file: Value = serde_json::from_str(&s.document_text()).unwrap();
    assert!(file["document"]["properties"]["source"].is_null());
}

#[test]
fn the_sample_reads_its_definition_and_source() {
    let mut s = Session::new();
    assert!(s.opened(
        include_str!("../../../kangal-core/tests/samples/definition_and_source.kpart"),
        None
    ));
    let p = &s.cx.doc.state.properties;
    assert_eq!(p.definition.as_deref(), Some("Corpus part"));
    assert_eq!(p.source, SourceKind::Made);
    assert!(!s.cx.doc.is_modified());
    // Written back the same.
    let file: Value = serde_json::from_str(&s.document_text()).unwrap();
    assert_eq!(file["document"]["properties"]["source"], "Made");
}

#[test]
fn save_as_new_document_gives_a_new_id_and_remembers_the_old_one() {
    let mut s = described_part();
    let old = s.cx.doc.meta.id.clone();
    s.saved("/work/BRK-001.kpart".into());
    assert!(s.run("save_as_new"));
    assert_eq!(
        s.cx.file_request.take(),
        Some(FileRequest::Save { location: None })
    );
    // The text the front end stores is already the new document's.
    let text = s.document_text();
    assert_ne!(id_in(&text), old);
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["origin"], old.as_str());
    s.saved("/work/BRK-002.kpart".into());
    assert_eq!(id_in(&s.document_text()), id_in(&text));
    assert_eq!(s.location.as_deref(), Some("/work/BRK-002.kpart"));
}

#[test]
fn a_cancelled_save_as_new_document_keeps_the_old_identity() {
    let mut s = described_part();
    let old = s.cx.doc.meta.id.clone();
    assert!(s.run("save_as_new"));
    s.cx.file_request.take();
    assert_ne!(s.cx.doc.meta.id, old);
    s.file_cancelled();
    assert_eq!(s.cx.doc.meta.id, old);
    assert_eq!(s.cx.doc.meta.origin, None);
}

#[test]
fn plain_save_as_keeps_the_id() {
    let mut s = described_part();
    let old = s.cx.doc.meta.id.clone();
    assert!(s.run("save_as"));
    s.cx.file_request.take();
    s.saved("/work/Other.kpart".into());
    assert_eq!(id_in(&s.document_text()), old);
}

#[test]
fn new_from_makes_an_unsaved_copy_with_a_new_id() {
    let mut s = described_part();
    s.cx.doc.meta.revision = Some(serde_json::json!({"label": "B.2"}));
    let old = s.cx.doc.meta.id.clone();
    let text = s.document_text();
    let mut ws = Workspace::empty();
    assert!(ws.run("new_from"));
    assert_eq!(ws.take_file_request(), Some(FileRequest::NewFrom));
    assert!(ws.opened(&text, Some("/work/BRK-001.kpart".into())));
    let doc = &ws.cx.doc;
    assert_ne!(doc.meta.id, old);
    assert_eq!(doc.meta.origin.as_deref(), Some(old.as_str()));
    assert_eq!(doc.meta.revision, None, "a copy starts without a revision");
    assert_eq!(doc.state.name, "Part1");
    assert!(doc.is_modified(), "it has no file yet");
    assert_eq!(ws.location, None);
    assert_eq!(doc.state.properties.part_number.as_deref(), Some("BRK-001"));
    assert_eq!(doc.state.features.len(), s.cx.doc.state.features.len());
    // The next Open is an ordinary open again.
    assert!(ws.opened(&text, Some("/work/BRK-001.kpart".into())));
    assert_eq!(ws.cx.doc.meta.id, old);
}

/// A template is often kept read-only; what is made from it is not.
#[test]
fn a_copy_of_a_read_only_file_is_editable() {
    let text = described_part().document_text();
    let mut ws = Workspace::empty();
    assert!(ws.run("new_from"));
    ws.take_file_request();
    assert!(ws.opened(&text, Some("/work/BRK-001.kpart".into())));
    ws.open_read_only();
    assert_eq!(ws.read_only(), None);
}

#[test]
fn a_cancelled_new_from_leaves_the_next_open_alone() {
    let text = described_part().document_text();
    let mut ws = Workspace::empty();
    assert!(ws.run("new_from"));
    ws.take_file_request();
    ws.file_cancelled();
    assert!(ws.opened(&text, Some("/work/BRK-001.kpart".into())));
    assert_eq!(ws.location.as_deref(), Some("/work/BRK-001.kpart"));
}

#[test]
fn a_read_only_document_refuses_edits_and_says_why_but_still_measures_and_saves_as() {
    let mut s = Session::new();
    assert!(s.opened(HOUSING, Some("/work/Gearbox.kpart".into())));
    s.set_read_only(Some(READ_ONLY_FILE));
    let features = s.cx.doc.state.features.len();
    for id in ["pad", "pocket", "edge_fillet", "save", "delete", "sketch"] {
        assert!(!s.run(id), "{id}");
        assert_eq!(s.error, Some(READ_ONLY_FILE), "{id}");
        assert_eq!(s.disabled_reason(id), Some(READ_ONLY_FILE), "{id}");
        s.error = None;
    }
    assert_eq!(s.cx.doc.state.features.len(), features);
    assert!(!s.cx.doc.is_modified());
    for id in ["fit_all", "view_iso", "save_as", "export", "properties"] {
        assert!(s.enabled(id), "{id}");
    }
    // Properties opens, but OK refuses to write.
    assert!(s.run("properties"));
    s.set_field_text("f_prop_definition", "Housing");
    s.ok();
    assert_eq!(s.error, Some(READ_ONLY_FILE));
    assert_eq!(s.cx.doc.state.properties.definition, None);
    s.cancel();
}

#[test]
fn saving_a_read_only_document_under_another_name_makes_it_editable() {
    let mut ws = Workspace::empty();
    assert!(ws.opened(HOUSING, Some("/work/Gearbox.kpart".into())));
    ws.open_read_only();
    assert!(!ws.enabled("pad"));
    assert!(ws.run("save_as"));
    ws.take_file_request();
    // Saved where it was: still read-only.
    ws.saved("/work/Gearbox.kpart".into());
    assert!(ws.read_only().is_some());
    ws.saved("/work/Gearbox-2.kpart".into());
    assert_eq!(ws.read_only(), None);
    assert!(ws.enabled("pad"));
}

// ---- Save Management, Send To, Desk and Links on a product ------------------------

use crate::command::FileRequest as Req;
use crate::common::products::{insert, saved_parts, Disk};
use crate::workspace::DocumentId;

const PARTS: [&str; 4] = [
    "/work/parts/Bracket.kpart",
    "/work/parts/Shaft.kpart",
    "/work/parts/Bolt.kpart",
    "/work/parts/Bolt.kpart",
];

fn pick(ws: &mut Workspace, key: &str, row: usize) {
    let rows = ws.list_rows(key).len();
    ws.set_field(
        key,
        FieldValue::List {
            rows,
            selected: Some(row),
        },
    );
}

/// The gearbox-like product: a bracket, a shaft and a bolt used twice,
/// saved as /work/Gearbox.kproduct beside its parts.
fn saved_product(disk: &mut Disk) -> (Workspace, DocumentId) {
    let mut ws = saved_parts(disk);
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    insert(&mut ws, disk, &PARTS);
    disk.save_as.push("/work/Gearbox.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    assert!(!ws.cx.doc.is_modified());
    (ws, p)
}

fn text_of(disk: &Disk, at: &str) -> Value {
    serde_json::from_str(&disk.files[at]).unwrap()
}

#[test]
fn save_management_lists_the_documents_and_saves_a_product_with_its_parts_into_one_new_directory() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    insert(&mut ws, &disk, &PARTS);
    assert!(ws.run("save_management"));
    let rows: Vec<String> = ws
        .list_rows("f_sm_documents")
        .iter()
        .map(|r| ws.list_row_text(r))
        .collect();
    assert_eq!(rows.len(), 4, "{rows:?}");
    assert!(rows[0].contains("Bracket") && rows[0].contains("Unmodified"));
    assert!(
        rows[3].contains("Product1") && rows[3].contains("New"),
        "{rows:?}"
    );
    // The new product defaults to Save As, the untouched parts to Don't save.
    assert!(rows[3].contains("Save As"), "{rows:?}");
    assert!(rows[0].contains("Don't save"), "{rows:?}");
    // Everything goes to /release: Save As on each row, one directory.
    for row in 0..4 {
        pick(&mut ws, "f_sm_documents", row);
        ws.set_field(
            "f_sm_action",
            FieldValue::Choice {
                options: &[],
                selected: 1,
            },
        );
    }
    ws.set_field_text("f_sm_directory", "/release");
    ws.ok();
    assert_eq!(ws.error, None);
    disk.serve(&mut ws);
    for name in [
        "Bracket.kpart",
        "Shaft.kpart",
        "Bolt.kpart",
        "Product1.kproduct",
    ] {
        assert!(
            disk.files.contains_key(&format!("/release/{name}")),
            "{name}"
        );
    }
    // The product points to the parts beside it, by the same ids.
    let product = text_of(&disk, "/release/Product1.kproduct");
    let links = product["document"]["documents"].as_array().unwrap();
    assert_eq!(links.len(), 3);
    for l in links {
        let path = l["path"].as_str().unwrap();
        assert!(!path.contains('/'), "{path}");
        let part = text_of(&disk, &format!("/release/{path}"));
        assert_eq!(part["id"], l["id"]);
    }
    assert_eq!(ws.location.as_deref(), Some("/release/Product1.kproduct"));
}

#[test]
fn propagate_directory_takes_the_folder_of_the_chosen_document() {
    let mut disk = Disk::new();
    let (mut ws, _) = saved_product(&mut disk);
    assert!(ws.run("save_management"));
    pick(&mut ws, "f_sm_documents", 0);
    ws.press("f_sm_propagate");
    assert_eq!(ws.field_text("f_sm_directory"), "/work/parts");
    ws.cancel();
    assert!(ws.cx.files.orders.is_empty());
}

#[test]
fn save_management_with_nothing_to_save_does_nothing() {
    let mut disk = Disk::new();
    let (mut ws, _) = saved_product(&mut disk);
    assert!(ws.run("save_management"));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.take_file_request(), None);
}

#[test]
fn send_to_directory_copies_a_product_with_its_parts_and_rewrites_the_links() {
    let mut disk = Disk::new();
    let (mut ws, _) = saved_product(&mut disk);
    let product_id = ws.cx.doc.meta.id.clone();
    let before = disk.files.clone();
    assert!(ws.run("send_to_directory"));
    let rows: Vec<String> = ws
        .list_rows("f_st_documents")
        .iter()
        .map(|r| ws.list_row_text(r))
        .collect();
    assert_eq!(rows.len(), 4, "the product and its three parts: {rows:?}");
    // Rename the bracket's file.
    pick(&mut ws, "f_st_documents", 1);
    ws.set_field_text("f_st_name", "Bracket-B.kpart");
    ws.set_field_text("f_st_directory", "/ship");
    ws.ok();
    assert_eq!(ws.error, None);
    // The workspace sends them between events.
    disk.serve(&mut ws);
    let said = ws.status_text.as_deref();
    assert_eq!(said, Some("Documents sent to the directory: 4"));
    let mut sent: Vec<&String> = disk
        .files
        .keys()
        .filter(|k| k.starts_with("/ship/"))
        .collect();
    sent.sort();
    assert_eq!(sent.len(), 4, "{sent:?}");
    assert!(disk.files.contains_key("/ship/Bracket-B.kpart"));
    let copy = text_of(&disk, "/ship/Gearbox.kproduct");
    assert_eq!(copy["id"], product_id.as_str(), "ids are kept");
    let paths: Vec<&str> = copy["document"]["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["path"].as_str().unwrap())
        .collect();
    assert!(paths.contains(&"Bracket-B.kpart"), "{paths:?}");
    assert!(paths.iter().all(|p| !p.contains('/')));
    // The open documents and their files did not move.
    for (k, v) in &before {
        assert_eq!(&disk.files[k], v, "{k}");
    }
    assert_eq!(ws.location.as_deref(), Some("/work/Gearbox.kproduct"));
    assert!(!ws.cx.doc.is_modified());
    // The copy opens on its own, away from the originals, with every part found.
    let mut other = Workspace::empty();
    let mut ship = Disk::new();
    for (k, v) in disk.files.iter().filter(|(k, _)| k.starts_with("/ship/")) {
        ship.files.insert(k.clone(), v.clone());
    }
    assert!(other.opened(
        &ship.files["/ship/Gearbox.kproduct"],
        Some("/ship/Gearbox.kproduct".into())
    ));
    ship.serve(&mut other);
    let active = other.active_document().unwrap();
    assert_eq!(other.components(active).len(), 4);
    assert!(other
        .components(active)
        .iter()
        .all(|c| other.component_problem(c.id).is_none()));
}

/// The same product as one packed file, with a name that is not ASCII.
#[test]
fn send_to_directory_packs_a_product_into_one_file() {
    let mut disk = Disk::new();
    let (mut ws, _) = saved_product(&mut disk);
    assert!(ws.run("send_to_directory"));
    pick(&mut ws, "f_st_documents", 1);
    ws.set_field_text("f_st_name", "Dişli Kutusu.kpart");
    ws.set_field_text("f_st_directory", "");
    ws.set_field("f_st_packed", crate::command::FieldValue::Bool(true));
    assert!(!ws.field_enabled("f_st_directory"));
    ws.ok();
    assert_eq!(ws.error, None);
    let Some(Req::Export {
        name,
        extension,
        bytes,
    }) = ws.take_file_request()
    else {
        panic!("no packed file");
    };
    assert_eq!((name.as_str(), extension), ("Gearbox", "zip"));
    let entries = crate::export::zip::read_stored(&bytes).unwrap();
    assert_eq!(entries.len(), 4);
    assert!(entries.iter().any(|e| e.name == "Dişli Kutusu.kpart"));
    let product = &entries[0];
    assert_eq!(product.name, "Gearbox.kproduct");
    let text = std::str::from_utf8(&product.data).unwrap();
    assert!(text.contains("\"path\": \"Dişli Kutusu.kpart\""));
}

#[test]
fn send_to_directory_refuses_an_empty_directory_and_duplicate_names() {
    let mut disk = Disk::new();
    let (mut ws, _) = saved_product(&mut disk);
    assert!(ws.run("send_to_directory"));
    ws.set_field_text("f_st_directory", "");
    ws.ok();
    assert_eq!(ws.error, Some("err_send_to_directory"));
    ws.set_field_text("f_st_directory", "/ship");
    pick(&mut ws, "f_st_documents", 1);
    ws.set_field_text("f_st_name", "Gearbox.kproduct");
    ws.ok();
    assert_eq!(ws.error, Some("err_send_to_duplicate"));
    assert_eq!(ws.take_file_request(), None);
}

#[test]
fn desk_lists_the_link_graph_and_marks_missing_documents() {
    let mut disk = Disk::new();
    let (ws, _) = saved_product(&mut disk);
    drop(ws);
    // The product opened alone: its parts are not on the disk the front end
    // can read, so they are missing.
    let product = disk.files["/work/Gearbox.kproduct"].clone();
    let mut ws = Workspace::empty();
    assert!(ws.opened(&product, Some("/work/Gearbox.kproduct".into())));
    let mut empty = Disk::new();
    empty.serve(&mut ws);
    assert!(ws.run("desk"));
    let rows: Vec<String> = ws
        .list_rows("f_desk_links")
        .iter()
        .map(|r| ws.list_row_text(r))
        .collect();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(rows.iter().all(|r| r.contains("MISSING")), "{rows:?}");
    // Find looks again, now that the parts are there.
    pick(&mut ws, "f_desk_links", 0);
    ws.press("f_desk_find");
    let request = ws.take_file_request();
    assert!(matches!(request, Some(Req::Find { .. })), "{request:?}");
    let mut found = Disk::new();
    found.files = disk.files.clone();
    let name = ws.file_session().cx.doc.state.name.clone();
    assert_eq!(name, "Gearbox");
    // Hand the find request on: the front end reads the candidates.
    if let Some(Req::Find {
        candidates, folder, ..
    }) = request
    {
        let files = &found.files;
        ws.find_with(
            &candidates,
            folder.as_deref(),
            |l| files.get(l).cloned(),
            |f| {
                files
                    .keys()
                    .filter(|k| crate::product::folder_of(k) == Some(f))
                    .cloned()
                    .collect()
            },
        );
    }
    assert!(ws.run("desk"));
    let rows: Vec<String> = ws
        .list_rows("f_desk_links")
        .iter()
        .map(|r| ws.list_row_text(r))
        .collect();
    assert!(rows.iter().any(|r| !r.contains("MISSING")), "{rows:?}");
}

#[test]
fn edit_links_replaces_a_link_with_another_open_document_only_when_the_box_allows_it() {
    let mut disk = Disk::new();
    let (mut ws, p) = saved_product(&mut disk);
    // A second shaft, another document.
    ws.new_document();
    crate::common::products::shaft(&mut ws);
    let other = ws.active_document().unwrap();
    ws.activate_document(p);
    let before: Vec<String> = ws
        .components(p)
        .iter()
        .map(|c| c.instance.clone())
        .collect();
    assert!(ws.run("links"));
    let rows: Vec<String> = ws
        .list_rows("f_desk_links")
        .iter()
        .map(|r| ws.list_row_text(r))
        .collect();
    assert_eq!(rows.len(), 3);
    let shaft_row = rows.iter().position(|r| r.contains("Shaft")).unwrap();
    pick(&mut ws, "f_desk_links", shaft_row);
    let open: Vec<_> = ws
        .list_rows("f_desk_with")
        .iter()
        .map(|r| ws.list_row_text(r))
        .collect();
    let with = ws.documents().iter().position(|d| d.id == other).unwrap();
    assert_eq!(open.len(), ws.documents().len());
    pick(&mut ws, "f_desk_with", with);
    ws.press("f_desk_replace");
    assert_eq!(ws.error, Some("err_desk_replace_id"), "this is refused");
    ws.set_field("f_desk_different", FieldValue::Bool(true));
    ws.press("f_desk_replace");
    assert_eq!(ws.error, None);
    ws.take_file_request();
    let other_id = ws.document(other).unwrap().cx.doc.meta.id.clone();
    let links = &ws.cx.doc.product().unwrap().documents;
    assert!(links.iter().any(|l| l.id == other_id));
    assert_eq!(links.len(), 3);
    assert_eq!(ws.components(p).len(), before.len());
    assert!(ws.cx.doc.is_modified());
    // One undo step puts the old link back.
    assert!(ws.run("undo"));
    assert!(!ws
        .cx
        .doc
        .product()
        .unwrap()
        .documents
        .iter()
        .any(|l| l.id == other_id));
}

#[test]
fn saving_an_unchanged_model_twice_hashes_the_same_and_a_change_does_not() {
    use crate::content_hash::file_content_hash;
    let mut s = Session::new();
    let hash = |s: &Session| {
        let file: Value = serde_json::from_str(&s.document_text()).unwrap();
        file_content_hash(&file).unwrap()
    };
    s.saved("/a.kpart".into());
    let first = hash(&s);
    s.saved("/elsewhere/a.kpart".into());
    assert_eq!(hash(&s), first);
    s.cx.doc.state.properties.part_number = Some("X-1".into());
    assert_ne!(hash(&s), first);
}

#[test]
fn a_read_only_document_refuses_edits_that_are_no_commands() {
    let mut s = Session::new();
    assert!(s.opened(HOUSING, Some("/work/Gearbox.kpart".into())));
    s.set_read_only(Some(READ_ONLY_FILE));
    let before = s.cx.doc.state.clone();
    // A double click on every feature opens no definition and says why.
    let ids: Vec<_> = before.features.iter().map(|f| f.id).collect();
    for id in ids {
        s.error = None;
        s.activate(id);
        assert_eq!(s.active_id(), None);
        assert_eq!(s.cx.active_sketch, None);
        assert_eq!(s.error, Some(READ_ONLY_FILE));
    }
    let made = s.add_parameter(crate::params::ParamKind::Length, Some("Width"), Some("3"));
    assert!(made.is_err());
    assert!(s.cx.doc.state == before && !s.cx.doc.is_modified());
}

#[test]
fn save_management_saves_a_row_as_a_new_document() {
    let mut disk = Disk::new();
    let (mut ws, _) = saved_product(&mut disk);
    let id = |disk: &Disk, at: &str| text_of(disk, at)["id"].as_str().unwrap().to_owned();
    let old = id(&disk, "/work/parts/Shaft.kpart");
    assert!(ws.run("save_management"));
    let rows = ws.list_rows("f_sm_documents");
    let shaft = rows
        .iter()
        .position(|r| ws.list_row_text(r).starts_with("Shaft\t"))
        .unwrap();
    assert_eq!(ws.list_columns("f_sm_documents").len(), 4);
    pick(&mut ws, "f_sm_documents", shaft);
    ws.set_field(
        "f_sm_action",
        FieldValue::Choice {
            options: &["", "", "", ""],
            selected: 3,
        },
    );
    ws.set_field_text("f_sm_name", "Shaft-long.kpart");
    ws.set_field_text("f_sm_directory", "/work/parts");
    ws.ok();
    assert_eq!(ws.error, None);
    disk.serve(&mut ws);
    let new = text_of(&disk, "/work/parts/Shaft-long.kpart");
    assert_ne!(new["id"].as_str(), Some(old.as_str()));
    assert_eq!(new["origin"].as_str(), Some(old.as_str()));
    assert_eq!(id(&disk, "/work/parts/Shaft.kpart"), old, "it stays");
}

#[test]
fn send_to_directory_takes_the_documents_along_that_were_not_open() {
    let mut disk = Disk::new();
    let (ws, _) = saved_product(&mut disk);
    drop(ws);
    // The parts are away while the product is opened, and come back.
    let product = disk.files["/work/Gearbox.kproduct"].clone();
    let mut ws = Workspace::empty();
    assert!(ws.opened(&product, Some("/work/Gearbox.kproduct".into())));
    Disk::new().serve(&mut ws);
    assert!(ws.run("send_to_directory"));
    assert_eq!(ws.list_rows("f_st_documents").len(), 1);
    ws.set_field_text("f_st_name", "Box.kproduct");
    ws.press("f_st_find");
    disk.serve(&mut ws);
    assert_eq!(ws.active_id(), Some("send_to_directory"));
    let rows = ws.list_rows("f_st_documents");
    assert_eq!(rows.len(), 4);
    assert!(ws.list_row_text(&rows[0]).ends_with("Box.kproduct"));
    ws.set_field_text("f_st_directory", "/ship");
    ws.ok();
    assert_eq!(ws.error, None);
    disk.serve(&mut ws);
    assert!(disk.files.contains_key("/ship/Shaft.kpart"));
    assert!(disk.files.contains_key("/ship/Box.kproduct"));
}

#[test]
fn parts_on_another_server_wait_for_update() {
    let mut disk = Disk::new();
    let (ws, _) = saved_product(&mut disk);
    drop(ws);
    // The shaft lies on a server the product was not opened from.
    let mut product = text_of(&disk, "/work/Gearbox.kproduct");
    let links = product["document"]["documents"].as_array_mut().unwrap();
    let shaft = links.iter_mut().find(|l| l["name"] == "Shaft").unwrap();
    shaft["path"] = "//server/parts/Shaft.kpart".into();
    let part = disk.files.remove("/work/parts/Shaft.kpart").unwrap();
    disk.files.insert("//server/parts/Shaft.kpart".into(), part);
    let mut ws = Workspace::empty();
    assert!(ws.opened(&product.to_string(), Some("/work/Gearbox.kproduct".into())));
    let p = ws.active_document().unwrap();
    let open = |ws: &Workspace| ws.documents().len();
    disk.serve(&mut ws);
    assert_eq!(ws.document(p).unwrap().notice, Some("note_part_waiting"));
    assert_eq!(open(&ws), 3, "the product, the bracket and the bolt");
    // The user asks.
    assert!(ws.enabled("update"));
    assert!(ws.run("update"));
    disk.serve(&mut ws);
    assert_eq!(open(&ws), 4);
}
