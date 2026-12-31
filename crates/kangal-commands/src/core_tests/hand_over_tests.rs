// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is said of a page of a product, with the texts of the modules.

use crate::export::page;
use crate::workspace::hand_over::page_note;

#[test]
fn a_page_that_opens_slowly_is_told_beside_what_else_there_is_to_say() {
    assert_eq!(page_note(None, page::LARGE), None);
    let large = page_note(None, 120_000_000);
    assert_eq!(large, Some(("note_export_page_large", "120".into())));
    let both = page_note(Some(("note_absent", "Pin.1".into())), 120_000_000).unwrap();
    assert_eq!(both.0, "note_absent");
    assert!(both.1.starts_with("Pin.1. "), "{both:?}");
}
