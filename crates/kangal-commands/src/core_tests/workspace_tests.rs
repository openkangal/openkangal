// SPDX-License-Identifier: AGPL-3.0-or-later
//! The workspace of open documents (docs/design/workspace.md): New, Open,
//! Close, Exit, the Window cycling, per-document state, the shared values
//! and the clipboard between documents.

use crate::command::{FileRequest, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::journal::Step;
use crate::session::{Answer, Session};
use crate::shortcuts::Shortcut;
use crate::tree_ops::BROKEN;
use crate::workbench::WorkbenchId;
use crate::workspace::{CloseRefusal, DocumentKind, Workspace};
use glam::DVec2;

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

/// A rectangle sketch on `plane` (a plane feature, or a face of a solid
/// given as feature and face index), padded `length` mm.
fn pad(s: &mut Session, on: (FeatureId, Option<usize>), a: DVec2, b: DVec2, length: f64) {
    assert!(s.run("sketch"));
    match on {
        (f, None) => s.click(f, false),
        (f, Some(face)) => s.click_sub(f, crate::naming::SubRef::Face(face), false),
    }
    assert_eq!(s.cx.workbench, WorkbenchId::Sketcher);
    assert!(s.run("rectangle"));
    s.point(a, 0.0);
    s.point(b, 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", crate::command::FieldValue::Length(length));
    s.ok();
    assert!(s.error.is_none(), "{:?}", s.error);
}

/// The index of the face of `feature`'s solid facing +z, highest.
fn top_face(s: &Session, feature: FeatureId) -> (FeatureId, usize) {
    let shape = s.cx.build.shape(feature).expect("a solid");
    let mut best: Option<(usize, f64)> = None;
    for (i, f) in shape.solid.faces.iter().enumerate() {
        if let Some(p) = f.plane() {
            if p.x.cross(p.y).z > 0.99 && best.is_none_or(|b| p.origin.z > b.1 + 1e-9) {
                best = Some((i, p.origin.z));
            }
        }
    }
    (shape.feature, best.expect("a face up").0)
}

fn volume(s: &Session) -> f64 {
    s.cx.build.shapes.iter().map(|b| b.mesh.volume()).sum()
}

fn xy(s: &Session) -> FeatureId {
    id_of(s, "xy plane")
}

#[test]
fn new_adds_a_document_and_makes_it_active() {
    let mut ws = Workspace::new();
    assert_eq!(ws.documents().len(), 1);
    assert_eq!(ws.cx.doc.state.name, "Part1");
    let first = ws.active_document().unwrap();
    pad(
        &mut ws,
        (FeatureId(1), None),
        DVec2::ZERO,
        DVec2::new(10.0, 10.0),
        5.0,
    );
    assert!(ws.run("new"));
    let docs = ws.documents();
    assert_eq!(docs.len(), 2);
    assert_eq!(ws.cx.doc.state.name, "Part2");
    assert!(!ws.cx.doc.is_modified(), "a new part is not modified");
    assert!(docs[1].active && !docs[0].active);
    assert_eq!(docs[1].kind, DocumentKind::Part);
    // The first one is untouched and still modified.
    let s1 = ws.document(first).unwrap();
    assert!(s1.cx.doc.is_modified());
    assert_eq!(s1.cx.build.shapes.len(), 1);
    assert!(ws.cx.build.shapes.is_empty());
    // New asks nothing: no question is pending in either document.
    assert!(ws.confirm.is_none() && s1.confirm.is_none());
}

#[test]
fn close_asks_when_modified_and_closes_on_no() {
    let mut ws = Workspace::new();
    let a = ws.active_document().unwrap();
    assert!(ws.run("new"));
    let b = ws.active_document().unwrap();
    // Unmodified: closes at once; the document before it becomes active.
    assert!(ws.run("close"));
    assert_eq!(ws.active_document(), Some(a));
    assert!(ws.document(b).is_none());
    // Modified: the question first; Cancel keeps it.
    pad(
        &mut ws,
        (FeatureId(1), None),
        DVec2::ZERO,
        DVec2::new(5.0, 5.0),
        5.0,
    );
    assert!(ws.run("close"));
    assert_eq!(ws.confirm, Some("close"));
    ws.answer(Answer::Cancel);
    assert!(ws.confirm.is_none());
    assert_eq!(ws.active_document(), Some(a));
    // No: closed without saving. That was the last one: no document.
    assert!(ws.run("close"));
    ws.answer(Answer::No);
    assert!(!ws.has_document());
    assert!(ws.documents().is_empty());
    assert_eq!(ws.cx.file_request, None, "nothing was saved");
}

#[test]
fn close_with_yes_saves_then_closes() {
    let mut ws = Workspace::new();
    pad(
        &mut ws,
        (FeatureId(1), None),
        DVec2::ZERO,
        DVec2::new(5.0, 5.0),
        5.0,
    );
    assert!(ws.run("new"));
    let b = ws.active_document().unwrap();
    assert!(ws.activate_document(1));
    assert!(ws.run("close"));
    ws.answer(Answer::Yes);
    // The save request; the document closes once it is stored.
    assert_eq!(
        ws.take_file_request(),
        Some(FileRequest::Save { location: None })
    );
    assert_eq!(ws.documents().len(), 2, "still open while saving");
    ws.saved("C:/parts/first.kpart".into());
    assert_eq!(ws.documents().len(), 1);
    assert_eq!(ws.active_document(), Some(b));
    // A cancelled save keeps the document open.
    pad(
        &mut ws,
        (FeatureId(1), None),
        DVec2::ZERO,
        DVec2::new(5.0, 5.0),
        5.0,
    );
    assert!(ws.run("close"));
    ws.answer(Answer::Yes);
    assert!(ws.take_file_request().is_some());
    ws.file_cancelled();
    assert_eq!(ws.active_document(), Some(b));
}

#[test]
fn the_empty_workspace_runs_only_what_needs_no_document() {
    let mut ws = Workspace::new();
    assert!(ws.run("close"));
    assert!(!ws.has_document());
    assert!(!Session::has_document(&ws));
    for id in ["new", "open", "options", "shortcuts", "exit"] {
        assert!(ws.enabled(id), "{id}");
    }
    for id in ["save", "sketch", "pad", "undo", "close", "fit_all", "paste"] {
        assert!(!ws.enabled(id), "{id}");
        assert_eq!(ws.disabled_reason(id), Some("reason_no_document"), "{id}");
    }
    assert!(!ws.run("sketch"));
    assert_eq!(ws.prompt(), crate::i18n::tr(Lang::En, "prompt_no_document"));
    let v = ws.visible();
    assert!(v.planes.is_empty() && v.solids.is_empty() && v.sketches.is_empty());
    assert!(!v.origin_axes, "no part, no origin");
    let names: Vec<_> = ws.ribbon_layout().iter().map(|t| t.name).collect();
    assert_eq!(names, vec![crate::workbench::no_document().name]);
    // Options runs there, and New makes a document again.
    assert!(ws.run("options"));
    assert!(ws.active_id().is_some());
    ws.cancel();
    assert!(ws.run("new"));
    assert!(ws.has_document());
    assert_eq!(ws.cx.doc.state.name, "Part2", "names are not given twice");
    assert_eq!(ws.active_document(), Some(2), "ids are not reused");
}

#[test]
fn ids_are_stable_and_never_reused() {
    let mut ws = Workspace::new();
    ws.run("new");
    ws.run("new");
    assert_eq!(
        ws.documents().iter().map(|d| d.id).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(ws.close_document(2, false), Ok(()));
    ws.run("new");
    assert_eq!(
        ws.documents().iter().map(|d| d.id).collect::<Vec<_>>(),
        vec![1, 3, 4]
    );
    assert_eq!(ws.close_document(2, false), Err(CloseRefusal::Unknown));
    assert_eq!(ws.find("3"), Some(3));
    assert_eq!(ws.find("Part4"), Some(4));
    assert_eq!(ws.find("Part2"), None);
}

#[test]
fn close_document_refuses_a_modified_one_unless_discarded() {
    let mut ws = Workspace::new();
    pad(
        &mut ws,
        (FeatureId(1), None),
        DVec2::ZERO,
        DVec2::new(5.0, 5.0),
        5.0,
    );
    assert_eq!(ws.close_document(1, false), Err(CloseRefusal::Modified));
    assert!(ws.has_document());
    assert_eq!(ws.close_document(1, true), Ok(()));
    assert!(!ws.has_document());
}

#[test]
fn a_file_already_open_is_activated() {
    let mut src = Session::new();
    pad(
        &mut src,
        (FeatureId(1), None),
        DVec2::ZERO,
        DVec2::new(5.0, 5.0),
        5.0,
    );
    let text = src.document_text();
    let mut ws = Workspace::new();
    assert!(ws.run("open"));
    assert_eq!(ws.take_file_request(), Some(FileRequest::Open));
    assert!(ws.opened(&text, Some("C:\\parts\\block.kpart".into())));
    // The untouched Part1 the workspace started with gives way to it.
    assert_eq!(ws.documents().len(), 1);
    let block = ws.active_document().unwrap();
    assert_eq!(ws.cx.doc.state.name, "block");
    ws.new_document();
    // The same file again (the case and slashes of Windows do not matter).
    assert!(ws.opened(&text, Some("c:/parts/block.kpart".into())));
    assert_eq!(ws.documents().len(), 2);
    assert_eq!(ws.active_document(), Some(block));
    // A file that is not a part opens nothing; the active one shows why.
    assert!(!ws.opened("not a part", Some("x.kpart".into())));
    assert_eq!(ws.documents().len(), 2);
    assert_eq!(ws.active_document(), Some(block));
    assert!(ws.notice.is_some());
}

#[test]
fn cycling_goes_round_the_documents() {
    let mut ws = Workspace::new();
    assert!(!ws.enabled("window_next"), "one document: nothing to cycle");
    ws.run("new");
    ws.run("new");
    assert!(ws.enabled("window_next") && ws.enabled("window_previous"));
    assert_eq!(ws.active_document(), Some(3));
    assert!(ws.run("window_next"));
    assert_eq!(ws.active_document(), Some(1));
    assert!(ws.run("window_previous"));
    assert!(ws.run("window_previous"));
    assert_eq!(ws.active_document(), Some(2));
    // Workspace commands are not part of a document's journal.
    for d in [1, 2, 3] {
        let steps = ws.document(d).unwrap().journal().steps;
        assert!(
            steps.iter().all(|s| matches!(s, Step::Note { .. })),
            "{steps:?}"
        );
    }
}

#[test]
fn each_document_keeps_its_workbench_selection_dialog_and_undo() {
    let mut ws = Workspace::new();
    pad(
        &mut ws,
        (FeatureId(1), None),
        DVec2::ZERO,
        DVec2::new(10.0, 10.0),
        5.0,
    );
    let pad1 = id_of(&ws, "Pad.1");
    ws.click(pad1, false);
    // Part2: left in the Sketcher.
    ws.run("new");
    assert!(ws.run("sketch"));
    let plane = xy(&ws);
    ws.click(plane, false);
    assert_eq!(ws.cx.workbench, WorkbenchId::Sketcher);
    // Back to Part1: a Pad dialog open there.
    ws.activate_document(1);
    assert_eq!(ws.cx.workbench, WorkbenchId::PartDesign);
    assert_eq!(ws.cx.selection, vec![SelItem::Feature(pad1)]);
    assert!(ws.run("pad"));
    assert!(ws.dialog().is_some());
    // Part2 again: still in its sketch, no dialog; Part1's dialog stays open.
    ws.activate_document(2);
    assert_eq!(ws.cx.workbench, WorkbenchId::Sketcher);
    assert!(ws.dialog().is_none());
    assert_eq!(ws.document(1).unwrap().active_id(), Some("pad"));
    ws.activate_document(1);
    assert_eq!(ws.active_id(), Some("pad"));
    ws.cancel();
    // Undo is per document.
    assert!(ws.run("undo"));
    assert!(ws.cx.doc.feature(pad1).is_none());
    ws.activate_document(2);
    assert!(ws.cx.doc.can_undo(), "Part2 keeps its own history");
}

#[test]
fn options_shortcuts_and_the_ribbon_are_shared() {
    let mut ws = Workspace::new();
    let mut o = ws.options().clone();
    o.field_decimals = 1;
    o.language = Lang::Tr;
    ws.set_options(o);
    let w = Shortcut::parse("Ctrl+Shift+Q").unwrap();
    ws.set_shortcut("pad", w, false, false);
    ws.run("new");
    assert_eq!(ws.options().field_decimals, 1);
    assert_eq!(ws.lang, Lang::Tr);
    assert_eq!(ws.shortcut_command(&w), Some("pad"));
    // Changed in Part2, seen in Part1.
    let mut o = ws.options().clone();
    o.field_decimals = 5;
    ws.set_options(o);
    ws.activate_document(1);
    assert_eq!(ws.options().field_decimals, 5);
    assert_eq!(ws.shortcut_command(&w), Some("pad"));
    // A new part starts with the user's options too.
    ws.close_document(2, true).unwrap();
    ws.run("close");
    ws.run("new");
    assert_eq!(ws.options().field_decimals, 5);
    assert_eq!(ws.shortcut_command(&w), Some("pad"));
}

#[test]
fn paste_into_another_part_breaks_outside_references() {
    let mut ws = Workspace::new();
    let plane = xy(&ws);
    pad(
        &mut ws,
        (plane, None),
        DVec2::ZERO,
        DVec2::new(20.0, 20.0),
        10.0,
    );
    let pad1 = id_of(&ws, "Pad.1");
    // A boss on the top face of Pad.1: its sketch refers to Pad.1.
    let (owner, face) = top_face(&ws, pad1);
    pad(
        &mut ws,
        (owner, Some(face)),
        DVec2::new(2.0, 2.0),
        DVec2::new(6.0, 6.0),
        5.0,
    );
    let boss = id_of(&ws, "Pad.2");
    ws.click_empty();
    ws.click(pad1, false);
    ws.click(boss, true);
    assert!(ws.run("copy"));
    ws.run("new");
    assert!(ws.enabled("paste"), "the clipboard is shared");
    assert!(ws.run("paste"));
    // Pad.1 and its sketch: the sketch keeps the xy plane (the same plane
    // in every part), so the copy builds.
    let copy1 = id_of(&ws, "Pad.1");
    let sketch1 = id_of(&ws, "Sketch.1");
    assert_eq!(ws.cx.doc.sketch(sketch1).unwrap().support.feature(), plane);
    assert!(ws.cx.build.error(copy1).is_none());
    // The boss's sketch referred to Pad.1 of the other part through a
    // face: inside the copied set, it goes to the copy.
    let sketch2 = id_of(&ws, "Sketch.2");
    assert_eq!(ws.cx.doc.sketch(sketch2).unwrap().support.feature(), copy1);
    assert!(ws.cx.build.errors.is_empty(), "{:?}", ws.cx.build.errors);
    assert!((volume(&ws) - (20.0 * 20.0 * 10.0 + 4.0 * 4.0 * 5.0)).abs() < 1e-3);
    // The boss alone: its support (Pad.1 of Part1) is outside the copied
    // set and cannot be kept in another document.
    ws.activate_document(1);
    ws.click_empty();
    ws.click(boss, false);
    assert!(ws.run("copy"));
    ws.activate_document(2);
    ws.click_empty();
    assert!(ws.run("paste"));
    let lone = id_of(&ws, "Sketch.3");
    assert_eq!(ws.cx.doc.sketch(lone).unwrap().support.feature(), BROKEN);
    assert_eq!(ws.cx.build.error(lone), Some("err_ref_missing"));
    // In its own document the same paste keeps the reference.
    ws.activate_document(1);
    ws.click_empty();
    assert!(ws.run("paste"));
    let own = id_of(&ws, "Sketch.3");
    assert_eq!(ws.cx.doc.sketch(own).unwrap().support.feature(), pad1);
    // New and Open keep the clipboard.
    ws.run("new");
    assert!(ws.enabled("paste"));
}

#[test]
fn each_document_records_its_own_journal() {
    let mut ws = Workspace::new();
    pad(
        &mut ws,
        (FeatureId(1), None),
        DVec2::ZERO,
        DVec2::new(10.0, 10.0),
        5.0,
    );
    ws.run("new");
    assert!(ws.run("sketch"));
    let journal2 = ws.journal().steps;
    ws.activate_document(1);
    let journal1 = ws.journal().steps;
    let runs = |steps: &[Step]| -> Vec<String> {
        steps
            .iter()
            .filter_map(|s| match s {
                Step::Run { command, .. } => Some(command.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(runs(&journal2), vec!["sketch"]);
    assert_eq!(
        runs(&journal1),
        vec!["sketch", "rectangle", "exit_sketch", "pad"]
    );
    // Part1's journal replays into a new part and makes the same pad.
    let text = ws.journal().text();
    ws.run("new");
    let done = ws.run_macro(&text).unwrap();
    assert!(done.failure.is_none(), "{:?}", done.failure);
    assert!(matches!(
        ws.cx.doc.feature(id_of(&ws, "Pad.1")).map(|f| &f.kind),
        Some(FeatureKind::Pad(_))
    ));
}

#[test]
fn exit_asks_for_each_modified_document() {
    let mut ws = Workspace::new();
    pad(
        &mut ws,
        (FeatureId(1), None),
        DVec2::ZERO,
        DVec2::new(5.0, 5.0),
        5.0,
    );
    ws.run("new");
    ws.run("new");
    pad(
        &mut ws,
        (FeatureId(1), None),
        DVec2::ZERO,
        DVec2::new(5.0, 5.0),
        5.0,
    );
    ws.activate_document(2);
    assert!(ws.run("exit"));
    // Part1 first: No.
    assert_eq!(ws.active_document(), Some(1));
    assert_eq!(ws.confirm, Some("close"));
    ws.answer(Answer::No);
    // Then Part3: Cancel stops the exit, every document stays open.
    assert_eq!(ws.active_document(), Some(3));
    ws.answer(Answer::Cancel);
    assert!(!ws.quit);
    assert_eq!(ws.documents().len(), 3);
    // Again, with No twice: the program ends.
    assert!(ws.run("exit"));
    ws.answer(Answer::No);
    ws.answer(Answer::No);
    assert!(ws.quit);
    // Nothing modified: Exit ends at once.
    let mut ws = Workspace::new();
    assert!(ws.run("exit"));
    assert!(ws.quit);
}

#[test]
fn running_against_another_document_leaves_the_active_one() {
    let mut ws = Workspace::new();
    ws.run("new");
    let done = ws.with_document(1, |ws| {
        pad(
            ws,
            (FeatureId(1), None),
            DVec2::ZERO,
            DVec2::new(5.0, 5.0),
            5.0,
        );
        ws.cx.build.shapes.len()
    });
    assert_eq!(done, Some(1));
    assert_eq!(ws.active_document(), Some(2));
    assert!(ws.cx.build.shapes.is_empty());
    assert_eq!(ws.document(1).unwrap().cx.build.shapes.len(), 1);
    assert_eq!(ws.with_document(9, |_| ()), None);
}
