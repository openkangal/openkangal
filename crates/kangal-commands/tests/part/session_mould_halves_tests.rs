// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Halves (docs/design/mould-halves.md) in the session: a box
//! 100 x 50 x 20 in a block 160 x 110 x 100.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::parts::*;
use crate::session::Session;

fn box_part() -> (Session, FeatureId) {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 50.0));
    let outline = exit(&mut s);
    let pad = pad(&mut s, outline, 20.0);
    s.click_empty();
    (s, pad)
}

fn near(s: &Session, body: &str, want: f64) {
    let body = id(s, body);
    assert_valid(s, body);
    let got = volume(s, body);
    assert!((got - want).abs() < 1e-6 * want, "{got} vs {want}");
}

fn exact(s: &mut Session) {
    run(s, "mould_halves");
    s.set_field("f_mould_shrink", FieldValue::Number(0.0));
}

#[test]
fn a_mould_follows_its_part() {
    let (mut s, pad) = box_part();
    exact(&mut s);
    ok(&mut s, "mould");
    near(&s, "Cavity", 704_000.0);
    near(&s, "Core", 956_000.0);
    near(&s, "PartBody", 100_000.0);
    // The part is made 30 high: the block grows with it.
    s.activate(pad);
    length(&mut s, "f_length", 30.0);
    ok(&mut s, "pad");
    near(&s, "Cavity", 704_000.0);
    near(&s, "Core", 160.0 * 110.0 * 70.0 - 150_000.0);
    let again = reopen(&s);
    near(&again, "Core", 160.0 * 110.0 * 70.0 - 150_000.0);
    // Walls in the cavity, through the piece.
    let piece = id(&s, "Piece.1");
    s.activate(piece);
    assert_eq!(s.active_id(), Some("mould_halves"));
    let walls = FieldValue::Choice {
        options: &[],
        selected: 1,
    };
    s.set_field("f_mould_walls", walls);
    ok(&mut s, "walls");
    near(&s, "Core", 704_000.0);
    run(&mut s, "undo");
    run(&mut s, "undo");
    run(&mut s, "undo");
    assert_eq!(try_id(&s, "Core"), None);
    assert_eq!(try_id(&s, "Cavity"), None);
}

/// A plane as the parting surface is the same as its height.
#[test]
fn a_surface_parts_the_block() {
    let (mut s, _) = box_part();
    let xy = id(&s, "xy plane");
    run(&mut s, "ref_plane");
    s.click(xy, false);
    length(&mut s, "f_pl_offset", 5.0);
    ok(&mut s, "plane");
    let plane = id(&s, "Plane.1");
    s.click_empty();
    exact(&mut s);
    activate_box(&mut s, "f_mould_surface");
    s.click(plane, false);
    ok(&mut s, "mould");
    near(&s, "Cavity", 893_000.0);
    near(&s, "Core", 767_000.0);
}

#[test]
fn what_cannot_be_is_refused() {
    let (mut s, _) = box_part();
    exact(&mut s);
    length(&mut s, "f_mould_side", 0.0);
    s.ok();
    assert_eq!(s.error, Some("err_mould_border"));
    length(&mut s, "f_mould_side", 30.0);
    s.set_field("f_mould_shrink", FieldValue::Number(-2.0));
    s.ok();
    assert_eq!(s.error, Some("err_mould_shrinkage"));
    s.cancel();
    assert_eq!(try_id(&s, "Cavity"), None);
}
