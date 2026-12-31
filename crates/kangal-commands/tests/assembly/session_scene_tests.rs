// SPDX-License-Identifier: AGPL-3.0-or-later
//! Named views of a product (docs/design/view-display.md, "Named views"):
//! with the places of the components a view is a scene, and the file of the
//! product keeps it.

use super::asm_flexible_tests::fixture;
use crate::command::FieldValue;
use crate::doc::Document;
use crate::product::to_json_at;
use crate::view_settings::CameraState;
use glam::{DQuat, DVec3};
use kangal_kernel::transform::Transform;

#[test]
fn a_scene_puts_the_components_back_and_is_saved_with_the_product() {
    let mut f = fixture();
    let ws = &mut f.ws;
    ws.cx.camera = Some(CameraState {
        target: DVec3::ZERO,
        rot: DQuat::IDENTITY,
        height: 150.0,
        perspective: false,
    });
    let at = |ws: &crate::workspace::Workspace, c| {
        let p = ws.cx.doc.product().unwrap();
        p.world(c).unwrap().translation
    };
    let before = at(ws, f.cover);
    ws.click_empty();
    assert!(ws.run("view_named"));
    ws.press("nv_add");
    ws.set_field("nv_places", FieldValue::Bool(true));
    ws.press("nv_add");
    ws.ok();
    // The cover is taken off and hidden.
    let up = Transform::translation(DVec3::new(0.0, 0.0, 80.0));
    let p = ws.cx.doc.product_mut().unwrap();
    let to = p.world(f.cover).unwrap().then(&up);
    p.set_world(f.cover, &to);
    ws.sync_products();
    assert!(ws.hide_show_components(&[f.cover]));
    let shown = |ws: &crate::workspace::Workspace| {
        let p = ws.cx.doc.product().unwrap();
        !p.component(f.cover).unwrap().hidden
    };
    assert!(!shown(ws));
    let row = |i| FieldValue::List {
        rows: 2,
        selected: Some(i),
    };
    // The plain view leaves it there; the scene brings it back.
    assert!(ws.run("view_named"));
    ws.set_field("nv_list", row(0));
    assert!(!shown(ws));
    let depth = ws.cx.doc.undo_depth();
    ws.set_field("nv_list", row(1));
    assert!(shown(ws) && at(ws, f.cover).distance(before) < 1e-12);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    ws.ok();
    assert!(ws.run("undo"));
    assert!(!shown(ws));
    // The file keeps both.
    let text = to_json_at(&ws.cx.doc, None);
    let read = Document::read(&text).unwrap();
    assert_eq!(read.state.views, ws.cx.doc.state.views);
    assert_eq!(read.state.views.len(), 2);
    assert!(read.state.views[1].arrangement.is_some());
}
