// SPDX-License-Identifier: AGPL-3.0-or-later
//! A click on the sheet that asks for something which cannot be made says
//! why, as OK does, and the command goes on; one that hits nothing says
//! nothing.

use super::drawn_parts::*;
use crate::command::FieldValue;
use crate::common::products::{insert, saved_parts, Disk};
use crate::drawing::{Paper, ViewKind};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// The bore's edge of the housing on its upper face.
const BORE: DVec3 = DVec3::new(12.0, 16.0, 52.0);

/// A drawing of the housing, seen from above at 1:2; the view.
fn housing_above() -> (Workspace, u64) {
    let mut ws = drawing_of(housing);
    let id = front(&mut ws, 0, "1:2");
    (ws, id)
}

/// Clicks free paper `by` from the middle of view `id`.
fn beside(ws: &mut Workspace, id: u64, by: DVec2) {
    let at = view(ws, id).position() + by;
    assert!(ws.drawing_point(at), "{:?} takes no click", ws.active_id());
}

fn refused(ws: &Workspace, why: &str) {
    assert_eq!(ws.error, Some(why));
    assert!(ws.active_id().is_some(), "it goes on");
}

fn done(ws: &Workspace) {
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    assert_eq!(ws.error, None);
}

#[test]
fn a_dimension_with_a_wrong_tolerance() {
    let (mut ws, id) = housing_above();
    let free = v(50.0, 45.0);
    assert!(ws.run("drw_dimension"));
    choose(&mut ws, "f_drw_tolerance", 4);
    ws.set_field_text("f_drw_tol_class", "Q9");
    beside(&mut ws, id, free);
    assert_eq!(ws.error, None, "nothing is there");
    click(&mut ws, id, BORE);
    assert_eq!(ws.error, None);
    beside(&mut ws, id, free);
    refused(&ws, "err_drw_tol_class");
    ws.set_field_text("f_drw_tol_class", "h7");
    beside(&mut ws, id, free);
    done(&ws);
    assert_eq!(view(&ws, id).dimensions.len(), 1);
}

#[test]
fn a_tolerance_frame_and_a_datum_without_their_text() {
    for (command, row, why, text) in [
        ("drw_gdt", "f_drw_gdt_value", "err_drw_gdt_value", "0.1"),
        (
            "drw_datum_feature",
            "f_drw_datum_letter",
            "err_drw_datum_letter",
            "B",
        ),
    ] {
        let (mut ws, id) = housing_above();
        assert!(ws.run(command));
        ws.set_field_text(row, "");
        click(&mut ws, id, BORE);
        beside(&mut ws, id, v(50.0, 45.0));
        refused(&ws, why);
        ws.set_field_text(row, text);
        beside(&mut ws, id, v(50.0, 45.0));
        done(&ws);
        assert_eq!(view(&ws, id).gdt.len(), 1, "{command}");
    }
}

#[test]
fn a_datum_target_without_its_label() {
    let (mut ws, id) = housing_above();
    assert!(ws.run("drw_datum_target"));
    ws.set_field_text("f_drw_datum_target_label", "");
    click(&mut ws, id, BORE);
    beside(&mut ws, id, v(50.0, 45.0));
    refused(&ws, "err_drw_text_empty");
    ws.set_field_text("f_drw_datum_target_label", "a2");
    beside(&mut ws, id, v(50.0, 45.0));
    done(&ws);
    assert_eq!(view(&ws, id).annotations.len(), 1);
}

#[test]
fn a_hole_table_of_a_view_without_holes_or_without_its_part() {
    let mut ws = drawing_of(housing);
    let part = ws.documents()[0].id;
    let id = front(&mut ws, 2, "1:2");
    run_on(&mut ws, "drw_hole_table", id);
    beside(&mut ws, id, v(60.0, 40.0));
    refused(&ws, "err_drw_no_holes");
    ws.cancel();
    ws.close_document(part, true).expect("the part closes");
    ws.sync_products();
    run_on(&mut ws, "drw_hole_table", id);
    beside(&mut ws, id, v(60.0, 40.0));
    refused(&ws, "err_drw_source_closed");
}

#[test]
fn a_region_beside_its_view() {
    for (command, row, circle) in [
        ("drw_limit_view", "f_drw_limit", 2),
        ("drw_breakout_view", "f_drw_open_area", 1),
    ] {
        let (mut ws, id) = housing_above();
        run_on(&mut ws, command, id);
        choose(&mut ws, row, circle);
        beside(&mut ws, id, v(100.0, 0.0));
        assert_eq!(ws.error, None, "{command}");
        beside(&mut ws, id, v(105.0, 0.0));
        refused(&ws, "err_drw_region_beside");
        ws.cancel();
        assert!(view(&ws, id).shape.limit.is_none());
        assert!(view(&ws, id).shape.openings.is_empty());
    }
}

/// The button offered makes the section where the clicks had put it: through
/// the middle of the bore they were beside.
#[test]
fn a_section_without_room_keeps_the_centre_it_was_clicked_beside() {
    let mut ws = drawing_of(housing);
    ws.cx.doc.drawing_mut().unwrap().active_mut().paper = Paper::A4;
    let main = front(&mut ws, 0, "1:1");
    run_on(&mut ws, "drw_section_view", main);
    click(&mut ws, main, DVec3::new(-70.0, 0.6, 0.0));
    click(&mut ws, main, DVec3::new(70.0, 0.6, 0.0));
    refused(&ws, "err_drw_no_room");
    ws.press("f_drw_room_sheet");
    done(&ws);
    let ViewKind::Section { from, to, pins, .. } = last_view(&ws).kind else {
        panic!("a section")
    };
    let middle = view(&ws, main).frame.view_frame().to_plane(DVec3::ZERO);
    assert!((from[1] - middle.y).abs() < 1e-9, "{from:?} {middle}");
    assert!((to[1] - middle.y).abs() < 1e-9, "{to:?} {middle}");
    assert!(!pins.is_empty(), "it follows the bore");
}

#[test]
fn a_text_and_a_balloon_that_say_nothing() {
    for (command, row, on_an_edge) in [
        ("drw_text", "f_drw_text", false),
        ("drw_balloon", "f_drw_balloon_text", true),
    ] {
        let (mut ws, id) = housing_above();
        assert!(ws.run(command));
        if on_an_edge {
            beside(&mut ws, id, v(50.0, 45.0));
            assert_eq!(ws.error, None, "it waits for an edge");
            click(&mut ws, id, BORE);
        }
        ws.set_field_text(row, " ");
        beside(&mut ws, id, v(50.0, 45.0));
        refused(&ws, "err_drw_text_empty");
        ws.set_field_text(row, "5");
        beside(&mut ws, id, v(50.0, 45.0));
        done(&ws);
    }
}

/// In the corner of the view, outside its round flange, nothing closes; on
/// the paper beside it nothing is asked for.
#[test]
fn an_area_fill_where_no_edges_close() {
    let (mut ws, id) = housing_above();
    assert!(ws.run("drw_area_fill"));
    beside(&mut ws, id, v(100.0, 0.0));
    assert_eq!(ws.error, None);
    beside(&mut ws, id, v(27.5, 27.5));
    refused(&ws, "err_drw_no_region");
    click(&mut ws, id, DVec3::new(-28.0, 0.0, 52.0));
    done(&ws);
}

#[test]
fn balloons_that_are_there_and_a_bill_of_a_closed_product() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let product = ws.active_document().unwrap();
    insert(&mut ws, &disk, &["/work/parts/Bracket.kpart"]);
    ws.sync_products();
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    assert!(ws.run("drw_front_view"));
    let rows = ws.list_rows("f_drw_source");
    let named = |r| ws.list_row_text(r).contains("Product1");
    let list = FieldValue::List {
        rows: rows.len(),
        selected: rows.iter().position(named),
    };
    ws.set_field("f_drw_source", list);
    ok(&mut ws);
    let id = last_view(&ws).id;
    run_on(&mut ws, "drw_generate_balloons", id);
    done(&ws);
    run_on(&mut ws, "drw_generate_balloons", id);
    refused(&ws, "err_drw_no_balloons");
    ws.cancel();
    assert!(ws.run("drw_bom"));
    ws.close_document(product, true)
        .expect("the product closes");
    ws.sync_products();
    beside(&mut ws, id, v(150.0, 100.0));
    refused(&ws, "err_drw_product_view");
    assert!(ws.cx.doc.drawing().unwrap().active().tables.is_empty());
}
