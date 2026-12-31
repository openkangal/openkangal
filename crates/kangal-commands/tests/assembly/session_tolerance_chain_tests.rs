// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tolerance Chain (docs/design/tolerance-chain.md): the gap between two jaws
//! taken from their faces, and a chain typed and pasted.

use super::asm_values_and_numbering_tests::{fix, jaw, product, update};
use super::constraint_tests::{constrain, face, pick, plane};
use crate::command::{FieldValue, FileRequest};
use crate::common::products::rectangle;
use crate::session::Session;
use crate::sketch::{ConstraintKind, Ref, SketchEntity, Tolerance};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const SIZES: &str = "f_chain_sizes";

/// Two jaws, the second 15 beyond the first along y.
fn jaws() -> (Workspace, [u64; 2]) {
    two_of(jaw)
}

fn two_of(make: fn(&mut Session)) -> (Workspace, [u64; 2]) {
    let (mut ws, _, ids) = product(&[("Jaw", make)], &["Jaw", "Jaw"]);
    fix(&mut ws, ids[0]);
    let back = face(&ws, ids[1], plane(-DVec3::Y, 0.0));
    let front = face(&ws, ids[0], plane(DVec3::Y, 20.0));
    let apart = [("f_asm_offset", FieldValue::Length(15.0))];
    constrain(&mut ws, "asm_offset", back, front, &apart);
    update(&mut ws);
    ws.click_empty();
    (ws, [ids[0], ids[1]])
}

fn cells(ws: &Workspace, row: usize) -> Vec<String> {
    let sheet = ws.sheet(SIZES);
    sheet.rows[row]
        .cells
        .iter()
        .map(|c| c.text.clone())
        .collect()
}

fn type_in(ws: &mut Workspace, cell: &str, text: &str) {
    ws.set_field_text(&format!("{SIZES}[{cell}]"), text);
}

#[test]
fn a_gap_between_two_jaws_is_added_up() {
    let (mut ws, [one, two]) = jaws();
    assert!(ws.run("asm_tolerance_chain"));
    let steps = [
        // The gap, then the way through the first jaw, past both, back
        // through the second.
        (one, DVec3::Y, 20.0),
        (two, -DVec3::Y, 35.0),
        (one, DVec3::Y, 20.0),
        (one, -DVec3::Y, 0.0),
        (one, -DVec3::Y, 0.0),
        (two, DVec3::Y, 55.0),
        (two, DVec3::Y, 55.0),
        (two, -DVec3::Y, 35.0),
    ];
    for (i, (part, normal, at)) in steps.into_iter().enumerate() {
        let f = face(&ws, part, plane(normal, at));
        pick(&mut ws, f);
        if i == 5 {
            // The last size is still missing.
            let said = ws.field_text("f_chain_model");
            assert!(
                said.starts_with("15 mm") && said.contains("missing"),
                "{said}"
            );
        }
    }
    let rows: Vec<_> = (0..3).map(|i| cells(&ws, i)).collect();
    let of = |i: usize| {
        (
            rows[i][0].as_str(),
            rows[i][1].as_str(),
            rows[i][2].as_str(),
        )
    };
    assert_eq!(of(0), ("Jaw.1", "- narrows", "20"));
    assert_eq!(of(1), ("Size 1", "+ widens", "55"));
    assert_eq!(of(2), ("Jaw.2", "- narrows", "20"));
    assert_eq!(ws.field_text("f_chain_model"), "15 mm, as the chain says");
    assert_eq!(ws.overlay().lines.len(), 1);

    for cell in ["Jaw.1, Tolerance", "Size 1, Tolerance", "#2, #3"] {
        type_in(&mut ws, cell, "0.1");
        assert_eq!(ws.error, None);
    }
    assert_eq!(ws.field_text("f_chain_worst"), "14.7 mm to 15.3 mm");
    let likely = ws.field_text("f_chain_likely");
    assert!(likely.contains("give or take 0.1732 mm"), "{likely}");
    assert_eq!(cells(&ws, 1)[5], "33.3 %");

    // What the gap must keep to.
    ws.set_field_text("f_chain_least", "14.8");
    assert!(ws
        .field_text("f_chain_worst")
        .ends_with("not always as wanted"));
    assert!(ws.field_text("f_chain_drawn").contains("% not as wanted"));
    ws.set_field_text("f_chain_greatest", "14");
    assert_eq!(ws.error, Some("err_chain_limits"));
    ws.set_field_text("f_chain_least", "14.5");
    assert!(ws
        .field_text("f_chain_worst")
        .ends_with(": always as wanted"));

    // A face that leans to the way is no part of the chain.
    let side = face(&ws, one, plane(DVec3::X, 40.0));
    ws.click_sub(side.0, side.1, false);
    let front = face(&ws, one, plane(DVec3::Y, 20.0));
    ws.click_sub(front.0, front.1, false);
    assert_eq!(ws.error, Some("err_chain_aslant"));
    assert_eq!(ws.sheet(SIZES).rows.len(), 3);

    // The table waits for the next time.
    ws.ok();
    assert_eq!(ws.error, None);
    ws.click_empty();
    assert!(ws.run("asm_tolerance_chain"));
    assert_eq!(cells(&ws, 1)[3], "0.1");
    assert!(ws.field_text("f_chain_worst").starts_with("14.7 mm"));
}

#[test]
fn a_fit_is_typed_as_a_chain() {
    let (mut ws, _) = jaws();
    assert!(ws.run("asm_tolerance_chain"));
    ws.set_field_text(
        SIZES,
        "Name;Effect;Size;Tolerance\nBore;+;25;H7\nShaft;-;25;g6",
    );
    assert_eq!(ws.error, None);
    assert_eq!(ws.field_text("f_chain_nominal"), "0 mm");
    assert_eq!(ws.field_text("f_chain_worst"), "0.007 mm to 0.041 mm");
    // The class follows the size; one that is not held is refused, and the
    // cell stays.
    type_in(&mut ws, "Shaft, Size", "24.9");
    assert_eq!(ws.field_text("f_chain_worst"), "0.107 mm to 0.141 mm");
    type_in(&mut ws, "Shaft, Tolerance", "z6");
    assert_eq!(ws.error, Some("err_chain_no_values"));
    assert_eq!(cells(&ws, 1)[3], "g6");
    type_in(&mut ws, "Shaft, Name", "Bore");
    assert_eq!(ws.error, Some("err_chain_same_name"));

    ws.press("f_chain_save");
    let Some(FileRequest::Export { bytes, .. }) = ws.take_file_request() else {
        panic!("a table");
    };
    let table = String::from_utf8(bytes).unwrap();
    assert!(
        table
            .lines()
            .any(|l| l.starts_with("Bore,+ widens,25,0.021,0,")
                || l.starts_with("Bore,'+ widens,25,0.021,0,")),
        "{table}"
    );
    ws.press("f_chain_remove");
    assert_eq!(ws.sheet(SIZES).rows.len(), 1);
    ws.press("f_chain_clear");
    assert_eq!(ws.field_text("f_chain_worst"), "");
}

/// The jaw with its width of 20 dimensioned, plus-minus 0.1.
fn exact_jaw(s: &mut Session) {
    crate::common::products::pad(
        s,
        false,
        |s: &mut Session| {
            rectangle(DVec2::ZERO, DVec2::new(40.0, 20.0))(s);
            let sketch = s.cx.active_sketch.unwrap();
            let sk = s.cx.doc.sketch_mut(sketch).unwrap();
            let left = |e: &&crate::sketch::Element| {
                matches!(&e.curve, SketchEntity::Line { a, b }
                    if a.x.abs() < 1e-9 && b.x.abs() < 1e-9)
            };
            let line = sk.elements.iter().find(left).unwrap().id;
            let id = sk.constrain(ConstraintKind::Length {
                line: Ref::curve(line),
                value: 20.0,
            });
            let c = sk.constraints.iter_mut().find(|c| c.id == id).unwrap();
            c.tolerance = Some(Tolerance {
                upper: 0.1,
                lower: -0.1,
            });
        },
        10.0,
    );
}

#[test]
fn the_chain_comes_from_the_constraints() {
    let (mut ws, [one, two]) = two_of(exact_jaw);
    assert!(ws.run("asm_tolerance_chain"));
    let back = face(&ws, one, plane(-DVec3::Y, 0.0));
    pick(&mut ws, back);
    let far = face(&ws, two, plane(-DVec3::Y, 35.0));
    pick(&mut ws, far);
    ws.press("f_chain_find");
    assert_eq!(ws.error, None);
    ws.carry_out_orders();

    // The width of the first jaw and the distance between the two; the width of the
    // second lies beyond.
    assert_eq!(
        ws.sheet(SIZES).rows.len(),
        2,
        "{}",
        ws.field_text("f_chain_found")
    );
    let width = cells(&ws, 0);
    assert!(width[0].starts_with("Jaw.1\\"), "{width:?}");
    assert_eq!(width[1..4], ["+ widens", "20", "0.1"]);
    let apart = cells(&ws, 1);
    assert_eq!(apart[1..4], ["+ widens", "15", "0"]);
    assert_eq!(ws.field_text("f_chain_model"), "35 mm, as the chain says");
    assert_eq!(ws.field_text("f_chain_worst"), "34.9 mm to 35.1 mm");

    // The tolerance of the distance is typed; its size is the model's.
    type_in(&mut ws, "#1, Tolerance", "0.2");
    assert_eq!(ws.field_text("f_chain_worst"), "34.7 mm to 35.3 mm");
    type_in(&mut ws, "#1, Size", "16");
    assert_eq!(ws.error, Some("err_chain_from_model"));

    // What the gap must keep to, shared over the two.
    ws.set_field_text("f_chain_least", "34.9");
    assert!(ws
        .field_text("f_chain_worst")
        .ends_with("not always as wanted"));
    ws.press("f_chain_share");
    assert_eq!(ws.error, None);
    assert!(!cells(&ws, 0)[6].is_empty());
    ws.press("f_chain_share_take");
    assert!(ws
        .field_text("f_chain_worst")
        .ends_with(": always as wanted"));

    // Another gap has another chain.
    ws.press("f_chain_clear");
    assert_eq!(ws.sheet(SIZES).rows.len(), 0);
    assert_eq!(ws.field_text("f_chain_found"), "");
}

/// Without the distance the second jaw is loose.
#[test]
fn what_no_constraint_holds_is_named() {
    let (mut ws, _, ids) = product(&[("Jaw", jaw as fn(&mut Session))], &["Jaw", "Jaw"]);
    fix(&mut ws, ids[0]);
    ws.click_empty();
    assert!(ws.run("asm_tolerance_chain"));
    let a = face(&ws, ids[0], plane(-DVec3::Y, 0.0));
    pick(&mut ws, a);
    let b = face(&ws, ids[1], plane(DVec3::Y, 20.0));
    pick(&mut ws, b);
    ws.press("f_chain_find");
    ws.carry_out_orders();
    let said = ws.field_text("f_chain_found");
    assert!(said.contains("holds Jaw.2"), "{said}");
}
