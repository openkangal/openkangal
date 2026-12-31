// SPDX-License-Identifier: AGPL-3.0-or-later
//! Find a Way Out of Exploded View in Steps (docs/design/way-out.md). The search
//! itself has its tests in kangal-model, `taking_apart/way/tests.rs`.

use crate::command::FieldValue;
use crate::common::products::{block, product_of};
use crate::doc::Document;
use crate::product::{view_id, ComponentId};
use crate::workspace::Workspace;
use glam::DVec3;

const PRESS: FieldValue = FieldValue::Button { enabled: true };

/// Two blocks of 20 x 20 x 10, the second one `x` along, and a new step.
fn two(x: f64) -> (Workspace, ComponentId) {
    let files = ["/work/parts/Block.kpart"; 2];
    let (mut ws, ids) = product_of(&[("Block", block)], &files, &[DVec3::ZERO, DVec3::X * x]);
    assert!(ws.run("asm_taking_apart"));
    ws.set_field("f_apart_add", PRESS);
    (ws, ids[1])
}

/// Where the second block stands along x.
fn place(ws: &Workspace, c: ComponentId) -> DVec3 {
    ws.cx.doc.product().unwrap().world(c).unwrap().translation
}

/// The block beside the other one goes straight away from it; the way is kept
/// with the product, and the block stands where it was.
#[test]
fn a_part_finds_its_way_out_and_it_is_kept() {
    let (mut ws, second) = two(20.0);
    // Without a part there is nothing to look for.
    ws.set_field("f_apart_way", PRESS);
    assert_eq!(ws.error, Some("err_apart_way_parts"));
    ws.click(view_id(second, 0), false);
    ws.set_field("f_apart_way", PRESS);
    assert_eq!(ws.error, None);
    let told = ws.field_text("f_apart_told");
    assert!(told.starts_with("Way out found. Steps: 1."), "{told}");
    // Left a tenth of the 40 of the two away from the other.
    let went = place(&ws, second) - DVec3::X * 20.0;
    assert!((went - DVec3::X * 4.0).length() < 0.15, "{went}");
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(place(&ws, second), DVec3::X * 20.0);
    let kept = ws.cx.doc.product().unwrap().explosions.clone();
    assert_eq!((kept.len(), kept[0].steps.len()), (1, 1));
    let read = Document::read(&ws.document_text()).unwrap();
    assert_eq!(read.product().unwrap().explosions, kept);
}

#[test]
fn a_part_that_stands_in_another_is_not_looked_for() {
    let (mut ws, second) = two(15.0);
    ws.click(view_id(second, 0), false);
    ws.set_field("f_apart_way", PRESS);
    assert_eq!(ws.error, None);
    let told = ws.field_text("f_apart_told");
    assert!(
        told.starts_with("Not looked for") && told.ends_with("Block.1"),
        "{told}"
    );
    // The step stays as it was.
    assert_eq!(ws.list_rows("f_apart_steps").len(), 1);
}
