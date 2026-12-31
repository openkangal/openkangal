// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pointer on a sheet (docs/design/drafting.md, "17. A drawing by its
//! things"): clicks at places and on named parts of a view, drags of views,
//! dimensions and notes, and all of them again from the journal.

use super::drawing_tests::{bracket_and_drawing, front_view, view_id};
use crate::command::SelItem;
use crate::doc::FeatureId;
use crate::drawing::{self, CachedPrim, Drawing, View};
use crate::drawing_dim::{Dimension, RefPoint};
use crate::journal::Step;
use crate::view_parts::{point_of, PartKind, PartName};
use crate::workspace::Workspace;
use glam::DVec2;

fn drawn(ws: &Workspace) -> &Drawing {
    ws.cx.doc.drawing().unwrap()
}

fn view(ws: &Workspace, id: u64) -> &View {
    drawn(ws).view(id).unwrap().1
}

/// The longest line of view `id` that comes from the 3D.
fn longest(ws: &Workspace, id: u64) -> PartName {
    let long = |prim: &CachedPrim| match prim {
        CachedPrim::Line { a, b } => DVec2::from_array(*a).distance(DVec2::from_array(*b)),
        _ => 0.0,
    };
    let edges = view(ws, id).cache.edges.iter().enumerate();
    let (index, _) = edges
        .filter(|(_, e)| e.source.is_some())
        .max_by(|a, b| long(&a.1.prim).total_cmp(&long(&b.1.prim)))
        .unwrap();
    PartName::whole(PartKind::Edge, index)
}

/// Empty paper 20 mm above view `id`.
fn above(ws: &Workspace, id: u64) -> DVec2 {
    let rects = ws.drawing_view_rects();
    let (_, lo, hi) = rects.into_iter().find(|r| r.0 == id).unwrap();
    DVec2::new((lo.x + hi.x) / 2.0, hi.y + 20.0)
}

/// A dimension on `parts` of view `id`, placed above it.
fn dimension(ws: &mut Workspace, id: u64, parts: &[PartName]) -> FeatureId {
    assert!(ws.run("drw_dimension"));
    for name in parts {
        ws.drawing_click_part(drawing::item(id), *name).unwrap();
        assert_eq!(ws.active_id(), Some("drw_dimension"), "it waits for more");
    }
    let place = above(ws, id);
    ws.drawing_click(place);
    assert!(ws.active_id().is_none(), "the last click places it");
    drawing::item(view(ws, id).dimensions.last().unwrap().id)
}

/// The two ends of lines of view `id` that lie furthest apart along its
/// diagonal.
fn corners(ws: &Workspace, id: u64) -> [PartName; 2] {
    let mut ends = Vec::new();
    for (index, e) in view(ws, id).cache.edges.iter().enumerate() {
        if e.source.is_none() || !matches!(e.prim, CachedPrim::Line { .. }) {
            continue;
        }
        for which in [RefPoint::Start, RefPoint::End] {
            let point = Some(which);
            let kind = PartKind::Edge;
            let at = point_of(&e.prim, which).unwrap();
            ends.push((at.x + at.y, PartName { kind, index, point }));
        }
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    [ends[0].1, ends[ends.len() - 1].1]
}

#[test]
fn a_drawing_made_with_the_pointer_is_made_again_from_its_journal() {
    let (mut ws, _, _) = bracket_and_drawing();
    let front = front_view(&mut ws);
    let at = view(&ws, front).position();
    let name = longest(&ws, front);
    let width = dimension(&mut ws, front, &[name]);
    assert!(ws.run("drw_section_view"));
    ws.click(drawing::item(front), false);
    ws.drawing_click(at + DVec2::new(-60.0, -15.0));
    ws.drawing_click(at + DVec2::new(60.0, -15.0));
    let section = view_id(&ws, "Section view A-A");
    assert!(ws.run("drw_text"));
    ws.set_field_text("f_drw_text", "Break sharp edges");
    ws.drawing_click(DVec2::new(60.0, 60.0));
    let note = drawing::item(drawn(&ws).active().annotations[0].id);
    ws.drawing_move(width, &[DVec2::new(4.0, 3.0)]).unwrap();
    ws.drawing_move(note, &[DVec2::new(15.0, 0.0)]).unwrap();
    let before = view(&ws, section).position();
    ws.drawing_move(drawing::item(front), &[DVec2::new(8.0, 5.0)])
        .unwrap();
    assert!(
        (view(&ws, section).position() - before).length() > 1.0,
        "the section comes along"
    );
    let wanted = drawn(&ws).clone();
    let text = ws.journal().text();
    assert!(ws.run("new_drawing"));
    let result = ws.run_macro(&text).expect("a journal");
    assert!(result.failure.is_none(), "{:?}", result.failure);
    let made = drawn(&ws);
    assert!(made.sheets == wanted.sheets, "the same sheets");
}

#[test]
fn a_drag_in_steps_is_one_step_of_the_journal_and_one_undo() {
    let (mut ws, _, _) = bracket_and_drawing();
    let front = front_view(&mut ws);
    let at = view(&ws, front).position();
    let steps = ws.journal().steps.len();
    for _ in 0..4 {
        ws.drawing_move_view(0, DVec2::new(2.0, 1.0));
    }
    ws.drawing_move_end();
    let journal = ws.journal();
    assert_eq!(journal.steps.len(), steps + 1);
    let Some(Step::SheetMove { feature, by }) = journal.steps.last() else {
        panic!("a move: {:?}", journal.steps.last());
    };
    assert_eq!(*feature, drawing::item(front));
    assert_eq!(*by, [[8.0, 4.0]]);
    assert!(ws.run("undo"));
    assert_eq!(view(&ws, front).position(), at);
}

/// A dimension between two points turns to measure another way while it is
/// pulled round them; its journal still puts it where the hand did.
#[test]
fn a_dimension_pulled_round_its_points_comes_out_the_same() {
    let (mut ws, _, _) = bracket_and_drawing();
    let front = front_view(&mut ws);
    let ends = corners(&ws, front);
    let id = dimension(&mut ws, front, &ends);
    let index = (ws.drawing_views().iter())
        .position(|v| Some(&v.name) == ws.drawing_item_name(id).as_ref())
        .unwrap();
    // Down between its two points, where it measures along them, not to the
    // middle of the view: the upright of the bracket is higher than both.
    let v = view(&ws, front);
    let above = v.to_sheet(v.dimensions[0].at()).y;
    let (a, b, _) = v.dimensions[0].linear_frame().unwrap();
    let down = above - v.to_sheet((a + b) / 2.0).y;
    for (x, y) in [(3.0, -10.0), (0.0, 10.0 - down), (6.0, 4.0)] {
        ws.drawing_move_view(index, DVec2::new(x, y));
    }
    ws.drawing_move_end();
    let placed = view(&ws, front).dimensions[0].clone();
    let Some(Step::SheetMove { by, .. }) = ws.journal().steps.last().cloned() else {
        panic!("a move");
    };
    assert!(by.len() > 1, "it turned on the way: {by:?}");
    assert!(ws.run("undo"));
    let legs: Vec<DVec2> = by.into_iter().map(DVec2::from_array).collect();
    ws.drawing_move(id, &legs).unwrap();
    let again = &view(&ws, front).dimensions[0];
    assert!((again.at() - placed.at()).length() < 1e-9);
    let slid = |d: &Dimension| d.text_shift.unwrap_or(0.0);
    assert!((slid(again) - slid(&placed)).abs() < 1e-9);
}

/// Several things dragged at once come back with one Undo, and none goes
/// when one of them cannot.
#[test]
fn several_things_move_as_one_step_or_not_at_all() {
    let (mut ws, _, _) = bracket_and_drawing();
    let front = front_view(&mut ws);
    let name = longest(&ws, front);
    let width = dimension(&mut ws, front, &[name]);
    let item = drawing::item(front);
    let was = drawn(&ws).clone();
    let up = DVec2::new(0.0, 6.0);
    let sheet = drawing::item(was.active_sheet);
    let (which, why) = ws.drawing_move_all(&[(item, up), (sheet, up)]).unwrap_err();
    assert_eq!((which, why.key), (sheet, "refuse_sheet_item_not_shown"));
    assert!(drawn(&ws).sheets == was.sheets, "nothing moved");
    ws.drawing_move_all(&[(item, up), (width, up)]).unwrap();
    let moved = drawn(&ws).clone();
    let by = view(&ws, front).position() - was.view(front).unwrap().1.position();
    assert!((by - up).length() < 1e-9);
    assert!(moved.sheets != was.sheets);
    let text = ws.journal().text();
    assert!(ws.run("undo"));
    assert!(drawn(&ws).sheets == was.sheets, "one Undo takes both back");
    assert!(ws.run("new_drawing"));
    let result = ws.run_macro(&text).expect("a journal");
    assert!(result.failure.is_none(), "{:?}", result.failure);
    assert!(drawn(&ws).sheets == moved.sheets, "the journal has both");
}

#[test]
fn what_cannot_be_clicked_or_moved_says_why() {
    let (mut ws, _, _) = bracket_and_drawing();
    let front = front_view(&mut ws);
    let item = drawing::item(front);
    let key = |r: Result<(), crate::session::Refusal>| r.unwrap_err().key;
    let edge = longest(&ws, front);
    // No tool waits for a point.
    let refused = ws.drawing_click_part(item, edge).unwrap_err();
    assert_eq!(refused.key, "refuse_no_sheet_point");
    assert!(ws.run("drw_dimension"));
    let none = PartName::whole(PartKind::Edge, 100_000);
    let refused = ws.drawing_click_part(item, none).unwrap_err();
    assert_eq!(refused.key, "refuse_view_part_unknown");
    ws.cancel();
    // A view made from another moves only in line with it.
    assert!(ws.run("drw_projection_view"));
    ws.click(item, false);
    ws.ok();
    let left = drawing::item(view_id(&ws, "Left view"));
    let up = ws.drawing_move(left, &[DVec2::new(0.0, 9.0)]);
    assert_eq!(key(up), "refuse_sheet_move_in_line");
    // A sheet has no place on a sheet.
    let sheet = drawing::item(drawn(&ws).active_sheet);
    let moved = ws.drawing_move(sheet, &[DVec2::ONE]);
    assert_eq!(key(moved), "refuse_sheet_item_not_shown");
}

#[test]
fn a_click_beside_everything_clears_the_selection() {
    let (mut ws, _, _) = bracket_and_drawing();
    let front = front_view(&mut ws);
    let at = view(&ws, front).position();
    ws.drawing_click(at);
    assert_eq!(ws.cx.selection, [SelItem::Feature(drawing::item(front))]);
    ws.drawing_click(DVec2::new(-50.0, -50.0));
    assert!(ws.cx.selection.is_empty());
    assert_eq!(ws.journal().steps.last(), Some(&Step::ClickEmpty));
}
