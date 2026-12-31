// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part closed while a product shows it (docs/design/assembly.md, "Save
//! Management"): it stays for the product, and is not read from its file again.

use super::asm_tools_tests::product;
use super::constraint_tests::bracket;
use crate::common::products::{bolt, Disk};
use crate::doc::FeatureId;
use crate::session::Session;
use crate::workspace::assembly::Status;
use crate::workspace::put_away::Closed;
use crate::workspace::{CloseRefusal, DocumentId, Workspace};

/// A bracket and a bolt in a product, all saved; the product is active.
fn saved() -> (Workspace, Disk, DocumentId) {
    let parts: &[(&str, fn(&mut Session))] = &[("Bracket", bracket), ("Bolt", bolt)];
    let (mut ws, mut disk, p, _) = product(parts, &["Bracket", "Bolt"]);
    disk.save_as.push("/work/parts/Frame.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    ws.activate_document(p);
    (ws, disk, p)
}

/// The document of the first component.
fn part(ws: &Workspace, p: DocumentId) -> DocumentId {
    ws.components(p)[0].document.expect("it is open")
}

#[test]
fn a_part_a_product_shows_stays_for_it_and_goes_with_it() {
    let (mut ws, _disk, p) = saved();
    let name = ws.document(p).unwrap().cx.doc.state.name.clone();
    let open = ws.documents().len();
    for d in ws.documents().iter().filter(|d| d.id != p) {
        let kept = ws.put_away(d.id, true);
        assert_eq!(kept, Ok(Closed::KeptFor(name.clone())));
    }
    ws.sync_products();
    // Nothing is looked for, and the product is as it was.
    assert_eq!(ws.take_file_request(), None);
    assert_eq!(ws.documents().len(), open);
    assert!(ws.components(p).iter().all(|c| c.status == Status::Loaded));
    // The product closed, nothing is left.
    assert_eq!(ws.put_away(p, false), Ok(Closed::Gone));
    assert!(!ws.has_document());
    assert_eq!(ws.put_away(p, false), Err(CloseRefusal::Unknown));
}

#[test]
fn close_on_a_part_goes_back_to_the_product_that_shows_it() {
    let (mut ws, _disk, p) = saved();
    let part = part(&ws, p);
    ws.activate_document(part);
    assert!(ws.run("close"));
    assert_eq!(ws.active_document(), Some(p));
    let said = ws.status_text.clone().unwrap_or_default();
    assert!(said.contains("stays loaded"), "{said}");
}

/// Changes thrown away: the part is as its file has it again.
#[test]
fn a_changed_part_is_refused_or_read_again() {
    let (mut ws, mut disk, p) = saved();
    let part = part(&ws, p);
    let features = |ws: &Workspace, d: DocumentId| {
        let part = ws.document(d).expect("it is open");
        part.cx.doc.state.features.len()
    };
    let saved = features(&ws, part);
    ws.activate_document(part);
    ws.click_empty();
    assert!(ws.run("sketch"));
    ws.click(FeatureId(1), false);
    assert!(ws.run("exit_sketch"));
    assert!(ws.cx.doc.is_modified() && features(&ws, part) > saved);
    ws.activate_document(p);
    assert_eq!(ws.put_away(part, false), Err(CloseRefusal::Modified));
    assert_eq!(ws.put_away(part, true), Ok(Closed::Gone));
    ws.sync_products();
    disk.serve(&mut ws);
    let again = ws.components(p)[0].document.expect("read again");
    assert_ne!(again, part);
    assert_eq!(features(&ws, again), saved);
}
