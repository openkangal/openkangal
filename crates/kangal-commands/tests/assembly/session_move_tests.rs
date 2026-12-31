// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving components (docs/design/assembly.md "Moving components"): a
//! bracket with a hole, a shaft and two bolts put in place with the compass
//! dialog (exact increments and position), compass drags, Manipulation
//! drags, Fix Component, undo / redo, save and reopen, a part edited after
//! its instance moved, and a sub-product moved with its components.

use crate::command::FieldValue;
use crate::common::products::{bolt, circle, insert, near, pad, rectangle, shaft, Disk};
use crate::compass::Handle;
use crate::product::{view_id, ComponentId};
use crate::session::Session;
use crate::session_move::Grab;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Ray;
use std::f64::consts::FRAC_PI_2;

/// A 60 x 40 x 8 plate with a hole of 10 mm at (45, 20) and an 8 x 40 x 30
/// upright at x = 0..8.
fn bracket_with_hole(s: &mut Session) {
    pad(
        s,
        false,
        |s: &mut Session| {
            rectangle(DVec2::ZERO, DVec2::new(60.0, 40.0))(s);
            circle(DVec2::new(45.0, 20.0), 5.0)(s);
        },
        8.0,
    );
    pad(s, true, rectangle(DVec2::ZERO, DVec2::new(8.0, 40.0)), 30.0);
}

/// The parts saved in /work/parts, then a product of the bracket, the
/// shaft and two bolts. Returns the product and its components.
fn product(disk: &mut Disk) -> (Workspace, DocumentId, [ComponentId; 4]) {
    let mut ws = Workspace::empty();
    for (name, make) in [
        ("Bracket", bracket_with_hole as fn(&mut Session)),
        ("Shaft", shaft),
        ("Bolt", bolt),
    ] {
        ws.new_document();
        make(&mut ws);
        disk.save_as.push(format!("/work/parts/{name}.kpart"));
        assert!(ws.run("save"));
        disk.serve(&mut ws);
    }
    // The hole goes through the plate.
    let plate = 60.0 * 40.0 * 8.0 - std::f64::consts::PI * 25.0 * 8.0 + 8.0 * 40.0 * 30.0;
    let volume = ws.document(1).unwrap().cx.build.shapes[0].mesh.volume();
    assert!((volume - plate).abs() < plate * 0.01, "{volume} vs {plate}");
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    let files = [
        "/work/parts/Bracket.kpart",
        "/work/parts/Shaft.kpart",
        "/work/parts/Bolt.kpart",
        "/work/parts/Bolt.kpart",
    ];
    assert_eq!(insert(&mut ws, disk, &files), 4);
    let ids: Vec<ComponentId> = ws.components(p).iter().map(|c| c.id).collect();
    ws.click_empty();
    (ws, p, [ids[0], ids[1], ids[2], ids[3]])
}

fn box_of(ws: &Workspace, c: ComponentId) -> (DVec3, DVec3) {
    let shape = ws
        .cx
        .build
        .shape(view_id(c, 0))
        .expect("the instance is shown");
    shape.mesh.bounds().unwrap()
}

/// The ray straight down onto (x, y).
fn down(x: f64, y: f64) -> Ray {
    Ray {
        origin: DVec3::new(x, y, 500.0),
        dir: -DVec3::Z,
    }
}

fn press(ws: &mut Workspace, key: &str) {
    ws.set_field(key, FieldValue::Button { enabled: true });
    assert!(ws.error.is_none(), "{key}: {:?}", ws.error);
}

#[test]
fn the_shaft_goes_into_the_bracket_hole_by_an_exact_translation() {
    let mut disk = Disk::new();
    let (mut ws, _, [_, shaft, ..]) = product(&mut disk);
    // The compass dialog, on the shaft: the compass at the shaft's origin,
    // along its axes.
    assert!(ws.run("compass_edit"));
    ws.click(view_id(shaft, 0), false);
    let c = ws.compass().expect("the compass is on the shaft").clone();
    assert_eq!(c.on, vec![shaft]);
    near(c.origin, DVec3::ZERO);
    // Upside down: half a turn about U (x).
    ws.set_field(
        "f_compass_axis",
        FieldValue::Choice {
            options: &[],
            selected: 0,
        },
    );
    ws.set_field("f_compass_angle", FieldValue::Angle(2.0 * FRAC_PI_2));
    press(&mut ws, "f_compass_turn_plus");
    // Then to the hole: the collar on the plate, the shaft through it.
    ws.set_field("f_compass_x", FieldValue::Length(45.0));
    ws.set_field("f_compass_y", FieldValue::Length(20.0));
    ws.set_field("f_compass_z", FieldValue::Length(13.0));
    press(&mut ws, "f_compass_apply");
    ws.ok();
    ws.sync_products();
    let (lo, hi) = box_of(&ws, shaft);
    near(lo, DVec3::new(37.0, 12.0, -72.0));
    near(hi, DVec3::new(53.0, 28.0, 13.0));
    near(ws.compass().unwrap().origin, DVec3::new(45.0, 20.0, 13.0));
    let placement = ws
        .cx
        .doc
        .product()
        .unwrap()
        .component(shaft)
        .unwrap()
        .placement;
    assert_eq!(placement.translation, [45.0, 20.0, 13.0]);
    // Two steps, each undone on its own.
    assert!(ws.run("undo"));
    ws.sync_products();
    near(box_of(&ws, shaft).1, DVec3::new(8.0, 8.0, 0.0));
    assert!(ws.run("undo"));
    ws.sync_products();
    near(box_of(&ws, shaft).1, DVec3::new(8.0, 8.0, 85.0));
    assert!(ws.run("redo"));
    assert!(ws.run("redo"));
    ws.sync_products();
    near(box_of(&ws, shaft).0, DVec3::new(37.0, 12.0, -72.0));
}

#[test]
fn a_bolt_turns_a_quarter_about_z_with_the_compass() {
    let mut disk = Disk::new();
    let (mut ws, _, [_, _, bolt, _]) = product(&mut disk);
    // The compass dropped on the top of the bolt's head (z = 6, a face
    // looking up, beside the shaft): its W along +z, U along x. The two
    // bolts are at the same place: the first one takes it.
    ws.drop_compass(Some(&down(-6.0, 0.0)));
    let c = ws.compass().expect("dropped on a bolt").clone();
    assert_eq!(c.on, vec![bolt]);
    near(c.axis(2), DVec3::Z);
    near(c.axis(0), DVec3::X);
    near(c.origin, DVec3::new(-6.0, 0.0, 6.0));
    // A quarter turn about U by the dialog: the shank, along +z, lies
    // along -y now (about the axis through (-6, 0, 6)).
    assert!(ws.run("compass_edit"));
    ws.set_field("f_compass_angle", FieldValue::Angle(FRAC_PI_2));
    press(&mut ws, "f_compass_turn_plus");
    ws.ok();
    ws.sync_products();
    let (lo, hi) = box_of(&ws, bolt);
    near(lo, DVec3::new(-8.0, -30.0, -2.0));
    near(hi, DVec3::new(8.0, 6.0, 14.0));
    // A drag of the compass's W arc, a quarter turn seen from above.
    ws.drop_compass(Some(&down(0.0, 0.0)));
    let c = ws.compass().unwrap().clone();
    let moved = c.on[0];
    let before = box_of(&ws, moved);
    let at = |x: f64, y: f64| Ray {
        origin: c.origin + DVec3::new(x, y, 300.0),
        dir: -DVec3::Z,
    };
    assert!(ws.move_start(Grab::Compass(Handle::Arc(2)), &at(10.0, 0.0)));
    ws.move_drag(&at(7.0, 7.0));
    ws.move_drag(&at(0.0, 10.0));
    ws.move_end();
    ws.sync_products();
    let after = box_of(&ws, moved);
    // The box turned a quarter about the compass's W axis.
    let turn = |p: DVec3| {
        let d = p - c.origin;
        c.origin + DVec3::new(-d.y, d.x, d.z)
    };
    let (a, b) = (turn(before.0), turn(before.1));
    near(after.0, a.min(b));
    near(after.1, a.max(b));
    // Reset Compass: back to the corner.
    assert!(ws.run("compass_reset"));
    assert!(ws.compass().is_none());
}

#[test]
fn dragging_with_manipulation_moves_along_the_chosen_axis_and_undoes_in_one_step() {
    let mut disk = Disk::new();
    let (mut ws, _, [bracket, ..]) = product(&mut disk);
    // No command: a drag on the model is not a move.
    assert!(!ws.drags_components());
    assert!(!ws.move_start(Grab::Model, &down(30.0, 30.0)));
    assert!(ws.run("asm_manipulation"));
    assert!(ws.drags_components());
    // With respect to constraints is offered and off by default: this product
    // has none, so the drag is free either way.
    assert!(ws.field_enabled("f_with_constraints"));
    let depth = ws.cx.doc.undo_depth();
    // Along X (the first move): the plate is taken at (30, 30) and the
    // cursor goes to (55, 0): the bracket moves 25 along x, no more.
    assert!(ws.move_start(Grab::Model, &down(30.0, 30.0)));
    ws.move_drag(&down(40.0, 10.0));
    ws.move_drag(&down(55.0, 0.0));
    ws.move_end();
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1, "one undo step");
    ws.sync_products();
    near(box_of(&ws, bracket).0, DVec3::new(25.0, 0.0, 0.0));
    // In the XY plane: both.
    ws.set_field(
        "f_manip_mode",
        FieldValue::Choice {
            options: &[],
            selected: 4,
        },
    );
    assert!(ws.move_start(Grab::Model, &down(60.0, 30.0)));
    ws.move_drag(&down(50.0, 40.0));
    ws.move_end();
    ws.sync_products();
    near(box_of(&ws, bracket).0, DVec3::new(15.0, 10.0, 0.0));
    // A press and release without a move leaves no step (on the plate,
    // beside its hole, now at (60, 30)).
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.move_start(Grab::Model, &down(70.0, 45.0)));
    ws.move_end();
    assert_eq!(ws.cx.doc.undo_depth(), depth);
    // Along any line: the reference box takes an edge; without one, the
    // drag says why.
    ws.set_field(
        "f_manip_mode",
        FieldValue::Choice {
            options: &[],
            selected: 3,
        },
    );
    assert!(!ws.move_start(Grab::Model, &down(70.0, 45.0)));
    assert_eq!(ws.error, Some("err_manip_reference"));
    // About Z: a quarter turn about the centre of the bracket's box.
    ws.error = None;
    ws.set_field(
        "f_manip_mode",
        FieldValue::Choice {
            options: &[],
            selected: 10,
        },
    );
    let (lo, hi) = box_of(&ws, bracket);
    let centre = (lo + hi) / 2.0;
    let grab = DVec3::new(hi.x - 2.0, centre.y, hi.z);
    assert!(ws.move_start(Grab::Model, &down(grab.x, grab.y)));
    let arm = grab.x - centre.x;
    ws.move_drag(&down(centre.x, centre.y + arm));
    ws.move_end();
    ws.sync_products();
    let (l2, h2) = box_of(&ws, bracket);
    near((l2 + h2) / 2.0, centre);
    assert!((h2.x - l2.x - 40.0).abs() < 1e-6 && (h2.y - l2.y - 60.0).abs() < 1e-6);
    ws.ok();
    // Undo: one step per drag.
    assert!(ws.run("undo"));
    assert!(ws.run("undo"));
    ws.sync_products();
    near(box_of(&ws, bracket).0, DVec3::new(25.0, 0.0, 0.0));
    assert!(ws.run("undo"));
    ws.sync_products();
    near(box_of(&ws, bracket).0, DVec3::ZERO);
}

#[test]
fn a_fixed_component_moves_and_update_puts_it_back() {
    let mut disk = Disk::new();
    let (mut ws, p, [bracket, shaft, ..]) = product(&mut disk);
    // Fix Component on the selected bracket: at once, one undo step.
    ws.click(view_id(bracket, 0), false);
    assert!(ws.run("asm_fix"));
    assert!(ws.active_id().is_none(), "no dialog with a selection");
    assert!(ws.cx.doc.product().unwrap().is_fixed(bracket));
    let rows = ws.product_tree();
    assert!(rows
        .iter()
        .any(|r| r.component == Some(bracket) && r.fixed && r.text.starts_with("Bracket")));
    assert!(!rows.iter().any(|r| r.component == Some(shaft) && r.fixed));
    // Manipulation moves it anyway: the Fix is in space, and
    // the next Update puts it back.
    ws.click_empty();
    assert!(ws.run("asm_manipulation"));
    assert!(ws.move_start(Grab::Model, &down(30.0, 30.0)));
    ws.move_drag(&down(40.0, 30.0));
    ws.move_end();
    ws.ok();
    ws.sync_products();
    assert!(box_of(&ws, bracket).0.x > 5.0, "it moved");
    assert!(ws.needs_update());
    assert!(ws.run("asm_update"));
    ws.sync_products();
    near(box_of(&ws, bracket).0, DVec3::ZERO);
    // The compass dialog moves it too.
    ws.drop_compass(Some(&down(30.0, 30.0)));
    assert_eq!(ws.compass().unwrap().on, vec![bracket]);
    assert!(ws.run("compass_edit"));
    ws.set_field("f_compass_minus", FieldValue::Button { enabled: true });
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.cancel();
    assert!(ws.run("asm_update"));
    ws.sync_products();
    near(box_of(&ws, bracket).0, DVec3::ZERO);
    // With nothing selected, a dialog takes the component; on a fixed one
    // it frees it.
    ws.click_empty();
    assert!(ws.run("asm_fix"));
    assert_eq!(ws.active_id(), Some("asm_fix"));
    ws.click(view_id(bracket, 0), false);
    ws.ok();
    assert!(!ws.cx.doc.product().unwrap().is_fixed(bracket));
    // Undo fixes it again.
    assert!(ws.run("undo"));
    assert!(ws.cx.doc.product().unwrap().is_fixed(bracket));
    assert_eq!(ws.components(p).len(), 4);
}

#[test]
fn moves_survive_save_and_reopen_and_a_moved_instance_follows_its_part() {
    let mut disk = Disk::new();
    let (mut ws, p, [bracket, shaft, ..]) = product(&mut disk);
    ws.click(view_id(bracket, 0), false);
    assert!(ws.run("asm_fix"));
    ws.click_empty();
    assert!(ws.run("compass_edit"));
    ws.click(view_id(shaft, 0), false);
    ws.set_field("f_compass_x", FieldValue::Length(45.0));
    ws.set_field("f_compass_y", FieldValue::Length(20.0));
    ws.set_field("f_compass_z", FieldValue::Length(8.0));
    press(&mut ws, "f_compass_apply");
    ws.ok();
    // The shaft's part gets longer: the moved instance shows it, in place.
    let part = ws.components(p)[1].document.unwrap();
    ws.activate_document(part);
    pad(&mut ws, true, circle(DVec2::ZERO, 3.0), 10.0);
    ws.activate_document(p);
    ws.sync_products();
    let (lo, hi) = box_of(&ws, shaft);
    near(lo, DVec3::new(37.0, 12.0, 8.0));
    near(hi, DVec3::new(53.0, 28.0, 103.0));
    // Saved, closed, opened again: the placement and the fix are kept.
    disk.save_as.push("/work/asm/Moved.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    let text = disk.files["/work/asm/Moved.kproduct"].clone();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["version"], crate::product::FORMAT_VERSION);
    assert_eq!(
        file["document"]["constraints"][0]["kind"]["Fix"]["component"],
        file["document"]["components"][0]["id"]
    );
    for d in ws.documents() {
        let _ = ws.close_document(d.id, true);
    }
    assert!(ws.opened(&text, Some("/work/asm/Moved.kproduct".into())));
    let p = ws.active_document().unwrap();
    disk.serve(&mut ws);
    let comps = ws.components(p);
    assert!(ws.cx.doc.product().unwrap().is_fixed(comps[0].id));
    let (lo, hi) = box_of(&ws, comps[1].id);
    near(lo, DVec3::new(37.0, 12.0, 8.0));
    near(hi, DVec3::new(53.0, 28.0, 103.0));
    assert!(ws.compass().is_none(), "the compass starts in the corner");
}

#[test]
fn moving_a_sub_product_moves_its_children() {
    let mut disk = Disk::new();
    let (mut ws, p, [_, _, bolt1, bolt2]) = product(&mut disk);
    // A component of the product's own, the bolts moved into it.
    let sub = crate::common::products::new_in(&mut ws, "asm_new_component");
    ws.click(view_id(sub, 0), false);
    let n = insert(
        &mut ws,
        &disk,
        &["/work/parts/Bolt.kpart", "/work/parts/Bolt.kpart"],
    );
    assert_eq!(n, 2);
    for c in [bolt1, bolt2] {
        ws.click(view_id(c, 0), false);
        assert!(ws.run("delete"));
    }
    let product = ws.cx.doc.product().unwrap().clone();
    let inner: Vec<ComponentId> = product
        .component(sub)
        .unwrap()
        .children()
        .iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(inner.len(), 2);
    ws.sync_products();
    // One bolt moved inside the sub-product, by the dialog.
    ws.click_empty();
    assert!(ws.run("compass_edit"));
    ws.click(view_id(inner[1], 0), false);
    assert_eq!(
        ws.compass().unwrap().on,
        vec![inner[1]],
        "the picked component itself"
    );
    ws.set_field(
        "f_compass_axis",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    ws.set_field("f_compass_step", FieldValue::Length(30.0));
    press(&mut ws, "f_compass_plus");
    ws.ok();
    ws.sync_products();
    near(box_of(&ws, inner[1]).0, DVec3::new(-8.0, 22.0, 0.0));
    // The sub-product moved by a Manipulation drag on one of its bolts:
    // both follow, the placements of the bolts in it do not change.
    ws.click_empty();
    assert!(ws.run("asm_manipulation"));
    ws.set_field(
        "f_manip_mode",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    assert!(ws.move_start(Grab::Model, &down(-3.0, 30.0)));
    ws.move_drag(&down(2.0, 50.0));
    ws.move_end();
    ws.ok();
    ws.sync_products();
    near(box_of(&ws, inner[0]).0, DVec3::new(-8.0, 12.0, 0.0));
    near(box_of(&ws, inner[1]).0, DVec3::new(-8.0, 42.0, 0.0));
    let now = ws.cx.doc.product().unwrap();
    assert_eq!(
        now.component(sub).unwrap().placement.translation,
        [0.0, 20.0, 0.0]
    );
    assert_eq!(
        now.component(inner[1]).unwrap().placement.translation,
        [0.0, 30.0, 0.0]
    );
    // A fixed bolt inside: the sub-product still moves, and Update puts
    // it back where the bolt was fixed.
    ws.click(view_id(inner[0], 0), false);
    assert!(ws.run("asm_fix"));
    let before = ws.cx.doc.product().unwrap().world(inner[0]).unwrap();
    ws.click_empty();
    assert!(ws.run("asm_manipulation"));
    assert!(ws.move_start(Grab::Model, &down(-3.0, 50.0)));
    ws.move_drag(&down(7.0, 50.0));
    ws.move_end();
    ws.ok();
    assert!(ws.run("asm_update"));
    let after = ws.cx.doc.product().unwrap().world(inner[0]).unwrap();
    near(after.translation, before.translation);
    assert_eq!(ws.components(p).len(), 5, "nested ones included");
}

#[test]
fn a_drag_goes_in_steps_and_catches_on_the_bracket() {
    let mut disk = Disk::new();
    let (mut ws, _, [_, shaft, bolt, other]) = product(&mut disk);
    // The bolts out of the way of the shaft.
    for c in [bolt, other] {
        ws.click(view_id(c, 0), false);
        assert!(ws.run("hide_show"));
    }
    ws.click_empty();
    // The shaft's place after drags along the plane of the plate.
    let at = |ws: &Workspace| {
        ws.cx
            .doc
            .product()
            .unwrap()
            .world(shaft)
            .unwrap()
            .translation
    };
    // First beside the bracket, free: the compass takes it there.
    ws.drop_compass(Some(&down(0.0, 0.0)));
    assert_eq!(ws.compass().unwrap().on, vec![shaft]);
    assert!(ws.move_start(Grab::Compass(Handle::Plane(2)), &down(0.0, 0.0)));
    ws.move_drag(&down(100.3, 20.4));
    ws.move_end();
    ws.sync_products();
    near(at(&ws), DVec3::new(100.3, 20.4, 0.0));

    // Steps of 5: 12.6 is 15, 7.4 is 5.
    assert!(ws.run("asm_manipulation"));
    ws.set_field(
        "f_manip_mode",
        FieldValue::Choice {
            options: &[],
            selected: 4,
        },
    );
    ws.set_field("f_manip_step", FieldValue::Length(5.0));
    assert!(ws.move_start(Grab::Model, &down(100.3, 20.4)));
    ws.move_drag(&down(112.9, 27.8));
    ws.move_end();
    ws.sync_products();
    near(at(&ws), DVec3::new(115.3, 25.4, 0.0));
    assert!(ws.caught().is_none());

    // Near the hole of the plate the shaft comes in line with it, whatever
    // the step.
    ws.set_field("f_manip_snap", FieldValue::Bool(true));
    assert!(ws.move_start(Grab::Model, &down(115.3, 25.4)));
    ws.move_reach(1.0);
    ws.move_drag(&down(45.5, 19.3));
    near(at(&ws), DVec3::new(45.0, 20.0, 0.0));
    assert!(ws.caught().is_some());
    // Further on it goes in steps again.
    ws.move_drag(&down(95.6, 25.0));
    assert!(ws.caught().is_none());
    near(at(&ws), DVec3::new(95.3, 25.4, 0.0));
    ws.move_end();
    ws.ok();
    // The compass keeps the step.
    ws.sync_products();
    ws.drop_compass(Some(&down(95.3, 25.4)));
    assert!(ws.move_start(Grab::Compass(Handle::Axis(0)), &down(95.3, 25.4)));
    let u = ws.compass().unwrap().axis(0);
    let to = DVec3::new(95.3, 25.4, 0.0) + u * 21.0;
    ws.move_drag(&down(to.x, to.y));
    ws.move_end();
    near(at(&ws), DVec3::new(95.3, 25.4, 0.0) + u * 20.0);
}
