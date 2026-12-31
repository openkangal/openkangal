// SPDX-License-Identifier: AGPL-3.0-or-later
//! Versions of a product: what a version sets, comes from and keeps.

use super::{Cell, Column, Refusal, FIRST};
use crate::doc::Document;
use crate::params::{ParamKind, ParamRef};
use crate::product::{read, to_json_at, ComponentId, Link, LinkKind, Placement};
use crate::variant::Which;
use glam::DVec3;

fn link(name: &str) -> Link {
    Link {
        id: name.to_lowercase(),
        kind: LinkKind::Part,
        name: name.into(),
        part_number: None,
        path: None,
        revision: None,
        extra: Default::default(),
    }
}

/// A body, two bars and a cover that is off.
fn vice() -> (Document, Vec<ComponentId>) {
    let mut doc = Document::new_product("Vice".into());
    let p = doc.product_mut().unwrap();
    let ids: Vec<ComponentId> = ["Body", "Bar", "Bar", "Cover"]
        .iter()
        .map(|n| {
            p.insert_document(None, link(n), Placement::IDENTITY)
                .unwrap()
        })
        .collect();
    p.component_mut(ids[3]).unwrap().off = true;
    (doc, ids)
}

fn row(row: u64, name: &str) -> Which {
    Which::Row {
        table: crate::params::ParamId(1),
        row,
        name: name.into(),
    }
}

fn off(doc: &Document, c: ComponentId) -> bool {
    doc.product().unwrap().component(c).unwrap().off
}

fn at(doc: &Document, c: ComponentId) -> Placement {
    doc.product().unwrap().component(c).unwrap().placement
}

fn move_to(doc: &mut Document, c: ComponentId, x: f64) {
    let c = doc.product_mut().unwrap().component_mut(c).unwrap();
    c.placement = Placement::translation(DVec3::new(x, 0.1, 1.0 / 3.0));
}

#[test]
fn a_version_takes_what_it_does_not_say_from_the_one_it_comes_from() {
    let (mut doc, ids) = vice();
    let open = doc.add_version("Open").unwrap();
    let first = doc.versions().unwrap().list[0].clone();
    assert_eq!((first.id, first.name.as_str()), (1, FIRST));
    doc.set_version_cell(
        1,
        Cell::On {
            component: ids[3],
            on: false,
        },
    )
    .unwrap();
    doc.choose_version(open);
    let long = doc.add_version("Long").unwrap();
    let on = Cell::On {
        component: ids[3],
        on: true,
    };
    doc.set_version_cell(long, on.clone()).unwrap();
    let v = doc.versions().unwrap();
    assert_eq!(v.version(long).unwrap().parent, Some(open));
    assert_eq!(v.cell(long, &Column::On(ids[3])), Some(&on));
    assert_ne!(v.cell(open, &Column::On(ids[3])), Some(&on));
    assert!(off(&doc, ids[3]), "Open is shown");
    doc.choose_version(long);
    assert!(!off(&doc, ids[3]));
    doc.choose_version(1);
    assert!(off(&doc, ids[3]));
}

#[test]
fn a_version_chosen_again_stands_where_it_stood_to_the_last_bit() {
    let (mut doc, ids) = vice();
    move_to(&mut doc, ids[1], 0.1 + 0.2);
    let closed = at(&doc, ids[1]);
    let open = doc.add_version("Open").unwrap();
    assert!(!doc.choose_version(open).placed, "not stood anywhere yet");
    assert_eq!(at(&doc, ids[1]), closed, "it starts where it is");
    move_to(&mut doc, ids[1], 70.0);
    let opened = at(&doc, ids[1]);
    let table: Vec<_> = {
        let v = doc.versions().unwrap();
        v.list.iter().map(|v| v.cells.clone()).collect()
    };
    assert!(doc.choose_version(1).placed);
    assert_eq!(at(&doc, ids[1]), closed);
    assert!(doc.choose_version(open).placed);
    assert_eq!(at(&doc, ids[1]), opened);
    let v = doc.versions().unwrap();
    let after: Vec<_> = v.list.iter().map(|v| v.cells.clone()).collect();
    assert_eq!(after, table, "choosing changes no cell");
}

#[test]
fn an_edit_goes_where_the_value_is_said() {
    let (mut doc, ids) = vice();
    let open = doc.add_version("Open").unwrap();
    let shows = |component, which| Cell::Shows { component, which };
    let bar = ids[1];
    doc.set_version_cell(1, shows(bar, Some(row(1, "S"))))
        .unwrap();
    doc.choose_version(open);
    // Open says nothing of the bar: the change counts for both.
    let set = |doc: &mut Document, which| {
        let p = doc.product_mut().unwrap();
        p.component_mut(bar).unwrap().which = Some(which);
        doc.take_version_edits();
    };
    let said = |doc: &Document, v| {
        let cell = doc.versions().unwrap().cell(v, &Column::Shows(bar));
        match cell.unwrap() {
            Cell::Shows { which, .. } => which.as_ref().unwrap().name().to_owned(),
            other => panic!("{other:?}"),
        }
    };
    set(&mut doc, row(2, "M"));
    assert_eq!((said(&doc, 1), said(&doc, open)), ("M".into(), "M".into()));
    // With the switch it counts for the one shown.
    let p = doc.product_mut().unwrap();
    p.versions.as_mut().unwrap().alone = true;
    set(&mut doc, row(3, "L"));
    assert_eq!((said(&doc, 1), said(&doc, open)), ("M".into(), "L".into()));
    // The other bar never changed.
    let other = doc.product().unwrap().component(ids[2]).unwrap();
    assert_eq!(other.which, None);
}

#[test]
fn a_value_of_the_product_is_set_by_its_version() {
    let (mut doc, _) = vice();
    let gap = (doc.add_user_param(ParamKind::Length, Some("Gap"), 0.0)).unwrap();
    let open = doc.add_version("Open").unwrap();
    let value = |v: f64| Cell::Value {
        parameter: ParamRef::User(gap),
        value: v,
        text: String::new(),
    };
    doc.set_version_cell(1, value(0.0)).unwrap();
    doc.set_version_cell(open, value(70.0)).unwrap();
    let now = |doc: &Document| doc.param_value(&ParamRef::User(gap)).unwrap().0;
    assert_eq!(now(&doc), 0.0);
    assert_eq!(doc.choose_version(open).skipped, 0);
    assert_eq!(now(&doc), 70.0);
    doc.choose_version(1);
    assert_eq!(now(&doc), 0.0);
}

#[test]
fn what_would_break_the_table_is_refused() {
    let (mut doc, _) = vice();
    let open = doc.add_version("Open").unwrap();
    doc.choose_version(open);
    let long = doc.add_version("Long").unwrap();
    assert_eq!(doc.add_version(" Long "), Err(Refusal::Taken));
    assert_eq!(doc.add_version(" "), Err(Refusal::NoName));
    assert_eq!(doc.set_version_parent(open, long), Err(Refusal::Ring));
    assert_eq!(doc.set_version_parent(1, long), Err(Refusal::First));
    assert_eq!(doc.delete_version(open), Err(Refusal::InUse));
    assert_eq!(doc.delete_version(1), Err(Refusal::First));
    doc.delete_version(long).unwrap();
    let again = doc.add_version("Long").unwrap();
    assert!(again > long, "no number is given twice");
}

#[test]
fn versions_are_in_the_file_and_a_product_without_them_is_as_before() {
    let (mut doc, ids) = vice();
    let plain = to_json_at(&doc, None);
    assert!(!plain.contains("versions") && !plain.contains("which"));
    let open = doc.add_version("Open").unwrap();
    let p = doc.product_mut().unwrap();
    p.component_mut(ids[1]).unwrap().which = Some(row(2, "L"));
    doc.choose_version(open);
    let back = read(&to_json_at(&doc, None)).unwrap();
    assert_eq!(back.versions(), doc.versions());
    let bar = back.product().unwrap().component(ids[1]).unwrap();
    assert_eq!(bar.shown_id().unwrap(), "bar#row=1.2");
}
