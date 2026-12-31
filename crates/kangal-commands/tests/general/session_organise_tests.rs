// SPDX-License-Identifier: AGPL-3.0-or-later
//! Search, selection sets, groups of the tree and Show by Kind
//! (docs/design/selection.md), kept with the document.

use crate::command::{FieldValue, SelItem};
use crate::common::plates::{field, id_of, v};
use crate::common::products::{circle, pad, rectangle};
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::organisation::{group_of_row, group_row};
use crate::session::Session;

/// A stepped support: a plate, a boss and a pin on it (Pad.1 to Pad.3), and
/// a loose sketch.
fn support() -> Session {
    let mut s = Session::new();
    pad(&mut s, false, rectangle(v(0.0, 0.0), v(50.0, 30.0)), 6.0);
    pad(&mut s, true, circle(v(15.0, 15.0), 8.0), 12.0);
    pad(&mut s, true, circle(v(15.0, 15.0), 4.0), 10.0);
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(60.0, 0.0), 0.0);
    s.point(v(70.0, 10.0), 0.0);
    assert!(s.run("exit_sketch"));
    s.click_empty();
    s
}

fn selected(s: &Session) -> Vec<FeatureId> {
    s.cx.selected_features().collect()
}

fn choose(s: &mut Session, key: &'static str, selected: usize) {
    let FieldValue::Choice { options, .. } = field(s, key) else {
        panic!("{key} is no choice");
    };
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn read_again(s: &Session) -> Session {
    let text = s.cx.doc.to_json_at(Some("2026-12-24T12:00:00Z"));
    let mut t = Session::new();
    assert!(t.opened(&text, None), "{:?}", t.error);
    t
}

#[test]
fn search_finds_by_name_and_by_condition_and_acts_on_the_result() {
    let mut s = support();
    let pads: Vec<_> = ["Pad.1", "Pad.2", "Pad.3"].map(|n| id_of(&s, n)).into();
    assert!(s.run("search"));
    s.set_field_text("f_search_text", "pad");
    assert_eq!(s.held_in_box().len(), 3, "what is found is lit");
    s.ok();
    assert_eq!(selected(&s), pads);

    // A value: the last pad is the only one 10 long.
    s.click_empty();
    assert!(s.run("search"));
    s.set_field_text(
        "f_search_text",
        "kind=pad and name=\"Pad.*\" and not name=Pad.1",
    );
    s.ok();
    assert_eq!(selected(&s), pads[1..]);

    // Rows instead of words: all sketches, hidden.
    s.click_empty();
    assert!(s.run("search"));
    s.set_field_text("f_search_text", "");
    let FieldValue::Choice { options, .. } = field(&s, "f_search_kind") else {
        panic!("a choice");
    };
    let sketch = options.iter().position(|o| *o == "search_kind_sketch");
    choose(&mut s, "f_search_kind", sketch.unwrap());
    choose(&mut s, "f_search_do", 3);
    s.ok();
    assert_eq!(s.error, None);
    let loose = id_of(&s, "Sketch.4");
    assert!(s.cx.doc.feature(loose).unwrap().hidden);
    assert!(s.run("undo"));
    assert!(!s.cx.doc.feature(loose).unwrap().hidden);

    // What cannot be read says why, and OK waits.
    assert!(s.run("search"));
    s.set_field_text("f_search_text", "(pad or");
    s.ok();
    assert_eq!(s.active_id(), Some("search"));
    s.cancel();
}

#[test]
fn a_saved_search_is_kept_with_the_document() {
    let mut s = support();
    assert!(s.run("search"));
    s.set_field_text("f_search_text", "kind=sketch");
    s.set_field_text("f_search_name", "Sketches");
    s.press("f_search_save");
    s.cancel();
    let t = read_again(&s);
    let kept = &t.cx.doc.state.organisation.searches;
    assert_eq!(kept.len(), 1);
    assert_eq!(
        (&*kept[0].name, &*kept[0].text),
        ("Sketches", "kind=sketch")
    );
}

#[test]
fn a_selection_set_is_kept_selected_and_changed() {
    let mut s = support();
    let (first, last) = (id_of(&s, "Pad.1"), id_of(&s, "Pad.3"));
    let body = s.cx.build.shapes[0].feature;
    // Two features and a face, kept with two clicks.
    s.click(first, false);
    s.click(last, true);
    s.click_sub(body, SubRef::Face(0), true);
    let kept = s.cx.selection.clone();
    assert!(s.run("selection_sets"));
    s.ok();
    assert_eq!(s.error, None);
    let sets = &s.cx.doc.state.organisation.sets;
    assert_eq!((sets.len(), sets[0].items.len()), (1, 3));

    let mut t = read_again(&s);
    assert!(t.run("selection_sets"));
    t.press("f_sets_select");
    assert_eq!(t.cx.selection, kept);

    // A deleted feature leaves the set.
    t.click(last, false);
    assert!(t.run("delete"));
    t.ok();
    let sets = &t.cx.doc.state.organisation.sets;
    assert!(sets[0].items.iter().all(|i| i.feature != last));
}

#[test]
fn a_group_shows_in_the_tree_and_leaves_the_order_alone() {
    let mut s = support();
    let ids: Vec<_> = ["Pad.2", "Pad.3"].map(|n| id_of(&s, n)).into();
    let order: Vec<_> = s.cx.doc.state.features.iter().map(|f| f.id).collect();
    s.click(ids[0], false);
    s.click(ids[1], true);
    assert!(s.run("group"));
    s.set_field_text("f_group_name", "Boss");
    s.ok();
    assert_eq!(s.error, None);
    let after: Vec<_> = s.cx.doc.state.features.iter().map(|f| f.id).collect();
    assert_eq!(after, order);

    let t = read_again(&s);
    let id = t.cx.doc.state.organisation.groups[0].id;
    let rows = t.cx.doc.tree_with_groups();
    let at = rows.iter().position(|r| r.0 == group_row(id)).unwrap();
    assert_eq!(group_of_row(rows[at].0), Some(id));
    for m in &ids {
        let row = rows.iter().find(|r| r.0 == *m).unwrap();
        assert_eq!(row.1, rows[at].1 + 1, "one level below the group");
    }
    // Every feature is there once, and the first pad is outside.
    assert_eq!(rows.len(), t.cx.doc.tree().len() + 1);
    let first = rows.iter().find(|r| r.0 == id_of(&t, "Pad.1")).unwrap();
    assert_eq!(first.1, rows[at].1);

    // A click on the group selects its features; Ungroup lets them go.
    s.click_empty();
    s.click_group(id, false);
    assert_eq!(selected(&s), ids);
    assert!(s.run("ungroup"));
    assert!(s.cx.doc.state.organisation.groups.is_empty());
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state.organisation.groups.len(), 1);
}

#[test]
fn show_by_kind_hides_the_sketches_in_one_step() {
    let mut s = support();
    let loose = id_of(&s, "Sketch.4");
    assert!(s.run("show_by_kind"));
    assert_eq!(field(&s, "f_kind_sketches"), FieldValue::Bool(true));
    s.set_field("f_kind_sketches", FieldValue::Bool(false));
    s.ok();
    assert!(s.cx.doc.feature(loose).unwrap().hidden);
    let plane = id_of(&s, "xy plane");
    assert!(!s.cx.doc.feature(plane).unwrap().hidden, "not touched");
    assert!(s.run("undo"));
    assert!(!s.cx.doc.feature(loose).unwrap().hidden);
}

/// A set of features and a face, a group and a saved search.
fn organised_part() -> Session {
    let mut s = support();
    let body = s.cx.build.shapes[0].feature;
    let (first, two, three) = (id_of(&s, "Pad.1"), id_of(&s, "Pad.2"), id_of(&s, "Pad.3"));
    s.click(first, false);
    s.click_sub(body, SubRef::Face(0), true);
    assert!(s.run("selection_sets"));
    s.ok();
    s.select_items(
        vec![SelItem::Feature(two), SelItem::Feature(three)],
        crate::selecting::SelectOp::Replace,
    );
    assert!(s.run("group"));
    s.ok();
    s.cx.doc
        .state
        .organisation
        .put_search("Pads", "kind=pad and visible=yes");
    s.cx.doc.state.name = "organised".into();
    s
}

#[test]
fn a_saved_part_keeps_its_sets_groups_and_searches() {
    let t = organised_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_ne!(s.cx.doc.state.organisation, Default::default());
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
}
