// SPDX-License-Identifier: AGPL-3.0-or-later
//! Standard Parts that take their length from the place
//! (docs/design/standard-parts.md section 6): a stand-off between two plates,
//! a rivet through sheets, an insert in a blind hole, a grommet in a panel.

use super::constraint_tests::{bounds, close, cylinder, face};
use crate::command::FieldValue;
use crate::common::products::{circle, pad, product_of, rectangle};
use crate::product::ComponentId;
use crate::session::Session;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// Where the hole is.
const AT: (f64, f64) = (15.0, 10.0);

/// A plate of 30 x 20 with a hole through it.
fn plate(s: &mut Session, thickness: f64, radius: f64) {
    let draw = |s: &mut Session| {
        rectangle(DVec2::ZERO, DVec2::new(30.0, 20.0))(s);
        circle(DVec2::new(AT.0, AT.1), radius)(s);
    };
    pad(s, false, draw, thickness);
}

fn board(s: &mut Session) {
    plate(s, 2.0, 1.7);
}

fn panel(s: &mut Session) {
    plate(s, 2.0, 5.0);
}

const BOARD: &str = "/work/parts/Board.kpart";

/// Two boards, the lower side of the second at `z`.
fn boards(z: f64) -> (Workspace, Vec<ComponentId>) {
    let parts = [("Board", board as fn(&mut Session))];
    let at = [DVec3::ZERO, DVec3::new(0.0, 0.0, z)];
    let (mut ws, ids) = product_of(&parts, &[BOARD, BOARD], &at);
    ws.click_empty();
    (ws, ids)
}

/// Standard Parts with `search`, then the hole of `c` clicked near `z`.
fn pick(ws: &mut Workspace, search: &str, c: ComponentId, radius: f64, z: f64) {
    assert!(ws.run("asm_standard_parts"));
    ws.set_field_text("f_std_search", search);
    let (shape, sub) = face(ws, c, cylinder(radius, AT.0, AT.1));
    ws.click_sub_at(shape, sub, DVec3::new(AT.0 + radius, AT.1, z), false);
    assert_eq!(ws.error, None);
}

/// OK; the part placed last, its name and where it is along Z.
fn placed(ws: &mut Workspace) -> (String, [f64; 2]) {
    ws.ok();
    assert_eq!(ws.error, None);
    ws.sync_products();
    assert_eq!(ws.error, None);
    let p = ws.active_document().unwrap();
    let bad = ws.constraints(p);
    let bad: Vec<_> = bad.iter().filter(|k| k.state != "satisfied").collect();
    assert!(bad.is_empty(), "{bad:?}");
    let last = ws.components(p).pop().unwrap();
    let (lo, hi) = bounds(ws, last.id);
    println!("{} from {} to {}", last.reference, lo.z, hi.z);
    (last.reference, [lo.z, hi.z])
}

fn note(ws: &Workspace) -> Option<&'static str> {
    let rows = ws.dialog().unwrap();
    rows.iter().find_map(|f| match f.value {
        FieldValue::Info(key) if f.key == "f_stdp_note" => Some(key),
        _ => None,
    })
}

#[test]
fn a_stand_off_fills_the_gap_between_two_boards() {
    let (mut ws, ids) = boards(22.0);
    // Clicked at the outer end: it is put at the one that looks to the gap.
    pick(&mut ws, "stand-off", ids[0], 1.7, 0.1);
    assert_eq!(note(&ws), None);
    let (name, [low, high]) = placed(&mut ws);
    assert!(name.contains("M3 x 20"), "{name}");
    assert!(close(low, 2.0) && close(high, 22.0));

    // With a stud, down through the lower board.
    assert!(ws.run("undo"));
    ws.sync_products();
    ws.click_empty();
    pick(&mut ws, "stand-off stud", ids[0], 1.7, 1.9);
    let (name, [low, high]) = placed(&mut ws);
    assert!(name.contains("stud - M3 x 20"), "{name}");
    assert!(close(low, 2.0 - 6.0) && close(high, 22.0));
}

#[test]
fn a_gap_off_the_stock_and_a_typed_length() {
    let (mut ws, ids) = boards(19.0);
    pick(&mut ws, "spacer sleeve", ids[1], 1.7, 20.9);
    assert_eq!(note(&ws), Some("note_stdp_gap_odd"));
    ws.set_field("f_std_length", FieldValue::Length(16.0));
    let (name, [low, high]) = placed(&mut ws);
    assert!(name.contains("for M3 - 3.2 x 6 x 16"), "{name}");
    assert!(close(low, 3.0) && close(high, 19.0));
}

#[test]
fn a_rivet_is_long_enough_for_its_sheets() {
    let (mut ws, ids) = boards(2.0);
    pick(&mut ws, "blind rivet", ids[1], 1.7, 3.9);
    let (name, [low, high]) = placed(&mut ws);
    // 4 mm of sheets in a hole of 3.4: size 3.2, 8 mm long.
    assert!(name.contains("ISO 15977 - 3.2 x 8"), "{name}");
    assert!(close(low, 4.0 - 8.0) && close(high, 4.0 + 1.3));
}

/// The insert gets its own hole, not that of its screw, and only in the part
/// it is in.
#[test]
fn an_insert_has_its_hole_made() {
    let (mut ws, ids) = boards(2.0);
    pick(&mut ws, "heat-set M3", ids[1], 1.7, 3.9);
    assert_eq!(note(&ws), Some("note_stdp_short_hole"));
    ws.set_field("f_stdp_drill", FieldValue::Bool(true));
    let (name, [_, high]) = placed(&mut ws);
    assert!(name.contains("M3 x 5"), "{name}");
    assert!(close(high, 4.0));
    // Both boards are one document.
    face(&ws, ids[0], cylinder(2.0, AT.0, AT.1));
}

#[test]
fn a_grommet_takes_the_panel_between_its_flanges() {
    let parts = [("Panel", panel as fn(&mut Session))];
    let file = "/work/parts/Panel.kpart";
    let (mut ws, ids) = product_of(&parts, &[file], &[DVec3::ZERO]);
    ws.click_empty();
    pick(&mut ws, "grommet", ids[0], 5.0, 1.9);
    let (name, [low, high]) = placed(&mut ws);
    assert!(name.contains("hole 10 x 2"), "{name}");
    // 7 mm high, 2.5 mm over and under the panel.
    assert!(close(low, -2.5) && close(high, 4.5));
}
