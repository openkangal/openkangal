// SPDX-License-Identifier: AGPL-3.0-or-later
//! The drawing as a whole (docs/design/drawing-sheets.md): its lines and
//! letters, notes and changes of the block, copies and the order of sheets,
//! balloons in rows, a ring of holes, the sign of a sheet and formulas in a
//! table, on a drawing of a flanged housing.

use super::drawn_parts::*;
use crate::command::{FieldValue, SelItem};
use crate::drawing::{self, Drawing};
use crate::drawing_annot::{AnnotKind, TableContent, TextFrame};
use crate::drawing_dim::NoteKind;
use crate::drawing_style::DrawingStyle;
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_kernel::draw2d::Prim;

/// The housing seen from above at 1:2; the view.
fn housing_above() -> (Workspace, u64) {
    let mut ws = drawing_of(housing);
    let id = front(&mut ws, 0, "1:2");
    (ws, id)
}

fn drawn(ws: &Workspace) -> &Drawing {
    ws.cx.doc.drawing().unwrap()
}

/// The height of the letters text `said` is drawn with on the active sheet.
fn height(ws: &Workspace, said: &str) -> f64 {
    let sheet = ws.drawing_sheet().unwrap();
    let of = sheet.strokes.iter().find_map(|s| match &s.prim {
        Prim::Text { text, height, .. } if text == said => Some(*height),
        _ => None,
    });
    of.unwrap_or_else(|| panic!("no {said:?} on the sheet"))
}

fn says(ws: &Workspace, said: &str) -> bool {
    texts(ws).iter().any(|t| t == said)
}

/// A bolt hole's edge on the upper face of the flange.
fn on_hole(i: usize) -> DVec3 {
    let c = bolt_holes(0.0)[i];
    DVec3::new(c.x + 4.5, c.y, 12.0)
}

#[test]
fn lines_and_letters_follow_the_style() {
    let (mut ws, _) = housing_above();
    let name = last_view(&ws).label()[0].clone();
    let before = height(&ws, &name);
    let wide = |ws: &Workspace, w: f64| {
        let sheet = ws.drawing_sheet().unwrap();
        sheet.strokes.iter().any(|s| (s.pen.width - w).abs() < 1e-9)
    };
    assert!(!wide(&ws, 1.0));
    assert!(ws.run("drw_style"));
    // A length typed makes the set one's own.
    ws.set_field("f_drw_style_thick", FieldValue::Length(1.0));
    ws.set_field("f_drw_style_letters", FieldValue::Length(7.0));
    ok(&mut ws);
    let style = drawn(&ws).style.unwrap();
    assert_eq!((style.thick, style.letters), (1.0, 7.0));
    assert!(height(&ws, &name) > before);
    assert!(wide(&ws, 1.0) && wide(&ws, 0.5));
    round_trip(&ws);
    // No lines without a width.
    assert!(ws.run("drw_style"));
    ws.set_field("f_drw_style_thick", FieldValue::Length(0.0));
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_style"));
    ws.cancel();
    // The set of the paper; then as it was.
    assert!(ws.run("drw_style"));
    choose(&mut ws, "f_drw_style_by", 1);
    ok(&mut ws);
    let by_paper = DrawingStyle::by_paper(drawn(&ws).active());
    assert_eq!(drawn(&ws).style, Some(by_paper));
    assert!(ws.run("drw_style"));
    choose(&mut ws, "f_drw_style_by", 0);
    ok(&mut ws);
    assert_eq!(drawn(&ws).style, None);
    assert_eq!(height(&ws, &name), before);
}

#[test]
fn notes_of_the_block_are_for_all_sheets_or_one() {
    let (mut ws, _) = housing_above();
    assert!(ws.run("drw_sheet_notes"));
    ws.set_field_text("f_drw_note_tolerance", "ISO 2768-mK");
    ws.set_field_text("f_drw_note_own", "Heat treatment = tempered");
    ok(&mut ws);
    assert!(says(&ws, "ISO 2768-mK") && says(&ws, "tempered"));
    assert!(ws.run("drw_new_sheet"));
    if ws.active_id().is_some() {
        ok(&mut ws);
    }
    assert!(says(&ws, "ISO 2768-mK"));
    // Another one on the second sheet only.
    assert!(ws.run("drw_sheet_notes"));
    choose(&mut ws, "f_drw_notes_for", 1);
    ws.set_field_text("f_drw_note_tolerance", "ISO 2768-fH");
    ok(&mut ws);
    assert!(says(&ws, "ISO 2768-fH") && says(&ws, "tempered"));
    let d = drawn(&ws);
    assert_eq!(d.sheets[1].notes.len(), 1);
    assert_eq!(d.sheets[0].all_notes()["General tolerance"], "ISO 2768-mK");
    round_trip(&ws);
    // A line that is no note.
    assert!(ws.run("drw_sheet_notes"));
    ws.set_field_text("f_drw_note_own", "tempered");
    assert_eq!(ws.error, Some("err_drw_note_own"));
}

#[test]
fn a_change_gets_its_letter_zone_and_flag() {
    let (mut ws, _) = housing_above();
    assert!(ws.run("drw_changes"));
    ws.press("f_drw_change_add");
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_change_text"));
    ws.set_field_text("f_drw_change_text", "Holes moved");
    // The field of the grid at the upper left corner.
    let size = drawn(&ws).active().size();
    let corner = v(25.0, size.y - 15.0);
    assert!(ws.drawing_point(corner));
    ws.press("f_drw_change_add");
    ws.set_field_text("f_drw_change_text", "Bore wider");
    ok(&mut ws);
    let d = drawn(&ws);
    let rows: Vec<_> = (d.changes.iter())
        .map(|c| (c.letter.as_str(), c.zone.as_str(), c.text.as_str()))
        .collect();
    assert_eq!(rows, [("A", "A1", "Holes moved"), ("B", "", "Bore wider")]);
    let flags = &d.active().annotations;
    assert_eq!(flags.len(), 1);
    assert!(matches!(
        &flags[0].kind,
        AnnotKind::Text { text, frame: TextFrame::Flag, .. } if text == "A"
    ));
    assert!(says(&ws, "Bore wider"));
    round_trip(&ws);
    // Two changes with one letter are refused.
    assert!(ws.run("drw_changes"));
    ws.set_field_text("f_drw_change_letter", "A");
    assert_eq!(ws.error, Some("err_drw_change_letter"));
    ws.cancel();
    // One step takes list and flag back.
    assert!(ws.run("undo"));
    assert!(drawn(&ws).changes.is_empty());
    assert!(drawn(&ws).active().annotations.is_empty());
    assert!(!says(&ws, "Bore wider"));
}

#[test]
fn a_sheet_is_copied_and_moved() {
    let (mut ws, id) = housing_above();
    assert!(ws.run("drw_copy_sheet"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let d = drawn(&ws);
    assert_eq!(d.sheets.len(), 2);
    let copy = d.sheets[1].id;
    assert_eq!(d.active_sheet, copy);
    assert_eq!(d.sheets[1].views.len(), 1);
    assert_ne!(d.sheets[1].views[0].id, id);
    assert_eq!(d.sheets[1].views[0].source, d.sheets[0].views[0].source);
    ws.click_empty();
    assert!(ws.run("drw_move_sheet"));
    let first = FieldValue::Integer {
        value: 1,
        min: 1,
        max: 2,
    };
    ws.set_field("f_drw_sheet_place", first);
    ok(&mut ws);
    assert_eq!(drawn(&ws).sheets[0].id, copy);
    assert_eq!(drawn(&ws).sheets.len(), 2);
    round_trip(&ws);
}

#[test]
fn balloons_stand_in_rows_and_no_leaders_cross() {
    let (mut ws, id) = housing_above();
    let middle = view(&ws, id).position();
    for i in 0..6 {
        ws.click_empty();
        assert!(ws.run("drw_balloon"));
        if i == 0 {
            ws.set_field_text("f_drw_balloon_more", "7, 8");
        }
        click(&mut ws, id, on_hole(i));
        // All on one side, so that leaders cross.
        let at = middle + v(50.0, 40.0 - 12.0 * i as f64);
        assert!(ws.drawing_point(at));
        assert!(ws.active_id().is_none(), "{:?}", ws.error);
    }
    assert!(says(&ws, "7") && says(&ws, "8"));
    run_on(&mut ws, "drw_arrange_balloons", id);
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let shown = view(&ws, id);
    let leaders: Vec<_> = (shown.annotations.iter())
        .map(|a| [a.target().unwrap().point(), a.at()].map(|p| shown.to_sheet(p)))
        .collect();
    assert_eq!(leaders.len(), 6);
    let side = |a: glam::DVec2, b: glam::DVec2, p: glam::DVec2| (b - a).perp_dot(p - a);
    for (i, [a, b]) in leaders.iter().enumerate() {
        // Outside the flange, whose half is 30 on paper.
        assert!((*b - middle).abs().max_element() > 30.0);
        for [c, d] in &leaders[i + 1..] {
            let crossed = side(*a, *b, *c) * side(*a, *b, *d) < 0.0
                && side(*c, *d, *a) * side(*c, *d, *b) < 0.0;
            assert!(!crossed);
            assert!(b.distance(*d) > 5.0);
        }
    }
    round_trip(&ws);
}

#[test]
fn a_ring_goes_through_the_holes_of_a_flange() {
    let (mut ws, id) = housing_above();
    ws.click_empty();
    assert!(ws.run("drw_hole_ring"));
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_ring"));
    click(&mut ws, id, on_hole(1));
    ok(&mut ws);
    let shown = view(&ws, id);
    let AnnotKind::HoleRing { holes } = &shown.annotations[0].kind else {
        panic!("no ring");
    };
    assert_eq!(holes.len(), 6);
    let strokes = crate::drawing_annot::view_strokes(&shown, &shown.annotations[0]);
    // A bolt circle of 96 at 1:2.
    let ring = |p: &Prim| matches!(p, Prim::Circle { radius, .. } if (radius - 24.0).abs() < 1e-6);
    assert!(strokes.iter().any(|s| ring(&s.prim)), "{strokes:?}");
    round_trip(&ws);
}

#[test]
fn the_sign_of_the_sheet_names_the_other_values() {
    let (mut ws, id) = housing_above();
    for (i, value) in ["Ra 3.2", "Ra 3.2", "Ra 0.8"].into_iter().enumerate() {
        ws.click_empty();
        assert!(ws.run("drw_roughness"));
        ws.set_field_text("f_drw_rough_a", value);
        ws.set_field_text("f_drw_rough_e", "0.5");
        click(&mut ws, id, on_hole(i));
        ok(&mut ws);
    }
    let count = |ws: &Workspace, t: &str| texts(ws).iter().filter(|s| *s == t).count();
    let (coarse, fine) = (count(&ws, "Ra 3.2"), count(&ws, "Ra 0.8"));
    ws.click_empty();
    assert!(ws.run("drw_general_roughness"));
    ok(&mut ws);
    assert_eq!(count(&ws, "Ra 3.2"), coarse + 1);
    assert_eq!(count(&ws, "Ra 0.8"), fine + 1);
    // Started again it changes the one that is there.
    assert!(ws.run("drw_general_roughness"));
    ws.set_field_text("f_drw_rough_general", "Ra 6.3");
    ok(&mut ws);
    assert_eq!(drawn(&ws).active().annotations.len(), 1);
    assert!(says(&ws, "Ra 6.3"));
    round_trip(&ws);
}

#[test]
fn a_table_works_out_its_formulas() {
    let (mut ws, _) = housing_above();
    assert!(ws.run("drw_table"));
    ws.set_field_text("f_drw_table_cells", "2 | 3");
    ok(&mut ws);
    let id = drawn(&ws).active().tables[0].id;
    let open = |ws: &mut Workspace| {
        ws.cx.selection = vec![SelItem::Feature(drawing::item(id))];
        assert!(ws.run("drw_table_properties"));
    };
    open(&mut ws);
    ws.set_field_text("f_drw_table_lines", "2 | 3\n=A1*B1+1 | =SUM(A1:B1)");
    ws.set_field_text("f_drw_table_columns", "20 middle, 0 right");
    ok(&mut ws);
    assert!(says(&ws, "7") && says(&ws, "5"));
    let TableContent::Cells { rows, look, .. } = &drawn(&ws).active().tables[0].content else {
        panic!("a typed table");
    };
    // The formula is kept, not its value.
    assert_eq!(rows[1][0], "=A1*B1+1");
    assert_eq!(look.columns_text(), "20 middle, 0 right");
    round_trip(&ws);
    open(&mut ws);
    ws.set_field_text("f_drw_table_lines", "=B1 | =A1");
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_cell_ring"));
}

#[test]
fn a_tolerance_says_what_follows_its_value() {
    let (mut ws, id) = housing_above();
    ws.click_empty();
    assert!(ws.run("drw_gdt"));
    ws.set_field_text("f_drw_gdt_marks", "Q3");
    assert_eq!(ws.error, Some("err_drw_gdt_marks"));
    ws.set_field_text("f_drw_gdt_marks", "P10 CZ");
    ws.set_field_text("f_drw_gdt_above", "6x");
    click(&mut ws, id, on_hole(0));
    let beside = view(&ws, id).position() + v(50.0, 40.0);
    assert!(ws.drawing_point(beside));
    let NoteKind::Frame { marks, above, .. } = &view(&ws, id).gdt[0].kind else {
        panic!("no frame");
    };
    assert_eq!((marks.join(" "), above.as_str()), ("P10 CZ".into(), "6x"));
    for said in ["P", "10", "CZ", "6x"] {
        assert!(says(&ws, said), "{said}");
    }
    round_trip(&ws);
}
