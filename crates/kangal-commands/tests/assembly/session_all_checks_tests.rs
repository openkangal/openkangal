// SPDX-License-Identifier: AGPL-3.0-or-later
//! All Checks (docs/design/check-list.md) in a product.

use super::asm_values_and_numbering_tests::{jaw, product};
use crate::command::{FieldValue, SelItem};
use crate::params::{CheckKind, ParamKind};
use crate::product::view_id;
use crate::session::Session;

const LIST: &str = "f_chk_list";

/// A jaw whose wall is thinner than its check allows.
fn thin_jaw(s: &mut Session) {
    jaw(s);
    let doc = &mut s.cx.doc;
    doc.add_user_param(ParamKind::Length, Some("Wall"), 2.0)
        .unwrap();
    for text in ["Wall >= 3mm", "Wall <= 9mm"] {
        doc.set_check(None, CheckKind::Warning, text, "").unwrap();
    }
}

#[test]
fn a_product_lists_the_broken_checks_of_its_parts() {
    let (mut ws, _, ids) = product(&[("Jaw", thin_jaw)], &["Jaw", "Jaw"]);
    assert!(ws.run("know_all_checks"));
    // The part counts once, though it stands there twice.
    let rows = ws.list_rows(LIST);
    assert_eq!(rows.len(), 1);
    let text = rows[0].text.clone().unwrap();
    assert!(
        text.contains("Jaw") && text.contains("Wall = 2 mm"),
        "{text}"
    );

    let selected = Some(0);
    ws.set_field(LIST, FieldValue::List { rows: 1, selected });
    let both: Vec<_> = ids
        .iter()
        .map(|c| SelItem::Feature(view_id(*c, 0)))
        .collect();
    assert_eq!(ws.cx.selection, both);
}
