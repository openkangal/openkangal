// SPDX-License-Identifier: AGPL-3.0-or-later
//! All Checks (docs/design/check-list.md) in a part.

use crate::command::{FieldValue, SelItem};
use crate::common::products::{pad, rectangle};
use crate::params::{CheckKind, ParamKind};
use crate::session::Session;
use glam::DVec2;

const LIST: &str = "f_chk_list";

/// A plate as thick as its parameter Wall, 2, with three checks.
fn plate() -> Session {
    let mut s = Session::new();
    pad(
        &mut s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(40.0, 20.0)),
        2.0,
    );
    let doc = &mut s.cx.doc;
    for (name, value) in [("Wall", 2.0), ("Width", 40.0)] {
        doc.add_user_param(ParamKind::Length, Some(name), value)
            .unwrap();
    }
    let rows = doc.param_rows();
    let length = |r: &&crate::params::ParamRow| {
        r.name.contains("Pad.1") && r.kind == ParamKind::Length && r.value == 2.0
    };
    let target = rows.iter().find(length).unwrap().target.clone();
    doc.set_formula(&target, "Wall").unwrap();
    for (text, said) in [
        ("Width <= 50mm", "Too wide"),
        ("Wall >= 3mm", "Too thin"),
        ("Width > Wall", ""),
    ] {
        doc.set_check(None, CheckKind::Warning, text, said).unwrap();
    }
    s
}

fn select(s: &mut Session, row: usize) {
    let rows = s.list_rows(LIST).len();
    let selected = Some(row);
    s.set_field(LIST, FieldValue::List { rows, selected });
}

#[test]
fn three_checks_with_one_broken_give_one_row() {
    let mut s = plate();
    assert!(s.run("know_all_checks"));
    let rows = s.list_rows(LIST);
    assert_eq!(rows.len(), 1);
    let text = rows[0].text.clone().unwrap();
    for part in ["Violated", "Check.2", "Wall = 2 mm", "Too thin"] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert_eq!(
        s.field_text("f_chk_sum"),
        "1 violated, 0 that cannot be evaluated, 2 satisfied"
    );

    // Its place: the pad that takes the wall.
    select(&mut s, 0);
    let pad = s.cx.doc.state.features.last().unwrap().id;
    assert_eq!(s.cx.selection, vec![SelItem::Feature(pad)]);

    s.set_field("f_chk_all", FieldValue::Bool(true));
    let rows = s.list_rows(LIST);
    assert_eq!(rows.len(), 3);
    assert!(rows[0].text.as_ref().unwrap().contains("Check.2"));
}
