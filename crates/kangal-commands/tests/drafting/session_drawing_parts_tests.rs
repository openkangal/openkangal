// SPDX-License-Identifier: AGPL-3.0-or-later
//! Views of products and parts (docs/design/drawing-parts.md): edges and
//! parts drawn otherwise, a cut line changed later, a section on a sheet of its
//! own, a picture with a quarter cut away, and a product as in a named view.

use super::drawn_parts::*;
use crate::command::{FieldValue, SelItem};
use crate::common::products::{insert, saved_parts, Disk};
use crate::drawing::{self, Drawing, ViewKind};
use crate::named_views::{Arrangement, NamedView};
use crate::product::Placement;
use crate::view_rules::EdgePen;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use kangal_kernel::draw2d::LineType;

fn drawn(ws: &Workspace) -> &Drawing {
    ws.cx.doc.drawing().unwrap()
}

fn pick_row(ws: &mut Workspace, key: &'static str, said: &str) {
    let rows = ws.list_rows(key);
    let at = rows.iter().position(|r| ws.list_row_text(r).contains(said));
    let selected = Some(at.unwrap_or_else(|| panic!("no {said} in {key}")));
    let rows = rows.len();
    ws.set_field(key, FieldValue::List { rows, selected });
}

/// How many strokes of the sheet have line `line`.
fn strokes(ws: &Workspace, line: LineType) -> usize {
    let sheet = ws.drawing_sheet().unwrap();
    sheet.strokes.iter().filter(|s| s.pen.line == line).count()
}

/// A block 60 x 40 x 20 seen from the front with a section A-A through it.
fn cut_block() -> (Workspace, u64, u64) {
    let mut ws = drawing_of(|s| block(s, 60.0, 40.0, 20.0));
    let front = front(&mut ws, 1, "1:1");
    run_on(&mut ws, "drw_section_view", front);
    let v = view(&ws, front);
    assert!(ws.drawing_point(v.to_sheet(DVec2::new(5.0, -40.0))));
    assert!(ws.drawing_point(v.to_sheet(DVec2::new(5.0, 40.0))));
    if ws.active_id().is_some() {
        ok(&mut ws);
    }
    let section = last_view(&ws);
    assert_eq!(section.name, "Section view A-A");
    (ws, front, section.id)
}

#[test]
fn an_edge_that_is_not_drawn_keeps_its_dimension() {
    let mut ws = drawing_of(|s| block(s, 60.0, 40.0, 20.0));
    let id = front(&mut ws, 1, "1:1");
    let v = view(&ws, id);
    let top = v.cache.edges[0].prim.clone();
    let drawing::CachedPrim::Line { a, b } = top else {
        panic!("a line")
    };
    let middle = v.to_sheet((DVec2::from_array(a) + DVec2::from_array(b)) / 2.0);
    ws.click_empty();
    assert!(ws.run("drw_dimension"));
    assert!(ws.drawing_point(middle));
    ok(&mut ws);
    ws.click_empty();
    assert!(ws.run("drw_edge_line"));
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_edge_none"));
    assert!(ws.drawing_point(middle));
    ok(&mut ws);
    let v = view(&ws, id);
    assert_eq!(v.look.edges.len(), 1);
    let off = v.cache.edges.iter().filter(|e| e.pen == EdgePen::Off);
    assert_eq!(off.count(), 1);
    assert!(v.dimensions.len() == 1 && !v.dimensions[0].lost);
    round_trip(&ws);
    // All as before.
    assert!(ws.run("drw_edge_line"));
    tick(&mut ws, "f_drw_edges_back");
    ok(&mut ws);
    let v = view(&ws, id);
    assert!(v.look.edges.is_empty() && v.cache.edges.iter().all(|e| e.pen.is_own()));
}

#[test]
fn a_cut_line_and_its_letter_are_changed_later() {
    let (mut ws, front, section) = cut_block();
    let before = view(&ws, section);
    run_on(&mut ws, "drw_view_properties", section);
    assert_eq!(ws.field_text("f_drw_letter"), "A");
    ws.set_field_text("f_drw_letter", "C");
    ws.set_field_text("f_drw_cut_points", "-10, -40; -10, 40");
    ok(&mut ws);
    let v = view(&ws, section);
    assert_eq!(
        (v.name.as_str(), v.ident.as_str()),
        ("Section view C-C", "C")
    );
    assert_eq!(v.position, before.position);
    let ViewKind::Section { from, to, .. } = v.kind else {
        panic!("a section")
    };
    assert_eq!((from, to), ([-10.0, -40.0], [-10.0, 40.0]));
    let shift = DVec3::from_array(v.frame.origin) - DVec3::from_array(before.frame.origin);
    assert!((shift.length() - 15.0).abs() < 1e-9, "{shift}");
    assert!(!v.cache.hatch.is_empty());
    round_trip(&ws);
    // A letter another view has is refused, and nothing changes.
    run_on(&mut ws, "drw_detail_view", front);
    ok(&mut ws);
    let detail = last_view(&ws);
    run_on(&mut ws, "drw_view_properties", detail.id);
    ws.set_field_text("f_drw_letter", "C");
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_letter"));
    ws.cancel();
    assert_eq!(view(&ws, detail.id), detail);
}

#[test]
fn a_section_goes_to_a_sheet_of_its_own() {
    let (mut ws, front, section) = cut_block();
    let first = drawn(&ws).active_sheet;
    run_on(&mut ws, "drw_view_to_sheet", section);
    pick_row(&mut ws, "f_drw_to_sheet", "new sheet");
    ok(&mut ws);
    assert_eq!(drawn(&ws).sheets.len(), 2);
    assert_ne!(drawn(&ws).active_sheet, first);
    assert_eq!(drawn(&ws).active().views[0].id, section);
    assert!(texts(&ws).iter().any(|t| t == "Section view A-A (1)"));
    round_trip(&ws);
    // On the first sheet the cut line says where the section is.
    ws.click(drawing::item(first), false);
    assert!(ws.run("drw_activate_sheet"));
    assert!(texts(&ws).iter().any(|t| t == "A (2)"));
    assert_eq!(drawn(&ws).active().views[0].id, front);
    assert!(ws.run("undo"));
    assert!(ws.run("undo"));
    assert_eq!(drawn(&ws).sheets.len(), 1);
}

#[test]
fn a_picture_with_a_quarter_cut_away() {
    let mut ws = drawing_of(|s| block(s, 60.0, 40.0, 20.0));
    ws.click_empty();
    assert!(ws.run("drw_isometric_view"));
    choose(&mut ws, "f_drw_corner", 1);
    choose(&mut ws, "f_drw_cut_away", 1);
    ok(&mut ws);
    let v = last_view(&ws);
    // From the left: the other half of the corners.
    let eye = -v.frame.view_frame().look();
    assert!((eye - DVec3::new(-1.0, -1.0, 1.0).normalize()).length() < 1e-9);
    assert_eq!((v.cache.hatch.len(), v.cache.hatch_tilts.len()), (2, 2));
    for t in &v.cache.hatch_tilts {
        assert!((t.abs() - 60.0).abs() < 1e-6, "{t}");
    }
    round_trip(&ws);
    // The next one begins whole.
    ws.click_empty();
    assert!(ws.run("drw_isometric_view"));
    ok(&mut ws);
    assert!(last_view(&ws).cache.hatch.is_empty());
}

/// A bracket with a bolt in it; the product keeps view `Open`, in which the
/// bolt is 100 mm higher. A drawing of it with a front view.
fn opened_product() -> (Workspace, u64) {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    let files = ["/work/parts/Bracket.kpart", "/work/parts/Bolt.kpart"];
    insert(&mut ws, &disk, &files);
    let all = ws.components(p);
    let bolt = all.iter().find(|c| c.reference == "Bolt").unwrap().id;
    let product = ws.cx.doc.product_mut().unwrap();
    let place = |z| Placement::translation(DVec3::new(25.0, 20.0, z));
    product.component_mut(bolt).unwrap().placement = place(108.0);
    let open = Arrangement::of(product);
    product.component_mut(bolt).unwrap().placement = place(8.0);
    let camera = crate::view_settings::CameraState {
        target: DVec3::ZERO,
        rot: glam::DQuat::IDENTITY,
        height: 200.0,
        perspective: false,
    };
    let mut kept = NamedView::new("Open".into(), &camera, &Default::default());
    kept.arrangement = Some(open);
    ws.cx.doc.state.views.push(kept);
    ws.generation += 1;
    ws.sync_products();
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    assert!(ws.run("drw_front_view"));
    pick_row(&mut ws, "f_drw_source", "Product1");
    ok(&mut ws);
    let id = last_view(&ws).id;
    (ws, id)
}

/// How high the edges of `v` reach, and how many are drawn with two dots.
fn reach(ws: &Workspace, id: u64) -> (f64, usize) {
    let v = view(ws, id);
    let (lo, hi) = crate::drawing_view::extent(&v, None).unwrap();
    let dotted = v.cache.edges.iter().filter(|e| e.pen == EdgePen::Phantom);
    (hi.y - lo.y, dotted.count())
}

#[test]
fn a_product_is_drawn_as_in_a_named_view() {
    let (mut ws, id) = opened_product();
    let closed = reach(&ws, id).0;
    run_on(&mut ws, "drw_view_properties", id);
    pick_row(&mut ws, "f_drw_scene", "Open");
    ok(&mut ws);
    let (open, dotted) = reach(&ws, id);
    assert!(open > closed + 50.0, "{open} {closed}");
    assert_eq!(dotted, 0);
    // The bolt was lifted by 100 against the bracket.
    let moved = view(&ws, id).cache.moved;
    let lift = (moved[0].shift[1] - moved[1].shift[1]).abs();
    assert!((lift - 100.0).abs() < 1e-6 && moved.iter().all(|m| m.turned == 0));
    round_trip(&ws);
    // As it stands, with the open place thin besides.
    run_on(&mut ws, "drw_view_properties", id);
    pick_row(&mut ws, "f_drw_scene", "as it stands");
    pick_row(&mut ws, "f_drw_second", "Open");
    ok(&mut ws);
    assert!(reach(&ws, id).1 > 0);
    assert!(strokes(&ws, LineType::Phantom) > 0);
    // Only the bolt is elsewhere there.
    let v = view(&ws, id);
    let of = |e: &&drawing::CachedEdge| e.pen == EdgePen::Phantom;
    let mut solids: Vec<usize> = (v.cache.edges.iter().filter(of))
        .filter_map(|e| Some(e.source?[0]))
        .collect();
    solids.dedup();
    assert_eq!(solids.len(), 1);
}

#[test]
fn a_part_is_left_out_or_drawn_as_a_neighbour() {
    let (mut ws, id) = opened_product();
    let all = view(&ws, id).cache.edges.len();
    run_on(&mut ws, "drw_view_properties", id);
    pick_row(&mut ws, "f_drw_parts", "Bolt");
    ok(&mut ws);
    let without = view(&ws, id);
    assert_eq!(without.look.parts.len(), 1);
    let solids = |v: &drawing::View| {
        let all = v.cache.edges.iter().filter_map(|e| Some(e.source?[0]));
        all.collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(solids(&without).len(), 1);
    // Twice more: thin, then as a neighbour.
    run_on(&mut ws, "drw_view_properties", id);
    pick_row(&mut ws, "f_drw_parts", "Bolt");
    pick_row(&mut ws, "f_drw_parts", "Bolt");
    ok(&mut ws);
    assert!(reach(&ws, id).1 > 0);
    assert_eq!(solids(&view(&ws, id)).len(), 2);
    round_trip(&ws);
    // Once more: drawn as before.
    run_on(&mut ws, "drw_view_properties", id);
    pick_row(&mut ws, "f_drw_parts", "Bolt");
    ok(&mut ws);
    let v = view(&ws, id);
    assert!(v.look.parts.is_empty() && v.cache.edges.len() == all);
    ws.cx.selection = vec![SelItem::Feature(drawing::item(id))];
}
