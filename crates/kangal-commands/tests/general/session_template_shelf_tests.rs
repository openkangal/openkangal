// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shelf of templates, taking over a newer one and closed blocks
//! (docs/design/feature-templates.md, section 7), on a 100 x 60 x 10 plate
//! with a square boss of 20 x 20.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::params::ParamRef;
use crate::parts::*;
use crate::session::Session;
use crate::template::Standing;

const PLATE: f64 = 60000.0;

fn plate_with_boss() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(-50.0, -30.0), v2(50.0, 30.0));
    let base = exit(&mut s);
    pad(&mut s, base, 10.0);
    sketch_on_face(&mut s, v3(-40.0, 25.0, 10.0));
    rectangle(&mut s, v2(10.0, 0.0), v2(30.0, 20.0));
    let square = exit(&mut s);
    pad(&mut s, square, 20.0);
    s
}

fn volume_now(s: &Session) -> f64 {
    let part = id(s, "PartBody");
    assert_eq!(errors(s), Vec::new());
    volume(s, part)
}

fn select(s: &mut Session, features: &[FeatureId]) {
    s.click_empty();
    for (at, &f) in features.iter().enumerate() {
        s.click(f, at > 0);
    }
}

fn save(s: &mut Session) {
    let boss = id(s, "Pad.2");
    select(s, &[boss]);
    run(s, "template_save");
    s.set_field_text("f_tpl_name", "Boss");
    s.set_field_text("f_tpl_words", "plastic screw");
    ok(s, "template_save");
}

/// Inserts it on the underside; the pad made.
fn insert(s: &mut Session) -> FeatureId {
    s.click_empty();
    run(s, "template_insert");
    click_face(s, v3(-40.0, 25.0, 0.0), false);
    ok(s, "template_insert");
    let group = s.cx.doc.state.organisation.groups.last().unwrap();
    *group.members.last().unwrap()
}

fn length(s: &Session, pad: FeatureId) -> f64 {
    let path = "FirstLimit\\Length".to_owned();
    s.cx.doc
        .param_value(&ParamRef::feature(pad, path))
        .unwrap()
        .0
}

fn set_length(s: &mut Session, pad: FeatureId, value: f64) {
    let param = ParamRef::feature(pad, "FirstLimit\\Length".to_owned());
    s.cx.doc.checkpoint();
    s.cx.doc.set_param_value(&param, value).unwrap();
    s.refresh();
}

fn standing(s: &Session) -> Option<Standing> {
    let group = s.cx.doc.state.organisation.groups.last()?;
    s.group_standing(group.id)
}

#[test]
fn a_mark_does_not_depend_on_ids_and_tells_another_size() {
    let mut s = plate_with_boss();
    save(&mut s);
    let made = insert(&mut s);
    let doc = &s.cx.doc;
    let first = doc.state.organisation.templates[0].clone();
    assert_eq!((first.version, first.id.is_empty()), (1, false));
    // The one inserted, as a template of its own: other ids, one meaning.
    let mut copy = doc.new_template("Copy", &[made]);
    let names = first.inputs.iter().map(|i| i.name.clone());
    for (input, name) in copy.inputs.iter_mut().zip(names) {
        input.name = name;
    }
    for (value, kept) in copy.values.iter_mut().zip(&first.values) {
        value.name.clone_from(&kept.name);
    }
    assert_ne!(copy.features, first.features);
    assert_eq!(doc.template_mark(&copy), doc.template_mark(&first));
    // Another height: another mark, the same frame.
    set_length(&mut s, made, 35.0);
    let doc = &s.cx.doc;
    let (one, other) = (doc.template_mark(&first), doc.template_mark(&copy));
    assert_ne!(one.0, other.0);
    assert_eq!(one.1, other.1);
}

#[test]
fn the_shelf_finds_by_words() {
    let mut s = plate_with_boss();
    save(&mut s);
    s.click_empty();
    run(&mut s, "template_insert");
    for (typed, found) in [("boss", 1), ("plastic", 1), ("plastic clip", 0), ("", 1)] {
        s.set_field_text("f_tpl_find", typed);
        assert_eq!(s.list_rows("f_tpl_list").len(), found, "{typed}");
    }
    s.cancel();
}

#[test]
fn a_newer_template_is_taken_over_and_own_values_stay() {
    let mut s = plate_with_boss();
    save(&mut s);
    let made = insert(&mut s);
    assert_eq!(standing(&s), Some(Standing::UpToDate));
    let one = 400.0 * 20.0;
    assert!(rel_close(volume_now(&s), PLATE + 2.0 * one, 1e-9));
    set_length(&mut s, made, 35.0);
    assert_eq!(standing(&s), Some(Standing::UpToDate));

    // The template gets a chamfer of 2 at one upper edge.
    s.click_empty();
    let top = v3(20.0, 0.0, 30.0);
    chamfer(&mut s, &[top], 2.0).expect("the edge is cut");
    let cut = last(&s);
    let boss = id(&s, "Pad.2");
    // Saved again under its name, with the chamfer.
    select(&mut s, &[boss, cut]);
    run(&mut s, "template_save");
    s.set_field_text("f_tpl_name", "Boss");
    ok(&mut s, "template_save");
    let kept = &s.cx.doc.state.organisation.templates;
    assert_eq!((kept.len(), kept[0].version), (1, 2));
    assert_eq!(standing(&s), Some(Standing::Newer { values: false }));

    // Nothing moved by itself.
    let wedge = 2.0 * 2.0 / 2.0 * 20.0;
    let before = PLATE + one + 400.0 * 35.0 - wedge;
    assert!(rel_close(volume_now(&s), before, 1e-9));
    s.click_empty();
    run(&mut s, "template_renew");
    ok(&mut s, "template_renew");
    assert_eq!(length(&s, made), 35.0);
    assert!(rel_close(volume_now(&s), before - wedge, 1e-9));
    assert_eq!(standing(&s), Some(Standing::UpToDate));
    run(&mut s, "undo");
    assert!(rel_close(volume_now(&s), before, 1e-9));
}

#[test]
fn a_closed_block_is_one_row_with_its_values() {
    let mut s = plate_with_boss();
    save(&mut s);
    let made = insert(&mut s);
    let rows = s.cx.doc.tree_with_groups().len();
    select(&mut s, &[made]);
    run(&mut s, "template_block");
    s.set_field("f_blk_closed", FieldValue::Bool(true));
    let sheet = s.sheet("f_blk_values");
    let height = sheet.rows.iter().position(|r| r.cells[1].text == "20 mm");
    let height = height.expect("the height is one of its values");
    s.set_field_text(&format!("f_blk_values[#{height}, #1]"), "30");
    ok(&mut s, "template_block");
    assert_eq!(length(&s, made), 30.0);
    // The pad and its sketch are gone from the tree, not from the part.
    assert_eq!(s.cx.doc.tree_with_groups().len(), rows - 2);
    let is_pad = |f: &&crate::doc::Feature| matches!(f.kind, FeatureKind::Pad(_));
    assert_eq!(s.cx.doc.state.features.iter().filter(is_pad).count(), 3);
    // A double click opens its own window.
    let group = s.cx.doc.state.organisation.groups[0].id;
    assert!(s.edit_group(group));
    assert_eq!(s.active_id(), Some("template_block"));
    s.cancel();
    let kept = reopen(&s);
    assert!(kept.cx.doc.state.organisation.groups[0].closed);
}
