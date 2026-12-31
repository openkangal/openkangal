// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edit > Paste Special (docs/design/paste-special.md): As Result, As
//! Result With Link following its source, and the system clipboard between
//! windows, on a bracket and the shelled gearbox housing.

use crate::command::{FieldValue, SelItem};
use crate::common::products::{bracket, id_of, pad, rectangle};
use crate::doc::FeatureKind;
use crate::graphics::Graphics;
use crate::workspace::Workspace;
use glam::DVec2;
use kangal_kernel::measure::solid_properties;

const HOUSING: &str = include_str!("../../../kangal-core/tests/fixtures/gearbox_housing.kpart");

fn volume(ws: &Workspace) -> f64 {
    ws.cx
        .build
        .shapes
        .iter()
        .filter(|s| !s.solid.faces.is_empty())
        .map(|s| solid_properties(&s.solid).unwrap().volume)
        .sum()
}

fn paste_special(ws: &mut Workspace, mode: usize) {
    assert!(ws.enabled("paste_special"));
    assert!(ws.run("paste_special"));
    ws.set_field(
        "f_ps_mode",
        FieldValue::Choice {
            options: &[],
            selected: mode,
        },
    );
    ws.ok();
    assert_eq!(ws.error, None);
}

/// The bracket in a part of its own, painted; its PartBody copied.
fn copied_bracket() -> (Workspace, crate::workspace::DocumentId, f64) {
    let mut ws = Workspace::empty();
    let source = ws.new_document();
    bracket(&mut ws);
    let body = id_of(&ws, "PartBody");
    ws.cx.doc.state.graphics.set(
        body,
        Graphics {
            fill: Some([200, 40, 30]),
            ..Graphics::default()
        },
    );
    let v = volume(&ws);
    ws.cx.selection = vec![SelItem::Feature(body)];
    assert!(ws.run("copy"));
    (ws, source, v)
}

#[test]
fn as_result_pastes_the_solid_without_history() {
    let (mut ws, _, v) = copied_bracket();
    ws.new_document();
    // Nothing selected: into the In Work Object's body.
    ws.cx.selection.clear();
    paste_special(&mut ws, 2);
    let solids: Vec<_> = ws
        .cx
        .doc
        .state
        .features
        .iter()
        .filter_map(|f| match &f.kind {
            FeatureKind::DatumSolid(d) => Some((f.id, d.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(solids.len(), 1);
    let (id, d) = &solids[0];
    assert_eq!(d.link, None, "As Result has no link");
    assert!(ws.cx.doc.feature(*id).unwrap().name.starts_with("Solid"));
    // No pad came along: no history.
    assert!(!ws
        .cx
        .doc
        .state
        .features
        .iter()
        .any(|f| matches!(f.kind, FeatureKind::Pad(_))));
    assert!((volume(&ws) - v).abs() < 1e-6 * v);
    assert_eq!(ws.cx.doc.state.graphics.of(*id).fill, Some([200, 40, 30]));
    assert_eq!(ws.cx.selection, vec![SelItem::Feature(*id)]);
    // One undo step.
    assert!(ws.run("undo"));
    assert!(ws.cx.build.shapes.iter().all(|s| s.solid.faces.is_empty()));
}

#[test]
fn as_result_with_link_follows_the_source_body() {
    let (mut ws, source, v) = copied_bracket();
    let target = ws.new_document();
    // Proposed first for a copy from another part.
    assert!(ws.run("paste_special"));
    let mode = ws
        .dialog()
        .expect("the dialog")
        .into_iter()
        .find(|f| f.key == "f_ps_mode")
        .map(|f| f.value);
    assert!(
        matches!(mode, Some(FieldValue::Choice { selected: 1, .. })),
        "{mode:?}"
    );
    ws.ok();
    assert_eq!(ws.error, None);
    let linked = ws
        .cx
        .doc
        .state
        .features
        .iter()
        .find_map(|f| match &f.kind {
            FeatureKind::DatumSolid(d) => Some(d.link.clone()),
            _ => None,
        })
        .flatten()
        .expect("a link");
    assert_eq!(linked.document, ws.document(source).unwrap().cx.doc.meta.id);
    assert!((volume(&ws) - v).abs() < 1e-6 * v);
    ws.cx.doc.mark_saved();

    // The source grows a boss; the linked solid follows.
    ws.activate_document(source);
    pad(
        &mut ws,
        true,
        rectangle(DVec2::new(20.0, 10.0), DVec2::new(40.0, 30.0)),
        12.0,
    );
    let grown = volume(&ws);
    assert!(grown > v + 1.0);
    ws.sync_products();
    ws.activate_document(target);
    assert!(
        (volume(&ws) - grown).abs() < 1e-6 * grown,
        "{} {grown}",
        volume(&ws)
    );
    assert!(ws.cx.doc.is_modified(), "the part needs saving");

    // The link is kept through save and open.
    let text = ws.document_text();
    assert!(text.contains("\"link\""));
    let mut other = Workspace::empty();
    assert!(other.opened(&text, None));
    assert!(other.cx.doc.state.features.iter().any(|f| matches!(
        &f.kind,
        FeatureKind::DatumSolid(d) if d.link.as_ref() == Some(&linked)
    )));

    // The source closed: the solid stays where it was.
    ws.activate_document(source);
    ws.cx.doc.mark_saved();
    assert!(ws.run("close"));
    ws.activate_document(target);
    ws.sync_products();
    assert!((volume(&ws) - grown).abs() < 1e-6 * grown);

    // Within one part a link is refused.
    ws.cx.selection.clear();
    let body = id_of(&ws, "PartBody");
    ws.cx.selection = vec![SelItem::Feature(body)];
    assert!(ws.run("copy"));
    assert!(ws.run("paste_special"));
    ws.set_field(
        "f_ps_mode",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    ws.ok();
    assert_eq!(ws.error, Some("err_paste_link_same_part"));
}

#[test]
fn the_system_clipboard_carries_a_copy_between_windows() {
    // Window one: the gearbox housing, its PartBody copied.
    let mut one = Workspace::empty();
    assert!(one.opened(HOUSING, Some("/work/Gearbox.kpart".into())));
    let v = volume(&one);
    let body = id_of(&one, "PartBody");
    one.cx.selection = vec![SelItem::Feature(body)];
    assert!(one.run("copy"));
    let text = one.take_system_clipboard().expect("written");
    assert!(text.starts_with("PartBody\n"));
    // Window two: nothing copied there; the paste brings the text.
    let mut two = Workspace::empty();
    two.new_document();
    assert!(!two.enabled("paste"));
    assert!(!two.offer_system_clipboard("some other text"));
    assert!(two.offer_system_clipboard(&text));
    assert!(two.enabled("paste"));
    // As specified: the housing's features rebuild in the new part.
    assert!(two.run("paste"));
    assert!(two.cx.build.errors.is_empty(), "{:?}", two.cx.build.errors);
    let got = volume(&two);
    assert!((got - v).abs() < 1e-6 * v, "{got} {v}");
    // As Result: the housing's solid as one dead solid.
    let mut three = Workspace::empty();
    three.new_document();
    assert!(three.offer_system_clipboard(&text));
    paste_special(&mut three, 2);
    assert!((volume(&three) - v).abs() < 1e-6 * v);
    // The same text again changes nothing.
    assert!(!three.offer_system_clipboard(&text));
}
