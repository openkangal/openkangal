// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dimensions interrupted and moved to other edges, notes put on further
//! edges, points in a table (docs/design/drafting.md, sections 15 and 16),
//! on a drawing of a plate 100 x 60 with a hole.

use super::drawn_parts::*;
use crate::command::FieldValue;
use crate::common::plates::pad_of;
use crate::drawing::{self, View};
use crate::drawing_annot::{AnnotKind, Annotation};
use crate::drawing_dim::Dimension;
use crate::session::Session;
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_kernel::draw2d::{LineType, Prim};

fn plate(s: &mut Session) {
    pad_of(s, 100.0, 60.0, 12.0, Some((v(50.0, 30.0), 10.0)));
    s.cx.doc.state.properties.part_number = Some("PLT-100".into());
    s.refresh();
}

/// The drawing of the plate and its view from above at 1:1. Points are
/// given from the plate's lower left corner.
fn drawn() -> (Workspace, u64, DVec3) {
    let mut ws = drawing_of(plate);
    let id = front(&mut ws, 0, "1:1");
    let source = view(&ws, id).source.unwrap();
    let (lo, _) = ws.cx.drawing.get(&source).unwrap().bounds.unwrap();
    (ws, id, lo)
}

/// The length of the lower edge, its line 20 below it.
fn width(ws: &mut Workspace, id: u64, lo: DVec3) -> Dimension {
    ws.click_empty();
    assert!(ws.run("drw_dimension"));
    ws.set_field_text("f_drw_dim_prefix", "abt. ");
    click(ws, id, lo + DVec3::new(30.0, 0.0, 0.0));
    click(ws, id, lo + DVec3::new(50.0, -20.0, 0.0));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    view(ws, id).dimensions[0].clone()
}

/// Is a line drawn through `p` on the sheet?
fn drawn_at(ws: &Workspace, v: &View, p: DVec3) -> bool {
    let at = v.to_sheet(v.frame.view_frame().to_plane(p));
    let on = |prim: &Prim| match prim {
        Prim::Line { a, b } => {
            let t = ((at - *a).dot(*b - *a) / (*b - *a).length_squared()).clamp(0.0, 1.0);
            at.distance(*a + (*b - *a) * t) < 1e-3
        }
        _ => false,
    };
    let sheet = ws.drawing_sheet().unwrap();
    sheet.strokes.iter().any(|s| on(&s.prim))
}

#[test]
fn an_extension_line_is_interrupted_and_made_whole() {
    let (mut ws, id, lo) = drawn();
    width(&mut ws, id, lo);
    let shown = view(&ws, id);
    let on_left = |y: f64| lo + DVec3::new(0.0, -y, 0.0);
    assert!(drawn_at(&ws, &shown, on_left(8.0)));
    ws.click_empty();
    assert!(ws.run("drw_dim_interrupt"));
    click(&mut ws, id, on_left(5.0));
    click(&mut ws, id, on_left(11.0));
    let gaps = view(&ws, id).dimensions[0].gaps.clone();
    assert_eq!(gaps.len(), 1);
    assert!((gaps[0].from - 5.0).abs() < 1e-6 && (gaps[0].to - 11.0).abs() < 1e-6);
    assert!(!drawn_at(&ws, &shown, on_left(8.0)));
    assert!(drawn_at(&ws, &shown, on_left(3.0)));
    assert!(drawn_at(&ws, &shown, on_left(15.0)));
    // The other extension line is whole.
    assert!(drawn_at(&ws, &shown, on_left(8.0) + DVec3::X * 100.0));
    round_trip(&ws);
    // A click on its row takes it back.
    ws.set_field(
        "f_drw_dim_gaps",
        FieldValue::List {
            rows: 1,
            selected: Some(0),
        },
    );
    assert!(view(&ws, id).dimensions[0].gaps.is_empty());
    assert!(drawn_at(&ws, &shown, on_left(8.0)));
    ok(&mut ws);
}

#[test]
fn a_dimension_goes_to_other_edges_and_keeps_its_text() {
    let (mut ws, id, lo) = drawn();
    let old = width(&mut ws, id, lo);
    assert!((old.measured().unwrap() - 100.0).abs() < 1e-6);
    ws.click_empty();
    assert!(ws.run("drw_dim_reroute"));
    click(&mut ws, id, lo + DVec3::new(50.0, -20.0, 0.0));
    // A circle makes no length alone.
    click(&mut ws, id, lo + DVec3::new(60.0, 30.0, 0.0));
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_reroute_kind"));
    ws.cancel();
    assert_eq!(view(&ws, id).dimensions[0], old);
    // The left edge, alone: OK.
    ws.click_empty();
    assert!(ws.run("drw_dim_reroute"));
    click(&mut ws, id, lo + DVec3::new(50.0, -20.0, 0.0));
    click(&mut ws, id, lo + DVec3::new(0.0, 20.0, 0.0));
    ok(&mut ws);
    let new = view(&ws, id).dimensions[0].clone();
    assert!((new.measured().unwrap() - 60.0).abs() < 1e-6, "{new:?}");
    assert_eq!((new.id, &new.prefix), (old.id, &old.prefix));
    // Two edges: it moves with the second click.
    ws.click_empty();
    assert!(ws.run("drw_dim_reroute"));
    ws.click(drawing::item(new.id), false);
    click(&mut ws, id, lo + DVec3::new(30.0, 0.0, 0.0));
    click(&mut ws, id, lo + DVec3::new(30.0, 60.0, 0.0));
    assert!(ws.active_id().is_none());
    let last = view(&ws, id).dimensions[0].clone();
    assert_eq!(last.refs.len(), 2);
    assert!((last.measured().unwrap() - 60.0).abs() < 1e-6);
}

fn notes(ws: &Workspace, id: u64) -> Vec<Annotation> {
    view(ws, id).annotations
}

#[test]
fn a_linked_text_and_a_balloon_are_put_on_further_edges() {
    let (mut ws, id, lo) = drawn();
    let on = |x: f64, y: f64| lo + DVec3::new(x, y, 0.0);
    ws.click_empty();
    assert!(ws.run("drw_text_leader"));
    ws.set_field_text("f_drw_text", "<PartNumber>");
    click(&mut ws, id, on(30.0, 0.0));
    click(&mut ws, id, on(40.0, -15.0));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    assert!(ws.run("drw_note_replicate"));
    // Beside every edge there is nothing to put it on.
    click(&mut ws, id, on(25.0, 45.0));
    assert_eq!(notes(&ws, id).len(), 1);
    click(&mut ws, id, on(30.0, 60.0));
    ok(&mut ws);
    let made = notes(&ws, id);
    assert_eq!(made.len(), 2);
    let said = |a: &Annotation| match &a.kind {
        AnnotKind::Text { links, leader, .. } => (links["PartNumber"].clone(), leader.is_some()),
        other => panic!("{other:?}"),
    };
    assert_eq!(said(&made[1]), ("PLT-100".to_owned(), true));
    // As far from the upper edge as the first from the lower one.
    let by = made[1].at() - made[0].at();
    assert!(by.distance(v(0.0, 60.0)) < 1e-6, "{by}");

    ws.click_empty();
    assert!(ws.run("drw_balloon"));
    click(&mut ws, id, on(100.0, 20.0));
    click(&mut ws, id, on(115.0, 30.0));
    assert!(ws.run("drw_note_replicate"));
    click(&mut ws, id, on(0.0, 20.0));
    ok(&mut ws);
    let number = |a: &Annotation| match &a.kind {
        AnnotKind::Balloon { text, .. } => Some(text.clone()),
        _ => None,
    };
    let numbers: Vec<_> = notes(&ws, id).iter().filter_map(number).collect();
    assert_eq!(numbers, ["1", "2"]);
}

#[test]
fn points_of_a_plate_are_listed_from_an_origin() {
    let (mut ws, id, lo) = drawn();
    let on = |x: f64, y: f64| lo + DVec3::new(x, y, 0.0);
    ws.click_empty();
    assert!(ws.run("drw_point_table"));
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_no_points"));
    for (x, y) in [(100.0, 0.0), (0.0, 60.0), (100.0, 60.0), (0.0, 60.0)] {
        click(&mut ws, id, on(x, y));
    }
    let slot = FieldValue::Slot {
        filled: None,
        active: true,
    };
    ws.set_field("f_drw_hole_origin", slot);
    click(&mut ws, id, on(0.0, 0.0));
    ok(&mut ws);
    let table = ws.cx.doc.drawing().unwrap().active().tables[0].table(None);
    // The one clicked twice is out.
    assert_eq!(
        table.rows,
        [["Point", "X", "Y"], ["P1", "100", "0"], ["P2", "100", "60"]]
    );
    let sheet = texts(&ws);
    assert_eq!(sheet.iter().filter(|t| *t == "P2").count(), 2);
    round_trip(&ws);
}

#[test]
fn a_drawn_line_has_a_type_a_width_and_a_colour() {
    let (mut ws, id, lo) = drawn();
    let on = |x: f64, y: f64| lo + DVec3::new(x, y, 0.0);
    let choice = |selected| FieldValue::Choice {
        options: &[],
        selected,
    };
    let pens = |ws: &Workspace| -> Vec<_> {
        let v = view(ws, id);
        let strokes = |a| crate::drawing_annot::view_strokes(&v, a);
        v.annotations.iter().map(|a| strokes(a)[0].pen).collect()
    };
    ws.click_empty();
    assert!(ws.run("drw_line"));
    click(&mut ws, id, on(10.0, 10.0));
    click(&mut ws, id, on(50.0, 10.0));
    assert_eq!(pens(&ws)[0], crate::drawing_pens::visible_pen());
    assert!(view(&ws, id).annotations[0].pen.is_none());
    assert!(ws.run("drw_line"));
    ws.set_field("f_drw_line_type", choice(1));
    ws.set_field("f_drw_line_width", FieldValue::Length(0.7));
    ws.set_field("f_drw_line_colour", choice(2));
    let depth = ws.cx.doc.undo_depth();
    click(&mut ws, id, on(10.0, 20.0));
    click(&mut ws, id, on(50.0, 20.0));
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    let red = pens(&ws)[1];
    assert_eq!((red.line, red.width), (LineType::Dashed, 0.7));
    assert_ne!(red.color, [0, 0, 0]);
    // The properties of the line just made; only the width is changed.
    assert!(ws.run("drw_note_properties"));
    ws.set_field("f_drw_line_width", FieldValue::Length(0.35));
    ok(&mut ws);
    let now = pens(&ws)[1];
    assert_eq!(
        (now.line, now.width, now.color),
        (red.line, 0.35, red.color)
    );
    round_trip(&ws);
}
