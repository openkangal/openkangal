// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI test of File > Properties: the dialog comes from the generic dialog
//! code and shows the document's identity.

use super::tests::{harness, menu, press};
use egui_kittest::kittest::Queryable as _;

#[test]
fn properties_from_the_file_menu_shows_the_document() {
    let mut h = harness();
    let id = h.state().session.cx.doc.meta.id.clone();
    menu(&mut h, "File", "Properties...");
    assert_eq!(h.state().session.active_id(), Some("properties"));
    h.get_by_label("Document Properties");
    h.get_by_label("Document id");
    h.get_by_label(id.as_str());
    h.get_by_label(format!("kpart, version {}", kangal_core::doc::FORMAT_VERSION).as_str());
    h.get_by_label("Written by");
    h.get_by_label("Part number");
    assert!(!h.state().session.cx.doc.is_modified());
    // The dialog settles its height (custom properties, material) over
    // a few frames; the footer is clicked where it ends up.
    h.run_steps(5);
    press(&mut h, "OK");
    assert_eq!(
        h.state().session.active_id(),
        None,
        "{:?}",
        h.state().session.error
    );
}
