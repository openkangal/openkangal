// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clash (docs/design/clash.md), on measured setups: a pin in an
//! undersized hole, touching blocks, blocks 2 mm apart with a clearance of
//! 5, the scopes, a row's status, and Stop on clash / Show clash while
//! dragging.

use crate::command::FieldValue;
use crate::common::products::{block, product_of};
use crate::common::products::{circle, pad, rectangle};
use crate::product::view_id;
use crate::session::Session;
use crate::session_move::Grab;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Ray;

/// A 60 x 60 x 10 plate with a hole of radius 4.5 at (30, 30).
fn plate(s: &mut Session) {
    pad(
        s,
        false,
        |s: &mut Session| {
            rectangle(DVec2::ZERO, DVec2::new(60.0, 60.0))(s);
            circle(DVec2::new(30.0, 30.0), 4.5)(s);
        },
        10.0,
    );
}

/// The plate with a hole of radius 4.8: 0.2 too small for the pin.
fn plate_48(s: &mut Session) {
    pad(
        s,
        false,
        |s: &mut Session| {
            rectangle(DVec2::ZERO, DVec2::new(60.0, 60.0))(s);
            circle(DVec2::new(30.0, 30.0), 4.8)(s);
        },
        10.0,
    );
}

/// A pin of radius 5, 30 long, on the origin.
fn pin(s: &mut Session) {
    pad(s, false, circle(DVec2::ZERO, 5.0), 30.0);
}

fn choose(ws: &mut Workspace, key: &str, selected: usize) {
    ws.set_field(
        key,
        FieldValue::Choice {
            options: &[],
            selected,
        },
    );
    assert!(ws.error.is_none(), "{key}: {:?}", ws.error);
}

fn apply(ws: &mut Workspace) -> Vec<String> {
    ws.set_field("f_clash_apply", FieldValue::Button { enabled: true });
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.list_rows("f_clash_results")
        .iter()
        .map(|r| ws.list_row_text(r))
        .collect()
}

fn reading(ws: &Workspace, key: &str) -> f64 {
    let fields = ws.dialog().expect("the clash dialog");
    match fields
        .iter()
        .find(|f| f.key == key)
        .map(|f| f.value.clone())
    {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

#[test]
fn a_pin_in_an_undersized_hole_clashes_by_its_depth_and_common_volume() {
    let (mut ws, ids) = product_of(
        &[("Plate", plate), ("Pin", pin)],
        &["/work/parts/Plate.kpart", "/work/parts/Pin.kpart"],
        &[DVec3::ZERO, DVec3::new(30.0, 30.0, -10.0)],
    );
    assert!(ws.run("asm_clash"));
    // Between all components needs no selection: Apply is ready.
    let rows = apply(&mut ws);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].starts_with("Clash: "), "{rows:?}");
    // The row chosen: the pair is selected, the interference is shown.
    ws.set_field(
        "f_clash_results",
        FieldValue::List {
            rows: 1,
            selected: Some(0),
        },
    );
    assert!(ws.cx.selection.len() == 2);
    for c in &ids {
        assert!(ws
            .cx
            .selection
            .contains(&crate::command::SelItem::Feature(view_id(*c, 0))));
    }
    // The pin comes out along its axis: 20 mm (reference: -19.648, the
    // tessellated value); the common volume is the ring the hole is too
    // small by, through the plate.
    let depth = reading(&ws, "f_clash_depth");
    assert!((depth - 20.0).abs() < 1e-3, "{depth}");
    let ring = std::f64::consts::PI * (25.0 - 20.25) * 10.0;
    let volume = reading(&ws, "f_clash_volume");
    assert!((volume - ring).abs() < ring * 1e-3, "{volume} vs {ring}");
    // Relevant: the row says so.
    choose(&mut ws, "f_clash_status", 1);
    let rows: Vec<String> = ws
        .list_rows("f_clash_results")
        .iter()
        .map(|r| ws.list_row_text(r))
        .collect();
    assert!(rows[0].ends_with("(!)"), "{rows:?}");
    ws.ok();
}

#[test]
fn a_pin_a_sag_band_too_large_for_its_hole_only_touches() {
    // Radius 5 in a hole of 4.8 is a contact, not a clash.
    let (mut ws, _) = product_of(
        &[("Plate48", plate_48), ("Pin", pin)],
        &["/work/parts/Plate48.kpart", "/work/parts/Pin.kpart"],
        &[DVec3::ZERO, DVec3::new(30.0, 30.0, -10.0)],
    );
    assert!(ws.run("asm_clash"));
    let rows = apply(&mut ws);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].starts_with("Contact: "), "{rows:?}");
    ws.ok();
}

#[test]
fn touching_blocks_are_a_contact_and_a_gap_below_the_clearance_is_listed() {
    // A and B touch; C is 2 mm from B, 22 from A.
    let (mut ws, ids) = product_of(
        &[("Block", block)],
        &[
            "/work/parts/Block.kpart",
            "/work/parts/Block.kpart",
            "/work/parts/Block.kpart",
        ],
        &[
            DVec3::ZERO,
            DVec3::new(20.0, 0.0, 0.0),
            DVec3::new(42.0, 5.0, 0.0),
        ],
    );
    assert!(ws.run("asm_clash"));
    let rows = apply(&mut ws);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].starts_with("Contact: "), "{rows:?}");
    // Clearance 5: the 2 mm gap is listed with its distance as well.
    choose(&mut ws, "f_clash_type", 1);
    ws.set_field("f_clash_clearance", FieldValue::Length(5.0));
    let rows = apply(&mut ws);
    assert_eq!(rows.len(), 2, "{rows:?}");
    let at = rows
        .iter()
        .position(|r| r.starts_with("Clearance: "))
        .expect("a clearance row");
    ws.set_field(
        "f_clash_results",
        FieldValue::List {
            rows: 2,
            selected: Some(at),
        },
    );
    let d = reading(&ws, "f_clash_distance");
    assert!((d - 2.0).abs() < 1e-6, "{d}");
    // Between two selections, A against C: nothing within 5.
    choose(&mut ws, "f_clash_scope", 3);
    let apply_on = |ws: &Workspace| {
        ws.dialog()
            .unwrap()
            .iter()
            .any(|f| f.key == "f_clash_apply" && f.value == FieldValue::Button { enabled: true })
    };
    assert!(!apply_on(&ws), "two selections are needed first");
    ws.click(view_id(ids[0], 0), false);
    ws.click(view_id(ids[2], 0), false);
    assert!(apply_on(&ws));
    let rows = apply(&mut ws);
    assert!(rows.is_empty(), "{rows:?}");
    let fields = ws.dialog().unwrap();
    assert!(fields.iter().any(|f| f.key == "f_clash_result"));
    ws.ok();
}

/// The ray straight down onto (x, y).
fn down(x: f64, y: f64) -> Ray {
    Ray {
        origin: DVec3::new(x, y, 500.0),
        dir: -DVec3::Z,
    }
}

#[test]
fn stop_on_clash_stops_the_drag_where_the_blocks_meet_and_show_clash_marks_them() {
    let (mut ws, ids) = product_of(
        &[("Block", block)],
        &["/work/parts/Block.kpart", "/work/parts/Block.kpart"],
        &[DVec3::ZERO, DVec3::new(30.0, 0.0, 0.0)],
    );
    let lo = |ws: &Workspace| {
        ws.cx
            .build
            .shape(view_id(ids[1], 0))
            .unwrap()
            .mesh
            .bounds()
            .unwrap()
            .0
    };
    assert!(ws.run("asm_manipulation"));
    // Stop on clash; along X (the first move).
    choose(&mut ws, "f_clash_detection", 2);
    assert!(ws.move_start(Grab::Model, &down(40.0, 10.0)));
    // 15 to the left would put B 5 into A: it stops where they touch,
    // within the sag band (0.4).
    ws.move_drag(&down(25.0, 10.0));
    assert!(ws.clashing().contains(&ids[1]), "{:?}", ws.clashing());
    ws.move_end();
    assert!(ws.clashing().is_empty());
    ws.sync_products();
    let x = lo(&ws).x;
    // Within the band: the common slab (d by 20 by 10) is a clash once its
    // thickness, taken as twice its volume over its area, passes 0.4; for
    // this face that is at d = 0.4255.
    assert!((20.0 - 0.426..=20.0 + 1e-9).contains(&x), "{x}");
    // Back out to the right is free.
    assert!(ws.move_start(Grab::Model, &down(x + 10.0, 10.0)));
    ws.move_drag(&down(x + 20.0, 10.0));
    ws.move_end();
    ws.sync_products();
    assert!((lo(&ws).x - (x + 10.0)).abs() < 1e-6);
    // Show clash: the drag goes into A and both are marked meanwhile.
    choose(&mut ws, "f_clash_detection", 1);
    let x = lo(&ws).x;
    assert!(ws.move_start(Grab::Model, &down(x + 10.0, 10.0)));
    ws.move_drag(&down(x + 10.0 - 15.0, 10.0));
    assert!(ws.clashing().contains(&ids[0]) && ws.clashing().contains(&ids[1]));
    ws.move_end();
    ws.sync_products();
    assert!((lo(&ws).x - (x - 15.0)).abs() < 1e-6);
    ws.ok();
}

/// Three blocks touching in a row and a fourth far away, checked side by
/// side: the rows come in the order of the pairs, as one pair at a time
/// gives them. A pair over its limit is told by its triangles, with their
/// accuracy; every pair left after Cancel is a row "not decided", and the far
/// pairs, settled by their boxes, are not.
#[test]
fn a_pair_over_its_limit_is_told_by_its_triangles_and_one_cancelled_is_left_open() {
    use crate::clash::{compute, pairs, Kind, Options, Scope};
    use crate::progress::{install, Progress};
    let (ws, _) = product_of(
        &[("Block", block)],
        &["/work/parts/Block.kpart"; 4],
        &[
            DVec3::ZERO,
            DVec3::new(20.0, 0.0, 0.0),
            DVec3::new(38.0, 0.0, 0.0),
            DVec3::new(500.0, 0.0, 0.0),
        ],
    );
    let shapes = &ws.cx.build.shapes;
    let p = ws.cx.doc.product().unwrap();
    let all = crate::clash::parts_below(p, shapes, crate::product::root_item().0);
    let list = pairs(&all, Scope::BetweenAll, &[], &[]);
    let o = Options::default();
    let rows = compute(shapes, &list, &o);
    let kinds: Vec<Kind> = rows.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [Kind::Contact, Kind::Clash]);
    let alone: Vec<_> = list
        .iter()
        .flat_map(|&pair| compute(shapes, &[pair], &o))
        .collect();
    assert_eq!(rows, alone);

    let none = Options {
        pair_limit: Some(std::time::Duration::ZERO),
        ..o
    };
    let late = compute(shapes, &list, &none);
    assert_eq!(late.len(), 2, "{late:?}");
    for (quick, exact) in late.iter().zip(&rows) {
        assert_eq!((quick.a, quick.b), (exact.a, exact.b));
        assert_eq!(quick.kind, exact.kind);
        assert_eq!(exact.accuracy, None);
        // Flat faces: the triangles are the parts.
        let off = quick.accuracy.expect("told by the triangles");
        assert!(off < 0.1, "{off}");
        assert!((quick.value - exact.value).abs() <= off + 1e-9, "{quick:?}");
        assert!((quick.volume - exact.volume).abs() < 1e-3 * exact.volume.max(1.0));
    }

    let progress = std::sync::Arc::new(Progress::new());
    let _g = install(progress.clone());
    assert_eq!(compute(shapes, &list, &o), rows);
    assert_eq!(progress.status().line, "progress_clash");
    assert_eq!((progress.status().index, progress.status().total), (2, 2));
    progress.cancel();
    let cancelled = compute(shapes, &list, &o);
    assert_eq!(cancelled.len(), 2);
    assert!(cancelled.iter().all(|r| r.kind == Kind::Unknown));
}

#[test]
fn a_check_is_kept_with_the_product_and_apply_carries_its_comments_over() {
    let (mut ws, ids) = product_of(
        &[("Block", block)],
        &["/work/parts/Block.kpart"; 3],
        &[
            DVec3::ZERO,
            DVec3::new(20.0, 0.0, 0.0),
            DVec3::new(38.0, 0.0, 0.0),
        ],
    );
    let choose_row = |ws: &mut Workspace, row: usize| {
        let rows = ws.list_rows("f_clash_results").len();
        let selected = Some(row);
        ws.set_field("f_clash_results", FieldValue::List { rows, selected });
    };
    let texts = |ws: &Workspace| -> Vec<String> {
        let rows = ws.list_rows("f_clash_results");
        rows.iter().map(|r| ws.list_row_text(r)).collect()
    };
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("asm_clash"));
    assert_eq!(apply(&mut ws).len(), 2);
    choose_row(&mut ws, 1);
    choose(&mut ws, "f_clash_status", 2);
    ws.set_field_text("f_clash_comment", "press fit");
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);

    // Written and read again.
    let text = ws.document_text();
    let read = crate::doc::Document::read(&text).unwrap();
    let kept = read.product().unwrap().clash.clone().expect("kept");
    assert_eq!(kept.conflicts.len(), 2);
    assert_eq!(kept.conflicts[1].comment, "press fit");

    // Opened again: the rows are there, the chosen one shows what the two
    // share, and OK without a change changes nothing.
    assert!(ws.run("asm_clash"));
    assert_eq!(texts(&ws).len(), 2);
    choose_row(&mut ws, 1);
    assert_eq!(ws.field_text("f_clash_comment"), "press fit");
    assert!(ws.preview.is_some(), "the common solid is worked out");
    // By component the middle block has both conflicts.
    choose(&mut ws, "f_clash_layout", 1);
    assert_eq!(texts(&ws).len(), 4);
    choose(&mut ws, "f_clash_layout", 0);
    ws.ok();
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);

    // The third block moved off: its conflict is gone after Apply; moved to
    // touch only, the comment stays and the status is open again.
    let c = ws.cx.doc.product_mut().unwrap().component_mut(ids[2]);
    c.unwrap().placement = crate::product::Placement::translation(DVec3::new(40.0, 0.0, 0.0));
    ws.sync_products();
    assert!(ws.run("asm_clash"));
    let rows = apply(&mut ws);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(
        rows[0].starts_with("Contact: ") && !rows[0].ends_with(')'),
        "{rows:?}"
    );
    // What changed stands first, and what was said of it before is told.
    assert!(rows[0].ends_with("was: Irrelevant"), "{rows:?}");
    let told = ws.field_text("f_clash_summary");
    assert!(
        told.ends_with("1 of another kind now, 1 as before"),
        "{told}"
    );
    choose_row(&mut ws, 0);
    assert_eq!(ws.field_text("f_clash_comment"), "press fit");
    ws.cancel();
}

fn cell(ws: &mut Workspace, at: &str, text: &str) {
    ws.set_field_text(&format!("f_clash_rules[{at}]"), text);
    assert!(ws.error.is_none(), "{at}: {:?}", ws.error);
}

/// Three blocks 5 into each other in a row, two checks with rules of their
/// own.
#[test]
fn checks_have_names_and_rules_and_are_kept_side_by_side() {
    let (mut ws, _) = product_of(
        &[("Block", block)],
        &[
            "/work/parts/Block.kpart",
            "/work/parts/Block.kpart",
            "/work/parts/Block.kpart",
        ],
        &[
            DVec3::ZERO,
            DVec3::new(15.0, 0.0, 0.0),
            DVec3::new(30.0, 0.0, 0.0),
        ],
    );
    let press = FieldValue::Button { enabled: true };
    assert!(ws.run("asm_clash"));
    assert_eq!(apply(&mut ws).len(), 2);
    assert!(ws
        .field_text("f_clash_summary")
        .starts_with("pairs checked: 3"));
    // The first block with any other is not checked.
    ws.set_field("f_clash_new", press);
    ws.set_field_text("f_clash_name", "Without the first");
    ws.set_field("f_clash_add_rule", press);
    cell(&mut ws, "#0, #0", "Block.1");
    let rows = apply(&mut ws);
    assert_eq!(rows.len(), 1, "{rows:?}");
    let told = ws.field_text("f_clash_summary");
    assert_eq!(told, "pairs checked: 1, left out by rules: 2");
    // It may cross by more than it does.
    ws.set_field("f_clash_add_rule", press);
    cell(&mut ws, "#1, #0", "Block*");
    cell(&mut ws, "#1, #2", "may cross by");
    cell(&mut ws, "#1, #3", "12");
    let rows = apply(&mut ws);
    assert!(rows.iter().all(|r| r.contains("gone")), "{rows:?}");
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);

    let p = ws.cx.doc.product().unwrap();
    let kept: Vec<(usize, usize)> = (p.checks())
        .map(|k| (k.rules.len(), k.conflicts.len()))
        .collect();
    assert_eq!(kept, [(0, 2), (2, 0)]);
    let read = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert!(read.product().unwrap().checks().eq(p.checks()));
}
