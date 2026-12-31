// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the 3D view draws and when it must draw again: `Session::visible`,
//! `Session::generation`, and the camera requests of entering and leaving
//! the Sketcher (docs/design/renderer.md).

use crate::command::{FieldValue, ViewRequest};
use crate::doc::{Document, FeatureId};
use crate::naming::{FaceName, Role, SubName};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A 40 x 20 rectangle sketched on the xy plane, left in the Sketcher.
fn rectangle_sketch(s: &mut Session) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let p = [v(0.0, 0.0), v(40.0, 0.0), v(40.0, 20.0), v(0.0, 20.0)];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    sketch
}

/// The rectangle padded by 10. Returns the sketch and the pad.
fn block(s: &mut Session) -> (FeatureId, FeatureId) {
    let sketch = rectangle_sketch(s);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    (sketch, s.cx.doc.state.features.last().unwrap().id)
}

/// The top edge of the block at y = 0.
fn top_front(pad: FeatureId) -> SubName {
    let face = |role, element| FaceName {
        feature: pad,
        role,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    };
    let mut faces = vec![face(Role::EndCap, 1), face(Role::Side, 1)];
    faces.sort();
    SubName::Edge(faces.into())
}

fn click_edge(s: &mut Session, name: &SubName) {
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(name).expect("the name resolves");
    let feature = shape.feature;
    s.click_sub(feature, sub, false);
}

/// The bodies drawn as built, and those the preview stands for.
fn solids(s: &Session) -> (Vec<FeatureId>, Vec<FeatureId>) {
    let visible = s.visible();
    (
        visible.solids.iter().map(|b| b.feature).collect(),
        visible.replaced.iter().map(|b| b.feature).collect(),
    )
}

/// An Edge Fillet with one edge picked: its preview replaces the body.
fn fillet_with_preview() -> (Session, FeatureId) {
    let mut s = Session::new();
    let (_, pad) = block(&mut s);
    s.click_empty();
    assert!(s.run("edge_fillet"));
    click_edge(&mut s, &top_front(pad));
    let body = s.cx.build.shapes[0].feature;
    assert!(s.preview.is_some());
    assert_eq!(s.preview_replaces(), Some(body));
    (s, body)
}

#[test]
fn cancelling_a_pad_with_a_preview_asks_the_view_to_draw_again() {
    let mut s = Session::new();
    rectangle_sketch(&mut s);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    assert!(s.preview.is_some(), "the pad shows its tool");
    assert!(s.visible().preview.is_some());
    let before = s.generation;
    s.cancel();
    assert_ne!(s.generation, before, "a cached scene would keep the tool");
    assert!(s.visible().preview.is_none());
}

#[test]
fn cancelling_an_edge_fillet_brings_the_body_back() {
    let (mut s, body) = fillet_with_preview();
    assert_eq!(
        solids(&s),
        (vec![], vec![body]),
        "the preview stands for it"
    );
    let before = s.generation;
    s.cancel();
    assert_ne!(s.generation, before);
    assert_eq!(solids(&s), (vec![body], vec![]));
    assert!(s.visible().preview.is_none());
}

#[test]
fn a_command_that_cannot_start_still_ends_the_old_one_visibly() {
    // `run` ends the running command before it finds that the new one
    // cannot start (Close in a session of its own, without a workspace):
    // the view must still learn that the fillet preview is gone. (Normal
    // View with nothing to look at was the example before view commands
    // became transparent; it now leaves the fillet running.)
    let (mut s, body) = fillet_with_preview();
    s.cx.selection.clear();
    let before = s.generation;
    assert!(!s.run("close"), "a session of its own closes nothing");
    assert_eq!(s.active_id(), None);
    assert_ne!(s.generation, before);
    assert_eq!(solids(&s), (vec![body], vec![]));
}

#[test]
fn the_visible_planes_sketches_and_solids() {
    let mut s = Session::new();
    let planes = |s: &Session| s.visible().planes.len();
    assert_eq!(planes(&s), 3, "the three reference planes");
    assert!(s.visible().solids.is_empty());
    let sketch = rectangle_sketch(&mut s);
    // The sketch being edited is shown, marked active.
    let shown = s.visible();
    assert_eq!(shown.sketches.len(), 1);
    assert_eq!(shown.sketches[0].id, sketch);
    assert!(shown.sketches[0].active);
    assert!(s.run("exit_sketch"));
    assert!(!s.visible().sketches[0].active);
    assert!(s.run("pad"));
    s.ok();
    // Padded: the sketch is consumed (hidden), the body is drawn.
    let body = s.cx.build.shapes[0].feature;
    assert!(s.visible().sketches.is_empty());
    assert_eq!(solids(&s), (vec![body], vec![]));
    // Hiding a plane removes its symbol; hiding the pad hides the body.
    let xy = s.cx.doc.state.features[0].id;
    s.cx.select_only(xy);
    assert!(s.run("hide_show"));
    assert_eq!(planes(&s), 2);
    assert!(s.visible().planes.iter().all(|(id, _)| *id != xy));
    let pad = s.cx.doc.state.features.last().unwrap().id;
    s.cx.select_only(pad);
    assert!(s.run("hide_show"));
    assert_eq!(solids(&s), (vec![], vec![]));
}

#[test]
fn a_pad_preview_is_drawn_over_the_body() {
    let mut s = Session::new();
    block(&mut s);
    let body = s.cx.build.shapes[0].feature;
    // A second sketch on the top face's plane, padded again: the tool is
    // drawn over the body, which stays.
    rectangle_sketch(&mut s);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    assert!(s.visible().preview.is_some());
    assert_eq!(solids(&s), (vec![body], vec![]));
}

// ---- camera requests --------------------------------------------------------

/// View commands are transparent. With Edge Fillet open and an
/// edge picked, every view command (from the view toolbar or the command
/// search, both `run`) turns the camera and leaves the command, its dialog, its
/// picked edge and its preview as they were; OK then makes the fillet.
#[test]
fn view_commands_keep_the_running_command_and_its_picks() {
    let (mut s, _) = fillet_with_preview();
    let dialog = s.dialog();
    assert!(dialog.is_some());
    for (id, request) in [
        ("fit_all", Some(ViewRequest::FitAll)),
        ("view_iso", Some(ViewRequest::Iso)),
        ("view_front", Some(ViewRequest::Front)),
        ("view_back", Some(ViewRequest::Back)),
        ("view_left", Some(ViewRequest::Left)),
        ("view_right", Some(ViewRequest::Right)),
        ("view_top", Some(ViewRequest::Top)),
        ("view_bottom", Some(ViewRequest::Bottom)),
    ] {
        s.cx.view_requests.clear();
        assert!(s.run(id), "{id} runs while Edge Fillet is open");
        assert_eq!(s.active_id(), Some("edge_fillet"), "{id} ended the command");
        assert_eq!(s.dialog(), dialog, "{id} changed the dialog");
        assert!(s.preview.is_some(), "{id} dropped the preview");
        assert_eq!(s.cx.last_view_request(), request, "{id}");
    }
    // Normal View with no plane to look at does nothing, and ends nothing.
    assert!(!s.run("normal_view"));
    assert_eq!(s.active_id(), Some("edge_fillet"));
    let features = s.cx.doc.state.features.len();
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    assert_eq!(
        s.cx.doc.state.features.len(),
        features + 1,
        "the fillet was made with the edge picked before the view commands"
    );
}

/// A view command found with the command search while Pocket is open keeps
/// Pocket and its dialog (Bottom from the search closed it).
#[test]
fn a_view_command_from_the_search_keeps_the_pocket_dialog() {
    let mut s = Session::new();
    block(&mut s);
    rectangle_sketch(&mut s);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    let dialog = s.dialog();
    assert!(dialog.is_some());
    s.cx.view_requests.clear();
    s.run_found("view_bottom");
    assert_eq!(s.cx.last_view_request(), Some(ViewRequest::Bottom));
    assert_eq!(s.active_id(), Some("pocket"));
    assert_eq!(s.dialog(), dialog);
}

#[test]
fn entering_a_sketch_saves_the_view_once_and_leaving_restores_it() {
    let mut s = Session::new();
    s.cx.view_requests.clear();
    let first = rectangle_sketch(&mut s);
    assert!(matches!(
        s.cx.view_requests.as_slice(),
        [ViewRequest::Save, ViewRequest::NormalTo(_)]
    ));
    // Another sketch opened from the Sketcher keeps the view saved before
    // the first one.
    s.cx.view_requests.clear();
    assert!(s.run("exit_sketch"));
    s.cx.view_requests.clear();
    let other = rectangle_sketch(&mut s);
    assert_ne!(other, first);
    s.cx.view_requests.clear();
    s.activate(first);
    assert_eq!(s.cx.active_sketch, Some(first));
    assert!(matches!(
        s.cx.view_requests.as_slice(),
        [ViewRequest::NormalTo(_)]
    ));
    assert!(s.run("exit_sketch"));
    assert_eq!(s.cx.last_view_request(), Some(ViewRequest::Restore));
}

#[test]
fn requests_made_before_the_view_draws_are_all_kept() {
    // Entering a sketch and a view command before the front end draws: the
    // Save is not overwritten (the old single slot lost it).
    let mut s = Session::new();
    s.cx.view_requests.clear();
    rectangle_sketch(&mut s);
    assert!(s.run("view_iso"));
    assert!(matches!(
        s.cx.view_requests.as_slice(),
        [
            ViewRequest::Save,
            ViewRequest::NormalTo(_),
            ViewRequest::Iso
        ]
    ));
}

#[test]
fn undoing_the_sketch_while_in_it_restores_the_view() {
    let mut s = Session::new();
    rectangle_sketch(&mut s);
    s.cx.view_requests.clear();
    // Undo back past the sketch's creation: it no longer exists.
    while s.cx.active_sketch.is_some() && s.cx.doc.can_undo() {
        assert!(s.run("undo"));
    }
    assert_eq!(s.cx.active_sketch, None);
    assert_eq!(s.cx.view_requests, vec![ViewRequest::Restore]);
}

#[test]
fn a_new_or_opened_document_does_not_inherit_camera_requests() {
    for open in [false, true] {
        let mut s = Session::new();
        rectangle_sketch(&mut s);
        // Still in the Sketcher, the Save and NormalTo not yet drawn.
        assert!(s.cx.view_requests.contains(&ViewRequest::Save));
        if open {
            let text = Document::new().to_json();
            assert!(s.opened(&text, None));
        } else {
            s.load(Document::new());
        }
        assert_eq!(s.cx.active_sketch, None);
        assert_eq!(s.cx.view_requests, vec![ViewRequest::FitAll]);
    }
}
