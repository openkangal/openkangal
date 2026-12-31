// SPDX-License-Identifier: AGPL-3.0-or-later
//! The refinements of the Drafting commands (docs/design/
//! product-drawing-options.md) as a user sets them: what a view shows, a
//! cut in steps, a rectangular detail, parts left whole in a section, how
//! dimensions are written (several changed together), a second tolerance
//! line, the sheet's own size and title block, and typed tables edited.

use crate::command::{FieldValue, SelItem};
use crate::common::products::{bracket, insert, saved_parts, Disk};
use crate::drawing::{self, View, ViewKind};
use crate::drawing_dim_look::{StoredFrame, StoredSide};
use crate::drawing_view_look::TangentEdges;
use crate::workspace::Workspace;
use glam::DVec2;

const NONE: &[&str] = &[];

fn choose(ws: &mut Workspace, key: &'static str, selected: usize) {
    let options = NONE;
    ws.set_field(key, FieldValue::Choice { options, selected });
}

fn tick(ws: &mut Workspace, key: &'static str) {
    ws.set_field(key, FieldValue::Bool(true));
}

fn ok(ws: &mut Workspace) {
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
}

/// The bracket's part and a drawing with its front view, whose id is
/// returned.
fn bracket_drawing() -> (Workspace, u64) {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    bracket(&mut ws);
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    assert!(ws.run("drw_front_view"));
    ok(&mut ws);
    let id = named(&ws, "Front view").id;
    (ws, id)
}

fn named(ws: &Workspace, name: &str) -> View {
    let d = ws.cx.doc.drawing().unwrap();
    let v = d.views().find(|v| v.name == name);
    v.unwrap_or_else(|| panic!("no view {name}")).clone()
}

fn view(ws: &Workspace, id: u64) -> View {
    ws.cx.doc.drawing().unwrap().view(id).unwrap().1.clone()
}

/// The texts on the sheet.
fn texts(ws: &Workspace) -> Vec<String> {
    let of = |s: &kangal_kernel::draw2d::Stroke| match &s.prim {
        kangal_kernel::draw2d::Prim::Text { text, .. } => Some(text.clone()),
        _ => None,
    };
    let sheet = ws.drawing_sheet().unwrap();
    sheet.strokes.iter().filter_map(of).collect()
}

/// The visible lines of `v`, on the sheet, longest first.
fn lines(v: &View) -> Vec<(DVec2, DVec2)> {
    let mut out: Vec<(DVec2, DVec2)> = v
        .cache
        .edges
        .iter()
        .filter(|e| e.visible)
        .filter_map(|e| match e.prim {
            drawing::CachedPrim::Line { a, b } => {
                Some((v.to_sheet(a.into()), v.to_sheet(b.into())))
            }
            _ => None,
        })
        .collect();
    out.sort_by(|p, q| q.0.distance(q.1).total_cmp(&p.0.distance(p.1)));
    out
}

/// The box of the lines and circles of `v`, in its plane.
fn edges_box(v: &View) -> (DVec2, DVec2) {
    use crate::drawing::CachedPrim::{Arc, Circle, Line, Polyline};
    let points: Vec<DVec2> = v
        .cache
        .edges
        .iter()
        .flat_map(|e| match &e.prim {
            Line { a, b } => vec![DVec2::from(*a), DVec2::from(*b)],
            Circle { center, radius } => {
                let (c, r) = (DVec2::from(*center), DVec2::splat(*radius));
                vec![c - r, c + r]
            }
            Polyline { points, .. } => points.iter().map(|p| DVec2::from(*p)).collect(),
            Arc { .. } => Vec::new(),
        })
        .collect();
    let lo = points.iter().copied().reduce(DVec2::min).unwrap();
    (lo, points.into_iter().reduce(DVec2::max).unwrap())
}

/// Reads the drawing back as it is written.
fn round_trip(ws: &Workspace) {
    let doc = &ws.cx.doc;
    let back = crate::doc::Document::read(&doc.to_json_at(None)).unwrap();
    assert_eq!(back.state.drawing, doc.state.drawing);
}

#[test]
fn a_view_keeps_what_it_shows_for_the_next_one() {
    let (mut ws, front) = bracket_drawing();
    assert!(ws.run("drw_projection_view"));
    ws.click(drawing::item(front), false);
    // The refinements are under More.
    assert!(!ws.more_open());
    let rows = ws.dialog().unwrap_or_default();
    let (_, more) = crate::command::split_more(&rows);
    assert!(more.iter().any(|f| f.key == "f_drw_tangent"));
    choose(&mut ws, "f_drw_tangent", 2);
    tick(&mut ws, "f_drw_no_label");
    tick(&mut ws, "f_drw_free");
    ok(&mut ws);
    let left = named(&ws, "Left view");
    assert_eq!(left.look.tangent, TangentEdges::Hidden);
    assert!(!texts(&ws).contains(&"Left view".to_owned()));
    // It moves by itself now.
    let d = ws.cx.doc.drawing().unwrap();
    let i = d.active().views.iter().position(|v| v.id == left.id);
    ws.drawing_move_view(i.unwrap(), DVec2::new(0.0, 7.0));
    ws.drawing_move_end();
    let moved = view(&ws, left.id).position() - left.position();
    assert!((moved - DVec2::new(0.0, 7.0)).length() < 1e-9);
    // The next view of the command starts alike; the front did not change.
    assert!(ws.run("drw_projection_view"));
    ws.click(drawing::item(front), false);
    choose(&mut ws, "f_drw_direction", 2);
    ok(&mut ws);
    let top = named(&ws, "Top view");
    assert_eq!(top.look, left.look);
    assert!(view(&ws, front).look.is_default());
    // View Properties shows and changes it.
    ws.cx.selection = vec![SelItem::Feature(drawing::item(top.id))];
    assert!(ws.run("drw_view_properties"));
    choose(&mut ws, "f_drw_tangent", 0);
    ok(&mut ws);
    assert_eq!(view(&ws, top.id).look.tangent, TangentEdges::Shown);
    round_trip(&ws);
    assert!(ws.run("undo"));
    assert_eq!(view(&ws, top.id).look.tangent, TangentEdges::Hidden);
}

#[test]
fn a_front_view_turned_on_the_paper() {
    let (mut ws, front) = bracket_drawing();
    let size = |v: &View| {
        let (lo, hi) = edges_box(v);
        hi - lo
    };
    let straight = size(&view(&ws, front));
    ws.cx.selection.clear();
    assert!(ws.run("drw_front_view"));
    ws.set_field("f_drw_turn", FieldValue::Angle(std::f64::consts::FRAC_PI_2));
    ok(&mut ws);
    let last = ws.cx.doc.drawing().unwrap().views().last().unwrap().clone();
    let turned = size(&last);
    assert!((turned - DVec2::new(straight.y, straight.x)).length() < 1e-6);
}

#[test]
fn a_cut_in_steps_and_a_rectangular_detail() {
    let (mut ws, front) = bracket_drawing();
    let at = view(&ws, front).position();
    assert!(ws.run("drw_section_view"));
    ws.click(drawing::item(front), false);
    tick(&mut ws, "f_drw_stepped");
    assert!(ws.drawing_point(at + DVec2::new(-60.0, -15.0)));
    assert!(ws.drawing_point(at + DVec2::new(0.0, -15.0)));
    assert!(ws.active_id().is_some(), "more cuts may come");
    // Back along the first cut makes no step.
    assert!(ws.drawing_point(at + DVec2::new(-30.0, 5.0)));
    assert!(ws.drawing_point(at + DVec2::new(60.0, 5.0)));
    ok(&mut ws);
    let s = named(&ws, "Section view A-A");
    let ViewKind::Section { steps, .. } = &s.kind else {
        panic!("a section")
    };
    assert_eq!(steps.len(), 1);
    assert!(!s.cache.hatch.is_empty());
    // Its Update makes the same section.
    round_trip(&ws);

    assert!(ws.run("drw_detail_view"));
    ws.click(drawing::item(front), false);
    choose(&mut ws, "f_drw_detail_shape", 1);
    // About a corner, so that there are edges in it.
    let corner = lines(&view(&ws, front))[0].0;
    assert!(ws.drawing_point(corner));
    assert!(ws.drawing_point(corner + DVec2::new(20.0, 8.0)));
    let d = named(&ws, "Detail B");
    let ViewKind::Detail { half: Some(h), .. } = d.kind else {
        panic!("a rectangle")
    };
    assert!((DVec2::from_array(h) - DVec2::new(20.0, 8.0)).length() < 1e-9);
    // Only the rectangle is shown; the edges are kept whole for dimensions.
    let (lo, hi) = crate::drawing_view::extent(&d, None).unwrap();
    assert!((hi - lo).x <= 40.0 + 1e-6 && (hi - lo).y <= 16.0 + 1e-6);
}

#[test]
fn a_bolt_left_whole_in_a_section_of_a_product() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    insert(
        &mut ws,
        &disk,
        &["/work/parts/Bracket.kpart", "/work/parts/Bolt.kpart"],
    );
    let bolt = ws
        .components(p)
        .into_iter()
        .find(|c| c.reference == "Bolt")
        .unwrap()
        .id;
    let product = ws.cx.doc.product_mut().unwrap();
    product.component_mut(bolt).unwrap().placement =
        crate::product::Placement::translation(glam::DVec3::new(25.0, 20.0, 8.0));
    ws.sync_products();
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    assert!(ws.run("drw_front_view"));
    let rows = ws.list_rows("f_drw_source");
    let k = rows
        .iter()
        .position(|r| ws.list_row_text(r).contains("Product1"));
    ws.set_field(
        "f_drw_source",
        FieldValue::List {
            rows: rows.len(),
            selected: k,
        },
    );
    ok(&mut ws);
    let front = named(&ws, "Front view");
    // A vertical cut through the bolt's axis.
    let (lo, hi) = edges_box(&front);
    let axis = front
        .frame
        .view_frame()
        .to_plane(glam::DVec3::new(25.0, 20.0, 8.0));
    let cut = |ws: &mut Workspace, whole: bool| {
        assert!(ws.run("drw_section_view"));
        ws.click(drawing::item(front.id), false);
        tick(ws, "f_drw_hatch_parts");
        if whole {
            let rows = ws.list_rows("f_drw_uncut");
            assert_eq!(rows.len(), 2, "a row per part");
            let i = rows
                .iter()
                .position(|r| ws.list_row_text(r).contains("Bolt"));
            let rows = rows.len();
            ws.set_field("f_drw_uncut", FieldValue::List { rows, selected: i });
        }
        assert!(ws.drawing_point(front.to_sheet(DVec2::new(axis.x, lo.y - 5.0))));
        assert!(ws.drawing_point(front.to_sheet(DVec2::new(axis.x, hi.y + 5.0))));
        assert!(ws.active_id().is_none(), "{:?}", ws.error);
        ws.cx.doc.drawing().unwrap().views().last().unwrap().clone()
    };
    let both = cut(&mut ws, false);
    let mut parts = both.cache.hatch_parts.clone();
    parts.sort_unstable();
    parts.dedup();
    assert_eq!(parts, [0, 1], "each part has its hatch");
    let whole = cut(&mut ws, true);
    assert_eq!(whole.look.uncut, ["Bolt"]);
    assert!(whole.cache.hatch.len() < both.cache.hatch.len());
    // The next section cuts everything again.
    assert!(cut(&mut ws, false).look.uncut.is_empty());
    round_trip(&ws);
}

/// Dimensions the `i`-th longest line of view `front`.
fn dimension(ws: &mut Workspace, front: u64, i: usize) -> u64 {
    let (a, b) = lines(&view(ws, front))[i];
    assert!(ws.run("drw_dimension"));
    assert!(ws.drawing_point(a + (b - a) * 0.4));
    ok(ws);
    view(ws, front).dimensions.last().unwrap().id
}

#[test]
fn dimensions_are_written_as_asked_and_changed_together() {
    let (mut ws, front) = bracket_drawing();
    let (a, b) = lines(&view(&ws, front))[0];
    assert!(ws.run("drw_dimension"));
    choose(&mut ws, "f_drw_dim_decimals", 2);
    tick(&mut ws, "f_drw_dim_zeros");
    choose(&mut ws, "f_drw_dim_frame", 1);
    choose(&mut ws, "f_drw_dim_arrow_side", 2);
    ws.set_field_text("f_drw_dim_prefix", "2x ");
    assert!(ws.drawing_point(a + (b - a) * 0.4));
    ok(&mut ws);
    let first = view(&ws, front).dimensions[0].clone();
    assert_eq!(first.look.decimals, Some(1));
    assert_eq!(first.look.frame, StoredFrame::Exact);
    assert_eq!(first.look.arrows, StoredSide::Outside);
    let value = format!("{:.1}", a.distance(b));
    let said = texts(&ws);
    assert!(said.iter().any(|t| t.contains(&value)), "{said:?}");
    // The next one takes the decimals, not the prefix.
    let second = dimension(&mut ws, front, 1);
    let d = view(&ws, front).dimensions[1].clone();
    assert_eq!((d.id, d.look.decimals), (second, Some(1)));
    assert_eq!(d.prefix, "");
    // Both get a tolerance together; what differs is left as it was.
    ws.cx.selection = [first.id, second]
        .map(|id| SelItem::Feature(drawing::item(id)))
        .to_vec();
    assert!(ws.run("drw_dim_properties"));
    choose(&mut ws, "f_drw_tolerance", 1);
    ws.set_field_text("f_drw_tol_value", "0.2");
    ok(&mut ws);
    let dims = view(&ws, front).dimensions;
    let symmetric = crate::drawing_dim::StoredTolerance::Symmetric(0.2);
    assert!(dims.iter().all(|d| d.tolerance == symmetric), "{dims:?}");
    assert_eq!(dims[0].prefix.trim(), "2x");
    assert_eq!(dims[1].prefix, "");
    round_trip(&ws);
    assert!(ws.run("undo"), "one step for both");
    let dims = view(&ws, front).dimensions;
    assert!(dims.iter().all(|d| d.tolerance != symmetric));
}

#[test]
fn a_tolerance_frame_with_a_second_line_and_the_last_symbol_again() {
    use crate::drawing_annot::AnnotKind;
    use crate::drawing_dim::NoteKind;
    let (mut ws, front) = bracket_drawing();
    let (a, b) = lines(&view(&ws, front))[0];
    let on = a + (b - a) * 0.3;
    let off = view(&ws, front).position() + DVec2::new(90.0, 40.0);
    assert!(ws.run("drw_gdt"));
    ws.set_field_text("f_drw_gdt_datums", "a, b(m)");
    tick(&mut ws, "f_drw_gdt_all_around");
    tick(&mut ws, "f_drw_gdt_second");
    ws.set_field_text("f_drw_gdt_value2", "0.02");
    ws.set_field_text("f_drw_gdt_datums2", "");
    assert!(ws.drawing_point(on));
    assert!(ws.drawing_point(off));
    let gdt = view(&ws, front).gdt;
    let NoteKind::Frame {
        datums,
        all_around: true,
        second: Some(l),
        ..
    } = &gdt[0].kind
    else {
        panic!("{gdt:?}")
    };
    assert_eq!(datums, &["A", "B(M)"]);
    assert_eq!((l.value.as_str(), l.datums.len()), ("0.02", 0));
    assert!(texts(&ws).iter().any(|t| t == "0.02"));
    // Annotation Properties opens with the second line shown and drops it.
    ws.cx.selection = vec![SelItem::Feature(drawing::item(gdt[0].id))];
    assert!(ws.run("drw_note_properties"));
    ws.set_field("f_drw_gdt_second", FieldValue::Bool(false));
    ok(&mut ws);
    assert!(!texts(&ws).iter().any(|t| t == "0.02"));
    // A roughness symbol starts as the last one.
    for typed in [Some("Ra 0.8"), None] {
        assert!(ws.run("drw_roughness"));
        if let Some(t) = typed {
            ws.set_field_text("f_drw_rough_a", t);
        }
        assert!(ws.drawing_point(on));
        ok(&mut ws);
    }
    let notes = view(&ws, front).annotations;
    let said = |k: &AnnotKind| matches!(k, AnnotKind::Roughness { a, .. } if a == "Ra 0.8");
    assert_eq!(notes.iter().filter(|n| said(&n.kind)).count(), 2);
}

#[test]
fn a_sheet_of_its_own_size_and_its_title_block() {
    let (mut ws, _) = bracket_drawing();
    assert!(ws.run("drw_sheet_setup"));
    choose(&mut ws, "f_drw_paper", 10);
    ws.set_field("f_drw_paper_width", FieldValue::Length(9000.0));
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_paper_size"));
    ws.set_field("f_drw_paper_width", FieldValue::Length(900.0));
    ws.set_field("f_drw_paper_height", FieldValue::Length(300.0));
    ws.set_field_text("f_drw_title", "Angle bracket");
    ws.set_field_text("f_drw_revision", "B");
    ok(&mut ws);
    let size = ws.drawing_sheet().unwrap().size;
    assert_eq!(size, DVec2::new(900.0, 300.0));
    let said = texts(&ws);
    for want in ["Angle bracket", "B"] {
        assert!(said.iter().any(|t| t == want), "{want}: {said:?}");
    }
    round_trip(&ws);
    // Without the block its texts go too; a second OK changes nothing.
    assert!(ws.run("drw_sheet_setup"));
    ws.set_field("f_drw_title_block", FieldValue::Bool(false));
    ok(&mut ws);
    assert!(!texts(&ws).iter().any(|t| t == "Angle bracket"));
    assert!(ws.run("undo"));
    assert!(texts(&ws).iter().any(|t| t == "Angle bracket"));
}

#[test]
fn a_typed_table_is_edited() {
    use crate::drawing_annot::TableContent;
    let (mut ws, _) = bracket_drawing();
    assert!(ws.run("drw_table"));
    ws.set_field_text("f_drw_table_cells", "Rev | Change ; A | First issue");
    ok(&mut ws);
    let id = ws.cx.doc.drawing().unwrap().active().tables[0].id;
    ws.cx.selection = vec![SelItem::Feature(drawing::item(id))];
    assert!(ws.run("drw_table_properties"));
    ws.set_field_text(
        "f_drw_table_lines",
        "Rev | Change\nA | First issue\nB | Hole moved\n",
    );
    tick(&mut ws, "f_drw_table_header");
    ok(&mut ws);
    let t = ws.cx.doc.drawing().unwrap().active().tables[0].clone();
    let TableContent::Cells {
        rows, header: true, ..
    } = t.content
    else {
        panic!("a typed table with a heading")
    };
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[2], ["B", "Hole moved"]);
}

/// Two lengths of the same direction in line, then at a step, and the
/// second one written like the first.
#[test]
fn lengths_are_lined_up_and_take_a_format() {
    let (mut ws, front) = bracket_drawing();
    // Two edges of the front view that run the same way.
    let all = lines(&view(&ws, front));
    let along = |i: usize| (all[i].1 - all[i].0).normalize();
    let pair = (0..all.len())
        .flat_map(|i| (i + 1..all.len()).map(move |j| (i, j)))
        .find(|&(i, j)| along(i).perp_dot(along(j)).abs() < 1e-9)
        .expect("parallel edges");
    let first = dimension(&mut ws, front, pair.0);
    let second = dimension(&mut ws, front, pair.1);
    let select = |ws: &mut Workspace| {
        ws.cx.selection = [first, second]
            .map(|id| SelItem::Feature(drawing::item(id)))
            .to_vec();
    };
    let find = |ws: &Workspace, id: u64| {
        let v = view(ws, front);
        v.dimensions.into_iter().find(|d| d.id == id).unwrap()
    };
    let apart = |ws: &Workspace| {
        let (a, b) = (find(ws, first), find(ws, second));
        let (d, _) = a.line_direction().unwrap();
        d.perp_dot(b.at() - a.at()).abs() * view(ws, front).scale
    };
    select(&mut ws);
    assert!(ws.run("drw_line_up"));
    ws.set_field("f_drw_lineup_step", FieldValue::Length(0.0));
    ok(&mut ws);
    assert!(apart(&ws) < 1e-9);
    select(&mut ws);
    assert!(ws.run("drw_line_up"));
    ws.set_field("f_drw_lineup_step", FieldValue::Length(8.0));
    ok(&mut ws);
    assert!((apart(&ws) - 8.0).abs() < 1e-9, "mm on paper");
    // The first one boxed; the second takes that, not its prefix.
    ws.cx.selection = vec![SelItem::Feature(drawing::item(first))];
    assert!(ws.run("drw_dim_properties"));
    choose(&mut ws, "f_drw_dim_frame", 1);
    ws.set_field_text("f_drw_dim_prefix", "2x ");
    ok(&mut ws);
    select(&mut ws);
    assert!(ws.run("drw_copy_format"));
    ok(&mut ws);
    let d = find(&ws, second);
    assert_eq!(d.look.frame, StoredFrame::Exact);
    assert_eq!(d.prefix, "");
}
