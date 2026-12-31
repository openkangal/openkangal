// SPDX-License-Identifier: AGPL-3.0-or-later
//! Broken, limited, opened and aligned views and the slope, taper and curve
//! dimensions (docs/design/drawing-views.md) as a user makes them, on a
//! stepped shaft, a flanged housing and a small assembly; how they follow
//! the parts, and that they are in the files written.

use super::drawn_parts::*;
use crate::command::FieldValue;
use crate::common::products::{bracket, id_of, product_of};
use crate::drawing::{self, View, ViewKind};
use crate::drawing_dim::DimKind;
use crate::drawing_view as dv;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// The width and height of what `v` shows, on paper at 1:1.
fn shown(v: &View) -> DVec2 {
    let (lo, hi) = dv::sheet_rect(v, dv::extent(v, None));
    (hi - lo) / v.scale
}

/// A dimension by `tool` on the points `at` of the model, in view `id`.
fn dimension(
    ws: &mut Workspace,
    tool: &str,
    id: u64,
    at: &[DVec3],
) -> crate::drawing_dim::Dimension {
    let before = view(ws, id).dimensions.len();
    assert!(ws.run(tool));
    for p in at {
        click(ws, id, *p);
    }
    ok(ws);
    let v = view(ws, id);
    assert_eq!(v.dimensions.len(), before + 1, "{tool}");
    v.dimensions.last().unwrap().clone()
}

/// The width of what a dimension draws, on paper.
fn drawn(v: &View, i: usize) -> DVec2 {
    let strokes = crate::drawing_dim::dimension_strokes(v, &v.dimensions[i]);
    let (lo, hi) = crate::drawing_dim::bounds(&strokes).unwrap();
    hi - lo
}

/// The area of what a view cuts.
fn cut_area(v: &View) -> f64 {
    let of = |l: &Vec<[f64; 2]>| {
        let p = |i: usize| DVec2::from(l[i % l.len()]);
        (0..l.len())
            .map(|i| p(i).perp_dot(p(i + 1)))
            .sum::<f64>()
            .abs()
            / 2.0
    };
    let face = |f: &Vec<Vec<[f64; 2]>>| of(&f[0]) - f[1..].iter().map(of).sum::<f64>();
    v.cache.hatch.iter().map(face).sum()
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

#[test]
fn a_broken_shaft_keeps_its_true_lengths() {
    let mut ws = drawing_of(stepped_shaft);
    let part = ws.cx.doc.drawing().map(|_| ws.documents()[0].id).unwrap();
    let id = front(&mut ws, 2, "1:1");
    // Above it, in line, the view from below (first angle).
    run_on(&mut ws, "drw_projection_view", id);
    choose(&mut ws, "f_drw_direction", 2);
    ok(&mut ws);
    let top = last_view(&ws).id;
    near(shown(&view(&ws, id)).x, 400.0);

    run_on(&mut ws, "drw_break_view", id);
    click(&mut ws, id, DVec3::new(140.0, 0.0, 0.0));
    click(&mut ws, id, DVec3::new(320.0, 0.0, 0.0));
    tick(&mut ws, "f_drw_break_in_line");
    ok(&mut ws);
    let broken = view(&ws, id);
    assert_eq!(broken.shape.breaks.len(), 1);
    // 180 taken out, a gap of 4 left; the view in line is broken alike.
    near(shown(&broken).x, 224.0);
    near(shown(&view(&ws, top)).x, 224.0);
    assert_eq!(view(&ws, top).shape.breaks, broken.shape.breaks);

    // Over the break: the true length, drawn as long as the view is.
    let ends = [DVec3::new(0.0, 0.0, 8.0), DVec3::new(400.0, 0.0, 6.0)];
    let whole = dimension(&mut ws, "drw_dimension", id, &ends);
    assert_eq!(whole.label(), "400");
    let v = view(&ws, id);
    assert!((drawn(&v, 0).x - 224.0).abs() < 5.0, "{}", drawn(&v, 0));
    // Both sides of a break are the same outline: its diameter.
    let stem = [DVec3::new(330.0, 0.0, 15.0)];
    let stem = dimension(&mut ws, "drw_dim_diameter", id, &stem);
    assert_eq!(stem.label(), "Ø30");
    // Put by itself at the middle of the outline, which is taken out, it is
    // drawn beside the gap: its line 8 mm before it, its upright text (which
    // stands on the line) short of the break line too.
    let v = view(&ws, id);
    let f = v.frame.view_frame();
    let gap = v.to_sheet(f.to_plane(DVec3::new(140.0, 0.0, 0.0))).x;
    let mut line = f64::NEG_INFINITY;
    for s in crate::drawing_dim::dimension_strokes(&v, &v.dimensions[1]) {
        match &s.prim {
            kangal_kernel::draw2d::Prim::Line { a, b } => {
                assert!(a.x.max(b.x) < gap, "{a} {b} {gap}");
                if (a.y - b.y).abs() > 29.0 {
                    line = a.x;
                }
            }
            kangal_kernel::draw2d::Prim::Text {
                at, height, angle, ..
            } => {
                near(angle.sin().abs(), 1.0);
                assert!(at.x + height < gap, "{at} {gap}");
            }
            _ => {}
        }
    }
    near(gap - line, 8.0);
    // A click where the stretch was taken out finds nothing of it.
    assert_eq!(ws.cx.doc.drawing().unwrap().views().count(), 2);

    // The part gets longer: so does its dimension, not the view's break.
    ws.activate_document(part);
    lengthen_shaft(&mut ws);
    let dwg = ws.documents()[1].id;
    ws.activate_document(dwg);
    ws.sync_products();
    assert!(ws.run("update"));
    let v = view(&ws, id);
    assert_eq!(v.dimensions[0].label(), "500");
    assert_eq!(v.dimensions[1].label(), "Ø30");
    near(shown(&v).x, 324.0);
    round_trip(&ws);

    // It is in the files.
    let sheet = ws.drawing_sheet().unwrap();
    let dxf = crate::export::dxf::write(&sheet);
    let back = crate::export::dxf_import::read(dxf.as_bytes()).unwrap();
    let said = |t: &str| {
        back.strokes
            .iter()
            .any(|s| matches!(&s.prim, kangal_kernel::draw2d::Prim::Text { text, .. } if text == t))
    };
    assert!(said("500") && said("Ø30"));
    assert!(back.max.x <= sheet.size.x + 1e-6 && back.min.x >= -1e-6);
    let svg = crate::export::svg::write(&sheet);
    assert!(svg.contains(">500</text>") && svg.contains(">Ø30</text>"));
    assert!(crate::export::pdf::write(&[sheet], "Shaft").starts_with(b"%PDF"));

    // The list puts the piece back.
    run_on(&mut ws, "drw_break_view", id);
    let row = FieldValue::List {
        rows: 1,
        selected: Some(0),
    };
    ws.set_field("f_drw_breaks", row);
    ok(&mut ws);
    near(shown(&view(&ws, id)).x, 500.0);
    assert!(ws.run("undo"));
    near(shown(&view(&ws, id)).x, 324.0);
}

#[test]
fn a_break_must_leave_both_ends() {
    let mut ws = drawing_of(stepped_shaft);
    let id = front(&mut ws, 2, "1:2");
    for (from, to, why) in [
        (-300.0, 0.0, "err_drw_break_end"),
        (300.0, 350.0, "err_drw_break_beside"),
    ] {
        run_on(&mut ws, "drw_break_view", id);
        ws.set_field("f_drw_break_from", FieldValue::Length(from));
        ws.set_field("f_drw_break_to", FieldValue::Length(to));
        ws.ok();
        assert_eq!(ws.error, Some(why));
        ws.cancel();
    }
    assert!(view(&ws, id).shape.breaks.is_empty());
}

#[test]
fn half_a_shaft_has_half_dimensions_with_its_taper_and_slope() {
    let mut ws = drawing_of(stepped_shaft);
    let id = front(&mut ws, 2, "1:1");
    let collar = [DVec3::new(30.0, 0.0, 20.0)];
    dimension(&mut ws, "drw_dim_diameter", id, &collar);
    let whole = drawn(&view(&ws, id), 0);
    let side = DVec3::new(370.0, 0.0, 13.5);
    let taper = dimension(&mut ws, "drw_dim_taper", id, &[side]);
    assert_eq!(taper.kind, DimKind::Taper);
    near(taper.measured().unwrap(), 0.1);
    let slope = dimension(&mut ws, "drw_dim_slope", id, &[side]);
    near(slope.measured().unwrap(), 0.05);
    // Both on the same edge, placed by OK: one above the other.
    let v = view(&ws, id);
    let apart = |a: &crate::drawing_dim::Dimension, b: &crate::drawing_dim::Dimension| {
        !crate::drawing_dim_arrange::texts_overlap(&v, a, b)
    };
    assert!(apart(&taper, &slope), "{:?} {:?}", taper.at, slope.at);
    assert!(slope.at().y > taper.at().y);
    // A third on it finds a place too.
    let again = dimension(&mut ws, "drw_dim_taper", id, &[side]);
    assert!(
        apart(&again, &taper) && apart(&again, &slope),
        "{:?}",
        again.at
    );
    assert!(ws.run("undo"));
    for want in ["1:10", "1:20"] {
        assert!(texts(&ws).iter().any(|t| t == want), "{:?}", texts(&ws));
    }
    // In percent, with a text below.
    ws.cx.selection = vec![crate::command::SelItem::Feature(drawing::item(slope.id))];
    assert!(ws.run("drw_dim_properties"));
    choose(&mut ws, "f_drw_dim_slope", 1);
    ws.set_field_text("f_drw_dim_below", "ground");
    ok(&mut ws);
    assert!(texts(&ws).iter().any(|t| t == "ground"));
    assert!(texts(&ws).iter().any(|t| t.replace(' ', "") == "5%"));

    // The upper half: a click on the shaft gives its axis.
    run_on(&mut ws, "drw_limit_view", id);
    choose(&mut ws, "f_drw_limit", 1);
    choose(&mut ws, "f_drw_half_side", 2);
    click(&mut ws, id, DVec3::new(200.0, 0.0, 0.4));
    ok(&mut ws);
    let v = view(&ws, id);
    near(shown(&v).y, 20.0);
    // The diameter ends past the axis and says the whole.
    assert_eq!(v.dimensions[0].label(), "Ø40");
    let half = drawn(&v, 0);
    let (whole, half) = (whole.max_element(), half.max_element());
    assert!(half < whole - 4.0 && half > whole / 2.0, "{whole} {half}");
    round_trip(&ws);
    // The whole view again.
    run_on(&mut ws, "drw_limit_view", id);
    choose(&mut ws, "f_drw_limit", 0);
    ok(&mut ws);
    near(shown(&view(&ws, id)).y, 40.0);
}

/// A strut of 300 x 20 lying at 30 degrees is broken along itself, the
/// direction taken from its edge.
#[test]
fn a_strut_that_lies_aslant_is_broken_along_itself() {
    let mut ws = drawing_of(slanted_strut);
    let id = front(&mut ws, 0, "1:2");
    let at = |along: f64, across: f64| on_strut(along, across).extend(8.0);
    let size = |long: f64| {
        let turn = 30f64.to_radians();
        DVec2::new(
            long * turn.cos() + 20.0 * turn.sin(),
            long * turn.sin() + 20.0 * turn.cos(),
        )
    };
    assert!((shown(&view(&ws, id)) - size(300.0)).length() < 1e-6);

    run_on(&mut ws, "drw_break_view", id);
    ws.press("f_drw_break_along");
    click(&mut ws, id, at(60.0, 10.0));
    let turn = ws
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_drw_break_turn");
    assert!(
        matches!(turn.unwrap().value, FieldValue::Angle(a) if (a - 30.0).abs() < 1e-5),
        "the direction of the edge"
    );
    click(&mut ws, id, at(100.0, 0.0));
    click(&mut ws, id, at(200.0, 0.0));
    ok(&mut ws);
    // 100 taken out, a gap of 4 on paper is 8 at half the size.
    let v = view(&ws, id);
    assert_eq!(v.shape.breaks.len(), 1);
    assert!((shown(&v) - size(208.0)).length() < 1e-4, "{}", shown(&v));
    // Along the strut the true length.
    let ends = [at(0.0, 0.0), at(300.0, 0.0)];
    let whole = dimension(&mut ws, "drw_dimension", id, &ends);
    near(whole.measured().unwrap(), 300.0);
    round_trip(&ws);
    // The break taken back, the whole view is there.
    run_on(&mut ws, "drw_break_view", id);
    ws.set_field(
        "f_drw_breaks",
        FieldValue::List {
            rows: 1,
            selected: Some(0),
        },
    );
    ok(&mut ws);
    let v = view(&ws, id);
    assert!(v.shape.is_default() || v.shape.turn == 0.0);
    assert!((shown(&v) - size(300.0)).length() < 1e-6);
}

#[test]
fn a_view_square_to_a_taper_follows_it() {
    let mut ws = drawing_of(stepped_shaft);
    let part = ws.documents()[0].id;
    let id = front(&mut ws, 2, "1:2");
    run_on(&mut ws, "drw_auxiliary_view", id);
    click(&mut ws, id, DVec3::new(370.0, 0.0, 13.5));
    click(&mut ws, id, DVec3::new(370.0, 0.0, 60.0));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let aux = last_view(&ws);
    // The taper falls 3 in 60.
    let square = |v: &View, fall: f64| {
        let line = DVec3::new(60.0, 0.0, -fall).normalize();
        let look = v.frame.view_frame().look();
        assert!(look.dot(line).abs() < 1e-9 && look.y.abs() < 1e-9, "{look}");
    };
    square(&aux, 3.0);
    // Its end gets thinner: the view turns with it.
    ws.activate_document(part);
    ws.cx.doc.checkpoint();
    let sketch = id_of(&ws, "Sketch.1");
    for e in &mut ws.cx.doc.sketch_mut(sketch).unwrap().elements {
        if let crate::sketch::SketchEntity::Line { a, b } = &mut e.curve {
            for p in [a, b] {
                if p.y == 12.0 {
                    p.y = 9.0;
                }
            }
        }
    }
    ws.refresh();
    let dwg = ws.documents()[1].id;
    ws.activate_document(dwg);
    ws.sync_products();
    assert!(ws.run("update"));
    square(&view(&ws, aux.id), 6.0);
}

#[test]
fn a_housing_is_limited_opened_and_cut_through_its_holes() {
    let mut ws = drawing_of(housing);
    let part = ws.documents()[0].id;
    let main = front(&mut ws, 0, "1:2");
    // The bore's edge along itself.
    let bore = [DVec3::new(0.0, 20.0, 52.0)];
    let length = dimension(&mut ws, "drw_dim_curve", main, &bore);
    near(length.measured().unwrap(), 40.0 * std::f64::consts::PI);

    // A cut with a bend: through the hole at 180° to the bore's centre, then
    // through the hole at 60°, the clicks a little beside them.
    run_on(&mut ws, "drw_section_view", main);
    tick(&mut ws, "f_drw_aligned");
    click(&mut ws, main, DVec3::new(-70.0, 0.0, 0.0));
    click(&mut ws, main, DVec3::new(0.3, 0.2, 0.0));
    let out = 70.0 * DVec2::from_angle(60f64.to_radians());
    click(&mut ws, main, DVec3::new(out.x, out.y, 0.0));
    ok(&mut ws);
    let section = last_view(&ws);
    // Both legs at their true length: the whole flange, 120 wide. The cut
    // faces: flange 40 less a hole, hub 15 x 40, on both sides.
    near(shown(&section).x, 120.0);
    let both = 2.0 * (31.0 * 12.0 + 15.0 * 40.0);
    assert!(
        (cut_area(&section) - both).abs() < 0.01,
        "{}",
        cut_area(&section)
    );

    // A half section: the right half of the front view opened to the bore.
    run_on(&mut ws, "drw_projection_view", main);
    choose(&mut ws, "f_drw_direction", 3);
    ok(&mut ws);
    let side = last_view(&ws).id;
    run_on(&mut ws, "drw_breakout_view", side);
    choose(&mut ws, "f_drw_open_area", 2);
    choose(&mut ws, "f_drw_half_side", 1);
    click(&mut ws, side, DVec3::new(0.3, 0.0, 30.0));
    ok(&mut ws);
    let opened = view(&ws, side);
    assert_eq!(opened.shape.openings.len(), 1);
    let half = cut_area(&opened);
    assert!((half - both / 2.0).abs() < 0.01, "{half}");

    // The bolt circle turns 15°: the cut still runs through its holes.
    ws.activate_document(part);
    turn_bolt_circle(&mut ws, 15.0);
    let dwg = ws.documents()[1].id;
    ws.activate_document(dwg);
    ws.sync_products();
    assert!(ws.run("update"));
    let turned = view(&ws, section.id);
    let ViewKind::Section {
        to, steps, pins, ..
    } = &turned.kind
    else {
        panic!("a section")
    };
    assert!(!pins.is_empty());
    let (a, b) = (DVec2::from(*to), DVec2::from(steps[0]));
    let f = view(&ws, main).frame.view_frame();
    let hole = bolt_holes(15.0)[1];
    let hole = f.to_plane(DVec3::new(hole.x, hole.y, 0.0));
    near((b - a).normalize().perp_dot(hole - a), 0.0);
    assert!((cut_area(&turned) - both).abs() < 0.01);
    round_trip(&ws);

    // Only what is inside a circle round one hole.
    run_on(&mut ws, "drw_limit_view", main);
    choose(&mut ws, "f_drw_limit", 2);
    click(&mut ws, main, DVec3::new(48.0, 0.0, 12.0));
    click(&mut ws, main, DVec3::new(58.0, 0.0, 12.0));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let part_of_it = shown(&view(&ws, main));
    assert!(
        part_of_it.x <= 20.0 + 1e-6 && part_of_it.x > 10.0,
        "{part_of_it}"
    );
}

#[test]
fn a_detail_inside_a_drawn_outline() {
    let mut ws = drawing_of(housing);
    let main = front(&mut ws, 0, "1:2");
    run_on(&mut ws, "drw_detail_view", main);
    choose(&mut ws, "f_drw_detail_shape", 2);
    for (x, y) in [(35.0, -10.0), (65.0, -10.0), (65.0, 10.0), (35.0, 10.0)] {
        click(&mut ws, main, DVec3::new(x, y, 0.0));
    }
    // On the first point again: closed and made.
    click(&mut ws, main, DVec3::new(35.0, -10.0, 0.0));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let d = last_view(&ws);
    let ViewKind::Detail { outline, .. } = &d.kind else {
        panic!("a detail")
    };
    assert!(outline.len() >= 4);
    // The hole in it measures its true size.
    let hole = dimension(
        &mut ws,
        "drw_dim_diameter",
        d.id,
        &[DVec3::new(48.0, 4.5, 12.0)],
    );
    assert_eq!(hole.label(), "Ø9");
    round_trip(&ws);
}

/// A bolt M8: a head Ø16, 6 high, a shank 30 long.
fn bolt(s: &mut crate::session::Session) {
    crate::common::products::bolt(s);
}

#[test]
fn an_assembly_opened_round_its_bolt() {
    let files = ["/work/parts/Bracket.kpart", "/work/parts/Bolt.kpart"];
    let at = [DVec3::ZERO, DVec3::new(25.0, 20.0, 8.0)];
    let (mut ws, _) = product_of(&[("Bracket", bracket), ("Bolt", bolt)], &files, &at);
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    assert!(ws.run("drw_front_view"));
    let rows = ws.list_rows("f_drw_source");
    let k = rows
        .iter()
        .position(|r| ws.list_row_text(r).contains("Product1"));
    let list = FieldValue::List {
        rows: rows.len(),
        selected: k,
    };
    ws.set_field("f_drw_source", list);
    choose(&mut ws, "f_drw_plane", 2);
    ok(&mut ws);
    let id = last_view(&ws).id;
    run_on(&mut ws, "drw_breakout_view", id);
    choose(&mut ws, "f_drw_open_area", 1);
    click(&mut ws, id, DVec3::new(25.0, 0.0, 8.0));
    click(&mut ws, id, DVec3::new(41.0, 0.0, 8.0));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let v = view(&ws, id);
    let mut parts = v.cache.hatch_parts.clone();
    parts.sort_unstable();
    parts.dedup();
    assert_eq!(parts, [0, 1], "each part has its hatch");
    // The bolt left whole.
    run_on(&mut ws, "drw_view_properties", id);
    let rows = ws.list_rows("f_drw_uncut");
    let i = rows
        .iter()
        .position(|r| ws.list_row_text(r).contains("Bolt"));
    let list = FieldValue::List {
        rows: rows.len(),
        selected: i,
    };
    ws.set_field("f_drw_uncut", list);
    ok(&mut ws);
    let whole = view(&ws, id);
    // Only the bracket, the first part, is cut.
    assert!(!whole.cache.hatch.is_empty());
    assert!(whole.cache.hatch_parts.iter().all(|p| *p == 0));
    assert!(cut_area(&whole) < cut_area(&v));
    round_trip(&ws);
}
