// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unfolded View (docs/design/drafting.md, "Unfolded view"): a bracket with
//! one flange up and one down laid flat on the sheet, with its bend lines.

use super::drawn_parts::*;
use crate::command::FieldValue;
use crate::common::products::id_of;
use crate::drawing::{CachedMarkKind, View};
use crate::drawing_view as dv;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::workspace::Workspace;
use glam::DVec3;

const LENGTH: f64 = 120.0;
const WIDTH: f64 = 80.0;

/// Clicks the edge of the plate's top at `x`.
fn click_edge(s: &mut Session, x: f64) {
    let shape = &s.cx.build.shapes[0];
    let ends = [0.0, WIDTH].map(|y| DVec3::new(x, y, 2.0));
    let runs = |i: &usize| {
        let e = &shape.solid.edges[*i];
        let found = [e.eval(e.t0), e.eval(e.t1)];
        let same = |a: usize, b: usize| found[a].distance(ends[b]) < 1e-6;
        (same(0, 0) && same(1, 1)) || (same(0, 1) && same(1, 0))
    };
    let edge = (0..shape.solid.edges.len()).find(runs).expect("the edge");
    let owner = shape.owner(&shape.edge_name(edge));
    s.click_sub(owner, SubRef::Edge(edge), false);
}

/// A plate 2 mm thick with a flange up on its right and one down on its
/// left.
fn bracket(s: &mut Session) {
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_thickness", FieldValue::Length(2.0));
    s.set_field("f_sm_bend_radius", FieldValue::Length(3.0));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    assert!(s.run("sketch"));
    let plane = id_of(s, "xy plane");
    s.click(plane, false);
    let sketch = s.cx.active_sketch.expect("a sketch");
    let corners = [v(0.0, 0.0), v(LENGTH, 0.0), v(LENGTH, WIDTH), v(0.0, WIDTH)];
    for (i, a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % 4];
        let line = SketchEntity::Line { a: *a, b };
        s.cx.doc.sketch_mut(sketch).unwrap().add(line);
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    assert!(s.run("sm_wall"));
    s.click(sketch, false);
    s.ok();
    assert_eq!(s.error, None);
    for (x, reverse) in [(LENGTH, false), (0.0, true)] {
        s.click_empty();
        assert!(s.run("sm_flange"));
        click_edge(s, x);
        s.set_field("f_sm_flange_length", FieldValue::Length(20.0));
        s.set_field("f_sm_flange_reverse", FieldValue::Bool(reverse));
        s.ok();
        assert_eq!(s.error, None);
    }
}

fn size(v: &View) -> glam::DVec2 {
    let (lo, hi) = dv::extent(v, None).expect("something drawn");
    hi - lo
}

fn bends(v: &View) -> Vec<String> {
    let marks = v.cache.marks.iter();
    let bends = marks.filter(|m| m.kind == CachedMarkKind::Bend);
    bends.map(|m| m.bend.unwrap().text()).collect()
}

#[test]
fn a_bent_bracket_is_drawn_flat_with_its_bends() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    bracket(&mut ws);
    let body = ws.cx.build.shapes[0].feature;
    let flat = ws.flat_pattern(body).unwrap().extent();
    assert!(flat.x > LENGTH + 20.0, "{flat}");
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    let folded = {
        let id = front(&mut ws, 0, "1:2");
        size(&view(&ws, id))
    };
    assert!(flat.x - folded.x > 20.0, "{folded}");
    ws.click_empty();
    assert!(ws.run("drw_unfolded_view"));
    ok(&mut ws);
    let made = last_view(&ws);
    assert_eq!(made.name, "Unfolded view");
    assert!(size(&made).distance(flat) < 1e-4, "{} {flat}", size(&made));
    let mut said = bends(&made);
    said.sort();
    assert_eq!(said, ["DOWN 90\u{b0} R3", "UP 90\u{b0} R3"]);
    // They are written on the sheet, and are in the file.
    let sheet = texts(&ws);
    assert!(said.iter().all(|t| sheet.contains(t)), "{sheet:?}");
    round_trip(&ws);

    // From the other side what was up on the right is down on the left.
    ws.click_empty();
    assert!(ws.run("drw_unfolded_view"));
    tick(&mut ws, "f_drw_other_side");
    ok(&mut ws);
    let behind = last_view(&ws);
    let of = |v: &View, up: bool| {
        let mut marks = v.cache.marks.iter();
        let m = marks.find(|m| m.bend.is_some_and(|b| b.up == up)).unwrap();
        m.center[0]
    };
    assert!((of(&made, true) + of(&made, false)).abs() < 1e-4);
    assert!((of(&made, true) - of(&behind, true)).abs() < 1e-4);
    assert_eq!(bends(&behind).len(), 2);

    // A view made from it shows the flat pattern, edge on without bends.
    run_on(&mut ws, "drw_projection_view", made.id);
    ok(&mut ws);
    let edge_on = last_view(&ws);
    assert!(edge_on.look.unfolded && bends(&edge_on).is_empty());
    assert!((size(&edge_on).x - 2.0).abs() < 1e-4, "{}", size(&edge_on));

    // Nothing of the folded shape is dimensioned in it.
    run_on(&mut ws, "drw_generate_dimensions", made.id);
    ws.ok();
    assert!(view(&ws, made.id).dimensions.is_empty());
}

#[test]
fn the_bends_are_listed_and_numbered() {
    use crate::drawing_annot::TableContent;
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    bracket(&mut ws);
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    front(&mut ws, 0, "1:2");
    // A view of the folded part has none.
    assert!(ws.run("drw_bend_table"));
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_no_view"));
    ws.cancel();
    ws.click_empty();
    assert!(ws.run("drw_unfolded_view"));
    ok(&mut ws);
    ws.click_empty();
    assert!(ws.run("drw_bend_table"));
    ok(&mut ws);
    let table = ws.cx.doc.drawing().unwrap().active().tables[0].clone();
    let TableContent::Bends { rows, .. } = &table.content else {
        panic!("a table of bends")
    };
    assert_eq!(rows.len(), 2);
    assert!(rows
        .iter()
        .all(|r| (r.note.radius - 3.0).abs() < 1e-9 && r.length > 1.0));
    assert_eq!(rows.iter().filter(|r| r.note.up).count(), 1);
    let said = texts(&ws);
    for t in ["(1)", "(2)", "Up", "Down", "90\u{b0}"] {
        assert!(said.iter().any(|s| s == t), "{t}: {said:?}");
    }
    round_trip(&ws);
}

#[test]
fn a_turned_part_has_nothing_to_unfold() {
    let mut ws = drawing_of(stepped_shaft);
    assert!(ws.run("drw_unfolded_view"));
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_no_flat"));
}

/// A drawing first read while its part is shown flat does not keep the flat
/// solids when the part is folded back.
#[test]
fn a_part_folded_back_is_drawn_folded() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let part = ws.active_document().unwrap();
    bracket(&mut ws);
    let flat = ws.flat_pattern(ws.cx.build.shapes[0].feature).unwrap();
    let flat = flat.extent();
    ws.click_empty();
    assert!(ws.run("sm_fold_unfold"));
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    let drawing = ws.active_document().unwrap();
    let id = front(&mut ws, 0, "1:2");
    let before = size(&view(&ws, id));
    assert!((before.x - flat.x).abs() < 1e-4, "{before} {flat}");
    ws.activate_document(part);
    ws.click_empty();
    assert!(ws.run("sm_fold_unfold"));
    ws.activate_document(drawing);
    ws.sync_products();
    ws.click_empty();
    assert!(ws.run("update"));
    let after = size(&view(&ws, id));
    assert!(flat.x - after.x > 20.0, "{after} {flat}");
}
