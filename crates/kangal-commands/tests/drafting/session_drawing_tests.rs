// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawings (docs/design/drafting.md) through the workspace, as a user
//! makes them: File > New Drawing and its setup, sheets added, renamed and
//! deleted with Undo, the views of an L bracket (front, left, section,
//! detail, isometric) placed beside their parent, the plane picked in the
//! part's window handed to Front View, a drawing that falls out of date
//! when the part changes and comes back with Update, and Save / Open.

use crate::command::{FieldValue, SelItem};
use crate::common::products::{bracket, id_of, pad, rectangle, shaft};
use crate::drawing::{self, Paper, ViewKind};
use crate::workbench::WorkbenchId;
use crate::workspace::{DocumentId, DocumentKind, Workspace};
use glam::DVec2;

/// A workspace with the bracket part, then a new drawing (active) with
/// its setup dialog closed.
pub(super) fn bracket_and_drawing() -> (Workspace, DocumentId, DocumentId) {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let part = ws.active_document().unwrap();
    bracket(&mut ws);
    assert!(ws.run("new_drawing"));
    let dwg = ws.active_document().unwrap();
    assert_eq!(ws.active_id(), Some("drw_new_drawing"));
    ws.ok();
    (ws, part, dwg)
}

pub(super) fn view_id(ws: &Workspace, name: &str) -> u64 {
    ws.cx
        .doc
        .drawing()
        .unwrap()
        .views()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("no view {name}"))
        .id
}

pub(super) fn front_view(ws: &mut Workspace) -> u64 {
    assert!(ws.run("drw_front_view"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    view_id(ws, "Front view")
}

#[test]
fn new_drawing_sheets_rename_delete_and_undo() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_drawing"));
    assert!(ws.is_drawing());
    assert_eq!(ws.cx.workbench, WorkbenchId::Drafting);
    assert_eq!(ws.cx.doc.state.name, "Drawing1");
    let id = ws.active_document().unwrap();
    assert_eq!(
        ws.documents().iter().find(|d| d.id == id).unwrap().kind,
        DocumentKind::Drawing
    );
    // The New Drawing dialog: A3 portrait.
    assert_eq!(ws.active_id(), Some("drw_new_drawing"));
    ws.set_field(
        "f_drw_paper",
        FieldValue::Choice {
            options: Paper::KEYS,
            selected: 3,
        },
    );
    ws.set_field(
        "f_drw_orientation",
        FieldValue::Choice {
            options: drawing::Orientation::KEYS,
            selected: 1,
        },
    );
    ws.ok();
    let size = ws.drawing_sheet().unwrap().size;
    assert_eq!(size, DVec2::new(297.0, 420.0));
    assert!(!ws.cx.doc.is_modified(), "the setup is part of making it");
    // The tree: Drawing1 > Sheet.1.
    let tree = ws.drawing_tree();
    let texts: Vec<&str> = tree.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(texts, ["Drawing1", "Sheet.1"]);
    assert!(tree[1].active);
    // New Sheet: Sheet.2, like Sheet.1, active.
    assert!(ws.run("drw_new_sheet"));
    let d = ws.cx.doc.drawing().unwrap();
    assert_eq!(d.sheets.len(), 2);
    assert_eq!(d.active().name, "Sheet.2");
    assert_eq!(d.active().paper, Paper::A3);
    let second = d.active_sheet;
    // Rename it.
    assert!(ws.run("drw_rename_sheet"));
    ws.set_field_text("f_drw_name", "Sections");
    ws.ok();
    assert_eq!(ws.cx.doc.drawing().unwrap().active().name, "Sections");
    // A name in use is refused.
    assert!(ws.run("drw_rename_sheet"));
    ws.set_field_text("f_drw_name", "Sheet.1");
    ws.ok();
    assert!(ws.error.is_some());
    ws.cancel();
    // Activate Sheet.1 by clicking it.
    let first = ws.cx.doc.drawing().unwrap().sheets[0].id;
    assert!(ws.run("drw_activate_sheet"));
    ws.click(drawing::item(first), false);
    assert_eq!(ws.cx.doc.drawing().unwrap().active_sheet, first);
    // Delete the second through the tree's Delete; the last one stays.
    ws.click(drawing::item(second), false);
    assert!(ws.run("delete"));
    assert_eq!(ws.cx.doc.drawing().unwrap().sheets.len(), 1);
    ws.cx.selection = vec![SelItem::Feature(drawing::item(first))];
    assert!(!ws.enabled("delete"), "the last sheet stays");
    // Undo brings it back, renamed.
    assert!(ws.run("undo"));
    let d = ws.cx.doc.drawing().unwrap();
    assert_eq!(d.sheets.len(), 2);
    assert_eq!(d.sheets[1].name, "Sections");
}

#[test]
fn views_of_a_part_are_placed_beside_their_parent() {
    let (mut ws, part, dwg) = bracket_and_drawing();
    // The Source list holds the bracket.
    assert!(ws.run("drw_front_view"));
    let rows = ws.list_rows("f_drw_source");
    assert_eq!(rows.len(), 1);
    ws.ok();
    let front = view_id(&ws, "Front view");
    let d = ws.cx.doc.drawing().unwrap();
    let (_, v) = d.view(front).unwrap();
    assert!(!v.cache.edges.is_empty(), "projected at once");
    assert!(v.cache.fingerprint.is_some());
    assert_eq!(d.documents.len(), 1);
    assert_eq!(v.source.as_deref(), Some(d.documents[0].id.as_str()));
    let front_at = v.position();
    // Left view: to the right of the front (first angle), lined up.
    assert!(ws.run("drw_projection_view"));
    ws.click(drawing::item(front), false);
    ws.ok();
    let left = view_id(&ws, "Left view");
    let (_, l) = ws.cx.doc.drawing().unwrap().view(left).unwrap();
    assert!(l.position().x > front_at.x + 30.0);
    assert!((l.position().y - front_at.y).abs() < 1e-9);
    // Top view: below.
    assert!(ws.run("drw_projection_view"));
    ws.click(drawing::item(front), false);
    ws.set_field(
        "f_drw_direction",
        FieldValue::Choice {
            options: drawing::Direction::KEYS,
            selected: 2,
        },
    );
    ws.ok();
    let (_, t) = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .view(view_id(&ws, "Top view"))
        .unwrap();
    assert!(t.position().y < front_at.y - 20.0);
    assert!((t.position().x - front_at.x).abs() < 1e-9);
    // Section A-A: two clicks across the front view, through the plate.
    assert!(ws.run("drw_section_view"));
    ws.click(drawing::item(front), false);
    assert!(ws.drawing_wants_point());
    assert!(ws.drawing_point(front_at + DVec2::new(-60.0, -15.0)));
    assert!(ws.drawing_point(front_at + DVec2::new(60.0, -15.0)));
    let section = view_id(&ws, "Section view A-A");
    let (_, s) = ws.cx.doc.drawing().unwrap().view(section).unwrap();
    assert_eq!(s.ident, "A");
    assert!(!s.cache.hatch.is_empty(), "the cut is hatched");
    // Detail B: at twice the front's scale, clipped by its circle.
    assert!(ws.run("drw_detail_view"));
    ws.click(drawing::item(front), false);
    assert!(ws.drawing_point(front_at));
    assert!(ws.drawing_point(front_at + DVec2::new(12.0, 0.0)));
    let detail = view_id(&ws, "Detail B");
    let (_, dv) = ws.cx.doc.drawing().unwrap().view(detail).unwrap();
    assert_eq!(dv.scale, 2.0);
    let ViewKind::Detail { radius, .. } = dv.kind else {
        panic!("a detail")
    };
    assert!((radius - 12.0).abs() < 1e-9);
    // Isometric without a parent: from the model.
    assert!(ws.run("drw_isometric_view"));
    ws.set_field(
        "f_drw_parent",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    ws.ok();
    view_id(&ws, "Isometric view");
    // The sheet: frame, title block, every view with its label, the cut
    // line's letters.
    let sheet = ws.drawing_sheet().unwrap();
    let texts: Vec<String> = sheet
        .strokes
        .iter()
        .filter_map(|s| match &s.prim {
            kangal_kernel::draw2d::Prim::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    for want in [
        "Front view",
        "Left view",
        "Section view A-A",
        "Detail B",
        "Scale: 2:1",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    assert!(texts.iter().filter(|t| *t == "A").count() >= 2);
    assert_eq!(ws.drawing_views().len(), 6);
    // Moving the front takes the left and top views along; the left view
    // moves only sideways.
    let i = |ws: &Workspace, id| {
        ws.cx
            .doc
            .drawing()
            .unwrap()
            .active()
            .views
            .iter()
            .position(|v| v.id == id)
            .unwrap()
    };
    let before = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .view(left)
        .unwrap()
        .1
        .position();
    let fi = i(&ws, front);
    ws.drawing_move_view(fi, DVec2::new(5.0, 5.0));
    ws.drawing_move_view(fi, DVec2::new(5.0, 0.0));
    ws.drawing_move_end();
    let after = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .view(left)
        .unwrap()
        .1
        .position();
    assert!((after - before - DVec2::new(10.0, 5.0)).length() < 1e-9);
    let li = i(&ws, left);
    ws.drawing_move_view(li, DVec2::new(5.0, 7.0));
    ws.drawing_move_end();
    let moved = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .view(left)
        .unwrap()
        .1
        .position();
    assert!((moved - after - DVec2::new(5.0, 0.0)).length() < 1e-9);
    // One undo per drag.
    assert!(ws.run("undo"));
    assert!(ws.run("undo"));
    let back = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .view(left)
        .unwrap()
        .1
        .position();
    assert!((back - before).length() < 1e-9);
    // Delete of the front takes every view made from it.
    ws.click(drawing::item(front), false);
    assert!(ws.run("delete"));
    let names: Vec<String> = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .views()
        .map(|v| v.name.clone())
        .collect();
    assert_eq!(names, ["Isometric view"]);
    // A plane picked in the part's window goes into Front View's box.
    assert!(ws.run("drw_front_view"));
    ws.activate_document(part);
    let xy = id_of(&ws, "xy plane");
    ws.click(xy, false);
    ws.sync_products();
    assert_eq!(ws.active_document(), Some(dwg));
    assert_eq!(ws.active_id(), Some("drw_front_view"));
    let filled = ws.dialog().unwrap_or_default().into_iter().any(|f| {
        f.key == "f_drw_reference"
            && matches!(
                f.value,
                FieldValue::Slot {
                    filled: Some(_),
                    ..
                }
            )
    });
    assert!(filled, "the plane is in the box");
    ws.ok();
    let f = view_id(&ws, "Front view");
    let (_, v) = ws.cx.doc.drawing().unwrap().view(f).unwrap();
    // Looking down on the XY plane.
    assert!((v.frame.view_frame().look() + glam::DVec3::Z).length() < 1e-9);
}

#[test]
fn a_changed_part_puts_the_drawing_out_of_date_until_update() {
    let (mut ws, part, dwg) = bracket_and_drawing();
    let front = front_view(&mut ws);
    assert!(!ws.drawing_out_of_date());
    ws.cx.selection.clear();
    assert!(!ws.enabled("update"));
    let old = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .view(front)
        .unwrap()
        .1
        .cache
        .clone();
    // Model more in the part.
    ws.activate_document(part);
    pad(
        &mut ws,
        true,
        rectangle(DVec2::ZERO, DVec2::new(8.0, 10.0)),
        5.0,
    );
    ws.activate_document(dwg);
    ws.sync_products();
    assert!(ws.drawing_out_of_date());
    assert!(ws.enabled("update"));
    assert!(ws.drawing_tree().iter().any(|r| r.problem.is_some()));
    assert!(ws.run("update"));
    assert!(!ws.drawing_out_of_date());
    let new = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .view(front)
        .unwrap()
        .1
        .cache
        .clone();
    assert_ne!(new.fingerprint, old.fingerprint);
    // Undo of the Update: out of date again.
    assert!(ws.run("undo"));
    assert!(ws.drawing_out_of_date());
}

/// A view kept without one of its lines: its part has not changed, so nothing
/// is out of date; Update of the selected view has it.
#[test]
fn update_projects_a_selected_view_again() {
    let (mut ws, _, _) = bracket_and_drawing();
    let front = front_view(&mut ws);
    let edges = |ws: &Workspace| {
        let d = ws.cx.doc.drawing().unwrap();
        d.view(front).unwrap().1.cache.edges.len()
    };
    let all = edges(&ws);
    let d = ws.cx.doc.drawing_mut().unwrap();
    d.view_mut(front).unwrap().cache.edges.pop();
    ws.cx.selection.clear();
    assert!(!ws.drawing_out_of_date());
    assert!(!ws.enabled("update"));
    ws.cx.selection = vec![SelItem::Feature(drawing::item(front))];
    assert!(ws.enabled("update"));
    assert!(ws.run("update"));
    assert_eq!(edges(&ws), all);
}

#[test]
fn a_drawing_saves_and_opens_with_its_views() {
    let (mut ws, _part, _dwg) = bracket_and_drawing();
    front_view(&mut ws);
    let text = ws.document_text();
    let mut s = crate::session::Session::new();
    assert!(s.opened(&text, None));
    assert!(s.is_drawing());
    assert_eq!(s.cx.workbench, WorkbenchId::Drafting);
    // Without its part it shows what it last projected, not out of date.
    let d = s.cx.doc.drawing().unwrap();
    assert!(!d.views().next().unwrap().cache.edges.is_empty());
    assert!(!s.drawing_out_of_date());
    assert!(s.drawing_sheet().is_some());
}

#[test]
fn axes_centre_marks_and_threads_come_only_when_the_view_asks() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    shaft(&mut ws);
    assert!(ws.run("new_drawing"));
    ws.ok();
    let front = front_view(&mut ws);
    assert!(ws.run("drw_projection_view"));
    ws.click(drawing::item(front), false);
    ws.set_field(
        "f_drw_direction",
        FieldValue::Choice {
            options: drawing::Direction::KEYS,
            selected: 2,
        },
    );
    ws.ok();
    let top = view_id(&ws, "Top view");
    // The defaults: no axis, no centre mark, no thread.
    let d = ws.cx.doc.drawing().unwrap();
    for v in d.views() {
        assert!(!v.axes && !v.center_marks && !v.threads);
        assert!(v.cache.marks.is_empty());
    }
    let chain = |ws: &Workspace| {
        ws.drawing_sheet()
            .unwrap()
            .strokes
            .iter()
            .filter(|s| s.pen.line == kangal_kernel::draw2d::LineType::Chain)
            .count()
    };
    let none = chain(&ws);
    // The front gets its axis line, the top view its centre mark.
    for (view, key) in [(front, "f_drw_axes"), (top, "f_drw_center_marks")] {
        assert!(ws.run("drw_view_properties"));
        ws.click(drawing::item(view), false);
        ws.set_field(key, FieldValue::Bool(true));
        ws.ok();
        assert!(ws.error.is_none(), "{:?}", ws.error);
    }
    let d = ws.cx.doc.drawing().unwrap();
    let marks = |id| &d.view(id).unwrap().1.cache.marks;
    assert_eq!(marks(front).len(), 1);
    assert_eq!(marks(front)[0].kind, drawing::CachedMarkKind::Axis);
    assert_eq!(marks(top).len(), 1);
    assert_eq!(marks(top)[0].kind, drawing::CachedMarkKind::Center);
    assert_eq!(marks(top)[0].lines.len(), 2);
    assert_eq!(chain(&ws), none + 3);
    // Undo takes the centre mark away again.
    assert!(ws.run("undo"));
    assert_eq!(chain(&ws), none + 1);
}

#[test]
fn insert_dxf_places_a_block_that_moves_and_deletes() {
    let (mut ws, _part, _dwg) = bracket_and_drawing();
    let dxf = crate::export::dxf::write(&crate::export::sheet2d::sample_sheet());
    assert!(ws.run("drw_insert_dxf"));
    assert_eq!(
        ws.take_file_request(),
        Some(crate::command::FileRequest::Import)
    );
    assert_eq!(ws.import_filter().1, ["dxf"]);
    // A file that is no DXF is refused; the command keeps waiting.
    assert!(!ws.import_file("/work/bracket.stl", b"solid x"));
    assert_eq!(ws.active_id(), Some("drw_insert_dxf"));
    assert!(ws.import_file("/work/border.dxf", dxf.as_bytes()));
    assert!(ws.drawing_wants_point());
    assert!(ws.drawing_point(DVec2::new(100.0, 50.0)));
    assert!(ws.active_id().is_none());
    let d = ws.cx.doc.drawing().unwrap();
    let b = &d.active().blocks[0];
    assert_eq!(b.name, "border.dxf");
    assert_eq!(b.position, [100.0, 50.0]);
    let texts = |ws: &Workspace| {
        ws.drawing_sheet()
            .unwrap()
            .strokes
            .iter()
            .filter(|s| matches!(&s.prim, kangal_kernel::draw2d::Prim::Text { text, .. } if text.starts_with('Ø')))
            .count()
    };
    assert_eq!(texts(&ws), 1, "its strokes are on the sheet");
    // It is the last thing the canvas picks; it drags alone.
    let i = ws.drawing_views().len() - 1;
    assert!(!ws.drawing_views()[i].framed);
    ws.drawing_pick(Some(i));
    assert_eq!(ws.drawing_selected_view(), Some(i));
    ws.drawing_move_view(i, DVec2::new(10.0, -5.0));
    ws.drawing_move_end();
    let b = &ws.cx.doc.drawing().unwrap().active().blocks[0];
    assert_eq!(b.position, [110.0, 45.0]);
    // Saved and read back with the drawing.
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(
        back.drawing().unwrap().active().blocks[0].position,
        [110.0, 45.0]
    );
    // Delete removes it; Undo brings it back.
    assert!(ws.run("delete"));
    assert!(ws.cx.doc.drawing().unwrap().active().blocks.is_empty());
    assert!(ws.run("undo"));
    assert_eq!(ws.cx.doc.drawing().unwrap().active().blocks.len(), 1);
}

#[test]
fn the_tree_marks_a_view_behind_its_part() {
    let (mut ws, part, dwg) = bracket_and_drawing();
    front_view(&mut ws);
    assert!(ws.drawing_tree().iter().all(|r| !r.out_of_date));
    ws.activate_document(part);
    pad(
        &mut ws,
        true,
        rectangle(DVec2::ZERO, DVec2::new(8.0, 10.0)),
        5.0,
    );
    ws.activate_document(dwg);
    ws.sync_products();
    let rows = ws.drawing_tree();
    let row = rows.iter().find(|r| r.text == "Front view").unwrap();
    assert!(row.out_of_date && row.problem.is_some());
}

/// The longest line of view `id` that comes from a model edge: its two
/// ends in sheet mm.
fn longest_line(ws: &Workspace, id: u64) -> (DVec2, DVec2) {
    let v = ws.cx.doc.drawing().unwrap().view(id).unwrap().1;
    v.cache
        .edges
        .iter()
        .filter(|e| e.source.is_some())
        .filter_map(|e| match e.prim {
            drawing::CachedPrim::Line { a, b } => Some((
                v.to_sheet(DVec2::from_array(a)),
                v.to_sheet(DVec2::from_array(b)),
            )),
            _ => None,
        })
        .max_by(|p, q| p.0.distance(p.1).total_cmp(&q.0.distance(q.1)))
        .expect("the view has a line")
}

/// A point of the sheet 20 mm above view `id`'s box: empty paper.
fn above(ws: &Workspace, id: u64) -> DVec2 {
    let (_, lo, hi) = ws
        .drawing_view_rects()
        .into_iter()
        .find(|r| r.0 == id)
        .unwrap();
    DVec2::new((lo.x + hi.x) / 2.0, hi.y + 20.0)
}

/// A length dimension on the longest line of the front view, placed
/// above it.
fn dimension_longest(ws: &mut Workspace, front: u64) -> u64 {
    let (a, b) = longest_line(ws, front);
    assert!(ws.run("drw_dimension"));
    assert!(ws.drawing_wants_point());
    assert!(ws.drawing_point((a + b) / 2.0));
    assert_eq!(ws.active_id(), Some("drw_dimension"));
    let at = above(ws, front);
    assert!(ws.drawing_point(at));
    assert!(ws.active_id().is_none(), "the second click places it");
    let v = ws.cx.doc.drawing().unwrap().view(front).unwrap().1;
    v.dimensions.last().expect("a dimension").id
}

#[test]
fn dimensions_follow_the_part_and_report_lost_edges() {
    let (mut ws, part, dwg) = bracket_and_drawing();
    let front = front_view(&mut ws);
    // Every projected edge of the bracket's faces names its model edge.
    let v = ws.cx.doc.drawing().unwrap().view(front).unwrap().1;
    assert!(v.cache.edges.iter().any(|e| e.source.is_some()));
    let (a, b) = longest_line(&ws, front);
    let id = dimension_longest(&mut ws, front);
    let dim = |ws: &Workspace| {
        ws.cx
            .doc
            .drawing()
            .unwrap()
            .annotation_view(id)
            .unwrap()
            .dimensions
            .iter()
            .find(|d| d.id == id)
            .unwrap()
            .clone()
    };
    let d = dim(&ws);
    assert!(matches!(d.kind, crate::drawing_dim::DimKind::Linear { .. }));
    let scale = ws.cx.doc.drawing().unwrap().view(front).unwrap().1.scale;
    let model = a.distance(b) / scale;
    let written: f64 = d.label().parse().unwrap();
    assert!((written - model).abs() < 0.01, "{written} vs {model}");
    // It is drawn, picked and dragged as a thing of the sheet.
    let i = ws
        .drawing_views()
        .iter()
        .position(|s| s.name == d.label())
        .expect("listed for the canvas");
    ws.drawing_pick(Some(i));
    assert_eq!(ws.drawing_selected_view(), Some(i));
    ws.drawing_move_view(i, DVec2::new(0.0, 5.0));
    ws.drawing_move_end();
    assert!((dim(&ws).at[1] - d.at[1] - 5.0 / scale).abs() < 1e-9);
    assert!(ws.run("undo"));
    assert_eq!(dim(&ws).at, d.at);
    // The part changes elsewhere; Update keeps the dimension on its edge.
    ws.activate_document(part);
    pad(
        &mut ws,
        true,
        rectangle(DVec2::ZERO, DVec2::new(8.0, 10.0)),
        5.0,
    );
    ws.activate_document(dwg);
    ws.sync_products();
    assert!(ws.run("update"));
    assert!(!dim(&ws).lost);
    // An edge that is not there any more: the dimension is lost and the
    // view's row says so.
    if let Some(v) = ws.cx.doc.drawing_mut().and_then(|d| d.view_mut(front)) {
        let r = &mut v.dimensions[0].refs[0];
        r.edge = [99, 99];
        r.last = drawing::CachedPrim::Line {
            a: [1e4, 1e4],
            b: [1e4 + 1.0, 1e4],
        };
        crate::drawing_dim::refresh(v);
    }
    assert!(dim(&ws).lost);
    let rows = ws.drawing_tree();
    let row = rows.iter().find(|r| r.text == "Front view").unwrap();
    assert!(row.problem.as_deref().is_some_and(|p| p.contains('1')));
    // Saved with the drawing; Delete removes it.
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(
        back.drawing()
            .unwrap()
            .view(front)
            .unwrap()
            .1
            .dimensions
            .len(),
        1
    );
    ws.cx.selection = vec![crate::command::SelItem::Feature(drawing::item(id))];
    assert!(ws.run("delete"));
    assert!(ws.cx.doc.drawing().unwrap().annotation_view(id).is_none());
}

#[test]
fn dimension_properties_tolerances_and_gdt() {
    let (mut ws, _part, _dwg) = bracket_and_drawing();
    let front = front_view(&mut ws);
    let id = dimension_longest(&mut ws, front);
    // Dimension Properties takes the selected dimension.
    ws.cx.selection = vec![crate::command::SelItem::Feature(drawing::item(id))];
    assert!(ws.run("drw_dim_properties"));
    ws.set_field(
        "f_drw_tolerance",
        FieldValue::Choice {
            options: crate::drawing_dim::StoredTolerance::KEYS,
            selected: 4,
        },
    );
    ws.set_field_text("f_drw_tol_class", "Q9");
    ws.ok();
    assert!(ws.error.is_some(), "not an ISO 286 class");
    ws.set_field_text("f_drw_tol_class", "h7");
    ws.set_field_text("f_drw_dim_prefix", "2x");
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let v = ws.cx.doc.drawing().unwrap().view(front).unwrap().1;
    let d = &v.dimensions[0];
    assert_eq!(d.prefix, "2x");
    assert_eq!(
        d.tolerance,
        crate::drawing_dim::StoredTolerance::Class {
            class: "h7".into(),
            values: false
        }
    );
    let texts = |ws: &Workspace| -> Vec<String> {
        ws.drawing_sheet()
            .unwrap()
            .strokes
            .iter()
            .filter_map(|s| match &s.prim {
                kangal_kernel::draw2d::Prim::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    };
    assert!(texts(&ws).iter().any(|t| t == "h7"));
    // A position tolerance on the dimension, a datum on the line.
    let (a, b) = longest_line(&ws, front);
    let box_of = |ws: &Workspace| {
        let s = ws
            .drawing_views()
            .into_iter()
            .find(|s| s.name.starts_with("2x"))
            .unwrap();
        (s.min + s.max) / 2.0
    };
    assert!(ws.run("drw_gdt"));
    let on_dim = box_of(&ws);
    assert!(ws.drawing_point(on_dim));
    let place = above(&ws, front) + DVec2::new(30.0, 10.0);
    assert!(ws.drawing_point(place));
    assert!(ws.active_id().is_none());
    assert!(ws.run("drw_datum_feature"));
    assert!(ws.drawing_point(a + (b - a) * 0.25));
    ws.ok();
    let v = ws.cx.doc.drawing().unwrap().view(front).unwrap().1;
    assert_eq!(v.gdt.len(), 2);
    assert!(matches!(
        v.gdt[0].attach,
        crate::drawing_dim::Attach::Dimension(d) if d == id
    ));
    assert!(matches!(
        &v.gdt[1].kind,
        crate::drawing_dim::NoteKind::Datum { letter } if letter == "A"
    ));
    assert!(texts(&ws).iter().any(|t| t == "A"));
    // Deleting the dimension takes its frame along; the datum stays.
    ws.cx.selection = vec![crate::command::SelItem::Feature(drawing::item(id))];
    assert!(ws.run("delete"));
    let v = ws.cx.doc.drawing().unwrap().view(front).unwrap().1;
    assert_eq!(v.gdt.len(), 1);
}

/// The annotations of view `id`.
pub(super) fn notes_of(ws: &Workspace, id: u64) -> Vec<crate::drawing_annot::Annotation> {
    ws.cx
        .doc
        .drawing()
        .unwrap()
        .view(id)
        .unwrap()
        .1
        .annotations
        .clone()
}

/// The texts on the active sheet.
pub(super) fn sheet_texts(ws: &Workspace) -> Vec<String> {
    ws.drawing_sheet()
        .unwrap()
        .strokes
        .iter()
        .filter_map(|s| match &s.prim {
            kangal_kernel::draw2d::Prim::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn annotations_geometry_and_tables_on_a_part_drawing() {
    use crate::drawing_annot::{AnnotKind, TableContent, Target};
    let (mut ws, part, dwg) = bracket_and_drawing();
    let front = front_view(&mut ws);
    let (a, b) = longest_line(&ws, front);
    let scale = ws.cx.doc.drawing().unwrap().view(front).unwrap().1.scale;
    // Text with a leader: the edge, then the place.
    assert!(ws.run("drw_text"));
    ws.set_field_text("f_drw_text", "Break the edges");
    assert!(ws.drawing_point((a + b) / 2.0));
    assert_eq!(ws.active_id(), Some("drw_text"));
    let place = above(&ws, front);
    assert!(ws.drawing_point(place));
    assert!(ws.active_id().is_none());
    let notes = notes_of(&ws, front);
    assert!(matches!(
        &notes[0].kind,
        AnnotKind::Text { text, leader: Some(Target::Edge { .. }), .. } if text == "Break the edges"
    ));
    assert!(sheet_texts(&ws).iter().any(|t| t == "Break the edges"));
    // A balloon, numbered 1, and a roughness symbol on the same line.
    assert!(ws.run("drw_balloon"));
    assert_eq!(ws.field_text("f_drw_balloon_text"), "1");
    assert!(ws.drawing_point(a + (b - a) * 0.25));
    let place = above(&ws, front) + DVec2::new(25.0, 0.0);
    assert!(ws.drawing_point(place));
    assert!(ws.run("drw_roughness"));
    assert!(ws.drawing_point(a + (b - a) * 0.75));
    let place = above(&ws, front) + DVec2::new(-25.0, 0.0);
    assert!(ws.drawing_point(place));
    assert!(ws.active_id().is_none());
    let texts = sheet_texts(&ws);
    assert!(texts.iter().any(|t| t == "1"));
    assert!(texts.iter().any(|t| t == "Ra 3.2"));
    // An axis line between the longest line and another parallel one.
    let other = {
        let v = ws.cx.doc.drawing().unwrap().view(front).unwrap().1;
        v.cache
            .edges
            .iter()
            .filter(|e| e.source.is_some())
            .find_map(|e| match e.prim {
                drawing::CachedPrim::Line { a: p, b: q } => {
                    let (p, q) = (
                        v.to_sheet(DVec2::from_array(p)),
                        v.to_sheet(DVec2::from_array(q)),
                    );
                    let d = (b - a).normalize();
                    let parallel = (q - p).normalize().perp_dot(d).abs() < 1e-9;
                    let apart = (p - a).perp_dot(d).abs() > 3.0;
                    (parallel && apart).then_some((p + q) / 2.0)
                }
                _ => None,
            })
            .expect("a parallel line")
    };
    assert!(ws.run("drw_axis_line"));
    assert!(ws.drawing_point((a + b) / 2.0));
    assert!(ws.drawing_point(other));
    assert!(ws.active_id().is_none());
    assert!(notes_of(&ws, front)
        .iter()
        .any(|n| matches!(n.kind, AnnotKind::AxisLine { .. })));
    // A circle in the view: its centre lands on the end of the line.
    assert!(ws.run("drw_circle"));
    assert!(ws.drawing_point(a + DVec2::new(0.5, 0.5)));
    assert!(ws.drawing_point(a + DVec2::new(5.0, 0.0)));
    let circle = notes_of(&ws, front).into_iter().last().unwrap();
    let AnnotKind::Circle { center, radius } = circle.kind else {
        panic!("{:?}", circle.kind);
    };
    let v = ws.cx.doc.drawing().unwrap().view(front).unwrap().1;
    assert!((v.to_sheet(DVec2::from_array(center)) - a).length() < 1e-9);
    assert!((radius - 5.0 / scale).abs() < 1e-9);
    // On the sheet: a line and a hatched triangle in its corner, a table.
    assert!(ws.run("drw_line"));
    assert!(ws.drawing_point(DVec2::new(30.0, 30.0)));
    assert!(ws.drawing_point(DVec2::new(60.0, 30.0)));
    let areas = |ws: &Workspace| {
        ws.drawing_sheet()
            .unwrap()
            .strokes
            .iter()
            .filter(|s| matches!(s.prim, kangal_kernel::draw2d::Prim::Area { .. }))
            .count()
    };
    let before = areas(&ws);
    assert!(ws.run("drw_area_fill"));
    ws.set_field(
        "f_drw_fill_by",
        FieldValue::Choice {
            options: &["drw_fill_by_area", "drw_fill_by_corners"],
            selected: 1,
        },
    );
    for p in [(30.0, 40.0), (60.0, 40.0), (45.0, 60.0)] {
        assert!(ws.drawing_point(DVec2::new(p.0, p.1)));
    }
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(areas(&ws), before + 1);
    assert!(ws.run("drw_table"));
    ws.set_field_text("f_drw_table_cells", "Rev|Change;A|First issue");
    ws.set_field("f_drw_table_header", FieldValue::Bool(true));
    assert!(ws.drawing_point(DVec2::new(40.0, 800.0)));
    let d = ws.cx.doc.drawing().unwrap();
    let sheet = d.active();
    assert_eq!(sheet.annotations.len(), 2, "the line and the area");
    let table = sheet.tables[0].clone();
    let TableContent::Cells { rows, header, .. } = &table.content else {
        panic!("{:?}", table.content);
    };
    assert!(*header);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1][1], "First issue");
    assert!(sheet_texts(&ws).iter().any(|t| t == "First issue"));
    // Dragged like the views: the text in its view's plane, the table on
    // the sheet; one undo each.
    let index = |ws: &Workspace, name: &str| {
        ws.drawing_views()
            .iter()
            .position(|s| s.name == name)
            .unwrap_or_else(|| panic!("{name} is not listed"))
    };
    let at = notes_of(&ws, front)[0].at;
    let i = index(&ws, "Break the edges");
    ws.drawing_move_view(i, DVec2::new(0.0, 5.0));
    ws.drawing_move_end();
    assert!((notes_of(&ws, front)[0].at[1] - at[1] - 5.0 / scale).abs() < 1e-9);
    let i = index(&ws, "Table");
    ws.drawing_move_view(i, DVec2::new(10.0, 0.0));
    ws.drawing_move_end();
    let moved = ws.cx.doc.drawing().unwrap().table(table.id).unwrap().at;
    assert_eq!(moved, [table.at[0] + 10.0, table.at[1]]);
    assert!(ws.run("undo"));
    assert!(ws.run("undo"));
    assert_eq!(notes_of(&ws, front)[0].at, at);
    // The part changes elsewhere: Update keeps them on their edges.
    ws.activate_document(part);
    pad(
        &mut ws,
        true,
        rectangle(DVec2::ZERO, DVec2::new(8.0, 10.0)),
        5.0,
    );
    ws.activate_document(dwg);
    ws.sync_products();
    assert!(ws.run("update"));
    assert!(notes_of(&ws, front).iter().all(|n| !n.lost));
    // Saved with the drawing; Delete removes a table.
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    let d = back.drawing().unwrap();
    assert_eq!(d.view(front).unwrap().1.annotations.len(), 5);
    assert_eq!(d.active().annotations.len(), 2);
    assert_eq!(d.active().tables.len(), 1);
    ws.cx.selection = vec![SelItem::Feature(drawing::item(table.id))];
    assert!(ws.run("delete"));
    assert!(ws.cx.doc.drawing().unwrap().active().tables.is_empty());
}

#[test]
fn bill_of_material_and_generated_balloons_of_a_product() {
    use crate::common::products::{insert, saved_parts, Disk};
    use crate::drawing_annot::{AnnotKind, TableContent, Target};
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    insert(
        &mut ws,
        &disk,
        &[
            "/work/parts/Bracket.kpart",
            "/work/parts/Bolt.kpart",
            "/work/parts/Bolt.kpart",
        ],
    );
    // The bolts stand on the bracket's plate.
    let bolts: Vec<_> = ws
        .components(p)
        .into_iter()
        .filter(|c| c.reference == "Bolt")
        .map(|c| c.id)
        .collect();
    let place = |ws: &mut Workspace, c: crate::product::ComponentId, x: f64| {
        let comp = ws.cx.doc.product_mut().unwrap().component_mut(c).unwrap();
        comp.placement = crate::product::Placement::translation(glam::DVec3::new(x, 20.0, 8.0));
    };
    place(&mut ws, bolts[0], 25.0);
    place(&mut ws, bolts[1], 45.0);
    ws.sync_products();
    assert!(ws.run("new_drawing"));
    let dwg = ws.active_document().unwrap();
    ws.ok();
    assert!(ws.run("drw_front_view"));
    let rows = ws.list_rows("f_drw_source");
    let k = rows
        .iter()
        .position(|r| ws.list_row_text(r).contains("Product1"))
        .expect("the product is listed");
    ws.set_field(
        "f_drw_source",
        FieldValue::List {
            rows: rows.len(),
            selected: Some(k),
        },
    );
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let front = view_id(&ws, "Front view");
    // The bill of material: the only product view is taken; OK stands it
    // on the title block.
    assert!(ws.run("drw_bom"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let bom = |ws: &Workspace| {
        let t = ws.cx.doc.drawing().unwrap().active().tables[0].clone();
        match t.content {
            TableContent::Bom { view, rows, .. } => (t.id, view, rows),
            other => panic!("{other:?}"),
        }
    };
    let (table, view, rows) = bom(&ws);
    assert_eq!(view, front);
    let short: Vec<(&str, usize, bool)> = rows
        .iter()
        .map(|r| (r.part_number.as_str(), r.quantity, r.product))
        .collect();
    assert_eq!(short, [("Bracket", 1, false), ("Bolt", 2, false)]);
    let texts = sheet_texts(&ws);
    for t in ["Number", "Part Number", "Quantity", "Bracket", "Bolt", "2"] {
        assert!(texts.iter().any(|x| x == t), "{t} in the list");
    }
    // Generate Balloons: one per row, numbered as the rows, each on an
    // edge of a component of its row.
    assert!(ws.run("drw_generate_balloons"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let rows_of = ws
        .drawing_sources()
        .get(
            ws.cx
                .doc
                .drawing()
                .unwrap()
                .view(front)
                .unwrap()
                .1
                .source
                .as_deref()
                .unwrap(),
        )
        .unwrap()
        .solid_rows
        .clone();
    let balloons = |ws: &Workspace| -> Vec<(String, usize)> {
        notes_of(ws, front)
            .iter()
            .filter_map(|n| match &n.kind {
                AnnotKind::Balloon {
                    text,
                    target: Target::Edge { edge, .. },
                    ..
                } => Some((text.clone(), edge.edge[0])),
                _ => None,
            })
            .collect()
    };
    let made = balloons(&ws);
    assert_eq!(made.len(), 2);
    for (text, solid) in &made {
        let row = rows_of[*solid].expect("a component's solid");
        assert_eq!(*text, (row + 1).to_string());
    }
    // Again: every row has its balloon.
    assert!(ws.run("drw_generate_balloons"));
    ws.ok();
    assert!(ws.error.is_some());
    ws.cancel();
    // A balloon by hand on a bolt takes the bolt's row. Seen from the
    // front, the bolts' edges are circles seen edge-on (polylines).
    let bolt_edge = {
        let v = ws.cx.doc.drawing().unwrap().view(front).unwrap().1;
        v.cache
            .edges
            .iter()
            .filter(|e| e.visible)
            .find_map(|e| {
                let s = e.source?;
                if rows_of[s[0]] != Some(1) {
                    return None;
                }
                let p = match &e.prim {
                    drawing::CachedPrim::Line { a, b } => {
                        (DVec2::from_array(*a) + DVec2::from_array(*b)) / 2.0
                    }
                    drawing::CachedPrim::Polyline { points, .. } => {
                        DVec2::from_array(points[points.len() / 2])
                    }
                    _ => return None,
                };
                Some(v.to_sheet(p))
            })
            .expect("a bolt edge")
    };
    assert!(ws.run("drw_balloon"));
    assert!(ws.drawing_point(bolt_edge));
    assert_eq!(ws.field_text("f_drw_balloon_text"), "2");
    ws.ok();
    assert_eq!(balloons(&ws).len(), 3);
    // A bolt moves: Update keeps the balloons on it and the list.
    ws.activate_document(p);
    place(&mut ws, bolts[0], 30.0);
    ws.activate_document(dwg);
    ws.sync_products();
    assert!(ws.run("update"));
    assert!(notes_of(&ws, front).iter().all(|n| !n.lost));
    assert_eq!(bom(&ws).2, rows);
    // Deleting the view takes its list along.
    ws.cx.selection = vec![SelItem::Feature(drawing::item(front))];
    assert!(ws.run("delete"));
    let d = ws.cx.doc.drawing().unwrap();
    assert!(d.table(table).is_none());
}
