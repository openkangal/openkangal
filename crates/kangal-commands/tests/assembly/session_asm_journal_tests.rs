// SPDX-License-Identifier: AGPL-3.0-or-later
//! Undo and journal of a product (docs/design/assembly.md "Undo and
//! journal"): a component put into the document of a sub-product from the
//! product above is undone with it, and what was done in a product is
//! replayed from its journal.

use super::asm_flexible_tests::fixture;
use super::constraint_tests::{constrain, face, plane};
use crate::product::view_id;
use glam::DVec3;

#[test]
fn undo_takes_back_the_component_put_into_the_vice() {
    let mut f = fixture();
    let count = |f: &super::asm_flexible_tests::Fixture| f.ws.components(f.vice_doc).len();
    f.ws.click_empty();
    f.ws.click(view_id(f.vice, 0), false);
    assert!(f.ws.run("asm_new_component"));
    assert!(f.ws.error.is_none(), "{:?}", f.ws.error);
    assert_eq!(count(&f), 4, "it is in the vice's document");
    assert!(f.ws.run("undo"));
    assert_eq!(count(&f), 3);
    assert!(f.ws.run("redo"));
    assert_eq!(count(&f), 4);
    // Undone from the vice's own window as well.
    assert!(f.ws.activate_document(f.vice_doc));
    assert!(f.ws.run("undo"));
    assert_eq!(count(&f), 3);
    // A newer change there: the fixture's undo leaves it alone.
    assert!(f.ws.run("redo"));
    f.ws.click_empty();
    f.ws.click(view_id(f.inside[1], 0), false);
    assert!(f.ws.run("delete"));
    assert!(f.ws.activate_document(f.product));
    f.ws.run("undo");
    assert_eq!(count(&f), 3, "the jaw deleted, the new component there");
}

#[test]
fn a_product_is_built_again_from_its_journal() {
    let mut f = fixture();
    let bottom = face(&f.ws, f.cover, plane(-DVec3::Z, 0.0));
    let top = face(&f.ws, f.table, plane(DVec3::Z, 10.0));
    constrain(&mut f.ws, "asm_contact", bottom, top, &[]);
    assert!(f.ws.run("asm_update"));
    f.ws.sync_products();
    assert!(f.ws.hide_show_components(&[f.cover]));
    f.ws.sync_products();
    let wanted = f.ws.cx.doc.product().unwrap().clone();
    let text = f.ws.journal().text();
    // On a new product, with the same documents open.
    assert!(f.ws.run("new_product"));
    let result = f.ws.run_macro(&text).expect("a journal");
    assert!(result.failure.is_none(), "{:?}", result.failure);
    let made = f.ws.cx.doc.product().unwrap();
    assert_eq!(made.components, wanted.components);
    assert_eq!(made.constraints, wanted.constraints);
}
