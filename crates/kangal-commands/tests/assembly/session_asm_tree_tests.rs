// SPDX-License-Identifier: AGPL-3.0-or-later
//! Picks for a constraint (docs/design/assembly.md "What a click takes",
//! "The tree while a command runs", "Creation modes"): refused elements say
//! why at the click, a constraint not made is told, planes are picked in
//! the tree, a cover is hidden while the dialog waits, and Chain and Stack
//! keep the dialog open.

use super::asm_flexible_tests::{fix, fixture, update, Fixture};
use super::constraint_tests::{face, pick, plane, state};
use crate::command::FieldValue;
use crate::naming::SubRef;
use crate::product::view_id;
use crate::workspace::assembly::ProductRow;
use glam::DVec3;

/// The row of a plane named `name` of the part below component `c`.
fn plane_row(f: &Fixture, c: u64, name: &str) -> ProductRow {
    f.ws.product_tree()
        .into_iter()
        .find(|r| r.component == Some(c) && r.path.is_empty() && r.text == name)
        .unwrap_or_else(|| panic!("no row {name}"))
}

fn creation(f: &mut Fixture, selected: usize) {
    f.ws.set_field(
        "f_asm_creation_mode",
        FieldValue::Choice {
            options: &[],
            selected,
        },
    );
}

#[test]
fn a_contact_refuses_an_edge_at_the_click_and_tells_when_it_was_not_made() {
    let mut f = fixture();
    f.ws.click_empty();
    assert!(f.ws.run("asm_contact"));
    let (cover, _) = face(&f.ws, f.cover, plane(-DVec3::Z, 0.0));
    f.ws.click_sub(cover, SubRef::Edge(0), false);
    assert!(f.ws.error.is_some(), "an edge has no contact");
    let bottom = face(&f.ws, f.cover, plane(-DVec3::Z, 0.0));
    pick(&mut f.ws, bottom);
    // Another command starts: the dialog closes without a constraint.
    assert!(f.ws.run("asm_offset"));
    assert_eq!(f.ws.status_note, Some("note_asm_not_made"));
    f.ws.cancel();
}

#[test]
fn a_plane_of_a_part_is_picked_in_the_tree() {
    let mut f = fixture();
    f.ws.click_empty();
    let table = plane_row(&f, f.table, "yz plane").element().unwrap();
    assert!(!f.ws.pick_element(&table), "no command waits for it");
    assert!(f.ws.run("asm_offset"));
    let cover = plane_row(&f, f.cover, "yz plane").element().unwrap();
    assert!(f.ws.pick_element(&cover));
    assert!(f.ws.pick_element(&table));
    f.ws.set_field("f_asm_offset", FieldValue::Length(40.0));
    f.ws.ok();
    assert!(f.ws.error.is_none(), "{:?}", f.ws.error);
    update(&mut f.ws);
    assert_eq!(state(&f.ws, f.product, "Offset.1"), "satisfied");
    let p = f.ws.cx.doc.product().unwrap();
    let x = p.world(f.cover).unwrap().translation.x;
    assert!((x.abs() - 40.0).abs() < 1e-6, "{x}");
}

#[test]
fn hiding_the_housing_keeps_the_constraint_dialog_and_its_picks() {
    let mut f = fixture();
    f.ws.click_empty();
    assert!(f.ws.run("asm_contact"));
    let vice = face(&f.ws, f.vice, plane(-DVec3::Z, 10.0));
    pick(&mut f.ws, vice);
    assert!(f.ws.hide_show_components(&[f.cover]));
    f.ws.sync_products();
    assert_eq!(f.ws.active_id(), Some("asm_contact"));
    let shown = |f: &Fixture| {
        let v = f.ws.visible();
        v.solids
            .iter()
            .any(|s| crate::product::component_of(s.feature) == f.cover)
    };
    assert!(!shown(&f), "the cover is not drawn");
    let table = face(&f.ws, f.table, plane(DVec3::Z, 10.0));
    pick(&mut f.ws, table);
    f.ws.ok();
    assert!(f.ws.error.is_none(), "{:?}", f.ws.error);
    assert_eq!(state(&f.ws, f.product, "Contact.1"), "satisfied");
    // The command on the selection shows it again.
    f.ws.click_empty();
    f.ws.click(view_id(f.cover, 0), false);
    assert!(f.ws.run("hide_show"));
    f.ws.sync_products();
    assert!(shown(&f));
}

#[test]
fn chain_and_stack_keep_the_dialog_open() {
    let mut f = fixture();
    fix(&mut f.ws, f.vice);
    let table = face(&f.ws, f.table, plane(-DVec3::X, 0.0));
    let cover = face(&f.ws, f.cover, plane(-DVec3::X, 0.0));
    let vice = face(&f.ws, f.vice, plane(-DVec3::X, 0.0));
    f.ws.click_empty();
    assert!(f.ws.run("asm_offset"));
    creation(&mut f, 1);
    pick(&mut f.ws, table);
    pick(&mut f.ws, cover);
    f.ws.ok();
    assert_eq!(f.ws.active_id(), Some("asm_offset"), "Chain goes on");
    pick(&mut f.ws, vice);
    creation(&mut f, 2);
    f.ws.ok();
    let k = f.ws.cx.doc.product().unwrap().constraints.clone();
    let last = k.last().unwrap();
    assert_eq!(last.elements[0].component, f.cover, "from the last one");
    assert_eq!(last.elements[1].component, f.vice);
    // Stack: the first stays.
    pick(&mut f.ws, table);
    f.ws.ok();
    let p = f.ws.cx.doc.product().unwrap();
    assert_eq!(p.constraints.last().unwrap().elements[0].component, f.cover);
    assert_eq!(p.constraints.len(), k.len() + 1);
    f.ws.cancel();
    assert_ne!(f.ws.status_note, Some("note_asm_not_made"));
}
