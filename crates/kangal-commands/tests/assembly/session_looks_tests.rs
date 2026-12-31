// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is kept with a product to look at it: exploded views in steps
//! (docs/design/taking-apart.md) and sections (docs/design/assembly.md).

use crate::command::FieldValue;
use crate::common::products::{block, product_of};
use crate::doc::Document;
use crate::product::{constraint_item, view_id, ComponentId};
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_kernel::transform::Transform;

const PRESS: FieldValue = FieldValue::Button { enabled: true };

/// Blocks, each at its place.
fn blocks(at: &[DVec3]) -> (Workspace, Vec<ComponentId>) {
    let files = vec!["/work/parts/Block.kpart"; at.len()];
    let (ws, _) = product_of(&[("Block", block)], &files, at);
    let p = ws.cx.doc.product().unwrap();
    let ids = p.components.iter().map(|c| c.id).collect();
    (ws, ids)
}

fn places(ws: &Workspace, ids: &[ComponentId]) -> Vec<DVec3> {
    let p = ws.cx.doc.product().unwrap();
    let at = |c: &ComponentId| p.world(*c).unwrap().translation;
    ids.iter().map(at).collect()
}

fn slide(ws: &mut Workspace, value: f64) {
    let rows = ws.dialog().unwrap();
    let row = rows.into_iter().find(|f| f.key == "f_apart_time").unwrap();
    let FieldValue::Slider { min, max, unit, .. } = row.value else {
        panic!("{row:?}");
    };
    let to = FieldValue::Slider {
        value,
        min,
        max,
        unit,
    };
    ws.set_field("f_apart_time", to);
    assert_eq!(ws.error, None);
}

/// Two steps by hand: half way through the second one the second block is half
/// way out. Afterwards everything stands where it was.
#[test]
fn a_product_taken_apart_stays_as_it_is() {
    let apart = [DVec3::ZERO, DVec3::X * 100.0, DVec3::X * 200.0];
    let (mut ws, ids) = blocks(&apart);
    let before = places(&ws, &ids);
    assert!(ws.run("asm_taking_apart"));
    for (k, by) in [(2, 30.0), (1, 80.0)] {
        ws.set_field("f_apart_add", PRESS);
        ws.click(view_id(ids[k], 0), false);
        ws.set_field("f_apart_by", FieldValue::Length(by));
        assert_eq!(ws.error, None);
    }
    slide(&mut ws, 1.5);
    let now = places(&ws, &ids);
    let moved: Vec<DVec3> = now.iter().zip(&before).map(|(a, b)| *a - *b).collect();
    let want = [DVec3::ZERO, DVec3::Z * 40.0, DVec3::Z * 30.0];
    for (m, w) in moved.iter().zip(want) {
        assert!((*m - w).length() < 1e-9, "{moved:?}");
    }
    let depth = ws.cx.doc.undo_depth();
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(places(&ws, &ids), before);
    // The step the parts moved in is gone, the one of the new view is there.
    assert_eq!(ws.cx.doc.undo_depth(), depth);

    // It is a row of the tree and opens from there; deleted it is gone.
    let p = ws.cx.doc.product().unwrap();
    let kept = p.explosions[0].clone();
    assert_eq!((kept.steps.len(), kept.name.as_str()), (2, "Exploded.1"));
    let read = Document::read(&ws.document_text()).unwrap();
    assert_eq!(read.product().unwrap().explosions, [kept.clone()]);
    ws.click(constraint_item(kept.id), false);
    assert!(ws.run("asm_taking_apart"));
    assert_eq!(ws.field_text("f_apart_name"), "Exploded.1");
    ws.cancel();
    assert_eq!(places(&ws, &ids), before);
    ws.click_empty();
    ws.click(constraint_item(kept.id), false);
    assert!(ws.run("delete"));
    assert!(ws.cx.doc.product().unwrap().explosions.is_empty());
}

/// Three blocks side by side, the first one fixed: the two others go off.
#[test]
fn an_order_is_found_and_shown() {
    let (mut ws, ids) = blocks(&[DVec3::ZERO, DVec3::X * 20.0, DVec3::X * 40.0]);
    ws.click_empty();
    ws.click(view_id(ids[0], 0), false);
    assert!(ws.run("asm_fix"));
    ws.click_empty();
    assert!(ws.run("asm_taking_apart"));
    ws.set_field("f_apart_find", PRESS);
    assert_eq!(ws.error, None);
    assert_eq!(ws.list_rows("f_apart_steps").len(), 2);
    let now = places(&ws, &ids);
    assert_eq!(now[0], DVec3::ZERO);
    assert!(now[1] != DVec3::X * 20.0 && now[2] != DVec3::X * 40.0);
    ws.cancel();
    assert_eq!(places(&ws, &ids)[2], DVec3::X * 40.0);
}

/// The order comes from how the product is together: pressed again, with the
/// parts taken apart in the view or half way out, it is the same one.
#[test]
fn an_order_found_again_is_the_same() {
    let found = |again: &[f64]| {
        let (mut ws, ids) = blocks(&[DVec3::ZERO, DVec3::X * 20.0, DVec3::X * 40.0]);
        ws.click_empty();
        ws.click(view_id(ids[0], 0), false);
        assert!(ws.run("asm_fix"));
        ws.click_empty();
        assert!(ws.run("asm_taking_apart"));
        ws.set_field("f_apart_find", PRESS);
        for time in again {
            slide(&mut ws, *time);
            // The view shows the parts there, as in the window.
            ws.sync_products();
            ws.set_field("f_apart_find", PRESS);
            assert_eq!(ws.error, None);
        }
        ws.ok();
        ws.cx.doc.product().unwrap().explosions[0].clone()
    };
    let once = found(&[]);
    assert_eq!(once.steps.len(), 2);
    for again in [&[2.0][..], &[0.5], &[2.0, 1.5]] {
        let more = found(again);
        assert_eq!((more.steps.len(), &more.with), (2, &once.with), "{again:?}");
        for (a, b) in more.steps.iter().zip(&once.steps) {
            assert_eq!((&a.parts, a.along), (&b.parts, b.along), "{again:?}");
            assert!((a.by - b.by).abs() < 1e-9, "{again:?}: {} {}", a.by, b.by);
        }
    }
}

/// Two blocks 5 into each other: the cut shows it red. The section is
/// kept, read again and gives the same cut.
#[test]
fn a_section_is_kept_and_shows_where_parts_overlap() {
    let (mut ws, _) = blocks(&[DVec3::ZERO, DVec3::X * 15.0]);
    ws.click_empty();
    let whole = ws.cx.view.section;
    assert!(ws.run("asm_sectioning"));
    let choice = FieldValue::Choice {
        options: &[],
        selected: 2,
    };
    ws.set_field("f_sec_plane", choice);
    ws.set_field("f_sec_open", FieldValue::Bool(true));
    ws.set_field("f_sec_slice", FieldValue::Length(3.0));
    let over = ws.list_rows("f_sec_over");
    assert_eq!(over.len(), 1);
    let text = ws.list_row_text(&over[0]);
    assert!(text.starts_with("Overlap: Block.1 - Block.2"), "{text}");
    assert!(!ws.overlay().shaded.is_empty());
    let outlines = ws.overlay().curves;
    let cut = ws.cx.view.section;
    ws.set_field("f_sec_keep", PRESS);
    ws.set_field_text("f_sec_name", "Middle");
    ws.ok();
    assert_eq!(ws.error, None);

    let kept = ws.cx.doc.product().unwrap().sections[0].clone();
    assert_eq!((kept.name.as_str(), kept.slice), ("Middle", 3.0));
    let read = Document::read(&ws.document_text()).unwrap();
    assert_eq!(read.product().unwrap().sections, [kept.clone()]);
    ws.cx.view.section = whole;
    ws.click(constraint_item(kept.id), false);
    assert!(ws.run("asm_sectioning"));
    assert_eq!(ws.overlay().curves, outlines);
    assert_eq!(ws.cx.view.section, cut);
    ws.cancel();
    assert_eq!(ws.cx.view.section, whole);
}

/// What a section says beside its picture, and its area.
fn picture(ws: &Workspace) -> (String, f64) {
    let area = ws
        .dialog()
        .unwrap()
        .into_iter()
        .find_map(|f| match f.value {
            FieldValue::Reading { value, .. } if f.key == "f_sec_area" => Some(value),
            _ => None,
        });
    let label = ws.overlay().labels.first().map(|l| l.1.clone());
    (label.unwrap_or_default(), area.unwrap())
}

/// Two blocks of 20 x 20 cut at half their height, 800 mm² in all. The plane
/// goes above them, then one block does: a held picture stays, one made on a
/// click says that it is old, and a click makes it new.
#[test]
fn a_held_section_stays_until_it_is_made_anew() {
    let (mut ws, ids) = blocks(&[DVec3::ZERO, DVec3::X * 30.0]);
    let choice = |selected| FieldValue::Choice {
        options: &[],
        selected,
    };
    let is = |ws: &Workspace, says: &str, area: f64| {
        let (said, is) = picture(ws);
        assert_eq!(said, says);
        assert!((is - area).abs() < 1e-6, "{says}: {is}");
    };
    ws.click_empty();
    assert!(ws.run("asm_sectioning"));
    ws.set_field("f_sec_plane", choice(2));
    is(&ws, "", 800.0);
    ws.set_field("f_sec_renewal", choice(2));
    is(&ws, "held", 800.0);
    ws.set_field("f_sec_position", FieldValue::Length(50.0));
    is(&ws, "held", 800.0);
    ws.set_field("f_sec_renewal", choice(1));
    is(&ws, "out of date", 800.0);
    ws.set_field("f_sec_position", FieldValue::Length(5.0));
    is(&ws, "up to date", 800.0);
    ws.set_field("f_sec_keep", PRESS);
    ws.ok();
    assert_eq!(ws.error, None);
    let kept = ws.cx.doc.product().unwrap().sections[0].clone();
    let read = Document::read(&ws.document_text()).unwrap();
    assert_eq!(read.product().unwrap().sections, [kept.clone()]);

    // The second block goes up, out of the plane.
    let up = Transform::translation(DVec3::new(30.0, 0.0, 100.0));
    ws.cx.doc.product_mut().unwrap().set_world(ids[1], &up);
    ws.sync_products();
    ws.click(constraint_item(kept.id), false);
    assert!(ws.run("asm_sectioning"));
    is(&ws, "out of date", 800.0);
    ws.set_field("f_sec_renewal", choice(2));
    is(&ws, "held", 800.0);
    ws.set_field("f_sec_anew", PRESS);
    is(&ws, "held", 400.0);
    ws.set_field("f_sec_renewal", choice(0));
    is(&ws, "", 400.0);
    ws.cancel();
}
