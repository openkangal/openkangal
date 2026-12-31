// SPDX-License-Identifier: AGPL-3.0-or-later
//! The refinements of the Assembly Design commands (docs/design/
//! product-drawing-options.md): constraints with limits and round faces
//! that touch, copies round a flange, components inserted at a position,
//! the bill of material, stacked explosion, sections and clash lists.

use super::constraint_tests::{bounds, bracket, constrain, cylinder, face, pick, plane};
use crate::command::{FieldValue, FileRequest};
use crate::common::products::{bolt, insert, shaft, Disk};
use crate::product::{root_item, view_id, ComponentId};
use crate::session::Session;
use crate::workspace::Workspace;
use glam::DVec3;

fn saved(parts: &[(&str, fn(&mut Session))]) -> (Workspace, Disk) {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    for (name, make) in parts {
        ws.new_document();
        make(&mut ws);
        disk.save_as.push(format!("/work/parts/{name}.kpart"));
        assert!(ws.run("save"));
        disk.serve(&mut ws);
    }
    assert!(ws.run("new_product"));
    (ws, disk)
}

/// A bracket and `bolts` bolts, all at the origin, the bracket fixed.
fn bolted(bolts: usize) -> (Workspace, Vec<ComponentId>) {
    let (mut ws, disk) = saved(&[("Bracket", bracket), ("Bolt", bolt), ("Shaft", shaft)]);
    let mut files = vec!["/work/parts/Bracket.kpart"];
    files.extend((0..bolts).map(|_| "/work/parts/Bolt.kpart"));
    assert_eq!(insert(&mut ws, &disk, &files), files.len());
    let p = ws.active_document().unwrap();
    let ids: Vec<ComponentId> = ws.components(p).iter().map(|c| c.id).collect();
    ws.click_empty();
    ws.click(view_id(ids[0], 0), false);
    assert!(ws.run("asm_fix"));
    ws.click_empty();
    (ws, ids)
}

fn at(ws: &Workspace, c: ComponentId) -> DVec3 {
    ws.cx.doc.product().unwrap().world(c).unwrap().translation
}

fn shift(ws: &mut Workspace, c: ComponentId, v: DVec3) {
    let p = ws.cx.doc.product().unwrap();
    let moved = kangal_kernel::transform::Transform::translation(v);
    let to = p.world(c).unwrap().then(&moved);
    ws.cx.doc.product_mut().unwrap().set_world(c, &to);
    ws.sync_products();
}

fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

fn integer(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 1,
        max: 1000,
    }
}

fn update(ws: &mut Workspace) {
    assert!(ws.run("asm_update"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
}

fn exported(ws: &mut Workspace) -> (String, String) {
    match ws.take_file_request() {
        Some(FileRequest::Export {
            extension, bytes, ..
        }) => (extension.to_owned(), String::from_utf8(bytes).unwrap()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_bolt_with_an_offset_between_limits_slides_within_them() {
    let (mut ws, ids) = bolted(1);
    let (plate, screw) = (ids[0], ids[1]);
    // The head's shoulder from 0 to 5 below the plate, set at once.
    let shoulder = face(&ws, screw, plane(DVec3::Z, 6.0));
    let underside = face(&ws, plate, plane(-DVec3::Z, 0.0));
    constrain(
        &mut ws,
        "asm_offset",
        shoulder,
        underside,
        &[
            ("f_asm_limited", FieldValue::Bool(true)),
            ("f_asm_limit_low", FieldValue::Length(0.0)),
            ("f_asm_limit_high", FieldValue::Length(5.0)),
            ("f_asm_update_now", FieldValue::Bool(true)),
        ],
    );
    ws.sync_products();
    let k = ws.cx.doc.product().unwrap().constraints.last().unwrap();
    assert_eq!(k.limits, Some([0.0, 5.0]));
    assert!((at(&ws, screw).z + 6.0).abs() < 1e-6, "at the nearer limit");
    // Inside the limits Update leaves it; past one it comes back to it.
    shift(&mut ws, screw, DVec3::new(0.0, 0.0, -3.0));
    update(&mut ws);
    assert!((at(&ws, screw).z + 9.0).abs() < 1e-6);
    shift(&mut ws, screw, DVec3::new(0.0, 0.0, -10.0));
    update(&mut ws);
    assert!((at(&ws, screw).z + 11.0).abs() < 1e-6);
}

#[test]
fn two_shanks_touch_from_outside() {
    let (mut ws, ids) = bolted(2);
    ws.click(view_id(ids[1], 0), false);
    assert!(ws.run("asm_fix"));
    ws.click_empty();
    shift(&mut ws, ids[2], DVec3::new(20.0, 3.0, 0.0));
    let one = face(&ws, ids[1], cylinder(4.0, 0.0, 0.0));
    let two = face(&ws, ids[2], cylinder(4.0, 20.0, 3.0));
    constrain(
        &mut ws,
        "asm_contact",
        two,
        one,
        &[("f_asm_contact_kind", choice(1))],
    );
    update(&mut ws);
    let d = at(&ws, ids[2]) - at(&ws, ids[1]);
    assert!((d.truncate().length() - 8.0).abs() < 1e-6, "{d}");
}

#[test]
fn copies_go_round_the_axis_of_a_shaft_and_show_before_ok() {
    let (mut ws, disk) = saved(&[("Bolt", bolt), ("Shaft", shaft)]);
    let files = ["/work/parts/Shaft.kpart", "/work/parts/Bolt.kpart"];
    assert_eq!(insert(&mut ws, &disk, &files), 2);
    let p = ws.active_document().unwrap();
    let ids: Vec<ComponentId> = ws.components(p).iter().map(|c| c.id).collect();
    ws.click_empty();
    ws.sync_products();
    shift(&mut ws, ids[1], DVec3::new(30.0, 0.0, 0.0));
    ws.click(view_id(ids[1], 0), false);
    assert!(ws.run("asm_multi_instantiation"));
    ws.set_field("f_asm_mi_layout", choice(2));
    ws.set_field("f_asm_mi_count", integer(3));
    ws.set_field(
        "f_asm_mi_element",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    let collar = face(&ws, ids[0], cylinder(8.0, 0.0, 0.0));
    pick(&mut ws, collar);
    assert!(ws.preview.is_some(), "the copies show");
    let depth = ws.cx.doc.undo_depth();
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    let all: Vec<ComponentId> = ws.components(p).iter().map(|c| c.id).collect();
    assert_eq!(all.len(), 5);
    // A whole turn shared by four bolts.
    let across = at(&ws, all[3]);
    assert!((across - DVec3::new(-30.0, 0.0, 0.0)).length() < 1e-6);
}

#[test]
fn components_are_inserted_beside_each_other_and_the_first_is_fixed() {
    let (mut ws, disk) = saved(&[("Bracket", bracket), ("Bolt", bolt)]);
    let p = ws.active_document().unwrap();
    assert!(ws.run("asm_insert_at"));
    ws.set_field("f_asm_ins_x", FieldValue::Length(100.0));
    ws.set_field("f_asm_ins_each", integer(2));
    ws.set_field("f_asm_ins_gap", FieldValue::Length(5.0));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.take_file_request(), Some(FileRequest::OpenComponents));
    let depth = ws.cx.doc.undo_depth();
    let files = ["/work/parts/Bracket.kpart", "/work/parts/Bolt.kpart"];
    let chosen = files
        .iter()
        .map(|f| (disk.files[*f].clone(), Some(f.to_string())))
        .collect();
    ws.component_files(chosen);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    let ids: Vec<ComponentId> = ws.components(p).iter().map(|c| c.id).collect();
    assert_eq!(ids.len(), 4);
    assert!((at(&ws, ids[0]).x - 100.0).abs() < 1e-9);
    for pair in ids.windows(2) {
        let (a, b) = (bounds(&ws, pair[0]), bounds(&ws, pair[1]));
        assert!((b.0.x - a.1.x - 5.0).abs() < 1e-3, "{a:?} {b:?}");
    }
    let product = ws.cx.doc.product().unwrap();
    assert!(product.fix_of(ids[0]).is_some());
    // No file came (cancelled, not readable, no document): the next
    // Existing Component is plain.
    let stops: [fn(&mut Workspace); 3] = [
        |ws| ws.file_cancelled(),
        |ws| ws.file_failed(),
        |ws| assert_eq!(ws.component_files(vec![("no document".into(), None)]), 0),
    ];
    for stop in stops {
        assert!(ws.run("asm_insert_at"));
        ws.set_field("f_asm_ins_x", FieldValue::Length(50.0));
        ws.ok();
        assert_eq!(ws.take_file_request(), Some(FileRequest::OpenComponents));
        stop(&mut ws);
        ws.dismiss_notice();
        ws.click_empty();
        assert_eq!(insert(&mut ws, &disk, &files[1..]), 1);
        let last = ws.components(p).last().unwrap().id;
        assert_eq!(at(&ws, last), DVec3::ZERO);
    }
}

#[test]
fn the_bill_of_material_counts_the_bolts_and_is_saved() {
    let (mut ws, _) = bolted(3);
    assert!(ws.run("asm_bill"));
    ws.sync_products();
    ws.set_field("f_bom_sort", choice(2));
    let rows = ws.list_rows("f_bom_rows");
    let texts: Vec<String> = rows.iter().map(|r| ws.list_row_text(r)).collect();
    assert_eq!(texts, ["3 x Bolt", "1 x Bracket"]);
    ws.press("f_bom_save");
    let (extension, text) = exported(&mut ws);
    assert_eq!(extension, "csv");
    assert!(text.contains("\n1,3,Bolt,Part"), "{text}");
    ws.ok();
}

#[test]
fn a_stack_explodes_along_z_with_its_paths() {
    let (mut ws, ids) = bolted(2);
    shift(&mut ws, ids[1], DVec3::new(20.0, 10.0, 40.0));
    shift(&mut ws, ids[2], DVec3::new(20.0, 30.0, 40.0));
    let before = [at(&ws, ids[1]), at(&ws, ids[2])];
    ws.click(root_item(), false);
    assert!(ws.run("asm_explode"));
    ws.set_field("f_explode_type", choice(2));
    ws.set_field("f_explode_stacked", FieldValue::Bool(true));
    ws.set_field("f_explode_paths", FieldValue::Bool(true));
    assert_eq!(ws.overlay().curves.len(), 2);
    ws.ok();
    let moved = [at(&ws, ids[1]) - before[0], at(&ws, ids[2]) - before[1]];
    assert!(moved[0].z > 1.0 && moved[0].x == 0.0 && moved[0].y == 0.0);
    assert!(
        (moved[0] - moved[1]).length() < 1e-9,
        "level bolts together"
    );
}

#[test]
fn sections_parallel_to_a_face_are_repeated_and_saved() {
    let (mut ws, ids) = bolted(0);
    assert!(ws.run("asm_sectioning"));
    ws.set_field(
        "f_sec_element",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    let underside = face(&ws, ids[0], plane(-DVec3::Z, 0.0));
    pick(&mut ws, underside);
    // Outside the plate along the face's normal, then into it.
    ws.set_field("f_sec_position", FieldValue::Length(-4.0));
    ws.set_field("f_sec_planes", integer(2));
    ws.set_field("f_sec_step", FieldValue::Length(-16.0));
    // The plate at z = 4 and the upright (8 x 40) at z = 20.
    let area = ws
        .dialog()
        .unwrap()
        .into_iter()
        .find_map(|f| match f.value {
            FieldValue::Reading { value, .. } if f.key == "f_sec_area" => Some(value),
            _ => None,
        });
    let holes = 2.0 * std::f64::consts::PI * 16.0 + std::f64::consts::PI * 25.0;
    let want = 60.0 * 40.0 - holes + 8.0 * 40.0;
    assert!((area.unwrap() - want).abs() < 2.0, "{area:?} {want}");
    ws.press("f_sec_export");
    let (extension, text) = exported(&mut ws);
    assert_eq!(extension, "dxf");
    assert!(text.contains("LWPOLYLINE"));
}

#[test]
fn a_section_opens_the_view_follows_its_handle_and_leans() {
    let (mut ws, _) = bolted(0);
    let area = |ws: &Workspace| {
        let rows = ws.dialog().unwrap();
        let found = rows.into_iter().find_map(|f| match f.value {
            FieldValue::Reading { value, .. } if f.key == "f_sec_area" => Some(value),
            _ => None,
        });
        found.unwrap()
    };
    let position = |ws: &Workspace| {
        let rows = ws.dialog().unwrap();
        let row = rows.iter().find(|f| f.key == "f_sec_position").unwrap();
        match row.value {
            FieldValue::Length(v) => v,
            other => panic!("{other:?}"),
        }
    };
    let before = ws.cx.view.section;
    assert!(ws.run("asm_sectioning"));
    ws.set_field("f_sec_plane", choice(2));
    ws.set_field("f_sec_position", FieldValue::Length(4.0));
    let holes = 2.0 * std::f64::consts::PI * 16.0 + std::f64::consts::PI * 25.0;
    let plate = 60.0 * 40.0 - holes;
    assert!((area(&ws) - plate).abs() < 2.0, "{} {plate}", area(&ws));
    assert_eq!(ws.cx.view.section, before, "only when asked for");
    ws.set_field("f_sec_open", FieldValue::Bool(true));
    let section = ws.cx.view.section;
    assert!(section.keeps(DVec3::Z * 3.0, 0.0) && !section.keeps(DVec3::Z * 5.0, 0.0));
    // The handle dragged up to where only the upright (8 x 40) is.
    ws.drag_handle(0, DVec3::Z * 16.0);
    assert!((position(&ws) - 20.0).abs() < 1e-9, "{}", position(&ws));
    assert!((area(&ws) - 320.0).abs() < 1e-6, "{}", area(&ws));
    assert!(ws.cx.view.section.keeps(DVec3::Z * 19.0, 0.0));
    // Leaning by 10 degrees, one side of the upright's cut is longer.
    ws.set_field("f_sec_tilt_1", FieldValue::Angle(10f64.to_radians()));
    let leant = 320.0 / 10f64.to_radians().cos();
    assert!((area(&ws) - leant).abs() < 1e-6, "{} {leant}", area(&ws));
    // OK leaves the view open, Cancel puts back what was.
    ws.ok();
    let kept = ws.cx.view.section;
    assert!(kept.cuts());
    assert!(ws.run("asm_sectioning"));
    ws.set_field("f_sec_open", FieldValue::Bool(true));
    ws.cancel();
    assert_eq!(ws.cx.view.section, kept);
}

#[test]
fn a_meant_interference_is_left_out_of_the_clash_list() {
    let (mut ws, _) = bolted(1);
    ws.click_empty();
    assert!(ws.run("asm_clash"));
    ws.press("f_clash_apply");
    assert_eq!(ws.list_rows("f_clash_results").len(), 1);
    ws.press("f_clash_export");
    let (_, text) = exported(&mut ws);
    assert!(text.lines().nth(1).unwrap().contains("Clash"), "{text}");
    ws.set_field("f_clash_allowed", FieldValue::Length(1000.0));
    assert!(ws.list_rows("f_clash_results").is_empty());
    // Folded away or not, the window says that something is left out.
    ws.set_more_open(false);
    assert!(
        ws.dialog_row("f_clash_filtered").is_some(),
        "no hidden filter"
    );
}

#[test]
fn smart_move_leaves_a_gap_and_the_offset_that_keeps_it() {
    let (mut ws, ids) = bolted(1);
    let shoulder = face(&ws, ids[1], plane(DVec3::Z, 6.0));
    let underside = face(&ws, ids[0], plane(-DVec3::Z, 0.0));
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("asm_smart_move"));
    pick(&mut ws, shoulder);
    pick(&mut ws, underside);
    ws.set_field("f_snap_gap", FieldValue::Length(2.0));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    assert!((at(&ws, ids[1]).z + 8.0).abs() < 1e-6, "2 mm below");
    let k = ws.cx.doc.product().unwrap().constraints.last().unwrap();
    assert!((k.value().unwrap() - 2.0).abs() < 1e-9);
    // Update finds it as it wants it.
    update(&mut ws);
    assert!((at(&ws, ids[1]).z + 8.0).abs() < 1e-6);
}
