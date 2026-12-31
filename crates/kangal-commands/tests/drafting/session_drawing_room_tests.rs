// SPDX-License-Identifier: AGPL-3.0-or-later
//! Views that belong together stay in line whatever the room, and what does
//! not go on the sheet is said, with the scale and the sheet that take it
//! (docs/design/drawing-views.md, "Scale and place of a new view").

use super::drawn_parts::*;
use crate::drawing::{Paper, Projection, View};
use crate::drawing_view as dv;
use crate::drawing_view_label::with_label;
use crate::drawing_view_room::{meets, Rect};
use crate::workspace::Workspace;
use glam::DVec2;

/// The box of a view with its name.
fn named(v: &View) -> Rect {
    with_label(v, dv::sheet_rect(v, dv::extent(v, None)))
}

fn views(ws: &Workspace) -> Vec<View> {
    let d = ws.cx.doc.drawing().unwrap();
    d.active().views.clone()
}

fn by_name(ws: &Workspace, name: &str) -> View {
    let all = views(ws);
    let names: Vec<&String> = all.iter().map(|v| &v.name).collect();
    let found = all.iter().find(|v| v.name == name);
    found.unwrap_or_else(|| panic!("{name}: {names:?}")).clone()
}

/// Every view with its name is inside the frame, clear of the title block
/// and at least 5 mm from every other.
fn tidy(ws: &Workspace) {
    let sheet = ws.cx.doc.drawing().unwrap().active().clone();
    let size = sheet.size();
    let block = (
        DVec2::new(size.x - 190.0, 10.0),
        DVec2::new(size.x - 10.0, 46.0),
    );
    let all = views(ws);
    for (i, v) in all.iter().enumerate() {
        let r = named(v);
        assert!(r.0.x >= 20.0 && r.0.y >= 10.0, "{} {r:?}", v.name);
        assert!(
            r.1.x <= size.x - 10.0 && r.1.y <= size.y - 10.0,
            "{} {r:?}",
            v.name
        );
        assert!(!meets(r, block, 0.0), "{} {r:?} on the title block", v.name);
        for o in &all[..i] {
            let q = named(o);
            assert!(!meets(r, q, 4.99), "{} {r:?} and {} {q:?}", v.name, o.name);
        }
    }
}

/// The part 120 x 40 x 225 on an empty A3 sheet.
fn tall_on_a3() -> Workspace {
    let mut ws = drawing_of(|s| block(s, 120.0, 40.0, 225.0));
    ws.cx.doc.drawing_mut().unwrap().active_mut().paper = Paper::A3;
    ws
}

fn ask(ws: &mut Workspace, scale: &str, with: usize) {
    assert!(ws.run("drw_front_view"));
    choose(ws, "f_drw_plane", 2);
    choose(ws, "f_drw_with", with);
    ws.set_field_text("f_drw_scale", scale);
}

/// `side`: +1 where the view from the left stands right of the front view
/// and the one from above below it (first angle), -1 the other way.
fn in_line(ws: &Workspace, side: f64) {
    let at = |name: &str| by_name(ws, name).position();
    let (front, left, top) = (at("Front view"), at("Left view"), at("Top view"));
    assert!((left.y - front.y).abs() < 1e-9, "{left} {front}");
    assert!((top.x - front.x).abs() < 1e-9, "{top} {front}");
    assert!((left.x - front.x) * side > 0.0, "{left} {front}");
    assert!((top.y - front.y) * side < 0.0, "{top} {front}");
}

#[test]
fn views_too_large_for_the_sheet_are_said_and_the_scale_that_fits_is_offered() {
    let mut ws = tall_on_a3();
    let depth = ws.cx.doc.undo_depth();
    ask(&mut ws, "1:1", 2);
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_no_room"));
    assert_eq!(ws.active_id(), Some("drw_front_view"));
    assert!(views(&ws).is_empty(), "none is made");
    assert_eq!(ws.cx.doc.undo_depth(), depth);
    // 225 and 40 high, 32 between them and 11 for the last name, of 267.
    let needs = ws.field_text("f_drw_room_needs");
    assert!(
        needs.contains("x 308 mm") && needs.contains("1:1"),
        "{needs}"
    );
    assert_eq!(ws.field_text("f_drw_room_has"), "380 x 267 mm");
    assert_eq!(ws.field_text("f_drw_room_fit_scale"), "1:2");
    assert_eq!(ws.field_text("f_drw_room_fit_sheet"), "A2 (1:1)");

    ws.press("f_drw_room_scale");
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let all = views(&ws);
    assert_eq!(all.len(), 4);
    assert!(all.iter().all(|v| v.scale == 0.5));
    in_line(&ws, 1.0);
    tidy(&ws);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
}

#[test]
fn the_larger_sheet_takes_them_at_the_scale_typed() {
    for (method, side) in [
        (Projection::FirstAngle, 1.0),
        (Projection::ThirdAngle, -1.0),
    ] {
        let mut ws = tall_on_a3();
        let drawing = ws.cx.doc.drawing_mut().unwrap();
        drawing.active_mut().projection = method;
        ask(&mut ws, "1:1", 2);
        ws.ok();
        assert_eq!(ws.error, Some("err_drw_no_room"));
        ws.press("f_drw_room_sheet");
        assert!(ws.active_id().is_none(), "{:?}", ws.error);
        let sheet = ws.cx.doc.drawing().unwrap().active().clone();
        assert_eq!(sheet.paper, Paper::A2);
        assert!(sheet.views.iter().all(|v| v.scale == 1.0));
        in_line(&ws, side);
        tidy(&ws);
        // One step back: no views, and the sheet as it was.
        assert!(ws.run("undo"));
        let sheet = ws.cx.doc.drawing().unwrap().active();
        assert_eq!((sheet.paper, sheet.views.len()), (Paper::A3, 0));
    }
}

/// Over the frame only when told to, and in line even then.
#[test]
fn placed_all_the_same_they_are_still_in_line() {
    let mut ws = tall_on_a3();
    ask(&mut ws, "1:1", 1);
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_no_room"));
    ws.press("f_drw_room_over");
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    assert_eq!(views(&ws).len(), 3);
    in_line(&ws, 1.0);
}

/// Without a typed scale the first views take one that fits by themselves.
#[test]
fn the_first_views_find_their_scale() {
    let mut ws = tall_on_a3();
    ask(&mut ws, "", 4);
    ok(&mut ws);
    assert_eq!(views(&ws).len(), 7);
    let sheet = ws.cx.doc.drawing().unwrap().active();
    assert_eq!(sheet.scale, sheet.views[0].scale);
    assert!(sheet.scale < 1.0);
    in_line(&ws, 1.0);
    tidy(&ws);
}

/// A view that comes later finds no room in its column: the front view, and
/// what is lined up with it, make some.
#[test]
fn views_lined_up_move_together_to_make_room() {
    let mut ws = drawing_of(|s| block(s, 60.0, 50.0, 100.0));
    ws.cx.doc.drawing_mut().unwrap().active_mut().paper = Paper::A3;
    let id = front(&mut ws, 2, "1:1");
    // Low on the sheet: 50 and the names do not go below it.
    let at = view(&ws, id).position();
    let low = DVec2::new(0.0, 60.0 - named(&view(&ws, id)).0.y);
    ws.cx
        .doc
        .drawing_mut()
        .unwrap()
        .view_mut(id)
        .unwrap()
        .position = (at + low).to_array();
    run_on(&mut ws, "drw_projection_view", id);
    ok(&mut ws);
    let left = last_view(&ws);
    run_on(&mut ws, "drw_projection_view", id);
    choose(&mut ws, "f_drw_direction", 2);
    ok(&mut ws);
    in_line(&ws, 1.0);
    tidy(&ws);
    let up = view(&ws, id).position() - (at + low);
    assert!(up.y > 0.0, "{up}");
    let moved = view(&ws, left.id).position() - left.position();
    assert!(moved.distance(up) < 1e-9, "{moved} {up}");
}

/// A table in the row is passed, not walked round.
#[test]
fn a_view_slides_along_its_row_past_a_table() {
    let mut ws = drawing_of(housing);
    let main = front(&mut ws, 0, "1:2");
    let hi = named(&view(&ws, main)).1;
    assert!(ws.run("drw_table"));
    assert!(ws.drawing_point(hi + v(10.0, 0.0)));
    run_on(&mut ws, "drw_projection_view", main);
    ok(&mut ws);
    let (left, table) = (
        last_view(&ws),
        ws.cx.doc.drawing().unwrap().active().tables[0].rect(&Default::default()),
    );
    assert!((left.position().y - view(&ws, main).position().y).abs() < 1e-9);
    assert!(named(&left).0.x >= table.1.x + 4.99);
}

/// The click that asks for a view says what is in its way, as OK does.
#[test]
fn a_section_clicked_where_it_has_no_room_says_so() {
    let mut ws = tall_on_a3();
    let id = front(&mut ws, 2, "1:1");
    let at = view(&ws, id).position();
    run_on(&mut ws, "drw_section_view", id);
    ws.drawing_click(at - v(80.0, 0.0));
    assert_eq!(ws.error, None);
    ws.drawing_click(at + v(80.0, 0.0));
    assert_eq!(ws.error, Some("err_drw_no_room"));
    assert_eq!(ws.active_id(), Some("drw_section_view"));
    assert_eq!(views(&ws).len(), 1, "none is made");
    ws.press("f_drw_room_sheet");
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    assert_eq!(last_view(&ws).name, "Section view A-A");
}

/// Two clicks at one place make no view; the next two do.
#[test]
fn a_view_clicked_too_small_says_so_and_starts_again() {
    for (command, why) in [
        ("drw_section_view", "err_drw_line"),
        ("drw_detail_view", "err_drw_radius"),
    ] {
        let mut ws = drawing_of(|s| block(s, 60.0, 40.0, 20.0));
        let id = front(&mut ws, 0, "1:1");
        let at = view(&ws, id).position();
        run_on(&mut ws, command, id);
        ws.drawing_click(at);
        ws.drawing_click(at);
        assert_eq!(ws.error, Some(why), "{command}");
        assert_eq!(ws.active_id(), Some(command));
        ws.drawing_click(at - v(40.0, 0.0));
        assert_eq!(ws.error, None, "{command}");
        ws.drawing_click(at + v(40.0, 0.0));
        assert!(ws.active_id().is_none(), "{command}: {:?}", ws.error);
        assert_eq!(views(&ws).len(), 2, "{command}");
    }
}
