// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI test of the Part Design Shell: the ribbon button, the Shell
//! Definition dialog with its two face boxes, a face clicked in the view.

use super::chamfer_tests::block;
use super::tests::{click_at, harness, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, Pick};
use kangal_core::doc::FeatureKind;
use kangal_core::DVec3;

fn removed(h: &Harness<'static, App>) -> Option<Pick> {
    let rows = h.state().session.dialog().expect("the dialog is open");
    match rows.iter().find(|f| f.key == "f_shell_removed")?.value {
        FieldValue::Slot { filled, .. } => filled,
        _ => None,
    }
}

#[test]
fn shell_from_the_ribbon_opens_the_block_at_a_clicked_face() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    press(&mut h, "Shell");
    h.get_by_label("Shell Definition");
    h.get_by_label("Default inside thickness");
    h.get_by_label("Default outside thickness");
    h.get_by_label("Faces to remove");
    h.get_by_label("Other thickness faces");
    h.get_by_label("Other thickness");
    assert_eq!(removed(&h), None, "empty, and no error");
    assert_eq!(h.state().session.error, None);
    // Nothing removed yet: a closed hollow block is already previewed.
    assert!(h.state().session.preview.is_some());
    // The top face, clicked in the view.
    let at = h.state().viewport.screen_of(DVec3::new(20.0, 10.0, 10.0));
    click_at(&mut h, at);
    assert!(
        matches!(removed(&h), Some(Pick::Sub(..))),
        "{:?}",
        removed(&h)
    );
    // Too thick: the dialog says why, in words.
    h.state_mut()
        .session
        .set_field("f_shell_inside", FieldValue::Length(12.0));
    h.run_steps(4);
    assert!(h.state().session.preview.is_none());
    h.get_by_label("Note");
    h.state_mut()
        .session
        .set_field("f_shell_inside", FieldValue::Length(2.0));
    h.run_steps(4);
    assert!(h.query_all_by_label("Note").next().is_none());
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let shell = s.cx.doc.state.features.last().unwrap();
    let FeatureKind::Shell(sh) = &shell.kind else {
        panic!("not a shell")
    };
    assert_eq!(sh.removed.len(), 1);
    assert_eq!(sh.inside, 2.0);
    // 40 x 20 x 10 with a 36 x 16 x 8 cavity open at the top.
    let v = s.cx.build.shapes[0].mesh.volume();
    let expected = 8000.0 - 36.0 * 16.0 * 8.0;
    assert!((v - expected).abs() < 1e-6, "{v} vs {expected}");
    h.get_by_label("Shell.1");
}
