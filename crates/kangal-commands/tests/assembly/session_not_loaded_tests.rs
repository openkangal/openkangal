// SPDX-License-Identifier: AGPL-3.0-or-later
//! Components whose documents are not there when a product opens
//! (docs/design/assembly.md, "Finding the documents"): the reader is told
//! which and why, they keep their places and constraints, and Replace
//! Component gives them the new document.

use super::asm_tools_tests::{bolt_in_hole, centre, fix, near, product, update};
use super::constraint_tests::{bracket, state};
use crate::command::FileRequest;
use crate::common::products::{bolt, shaft, Disk};
use crate::product::view_id;
use crate::session::Session;
use crate::workspace::assembly::RowKind;
use crate::workspace::Workspace;

const PRODUCT: &str = "/work/parts/Frame.kproduct";
const BOLT: &str = "/work/parts/Bolt.kpart";

#[test]
fn a_component_whose_file_was_made_anew_is_told_and_taken_by_replace_component() {
    let (mut ws, mut disk, p, ids) = product(
        &[
            ("Bracket", bracket as fn(&mut Session)),
            ("Bolt", bolt),
            ("Shaft", shaft),
        ],
        &["Bracket", "Bolt", "Shaft"],
    );
    fix(&mut ws, ids[0]);
    bolt_in_hole(&mut ws, ids[0], ids[1], 10.0);
    update(&mut ws);
    let at = centre(&ws, ids[1]);
    assert!(ws.not_loaded(p).is_empty());
    assert_eq!(ws.not_loaded_text(), None);
    let old = ws.components(p)[1].document_id.clone().unwrap();
    disk.save_as.push(PRODUCT.into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);

    // Another document under the bolt's name; the shaft's file is gone.
    let new = "0b0e7c1a-5a0f-4c1e-9d53-8f6f2d1c7a11";
    let text = disk.files[BOLT].replace(&old, new);
    assert_ne!(text, disk.files[BOLT]);
    disk.files.insert(BOLT.into(), text.clone());
    disk.files.remove("/work/parts/Shaft.kpart");

    let mut ws = Workspace::empty();
    let file = disk.files[PRODUCT].clone();
    assert!(ws.opened(&file, Some(PRODUCT.into())));
    disk.serve(&mut ws);
    let p = ws.active_document().unwrap();
    let away = ws.not_loaded(p);
    let told: Vec<(&str, Option<&str>)> = away
        .iter()
        .map(|n| (n.instance.as_str(), n.other.as_deref()))
        .collect();
    assert_eq!(told, [("Bolt.1", Some(BOLT)), ("Shaft.1", None)]);
    let line = ws.not_loaded_text().unwrap();
    assert!(line.contains("Bolt.1 (another document"), "{line}");
    assert!(line.contains("Shaft.1 (no file)"), "{line}");
    assert!(line.contains("Replace Component"), "{line}");
    // In the tree at the component.
    let problem = ws.component_problem(away[0].component).unwrap();
    assert!(problem.contains(BOLT), "{problem}");
    assert!(problem.contains("Replace Component"), "{problem}");
    let rows = ws.product_tree();
    let wrong: Vec<_> = rows.iter().filter(|r| r.problem.is_some()).collect();
    let part = |r: &&&crate::workspace::assembly::ProductRow| r.component.is_some();
    let constraint =
        |r: &&&crate::workspace::assembly::ProductRow| matches!(r.kind, RowKind::Constraint { .. });
    // The two of the bolt and the constraints that lead to it.
    assert_eq!(wrong.iter().filter(part).count(), 2);
    assert_eq!(wrong.iter().filter(constraint).count(), 2);

    // Its place and its constraints are kept, also by an update.
    let placed = ws.components(p)[1].placement;
    let names: Vec<String> = ws.constraints(p).into_iter().map(|k| k.name).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    ws.run("asm_update");
    ws.error = None;
    ws.sync_products();
    assert_eq!(ws.components(p)[1].placement, placed);

    // Replace Component takes the document that is there now.
    ws.click_empty();
    ws.click(view_id(ids[1], 0), false);
    assert!(ws.run("asm_replace_component"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.take_file_request(), Some(FileRequest::OpenComponents));
    assert_eq!(ws.component_files(vec![(text, Some(BOLT.into()))]), 1);
    assert_eq!(ws.components(p)[1].document_id.as_deref(), Some(new));
    assert!(near(centre(&ws, ids[1]), at));
    for name in &names {
        assert_ne!(state(&ws, p, name), "broken", "{name}");
    }
    let away = ws.not_loaded(p);
    assert_eq!(away.len(), 1);
    assert_eq!(away[0].instance, "Shaft.1");
}

/// Two bolts and a shaft, whose files were made anew under their old names,
/// take the new documents with one command: no file is chosen.
#[test]
fn one_command_takes_the_documents_found() {
    const SHAFT: &str = "/work/parts/Shaft.kpart";
    let (mut ws, mut disk, p, ids) = product(
        &[
            ("Bracket", bracket as fn(&mut Session)),
            ("Bolt", bolt),
            ("Shaft", shaft),
        ],
        &["Bracket", "Bolt", "Shaft", "Bolt"],
    );
    let own = ws.components(p);
    let old = |i: usize| own[i].document_id.clone().unwrap();
    let (old_bolt, old_shaft) = (old(1), old(2));
    disk.save_as.push(PRODUCT.into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    let mut anew = |at: &str, old: &str, new: &str| {
        let text = disk.files[at].replace(old, new);
        disk.files.insert(at.into(), text);
    };
    let bolt_now = "0b0e7c1a-5a0f-4c1e-9d53-8f6f2d1c7a11";
    let shaft_now = "0b0e7c1a-5a0f-4c1e-9d53-8f6f2d1c7a12";
    anew(BOLT, &old_bolt, bolt_now);
    anew(SHAFT, &old_shaft, shaft_now);

    let mut ws = Workspace::empty();
    let file = disk.files[PRODUCT].clone();
    assert!(ws.opened(&file, Some(PRODUCT.into())));
    disk.serve(&mut ws);
    let p = ws.active_document().unwrap();
    assert_eq!(ws.not_loaded(p).len(), 3);
    let document = |ws: &Workspace, i: usize| ws.components(p)[i].document_id.clone().unwrap();

    // A file that is gone since leaves its component as it was.
    let away = disk.files.remove(SHAFT).unwrap();
    ws.click_empty();
    ws.click(view_id(ids[2], 0), false);
    assert!(ws.run("asm_take_found"));
    disk.serve(&mut ws);
    assert_eq!(ws.notice, Some("err_asm_take_gone"));
    ws.notice = None;
    assert_eq!(document(&ws, 2), old_shaft);
    disk.files.insert(SHAFT.into(), away);

    // One bolt selected: both, which are the same document, and no shaft.
    ws.click(view_id(ids[1], 0), false);
    assert!(ws.run("asm_take_found"));
    disk.serve(&mut ws);
    assert_eq!(ws.notice, None);
    let now = [1, 2, 3].map(|i| document(&ws, i));
    assert_eq!(now, [bolt_now, &old_shaft, bolt_now]);
    // Nothing selected: what is left.
    ws.click_empty();
    assert!(ws.run("asm_take_found"));
    disk.serve(&mut ws);
    assert_eq!(document(&ws, 2), shaft_now);
    assert!(ws.not_loaded(p).is_empty());
    assert!(!ws.enabled("asm_take_found"));
    assert!(ws.run("undo"));
    assert_eq!(document(&ws, 2), old_shaft);
}

/// The bolt went into a folder below, and an older state of it lies in
/// another: neither is taken, both are named; the one opened is it. Copies
/// that are the same are no question.
#[test]
fn of_two_files_that_hold_a_document_and_differ_none_is_taken() {
    let (mut ws, mut disk, _, _) = product(
        &[("Bracket", bracket as fn(&mut Session)), ("Bolt", bolt)],
        &["Bracket", "Bolt"],
    );
    disk.save_as.push(PRODUCT.into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    let (new, old) = ("/work/parts/bolts/Bolt.kpart", "/work/parts/old/Bolt.kpart");
    let text = disk.files.remove(BOLT).unwrap();
    disk.files.insert(new.into(), text.clone());
    disk.files.insert(old.into(), text.clone());
    let open = |disk: &mut Disk| {
        let mut ws = Workspace::empty();
        let file = disk.files[PRODUCT].clone();
        assert!(ws.opened(&file, Some(PRODUCT.into())));
        disk.serve(&mut ws);
        ws
    };
    let same = open(&mut disk);
    assert!(same.not_loaded(same.active_document().unwrap()).is_empty());

    disk.files.insert(old.into(), format!("{text}\n"));
    let mut ws = open(&mut disk);
    let p = ws.active_document().unwrap();
    let away = ws.not_loaded(p);
    assert_eq!(away.len(), 1, "{away:?}");
    assert_eq!(away[0].several, [new, old]);
    let line = ws.not_loaded_text().unwrap();
    assert!(line.contains("Bolt.1 (several files"), "{line}");
    let problem = ws.component_problem(away[0].component).unwrap();
    assert!(problem.contains(new) && problem.contains(old), "{problem}");
    assert!(ws.opened(&text, Some(new.into())));
    assert!(ws.activate_document(p));
    ws.sync_products();
    assert!(ws.not_loaded(p).is_empty());
}
