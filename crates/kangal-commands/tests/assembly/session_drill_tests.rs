// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drill Through Parts (docs/design/product-cuts.md), driven like a user
//! through the workspace.

use super::asm_tools_tests::product;
use super::constraint_tests::{cylinder, face, plane};
use crate::command::FieldValue;
use crate::common::products::{circle, pad, rectangle};
use crate::product::{component_of, ComponentId};
use crate::session::Session;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

fn plate(s: &mut Session, height: f64) {
    pad(
        s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(60.0, 40.0)),
        height,
    );
}

fn cover(s: &mut Session) {
    plate(s, 10.0);
}

/// The plate below, z -15..0.
fn base(s: &mut Session) {
    plate(s, 15.0);
    let made = s.cx.doc.state.features.last().unwrap().id;
    s.activate(made);
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
}

/// A plate with a hole of 8 mm at (30, 20).
fn guide(s: &mut Session) {
    let draw = |s: &mut Session| {
        rectangle(DVec2::ZERO, DVec2::new(60.0, 40.0))(s);
        circle(DVec2::new(30.0, 20.0), 4.0)(s);
    };
    pad(s, false, draw, 10.0);
}

fn volume(ws: &Workspace, c: ComponentId) -> f64 {
    let shapes = ws.cx.build.shapes.iter();
    shapes
        .filter(|s| component_of(s.feature) == c)
        .map(|s| {
            crate::measure::solid_properties(&s.solid)
                .expect("a solid")
                .volume
        })
        .sum()
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-6 * want, "{got} vs {want}");
}

fn click_top(ws: &mut Workspace, c: ComponentId, z: f64, (x, y): (f64, f64)) {
    let (shape, sub) = face(ws, c, plane(DVec3::Z, z));
    ws.click_sub_at(shape, sub, DVec3::new(x, y, z), false);
    assert_eq!(ws.error, None);
}

fn accept(ws: &mut Workspace) {
    ws.ok();
    assert_eq!(ws.error, None);
    ws.sync_products();
    assert_eq!(ws.error, None);
}

fn two_plates() -> (Workspace, DocumentId, Vec<ComponentId>) {
    let (ws, _disk, p, ids) = product(
        &[("Base", base as fn(&mut Session)), ("Cover", cover)],
        &["Base", "Cover"],
    );
    (ws, p, ids)
}

/// The texts of the open part documents.
fn files(ws: &Workspace, p: DocumentId) -> Vec<String> {
    let mut parts: Vec<DocumentId> = ws.components(p).iter().filter_map(|c| c.document).collect();
    parts.dedup();
    let text = |d: &DocumentId| {
        let features = &ws.document(*d).unwrap().cx.doc.state.features;
        format!("{features:?}")
    };
    parts.iter().map(text).collect()
}

#[test]
fn two_plates_are_drilled_and_their_files_stay() {
    let (mut ws, p, ids) = two_plates();
    let before = files(&ws, p);
    assert!(ws.run("asm_drill"));
    click_top(&mut ws, ids[1], 10.0, (30.0, 20.0));
    ws.set_field("f_pcut_diameter", FieldValue::Length(8.0));
    let depth = ws.cx.doc.undo_depth();
    accept(&mut ws);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    near(volume(&ws, ids[1]), 24000.0 - PI * 16.0 * 10.0);
    near(volume(&ws, ids[0]), 36000.0 - PI * 16.0 * 15.0);
    assert_eq!(files(&ws, p), before);
    let row = |ws: &Workspace| {
        let rows = ws.product_tree();
        rows.into_iter().find(|r| r.text.starts_with("Drilling.1"))
    };
    assert_eq!(row(&ws).expect("in the tree").problem, None);
    // The STEP model has the parts as they are shown.
    let model = ws.modelled(p, false).unwrap().model;
    let bodies = model.products[0].children.iter();
    let faces: Vec<usize> = bodies
        .map(|o| model.products[o.product].bodies[0].solid.faces.len())
        .collect();
    assert_eq!(faces, [7, 7]);

    // The cover stays whole, the base gets a size of its own.
    let cut = ws.cx.doc.product().unwrap().cuts[0].id;
    ws.click(crate::product::constraint_item(cut), false);
    assert!(ws.run("asm_drill"));
    ws.set_field_text("f_pcut_parts[#0, #1]", "no");
    ws.set_field_text("f_pcut_parts[#1, #2]", "6");
    accept(&mut ws);
    near(volume(&ws, ids[1]), 24000.0);
    near(volume(&ws, ids[0]), 36000.0 - PI * 9.0 * 15.0);

    // Written and read again.
    let text = ws.document_text();
    let read = crate::doc::Document::read(&text).unwrap();
    assert_eq!(read.product(), ws.cx.doc.product());

    ws.click(crate::product::constraint_item(cut), false);
    assert!(ws.run("delete"));
    ws.sync_products();
    near(volume(&ws, ids[0]), 36000.0);
    assert!(row(&ws).is_none());
}

/// M8 with its thread in the base: 9 through the cover, 6.75 in the base, 10
/// deep with the point of the drill.
#[test]
fn a_screw_gives_every_part_its_size() {
    let (mut ws, _p, ids) = two_plates();
    assert!(ws.run("asm_drill"));
    click_top(&mut ws, ids[1], 10.0, (30.0, 20.0));
    let names = crate::screw_holes::SCREW_NAMES;
    let m8 = names.iter().position(|n| *n == "M8").unwrap();
    ws.set_field(
        "f_pcut_screw",
        FieldValue::Choice {
            options: names,
            selected: m8,
        },
    );
    ws.set_field("f_pcut_tapped", FieldValue::Bool(true));
    ws.set_field("f_pcut_blind", FieldValue::Bool(true));
    ws.set_field("f_pcut_depth", FieldValue::Length(10.0));
    accept(&mut ws);
    near(volume(&ws, ids[1]), 24000.0 - PI * 4.5 * 4.5 * 10.0);
    let r: f64 = 3.375;
    let tip = r / 59f64.to_radians().tan();
    near(
        volume(&ws, ids[0]),
        36000.0 - PI * r * r * (10.0 + tip / 3.0),
    );
}

#[test]
fn a_hole_is_followed_through_the_part_below() {
    let (mut ws, _disk, _p, ids) = product(
        &[("Base", base as fn(&mut Session)), ("Guide", guide)],
        &["Base", "Guide"],
    );
    assert!(ws.run("asm_drill"));
    let (shape, sub) = face(&ws, ids[1], cylinder(4.0, 30.0, 20.0));
    ws.click_sub_at(shape, sub, DVec3::new(34.0, 20.0, 9.0), false);
    assert_eq!(ws.error, None);
    ws.set_field("f_pcut_diameter", FieldValue::Length(8.0));
    accept(&mut ws);
    near(volume(&ws, ids[0]), 36000.0 - PI * 16.0 * 15.0);
    near(volume(&ws, ids[1]), 24000.0 - PI * 16.0 * 10.0);
}

#[test]
fn the_holes_go_into_the_files_when_asked() {
    let (mut ws, p, ids) = two_plates();
    assert!(ws.run("asm_drill"));
    click_top(&mut ws, ids[1], 10.0, (30.0, 20.0));
    ws.set_field("f_pcut_files", FieldValue::Bool(true));
    let before = files(&ws, p);
    accept(&mut ws);
    assert!(ws.cx.doc.product().unwrap().cuts.is_empty());
    near(volume(&ws, ids[1]), 24000.0 - PI * 16.0 * 10.0);
    near(volume(&ws, ids[0]), 36000.0 - PI * 16.0 * 15.0);
    let after = files(&ws, p);
    assert!(before.iter().zip(&after).all(|(a, b)| a != b));
}

/// The same plate twice, one of them drilled: its file cannot have the hole.
#[test]
fn a_part_used_twice_keeps_its_file() {
    let (mut ws, _disk, _p, ids) =
        product(&[("Cover", cover as fn(&mut Session))], &["Cover", "Cover"]);
    let mut other = ws
        .cx
        .doc
        .product()
        .unwrap()
        .component(ids[1])
        .unwrap()
        .placement;
    other.translation = [200.0, 0.0, 0.0];
    ws.cx
        .doc
        .product_mut()
        .unwrap()
        .component_mut(ids[1])
        .unwrap()
        .placement = other;
    ws.sync_products();
    assert!(ws.run("asm_drill"));
    click_top(&mut ws, ids[0], 10.0, (30.0, 20.0));
    ws.set_field("f_pcut_files", FieldValue::Bool(true));
    ws.ok();
    ws.sync_products();
    assert_eq!(ws.error, Some("err_pcut_two_ways"));
    assert_eq!(ws.cx.doc.product().unwrap().cuts.len(), 1);
    near(volume(&ws, ids[0]), 24000.0 - PI * 16.0 * 10.0);
    near(volume(&ws, ids[1]), 24000.0);
    // Moved, the hole goes through another place of the plate, and it is told.
    ws.cx
        .doc
        .product_mut()
        .unwrap()
        .component_mut(ids[0])
        .unwrap()
        .placement
        .translation = [5.0, 0.0, 0.0];
    ws.sync_products();
    let rows = ws.product_tree();
    let row = rows.iter().find(|r| r.text.starts_with("Drilling.1"));
    assert!(row.unwrap().problem.as_ref().unwrap().contains("moved"));
}
