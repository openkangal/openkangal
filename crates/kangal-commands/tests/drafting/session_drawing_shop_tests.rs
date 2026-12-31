// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a shop reads (docs/design/shop-notes.md): notes and tables of holes,
//! the check of the dimensions, the words of the drawing, and dimensions to
//! the side of a round and to a rounded corner.

use super::drawn_parts::*;
use crate::command::FieldValue;
use crate::common::products::{id_of, top_face};
use crate::drawing::Drawing;
use crate::drawing_annot::{AnnotKind, TableContent};
use crate::drawing_check::Finding;
use crate::drawing_dim::Dimension;
use crate::naming::SubRef;
use crate::session::Session;
use crate::workspace::Workspace;
use glam::DVec3;

const HOLES: [(f64, f64); 2] = [(20.0, 25.0), (60.0, 25.0)];

fn drawn(ws: &Workspace) -> &Drawing {
    ws.cx.doc.drawing().unwrap()
}

/// A plate 80 x 50 x 20.
fn plate(s: &mut Session) {
    block(s, 80.0, 50.0, 20.0);
}

/// The plate with a tapped hole at each of [`HOLES`].
fn tapped_plate(s: &mut Session) {
    plate(s);
    for (x, y) in HOLES {
        s.click_empty();
        assert!(s.run("hole"));
        let (f, face) = top_face(s);
        s.click_sub_at(f, SubRef::Face(face), DVec3::new(x, y, 20.0), false);
        s.set_field("f_hole_threaded", FieldValue::Bool(true));
        s.ok();
        assert_eq!(s.error, None);
    }
}

/// Changes hole `name` of the part, then updates the drawing.
fn change_hole(ws: &mut Workspace, name: &str, change: fn(&mut crate::doc::Hole)) {
    let dwg = ws.active_document().unwrap();
    let part = ws.documents()[0].id;
    ws.activate_document(part);
    let id = id_of(ws, name);
    ws.cx.doc.checkpoint();
    let f = ws.cx.doc.state.features.iter_mut().find(|f| f.id == id);
    let Some(crate::doc::FeatureKind::Hole(h)) = f.map(|f| &mut f.kind) else {
        panic!("{name} is no hole")
    };
    change(h);
    ws.refresh();
    ws.activate_document(dwg);
    // As the window does between two events.
    ws.sync_products();
    assert!(ws.run("update"));
}

fn dimension(ws: &mut Workspace, id: u64, picks: &[DVec3], at: DVec3) -> Dimension {
    assert!(ws.run("drw_dimension"));
    for p in picks {
        click(ws, id, *p);
    }
    click(ws, id, at);
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    view(ws, id).dimensions.last().unwrap().clone()
}

/// The width and the depth of the plate, below it and to its left.
fn overall(ws: &mut Workspace, id: u64) {
    let p = |x: f64, y: f64| DVec3::new(x, y, 20.0);
    dimension(ws, id, &[p(40.0, 0.0)], p(40.0, -12.0));
    dimension(ws, id, &[p(0.0, 10.0)], p(-12.0, 25.0));
}

fn found(ws: &Workspace) -> Vec<Finding> {
    crate::drawing_check::check(drawn(ws), &ws.cx.drawing)
}

fn note(ws: &Workspace, id: u64) -> (String, Option<String>) {
    let v = view(ws, id);
    let kinds = v.annotations.iter().map(|a| &a.kind);
    let of = |k: &AnnotKind| match k {
        AnnotKind::HoleNote {
            look, hole, was, ..
        } => Some((hole.note(look, &v.words()), was.clone())),
        _ => None,
    };
    kinds.filter_map(of).last().expect("a hole note")
}

#[test]
fn a_hole_note_follows_the_hole() {
    let mut ws = drawing_of(tapped_plate);
    let id = front(&mut ws, 0, "1:1");
    let v = view(&ws, id);
    let holes = &ws
        .cx
        .drawing
        .get(v.source.as_deref().unwrap())
        .unwrap()
        .holes;
    assert_eq!(holes.len(), 2, "{holes:?}");
    let r = holes[0].spec.diameter / 2.0;
    let name = holes[0].spec.thread.as_ref().unwrap().name.clone();
    // Paper and edges that are no hole make none.
    assert!(ws.run("drw_hole_note"));
    click(&mut ws, id, DVec3::new(40.0, 0.0, 20.0));
    assert_eq!(ws.error, Some("err_drw_hole_none"));
    let (x, y) = HOLES[0];
    click(&mut ws, id, DVec3::new(x - r, y, 20.0));
    ws.set_field_text("f_drw_hole_class", "6H");
    click(&mut ws, id, DVec3::new(-20.0, 70.0, 20.0));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let (says, was) = note(&ws, id);
    assert!(says.starts_with(&format!("{name} - 6H")), "{says}");
    assert_eq!(was, None);
    assert!(texts(&ws).iter().any(|t| *t == name));
    round_trip(&ws);
    // The hole changes: so does the note, and it is told.
    change_hole(&mut ws, "Hole.1", |h| {
        h.thread.diameter = 16.0;
        h.thread.pitch = 2.0;
        h.diameter = 14.0;
    });
    let (now, was) = note(&ws, id);
    assert!(now.starts_with("M16 - 6H"), "{now}");
    assert_eq!(was, Some(says));
    let changed = |f: &Finding| matches!(f, Finding::Changed { .. });
    assert!(found(&ws).iter().any(changed));
    assert!(!ws.drawing_screen_marks().is_empty());
    assert!(ws.run("drw_check_dimensions"));
    ws.press("f_drw_check_confirm_all");
    ok(&mut ws);
    assert_eq!(note(&ws, id).1, None);
    assert!(!found(&ws).iter().any(changed));
}

#[test]
fn a_hole_table_has_a_row_for_each_kind() {
    let mut ws = drawing_of(tapped_plate);
    let id = front(&mut ws, 0, "1:1");
    run_on(&mut ws, "drw_hole_table", id);
    choose(&mut ws, "f_drw_hole_lists", 2);
    ok(&mut ws);
    let table = &drawn(&ws).active().tables[0];
    let TableContent::Holes { rows, .. } = &table.content else {
        panic!()
    };
    assert_eq!(rows.len(), 2);
    let lines = table.table(None).rows;
    assert_eq!(lines.len(), 2, "a heading and one kind: {lines:?}");
    assert_eq!(lines[1][..2], ["A".to_owned(), "2".to_owned()]);
    round_trip(&ws);
}

#[test]
fn the_check_names_the_size_that_is_missing() {
    let mut ws = drawing_of(plate);
    let id = front(&mut ws, 0, "1:1");
    let missing = |ws: &Workspace| {
        let all = found(ws);
        let places = all.iter().filter(|f| matches!(f, Finding::NoPlace { .. }));
        (places.count(), all.len())
    };
    assert_eq!(missing(&ws), (2, 2), "the width and the depth");
    let p = |x: f64, y: f64| DVec3::new(x, y, 20.0);
    dimension(&mut ws, id, &[p(40.0, 0.0)], p(40.0, -12.0));
    assert_eq!(missing(&ws), (1, 1));
    // The shop has the depth from elsewhere.
    assert!(ws.run("drw_check_dimensions"));
    assert_eq!(ws.list_rows("f_drw_check_list").len(), 1);
    ws.press("f_drw_check_tick");
    ok(&mut ws);
    assert_eq!((missing(&ws), drawn(&ws).given.len()), ((0, 0), 1));
    round_trip(&ws);
    // Asked for again, and given.
    assert!(ws.run("drw_check_dimensions"));
    ws.set_field(
        "f_drw_check_given",
        FieldValue::List {
            rows: 1,
            selected: Some(0),
        },
    );
    ws.press("f_drw_check_back");
    ok(&mut ws);
    assert_eq!(missing(&ws), (1, 1));
    dimension(&mut ws, id, &[p(0.0, 10.0)], p(-12.0, 25.0));
    assert_eq!(found(&ws), []);
    // The same width again is one too many.
    dimension(&mut ws, id, &[p(40.0, 50.0)], p(40.0, 62.0));
    assert!(matches!(found(&ws)[..], [Finding::Twice { off, .. }] if off == 0.0));
}

#[test]
fn a_typed_value_is_marked_on_the_screen_only() {
    let mut ws = drawing_of(plate);
    let id = front(&mut ws, 0, "1:1");
    overall(&mut ws, id);
    assert!(ws.drawing_screen_marks().is_empty());
    let first = view(&ws, id).dimensions[0].id;
    let on_paper = ws.drawing_sheet().unwrap().strokes.len();
    run_on(&mut ws, "drw_dim_properties", first);
    ws.set_field_text("f_drw_dim_value", "90");
    ok(&mut ws);
    assert!(matches!(found(&ws)[0], Finding::Typed { item, .. } if item == first));
    assert!(!ws.drawing_screen_marks().is_empty());
    assert_eq!(ws.drawing_sheet().unwrap().strokes.len(), on_paper);
    // It does not hold the drawing back, but it is said.
    assert!(ws.run("drawing_export_pdf"));
    let said = ws.status_text.clone().unwrap_or_default();
    assert!(said.starts_with("1 typed"), "{said}");
}

#[test]
fn the_words_of_the_drawing_are_for_all_dimensions() {
    let mut ws = drawing_of(plate);
    let id = front(&mut ws, 0, "1:1");
    overall(&mut ws, id);
    assert!(texts(&ws).iter().any(|t| t == "80"));
    assert!(ws.run("drw_style"));
    choose(&mut ws, "f_drw_words_decimals", 2);
    tick(&mut ws, "f_drw_words_zeros");
    tick(&mut ws, "f_drw_words_comma");
    tick(&mut ws, "f_drw_words_inches");
    ok(&mut ws);
    let all = texts(&ws);
    assert!(all.iter().any(|t| t == "80,0"), "{all:?}");
    assert!(all.iter().any(|t| t.contains("3,150")), "{all:?}");
    round_trip(&ws);
    // One dimension without inches.
    let first = view(&ws, id).dimensions[0].id;
    run_on(&mut ws, "drw_dim_properties", first);
    tick(&mut ws, "f_drw_dim_one_unit");
    ok(&mut ws);
    assert!(!texts(&ws).iter().any(|t| t.contains("3,150")));
}

/// The housing: its bolt holes are Ø9 on Ø96, so the outer sides of two that
/// face each other are 105 apart, and there are six of them.
#[test]
fn sides_of_rounds_are_measured_and_equal_ones_counted() {
    let mut ws = drawing_of(housing);
    let id = front(&mut ws, 0, "1:1");
    let p = |x: f64, y: f64| DVec3::new(x, y, 12.0);
    assert!(ws.run("drw_dimension"));
    choose(&mut ws, "f_drw_dim_round_at", 1);
    for x in [52.5, -52.5] {
        click(&mut ws, id, p(x, 0.0));
    }
    click(&mut ws, id, p(0.0, -75.0));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let d = view(&ws, id).dimensions[0].clone();
    assert!((d.measured().unwrap() - 105.0).abs() < 1e-6, "{d:?}");
    assert!(ws.run("drw_dim_diameter"));
    click(&mut ws, id, p(43.5, 0.0));
    tick(&mut ws, "f_drw_dim_count_like");
    click(&mut ws, id, p(80.0, 40.0));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let label = view(&ws, id).dimensions[1].label();
    assert_eq!(label, "6x Ø9");
    round_trip(&ws);
}
