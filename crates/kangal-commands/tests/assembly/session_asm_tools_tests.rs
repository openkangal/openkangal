// SPDX-License-Identifier: AGPL-3.0-or-later
//! The second Assembly Design block (docs/design/assembly.md): Replace
//! Component on a bolt of a bracket, Reuse Pattern on a flange's bolt
//! circle, Fix Together, Quick and Change Constraint on a shaft in its
//! housing, Snap and Smart Move, and the Analyze tools on a clamp, all
//! driven like a user through the workspace.

use super::constraint_tests::{
    bounds, bracket, constrain, cylinder, dof, face, pick, plane, state,
};
use crate::command::{FieldValue, FileRequest};
use crate::common::products::{bolt, circle, insert, rectangle, shaft, Disk};
use crate::doc::{AngularMode, FeatureId};
use crate::product::{constraint_item, view_id, ComponentId};
use crate::reference::{FramePart, FrameRef};
use crate::session::Session;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};

/// A sketch on the xy plane drawn by `draw`, then `command` (pad or
/// pocket) with its two lengths.
fn extrude(
    s: &mut Session,
    draw: impl FnOnce(&mut Session),
    command: &str,
    first: f64,
    second: f64,
) {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = crate::common::products::id_of(s, "xy plane");
    s.click(xy, false);
    draw(s);
    assert!(s.run("exit_sketch"));
    assert!(s.run(command));
    s.set_field("f_length", FieldValue::Length(first));
    s.set_field("f_length2", FieldValue::Length(second));
    s.ok();
    assert!(s.error.is_none(), "{command}: {:?}", s.error);
}

fn newest(s: &Session) -> FeatureId {
    s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap()
}

/// A flange: a disc of radius 40, z -10..0, with a bolt hole of 8 mm at
/// (25, 0) through it, patterned four times about the part's Z axis.
pub(super) fn flange(s: &mut Session) {
    extrude(s, circle(DVec2::ZERO, 40.0), "pad", 0.0, 10.0);
    extrude(s, circle(DVec2::new(25.0, 0.0), 4.0), "pocket", 10.0, 0.0);
    let hole = newest(s);
    s.click(hole, false);
    assert!(s.run("circ_pattern"));
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    s.set_field(
        "f_cp_mode",
        FieldValue::Choice {
            options: crate::commands::ANGULAR_MODES,
            selected: AngularMode::ALL
                .iter()
                .position(|m| *m == AngularMode::CompleteCrown)
                .unwrap(),
        },
    );
    s.set_field(
        "f_cp_instances",
        FieldValue::Integer {
            value: 4,
            min: 1,
            max: 1000,
        },
    );
    s.ok();
    assert!(s.error.is_none(), "{:?}", s.error);
}

/// A pin: a plain 8 mm rod 40 long (no head).
fn pin(s: &mut Session) {
    extrude(s, circle(DVec2::ZERO, 4.0), "pad", 40.0, 0.0);
}

/// A long bolt: the bolt's head and an 8 mm shank 50 long, built the same
/// way as the bolt (so its faces have the same names).
fn long_bolt(s: &mut Session) {
    crate::common::products::pad(s, false, circle(DVec2::ZERO, 8.0), 6.0);
    crate::common::products::pad(s, true, circle(DVec2::ZERO, 4.0), 50.0);
}

/// A clamp jaw: a 40 x 20 x 10 block.
fn jaw(s: &mut Session) {
    crate::common::products::pad(
        s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(40.0, 20.0)),
        10.0,
    );
}

/// The parts saved in /work/parts, then a product of `files`, every
/// instance where its part is; the components in order.
pub(super) fn product(
    parts: &[(&str, fn(&mut Session))],
    files: &[&str],
) -> (Workspace, Disk, DocumentId, Vec<ComponentId>) {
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
    let p = ws.active_document().unwrap();
    let paths: Vec<String> = files
        .iter()
        .map(|f| format!("/work/parts/{f}.kpart"))
        .collect();
    let refs: Vec<&str> = paths.iter().map(|s| s.as_str()).collect();
    assert_eq!(insert(&mut ws, &disk, &refs), files.len());
    let ids = ws.components(p).iter().map(|c| c.id).collect();
    ws.click_empty();
    ws.sync_products();
    (ws, disk, p, ids)
}

pub(super) fn fix(ws: &mut Workspace, c: ComponentId) {
    ws.click_empty();
    ws.click(view_id(c, 0), false);
    assert!(ws.run("asm_fix"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
}

pub(super) fn update(ws: &mut Workspace) {
    assert!(ws.run("asm_update"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
}

pub(super) fn centre(ws: &Workspace, c: ComponentId) -> DVec3 {
    let (lo, hi) = bounds(ws, c);
    (lo + hi) / 2.0
}

pub(super) fn near(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-6
}

fn status(ws: &Workspace) -> String {
    ws.status_text.clone().unwrap_or_default()
}

/// A bolt in a bracket's hole from below: its shank on the hole's axis,
/// its head's ring on the plate's underside.
pub(super) fn bolt_in_hole(ws: &mut Workspace, bracket: ComponentId, bolt: ComponentId, y: f64) {
    let shank = face(ws, bolt, cylinder(4.0, 0.0, 0.0));
    let hole = face(ws, bracket, cylinder(4.0, 20.0, y));
    constrain(ws, "asm_coincidence", shank, hole, &[]);
    let ring = face(ws, bolt, plane(DVec3::Z, 6.0));
    let underside = face(ws, bracket, plane(-DVec3::Z, 0.0));
    constrain(ws, "asm_contact", ring, underside, &[]);
}

#[test]
fn replace_component_swaps_a_bearing_and_reports_the_broken_constraint() {
    let (mut ws, disk, p, ids) = product(
        &[
            ("Bracket", bracket as fn(&mut Session)),
            ("Bolt", bolt),
            ("LongBolt", long_bolt),
            ("Pin", pin),
        ],
        &["Bracket", "Bolt", "Bolt"],
    );
    let (frame, bolts) = (ids[0], [ids[1], ids[2]]);
    fix(&mut ws, frame);
    bolt_in_hole(&mut ws, frame, bolts[0], 10.0);
    bolt_in_hole(&mut ws, frame, bolts[1], 30.0);
    update(&mut ws);
    assert!(ws.constraints(p).iter().all(|k| k.state == "satisfied"));
    let before = centre(&ws, bolts[0]);
    // The empty dialog first: OK without a component is refused, not an
    // error state.
    ws.click_empty();
    assert!(ws.run("asm_replace_component"));
    assert_eq!(ws.active_id(), Some("asm_replace_component"));
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_replace_pick"));
    ws.error = None;
    // The first bolt, every instance: both become long bolts.
    ws.click(view_id(bolts[0], 0), false);
    ws.set_field("f_replace_all", FieldValue::Bool(true));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.take_file_request(), Some(FileRequest::OpenComponents));
    let depth = ws.cx.doc.undo_depth();
    let long = "/work/parts/LongBolt.kpart";
    let n = ws.component_files(vec![(disk.files[long].clone(), Some(long.to_string()))]);
    assert_eq!(n, 2);
    assert_eq!(ws.active_document(), Some(p));
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    let names: Vec<String> = ws
        .components(p)
        .iter()
        .map(|c| c.instance.clone())
        .collect();
    assert_eq!(names, ["Bracket.1", "LongBolt.1", "LongBolt.2"]);
    // The faces have the same names: every constraint holds, nothing moves.
    assert!(
        ws.constraints(p).iter().all(|k| k.state == "satisfied"),
        "{:?}",
        ws.constraints(p)
            .iter()
            .map(|k| (&k.name, k.state))
            .collect::<Vec<_>>()
    );
    assert!(!ws.needs_update());
    assert!(status(&ws).starts_with("Replaced 2"), "{}", status(&ws));
    // The longer shank shows: 56 high instead of 36, on the same axis.
    let (lo, hi) = bounds(&ws, bolts[0]);
    assert!((hi.z - lo.z - 56.0).abs() < 1e-6, "{lo} {hi}");
    assert!(near(
        DVec3::new(centre(&ws, bolts[0]).x, centre(&ws, bolts[0]).y, 0.0),
        DVec3::new(before.x, before.y, 0.0)
    ));
    // The journal does it again without the file dialog.
    let (journal, wanted) = (ws.journal().text(), ws.cx.doc.product().unwrap().clone());
    assert!(ws.run("undo"));
    let step = (journal.lines())
        .rfind(|l| l.contains("\"replace\""))
        .expect("a step");
    let head = journal.lines().next().expect("a first line");
    let result = ws
        .run_macro(&format!("{head}\n{step}\n"))
        .expect("a journal");
    assert!(result.is_ok(), "{:?}", result.failure);
    assert_eq!(ws.cx.doc.product().unwrap(), &wanted);
    assert_eq!(ws.take_file_request(), None);
    ws.sync_products();
    // Only the second, by a pin: its shank face is gone, the coincidence
    // breaks and the note names it.
    ws.click_empty();
    ws.click(view_id(bolts[1], 0), false);
    assert!(ws.run("asm_replace_component"));
    ws.ok();
    assert_eq!(ws.take_file_request(), Some(FileRequest::OpenComponents));
    let pin_file = "/work/parts/Pin.kpart";
    let n = ws.component_files(vec![(
        disk.files[pin_file].clone(),
        Some(pin_file.to_string()),
    )]);
    assert_eq!(n, 1);
    let names: Vec<String> = ws
        .components(p)
        .iter()
        .map(|c| c.instance.clone())
        .collect();
    assert_eq!(names, ["Bracket.1", "LongBolt.1", "Pin.1"]);
    assert_eq!(state(&ws, p, "Coincidence.2"), "broken");
    assert!(status(&ws).contains("Coincidence.2"), "{}", status(&ws));
    // Undo brings the long bolt back with its constraint whole.
    assert!(ws.run("undo"));
    ws.sync_products();
    assert_eq!(state(&ws, p, "Coincidence.2"), "satisfied");
    // A file that is no document is refused.
    ws.click(view_id(bolts[1], 0), false);
    assert!(ws.run("asm_replace_component"));
    ws.ok();
    assert_eq!(ws.take_file_request(), Some(FileRequest::OpenComponents));
    assert_eq!(ws.component_files(vec![("hello".into(), None)]), 0);
    assert_eq!(ws.notice, Some("err_asm_not_document"));
}

#[test]
fn reuse_pattern_puts_a_bolt_in_every_hole_of_a_flange() {
    let (mut ws, _disk, p, ids) = product(
        &[("Flange", flange as fn(&mut Session)), ("Bolt", bolt)],
        &["Flange", "Bolt"],
    );
    let (fl, b) = (ids[0], ids[1]);
    fix(&mut ws, fl);
    let shank = face(&ws, b, cylinder(4.0, 0.0, 0.0));
    let hole = face(&ws, fl, cylinder(4.0, 25.0, 0.0));
    constrain(&mut ws, "asm_coincidence", shank, hole, &[]);
    let ring = face(&ws, b, plane(DVec3::Z, 6.0));
    let underside = face(&ws, fl, plane(-DVec3::Z, -10.0));
    constrain(&mut ws, "asm_contact", ring, underside, &[]);
    update(&mut ws);
    assert!(near(centre(&ws, b), DVec3::new(25.0, 0.0, -16.0 + 18.0)));
    // The dialog opens empty; the hole, then the bolt.
    ws.click_empty();
    assert!(ws.run("asm_reuse_pattern"));
    assert_eq!(ws.active_id(), Some("asm_reuse_pattern"));
    pick(&mut ws, hole);
    ws.click(view_id(b, 0), false);
    // Loose ones, each with the constraints.
    ws.set_field("f_reuse_follow", FieldValue::Bool(false));
    let depth = ws.cx.doc.undo_depth();
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    let comps = ws.components(p);
    let names: Vec<&str> = comps.iter().map(|c| c.instance.as_str()).collect();
    assert_eq!(names, ["Flange.1", "Bolt.1", "Bolt.2", "Bolt.3", "Bolt.4"]);
    assert!(status(&ws).contains("3 instance"), "{}", status(&ws));
    // One in every hole, at the same height.
    let mut at: Vec<(i64, i64)> = comps[1..]
        .iter()
        .map(|c| {
            let m = centre(&ws, c.id);
            assert!((m.z - 2.0).abs() < 1e-6, "{m}");
            (m.x.round() as i64, m.y.round() as i64)
        })
        .collect();
    at.sort();
    assert_eq!(at, [(-25, 0), (0, -25), (0, 25), (25, 0)]);
    // Each took the two constraints, on its own hole: they hold as they
    // are, and each new bolt keeps the turn about its axis.
    assert_eq!(ws.constraints(p).len(), 1 + 2 * 4);
    assert!(
        ws.constraints(p).iter().all(|k| k.state == "satisfied"),
        "{:?}",
        ws.constraints(p)
            .iter()
            .map(|k| (&k.name, k.state))
            .collect::<Vec<_>>()
    );
    assert!(!ws.needs_update());
    for c in &comps[1..] {
        assert_eq!(dof(&ws, p, c.id), Some(1), "{}", c.instance);
    }
    // Undo takes the three back.
    assert!(ws.run("undo"));
    ws.sync_products();
    assert_eq!(ws.components(p).len(), 2);
    // Without a pattern face: refused.
    ws.click_empty();
    assert!(ws.run("asm_reuse_pattern"));
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_reuse_pick"));
}

#[test]
fn fix_together_moves_the_group_as_one_and_update_keeps_it() {
    let (mut ws, _disk, p, ids) = product(
        &[
            ("Bracket", bracket as fn(&mut Session)),
            ("Shaft", shaft),
            ("Bolt", bolt),
        ],
        &["Bracket", "Shaft", "Bolt"],
    );
    let (frame, sh, b) = (ids[0], ids[1], ids[2]);
    fix(&mut ws, frame);
    // The bolt rides on the shaft (a collar screwed to it).
    ws.click_empty();
    ws.click(view_id(sh, 0), false);
    ws.click(view_id(b, 0), true);
    assert!(ws.run("asm_fix_together"));
    assert_eq!(ws.list_rows("f_ft_components").len(), 2);
    let depth = ws.cx.doc.undo_depth();
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    ws.sync_products();
    assert_eq!(state(&ws, p, "Fix Together.1"), "satisfied");
    // The shaft into the bracket's hole: Update takes the bolt along.
    let side = face(&ws, sh, cylinder(5.0, 0.0, 0.0));
    let hole = face(&ws, frame, cylinder(5.0, 45.0, 20.0));
    constrain(&mut ws, "asm_coincidence", side, hole, &[]);
    let shoulder = face(&ws, sh, plane(DVec3::Z, 5.0));
    let underside = face(&ws, frame, plane(-DVec3::Z, 0.0));
    constrain(&mut ws, "asm_contact", shoulder, underside, &[]);
    update(&mut ws);
    let product = ws.cx.doc.product().unwrap();
    let (ws_shaft, ws_bolt) = (product.world(sh).unwrap(), product.world(b).unwrap());
    let probe = DVec3::new(3.0, -7.0, 11.0);
    assert!(near(ws_shaft.point(probe), ws_bolt.point(probe)));
    assert!(near(
        ws_shaft.point(DVec3::ZERO),
        DVec3::new(45.0, 20.0, -5.0)
    ));
    assert!(ws.constraints(p).iter().all(|k| k.state == "satisfied"));
    // The freedom of a component is counted with the others held where
    // they are (`Rigid::analyse`), so the welded shaft has none left.
    assert_eq!(dof(&ws, p, sh), Some(0));
    // Edited: the bolt leaves the group, Update leaves it where it is.
    ws.click_empty();
    let id = ws
        .constraints(p)
        .iter()
        .find(|k| k.kind == "fix_together")
        .unwrap()
        .id;
    ws.click(constraint_item(id), false);
    assert!(ws.run("asm_fix_together"));
    ws.set_field(
        "f_ft_components",
        FieldValue::List {
            rows: 2,
            selected: Some(1),
        },
    );
    assert_eq!(ws.list_rows("f_ft_components").len(), 1);
    // One member is not a group.
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_fix_together_two"));
    ws.error = None;
    ws.cancel();
}

#[test]
fn quick_and_change_constraint_settle_a_shaft_in_its_housing() {
    let (mut ws, _disk, p, ids) = product(
        &[("Bracket", bracket as fn(&mut Session)), ("Shaft", shaft)],
        &["Bracket", "Shaft"],
    );
    let (housing, sh) = (ids[0], ids[1]);
    fix(&mut ws, housing);
    // Quick Constraint tries surface contact first: the
    // shaft's side in the hole of its size, the shoulder on the underside.
    let side = face(&ws, sh, cylinder(5.0, 0.0, 0.0));
    let hole = face(&ws, housing, cylinder(5.0, 45.0, 20.0));
    constrain(&mut ws, "asm_quick_constraint", side, hole, &[]);
    let shoulder = face(&ws, sh, plane(DVec3::Z, 5.0));
    let underside = face(&ws, housing, plane(-DVec3::Z, 0.0));
    constrain(&mut ws, "asm_quick_constraint", shoulder, underside, &[]);
    let kinds: Vec<(String, &str)> = ws
        .constraints(p)
        .iter()
        .map(|k| (k.name.clone(), k.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("Fix.1".to_string(), "fix"),
            ("Contact.1".to_string(), "contact"),
            ("Contact.2".to_string(), "contact"),
        ]
    );
    // The contact becomes an offset of what there is now (5 mm).
    let contact = ws.constraints(p)[2].id;
    ws.click_empty();
    ws.click(constraint_item(contact), false);
    assert!(ws.run("asm_change_constraint"));
    ws.set_field(
        "f_change_to",
        FieldValue::Choice {
            options: &[],
            selected: 2,
        },
    );
    let depth = ws.cx.doc.undo_depth();
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    ws.sync_products();
    let k = ws
        .constraints(p)
        .into_iter()
        .find(|k| k.id == contact)
        .unwrap();
    assert_eq!((k.name.as_str(), k.kind), ("Offset.1", "offset"));
    assert!((k.value.unwrap().abs() - 5.0).abs() < 1e-6, "{:?}", k.value);
    update(&mut ws);
    assert!(ws.constraints(p).iter().all(|k| k.state == "satisfied"));
    // The contact of two cylinders cannot become an offset (planes and
    // points only): refused with the reason, nothing changed.
    let cylinders = ws.constraints(p)[1].id;
    ws.click_empty();
    ws.click(constraint_item(cylinders), false);
    assert!(ws.run("asm_change_constraint"));
    ws.set_field(
        "f_change_to",
        FieldValue::Choice {
            options: &[],
            selected: 2,
        },
    );
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_offset_types"));
    ws.error = None;
    ws.cancel();
    assert_eq!(state(&ws, p, "Contact.1"), "satisfied");
}

#[test]
fn snap_and_smart_move_put_a_cover_on_its_housing() {
    let (mut ws, _disk, p, ids) = product(
        &[
            ("Bracket", bracket as fn(&mut Session)),
            ("Jaw", jaw),
            ("Bolt", bolt),
        ],
        &["Bracket", "Jaw", "Bolt"],
    );
    let (housing, cover, b) = (ids[0], ids[1], ids[2]);
    // Snap the bolt's shank onto the hole at (20, 10): it moves at once,
    // no constraint.
    let shank = face(&ws, b, cylinder(4.0, 0.0, 0.0));
    let hole = face(&ws, housing, cylinder(4.0, 20.0, 10.0));
    ws.click_empty();
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("asm_snap"));
    pick(&mut ws, shank);
    pick(&mut ws, hole);
    ws.sync_products();
    let m = centre(&ws, b);
    assert!(
        (m.x - 20.0).abs() < 1e-6 && (m.y - 10.0).abs() < 1e-6,
        "{m}"
    );
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    assert!(ws.constraints(p).is_empty());
    // Cancel puts it back.
    let before = centre(&ws, cover);
    let bottom = face(&ws, cover, plane(-DVec3::Z, 0.0));
    let top = face(&ws, housing, plane(DVec3::Z, 8.0));
    assert!(ws.run("asm_snap"));
    pick(&mut ws, bottom);
    pick(&mut ws, top);
    ws.sync_products();
    assert!((bounds(&ws, cover).0.z - 8.0).abs() < 1e-6);
    ws.cancel();
    ws.sync_products();
    assert!(near(centre(&ws, cover), before));
    // Smart Move: the cover on the plate, and the contact made with it.
    ws.click_empty();
    let bottom = face(&ws, cover, plane(-DVec3::Z, 0.0));
    let top = face(&ws, housing, plane(DVec3::Z, 8.0));
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("asm_smart_move"));
    pick(&mut ws, bottom);
    pick(&mut ws, top);
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    ws.sync_products();
    assert!((bounds(&ws, cover).0.z - 8.0).abs() < 1e-6);
    let k = &ws.constraints(p)[0];
    assert_eq!((k.kind, k.state), ("contact", "satisfied"));
    // One undo takes the move and the constraint back.
    assert!(ws.run("undo"));
    ws.sync_products();
    assert!(ws.constraints(p).is_empty());
    assert!(near(centre(&ws, cover), before));
}

#[test]
fn analyze_lists_the_states_freedoms_and_dependencies_of_a_clamp() {
    let (mut ws, _disk, p, ids) = product(
        &[
            ("Bracket", bracket as fn(&mut Session)),
            ("Jaw", jaw),
            ("Shaft", shaft),
        ],
        &["Bracket", "Jaw", "Shaft"],
    );
    let (frame, j, sh) = (ids[0], ids[1], ids[2]);
    fix(&mut ws, frame);
    // The jaw on the plate (it slides and turns on it), the shaft in its
    // hole (it slides and turns about its axis).
    let bottom = face(&ws, j, plane(-DVec3::Z, 0.0));
    let top = face(&ws, frame, plane(DVec3::Z, 8.0));
    constrain(&mut ws, "asm_contact", bottom, top, &[]);
    let side = face(&ws, sh, cylinder(5.0, 0.0, 0.0));
    let hole = face(&ws, frame, cylinder(5.0, 45.0, 20.0));
    constrain(&mut ws, "asm_coincidence", side, hole, &[]);
    // Before Update: two do not hold.
    ws.click_empty();
    assert!(ws.run("asm_analyze_constraints"));
    let count = |ws: &Workspace, key: &str| match ws
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
    {
        Some(FieldValue::Count(n)) => n,
        other => panic!("{key}: {other:?}"),
    };
    assert_eq!(count(&ws, "f_ac_total"), 3);
    assert_eq!(count(&ws, "f_ac_satisfied"), 1);
    assert_eq!(count(&ws, "f_ac_not_satisfied"), 2);
    let rows = ws.list_rows("f_ac_list");
    assert_eq!(rows.len(), 2);
    ws.set_field(
        "f_ac_list",
        FieldValue::List {
            rows: 2,
            selected: Some(1),
        },
    );
    let coincidence = ws.constraints(p)[2].id;
    assert_eq!(
        ws.cx.selection,
        vec![crate::command::SelItem::Feature(constraint_item(
            coincidence
        ))]
    );
    ws.ok();
    update(&mut ws);
    assert!(ws.run("asm_analyze_constraints"));
    assert!(ws
        .dialog()
        .unwrap()
        .iter()
        .any(|f| f.value == FieldValue::Info("asm_ac_all_hold")));
    ws.ok();
    // Degrees of freedom: the shaft slides along and turns about the
    // hole's axis; the jaw slides two ways and turns about the normal.
    ws.click_empty();
    assert!(ws.run("asm_dof_analysis"));
    assert_eq!(ws.active_id(), Some("asm_dof_analysis"));
    ws.click(view_id(sh, 0), false);
    assert_eq!(count(&ws, "f_dof_count"), 2);
    let rows: Vec<String> = ws
        .list_rows("f_dof_list")
        .iter()
        .map(|r| ws.list_row_text(r))
        .collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].starts_with("Translation along"), "{rows:?}");
    assert!(rows[1].contains("(45, 20,"), "{rows:?}");
    ws.click(view_id(j, 0), false);
    assert_eq!(count(&ws, "f_dof_count"), 3);
    ws.click(view_id(frame, 0), false);
    assert!(ws
        .dialog()
        .unwrap()
        .iter()
        .any(|f| f.value == FieldValue::Info("asm_dof_fixed")));
    ws.ok();
    // Dependencies of the bracket: the fix and both constraints, with the
    // jaw and the shaft at their other end.
    ws.click_empty();
    ws.click(view_id(frame, 0), false);
    assert!(ws.run("asm_dependencies"));
    let rows = ws.list_rows("f_dep_list");
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1].items.len(), 2);
    assert_eq!(rows[0].items.len(), 1);
    ws.click(view_id(sh, 0), false);
    assert_eq!(ws.list_rows("f_dep_list").len(), 1);
    ws.ok();
}

#[test]
fn sectioning_cuts_the_bracket_and_the_shaft_in_its_bore() {
    let (mut ws, _disk, p, ids) = product(
        &[("Bracket", bracket as fn(&mut Session)), ("Shaft", shaft)],
        &["Bracket", "Shaft"],
    );
    let (frame, sh) = (ids[0], ids[1]);
    fix(&mut ws, frame);
    let side = face(&ws, sh, cylinder(5.0, 0.0, 0.0));
    let hole = face(&ws, frame, cylinder(5.0, 45.0, 20.0));
    constrain(&mut ws, "asm_coincidence", side, hole, &[]);
    let shoulder = face(&ws, sh, plane(DVec3::Z, 5.0));
    let underside = face(&ws, frame, plane(-DVec3::Z, 0.0));
    constrain(&mut ws, "asm_contact", shoulder, underside, &[]);
    update(&mut ws);
    assert!(ws.constraints(p).iter().all(|k| k.state == "satisfied"));
    ws.click_empty();
    assert!(ws.run("asm_sectioning"));
    assert_eq!(ws.active_id(), Some("asm_sectioning"));
    // Normal to X at x = 43: 2 mm beside the shaft's axis.
    ws.set_field("f_sec_position", FieldValue::Length(43.0));
    let rows = ws.list_rows("f_sec_list");
    assert_eq!(rows.len(), 2, "the bracket's plate and the shaft");
    let area = |ws: &Workspace| match ws
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_sec_area")
        .map(|f| f.value)
    {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{other:?}"),
    };
    // The plate (40 x 8) less the bore's chord; the collar (16 mm, 5
    // high) and the shaft (10 mm, 80 long) by their chords.
    let chord = |r: f64| 2.0 * (r * r - 4.0f64).sqrt();
    let plate = 40.0 * 8.0 - chord(5.0) * 8.0;
    let shaft = chord(8.0) * 5.0 + chord(5.0) * 80.0;
    let total = area(&ws);
    assert!(
        (total - plate - shaft).abs() < 1e-6,
        "{total} vs {}",
        plate + shaft
    );
    let texts: Vec<String> = rows.iter().map(|r| ws.list_row_text(r)).collect();
    assert!(texts.iter().all(|t| t.ends_with("mm²")), "{texts:?}");
    // The outlines are drawn on the plane.
    let o = ws.overlay();
    assert!(!o.curves.is_empty());
    assert!(o.curves.iter().flatten().all(|q| (q.x - 43.0).abs() < 1e-6));
    // Normal to Z through the plate (z = 4): the plate with its three
    // holes, and the shaft filling the bore (curves by segments).
    ws.set_field(
        "f_sec_plane",
        FieldValue::Choice {
            options: &[],
            selected: 2,
        },
    );
    ws.set_field("f_sec_position", FieldValue::Length(4.0));
    let at4 = area(&ws);
    let small = std::f64::consts::PI * 16.0;
    assert!((at4 - (60.0 * 40.0 - 2.0 * small)).abs() < 1.0, "{at4}");
    // Beyond the product: nothing cut, no error.
    ws.set_field("f_sec_position", FieldValue::Length(500.0));
    assert!(ws
        .dialog()
        .unwrap()
        .iter()
        .any(|f| f.value == FieldValue::Info("asm_sec_nothing")));
    ws.ok();
    assert!(ws.error.is_none());
}
