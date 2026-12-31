// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weld and Weld List (docs/design/welds.md), driven like a user through the
//! workspace.

use super::asm_tools_tests::product;
use super::constraint_tests::{face, plane};
use crate::command::FieldValue;
use crate::common::products::{insert, move_to, pad, rectangle};
use crate::product::{constraint_item, ComponentId};
use crate::session::Session;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// A plate 100 x 60, z -10..0.
fn ground(s: &mut Session) {
    let outline = rectangle(DVec2::ZERO, DVec2::new(100.0, 60.0));
    pad(s, false, outline, 10.0);
    let made = s.cx.doc.state.features.last().unwrap().id;
    s.activate(made);
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
}

/// A rib on it, y 20..30.
fn rib(s: &mut Session) {
    let outline = rectangle(DVec2::new(0.0, 20.0), DVec2::new(100.0, 30.0));
    pad(s, false, outline, 40.0);
}

fn click(ws: &mut Workspace, c: ComponentId, normal: DVec3, level: f64, at: DVec3) {
    let (shape, sub) = face(ws, c, plane(normal, level));
    ws.click_sub_at(shape, sub, at, false);
    assert_eq!(ws.error, None);
}

fn accept(ws: &mut Workspace) {
    ws.ok();
    assert_eq!(ws.error, None);
    ws.sync_products();
    assert_eq!(ws.error, None);
}

fn mass(ws: &Workspace) -> f64 {
    ws.cx.constraints.seams.iter().map(|w| w.mass).sum()
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-5 * want, "{got} vs {want}");
}

/// Sent empty while it is active, a side lets go of its faces.
#[test]
fn a_side_of_a_weld_is_emptied() {
    let (mut ws, _disk, _p, ids) = product(
        &[("Ground", ground as fn(&mut Session)), ("Rib", rib)],
        &["Ground", "Rib"],
    );
    assert!(ws.run("asm_weld"));
    let on_rib = DVec3::new(50.0, 20.0, 15.0);
    click(&mut ws, ids[1], -DVec3::Y, 20.0, on_rib);
    click(&mut ws, ids[0], DVec3::Z, 0.0, DVec3::new(50.0, 8.0, 0.0));
    ws.set_field(
        "f_weld_first",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    ws.ok();
    assert_eq!(ws.error, Some("err_weld_sides"));
}

#[test]
fn a_weld_is_made_listed_and_weighed() {
    let (mut ws, _disk, _p, ids) = product(
        &[("Ground", ground as fn(&mut Session)), ("Rib", rib)],
        &["Ground", "Rib"],
    );
    assert!(ws.run("asm_weld"));
    ws.ok();
    assert_eq!(ws.error, Some("err_weld_sides"));
    ws.error = None;
    click(
        &mut ws,
        ids[1],
        -DVec3::Y,
        20.0,
        DVec3::new(50.0, 20.0, 15.0),
    );
    click(&mut ws, ids[0], DVec3::Z, 0.0, DVec3::new(50.0, 8.0, 0.0));
    // 0.7 of 10 mm is proposed.
    let rows = ws.dialog().unwrap();
    let throat = rows.iter().find(|r| r.key == "f_weld_throat").unwrap();
    assert_eq!(throat.value, FieldValue::Length(7.0));
    ws.set_field("f_weld_throat", FieldValue::Length(5.0));
    let depth = ws.cx.doc.undo_depth();
    accept(&mut ws);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    near(mass(&ws), 0.019625);
    let row = |ws: &Workspace| {
        let rows = ws.product_tree();
        rows.into_iter().find(|r| r.text.starts_with("Weld.1"))
    };
    let shown = row(&ws).expect("in the tree");
    assert_eq!((shown.text.as_str(), shown.problem), ("Weld.1 (a5)", None));

    // Changed: the number stays, the metal grows with the square.
    let id = ws.cx.doc.product().unwrap().welds[0].id;
    ws.click(constraint_item(id), false);
    assert!(ws.run("asm_weld"));
    ws.set_field("f_weld_throat", FieldValue::Length(6.0));
    accept(&mut ws);
    near(mass(&ws), 1.44 * 0.019625);
    assert_eq!(ws.cx.doc.product().unwrap().welds.len(), 1);

    assert!(ws.run("asm_weld_list"));
    let sheet = ws.sheet("f_weld_list");
    let texts: Vec<&str> = sheet.rows[0]
        .cells
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!((texts[0], texts[2]), ("1", "a6"));
    ws.ok();
    assert_eq!(ws.error, None);

    let text = ws.document_text();
    let read = crate::doc::Document::read(&text).unwrap();
    assert_eq!(read.product(), ws.cx.doc.product());

    // The rib lifted: the weld says that it runs nowhere, and weighs nothing.
    let p = ws.cx.doc.product_mut().unwrap();
    let mut lifted = p.component(ids[1]).unwrap().placement;
    lifted.translation[2] += 20.0;
    p.component_mut(ids[1]).unwrap().placement = lifted;
    ws.sync_products();
    assert!(row(&ws).unwrap().problem.is_some());
    assert_eq!(mass(&ws), 0.0);

    ws.click(constraint_item(id), false);
    assert!(ws.run("delete"));
    ws.sync_products();
    assert!(row(&ws).is_none());
    // The next one is number 2.
    assert_eq!(ws.cx.doc.product().unwrap().next_weld, 2);
}

/// What Measure Inertia says of what is picked: mass, centre, Izz.
fn measured(ws: &mut Workspace, pick: Option<ComponentId>) -> (f64, DVec3, f64) {
    ws.click_empty();
    assert!(ws.run("measure_inertia"));
    if let Some(c) = pick {
        ws.click(crate::product::view_id(c, 0), false);
    }
    let rows = ws.dialog().unwrap();
    let of = |key: &str| rows.iter().find(|r| r.key == key).unwrap().value;
    let number = |key: &str| match of(key) {
        FieldValue::Reading { value, .. } => value,
        other => panic!("{key}: {other:?}"),
    };
    let FieldValue::ReadingPoint { v, .. } = of("f_mi_cog") else {
        panic!("no centre");
    };
    let out = (number("f_mi_mass"), DVec3::from(v), number("f_mi_izz"));
    ws.cancel();
    out
}

/// Two blocks without a material, 0.06 and 0.04 kg, and a fillet a5 along
/// 100 mm: the closed forms of boxes and of a line, about the common centre.
/// The same again from a product that holds this one.
#[test]
fn the_inertia_of_a_product_has_the_metal_of_its_welds() {
    let (mut ws, mut disk, _p, ids) = product(
        &[("Ground", ground as fn(&mut Session)), ("Rib", rib)],
        &["Ground", "Rib"],
    );
    assert!(ws.run("asm_weld"));
    let at = DVec3::new(50.0, 20.0, 15.0);
    click(&mut ws, ids[1], -DVec3::Y, 20.0, at);
    click(&mut ws, ids[0], DVec3::Z, 0.0, DVec3::new(50.0, 8.0, 0.0));
    ws.set_field("f_weld_throat", FieldValue::Length(5.0));
    accept(&mut ws);

    let off = 5.0 * std::f64::consts::SQRT_2 / 3.0;
    let parts = [
        (
            0.06,
            DVec3::new(50.0, 30.0, -5.0),
            100.0f64.powi(2) + 3600.0,
        ),
        (0.04, DVec3::new(50.0, 25.0, 20.0), 100.0f64.powi(2) + 100.0),
        (
            0.019625,
            DVec3::new(50.0, 20.0 - off, off),
            100.0f64.powi(2),
        ),
    ];
    let mass: f64 = parts.iter().map(|p| p.0).sum();
    let centre = parts.iter().map(|p| p.1 * p.0).sum::<DVec3>() / mass;
    let izz: f64 = parts
        .iter()
        .map(|(m, g, s)| m * (s / 12.0 + (*g - centre).truncate().length_squared()))
        .sum();
    let holds = |got: (f64, DVec3, f64), moved: DVec3| {
        near(got.0, mass);
        assert!(got.1.distance(centre + moved) < 1e-3, "{}", got.1);
        near(got.2, izz);
    };
    holds(measured(&mut ws, None), DVec3::ZERO);
    // One part alone has no weld.
    near(measured(&mut ws, Some(ids[1])).0, 0.04);

    let frame = "/work/parts/Frame.kproduct";
    disk.save_as.push(frame.into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    assert_eq!(insert(&mut ws, &disk, &[frame]), 1);
    let c = ws.components(top)[0].id;
    let moved = DVec3::new(7.0, 0.0, 30.0);
    move_to(&mut ws, c, moved);
    ws.sync_products();
    holds(measured(&mut ws, None), moved);
    holds(measured(&mut ws, Some(c)), moved);
}
