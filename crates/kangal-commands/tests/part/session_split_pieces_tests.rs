// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Split that keeps every piece in a body of its own
//! (docs/adr/0013-several-bodies.md): a block 100 x 60 x 40.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::parts::*;
use crate::session::Session;

const BLOCK: f64 = 240_000.0;

fn block() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 60.0));
    let outline = exit(&mut s);
    pad(&mut s, outline, 40.0);
    s.click_empty();
    s
}

/// A plane parallel to `origin`, `offset` from it.
fn plane_at(s: &mut Session, origin: &str, offset: f64) -> FeatureId {
    let origin = id(s, origin);
    s.click_empty();
    run(s, "ref_plane");
    s.click(origin, false);
    length(s, "f_pl_offset", offset);
    ok(s, "plane");
    last_plane(s)
}

fn last_plane(s: &Session) -> FeatureId {
    let planes = s.cx.doc.state.features.iter();
    let planes = planes.filter(|f| matches!(f.kind, FeatureKind::RefPlane(_)));
    planes.map(|f| f.id).max().unwrap()
}

fn move_plane(s: &mut Session, plane: FeatureId, offset: f64) {
    s.activate(plane);
    length(s, "f_pl_offset", offset);
    ok(s, "plane moved");
}

/// Splits the body by `planes` and keeps all pieces; the Split.
fn split_all(s: &mut Session, planes: &[FeatureId]) -> FeatureId {
    s.click_empty();
    run(s, "pd_split");
    s.click(planes[0], false);
    if planes.len() > 1 {
        activate_box(s, "f_pd_split_more");
        planes[1..].iter().for_each(|&p| {
            s.click(p, false);
        });
    }
    flag(s, "f_pd_split_all", true);
    ok(s, "split");
    id(s, "Split.1")
}

/// Every body with material: id and volume.
fn bodies(s: &Session) -> Vec<(FeatureId, f64)> {
    let all = s.cx.doc.bodies().into_iter();
    let made = all.filter(|b| s.cx.build.shape(*b).is_some());
    made.map(|b| (b, volume(s, b))).collect()
}

fn check(s: &Session, expected: &[f64]) {
    check_told(s, expected, &[]);
}

/// The same where the update has something to say: these features, and nothing
/// else.
fn check_told(s: &Session, expected: &[f64], told: &[(&str, &str)]) {
    let said = errors(s);
    let said: Vec<(&str, &str)> = said.iter().map(|(f, key)| (f.as_str(), *key)).collect();
    assert_eq!(said, told);
    let made = bodies(s);
    assert_eq!(made.len(), expected.len(), "{made:?}");
    for ((body, v), e) in made.iter().zip(expected) {
        let shape = solid(s, *body);
        assert!(shape.is_closed() && kangal_core::kernel::check_solid(shape).is_ok());
        assert!((v - e).abs() < 1e-9 * BLOCK, "{made:?} vs {expected:?}");
    }
}

#[test]
fn two_halves_add_up_to_the_whole() {
    let mut s = block();
    let x = plane_at(&mut s, "yz plane", 30.0);
    let split = split_all(&mut s, &[x]);
    check(&s, &[168_000.0, 72_000.0]);
    let back = id(&s, "PartBody back");
    // One undo step, and redo brings the same body.
    run(&mut s, "undo");
    check(&s, &[BLOCK]);
    assert_eq!(try_id(&s, "PartBody back"), None);
    run(&mut s, "redo");
    assert_eq!(id(&s, "PartBody back"), back);
    // A saw 2 wide takes 4800.
    s.activate(split);
    length(&mut s, "f_pd_split_gap", 2.0);
    ok(&mut s, "gap");
    check(&s, &[165_600.0, 69_600.0]);
    assert_eq!(id(&s, "PartBody back"), back);
    // The file keeps the bodies and what makes them.
    let again = reopen(&s);
    check(&again, &[165_600.0, 69_600.0]);
    assert_eq!(id(&again, "PartBody back"), back);
}

#[test]
fn four_pieces_keep_their_bodies_when_a_plane_moves() {
    let mut s = block();
    let x = plane_at(&mut s, "yz plane", 30.0);
    // The normal of the zx plane points to +y.
    let y = plane_at(&mut s, "zx plane", 20.0);
    split_all(&mut s, &[x, y]);
    let before = bodies(&s);
    let mut volumes: Vec<f64> = before.iter().map(|b| b.1.round()).collect();
    volumes.sort_by(f64::total_cmp);
    assert_eq!(volumes, [24_000.0, 48_000.0, 56_000.0, 112_000.0]);
    // A round on a corner of the piece behind both: 40 high, radius 2.
    let corner = before.iter().find(|b| b.1.round() == 24_000.0).unwrap().0;
    let taken = 4.0 * (1.0 - std::f64::consts::PI / 4.0) * 40.0;
    s.click_empty();
    s.click(corner, false);
    run(&mut s, "define_in_work_object");
    let rounded = fillet(&mut s, &[v3(0.0, 0.0, 20.0)], 2.0).unwrap();
    assert_eq!(s.cx.doc.body_of(rounded), Some(corner));
    assert!((volume(&s, corner) - (24_000.0 - taken)).abs() < 1e-3);
    move_plane(&mut s, x, 45.0);
    let ids = |s: &Session| bodies(s).iter().map(|b| b.0).collect::<Vec<_>>();
    assert_eq!(ids(&s), before.iter().map(|b| b.0).collect::<Vec<_>>());
    assert!((volume(&s, corner) - (36_000.0 - taken)).abs() < 1e-3);
    assert_eq!(errors(&s), vec![]);
}

#[test]
fn a_piece_that_is_gone_keeps_its_body() {
    let mut s = block();
    let x = plane_at(&mut s, "yz plane", 30.0);
    split_all(&mut s, &[x]);
    let back = id(&s, "PartBody back");
    let piece = id(&s, "Piece.1");
    // Out of the block: all of it lies in front.
    move_plane(&mut s, x, -10.0);
    check_told(&s, &[BLOCK], &[("Piece.1", "err_piece_gone")]);
    assert_eq!(s.cx.build.error(piece), Some("err_piece_gone"));
    assert_eq!(id(&s, "PartBody back"), back);
    move_plane(&mut s, x, 30.0);
    check(&s, &[168_000.0, 72_000.0]);
    assert_eq!(id(&s, "PartBody back"), back);
}

#[test]
fn a_new_piece_is_told_and_given_a_body_at_ok() {
    let mut s = block();
    let x = plane_at(&mut s, "yz plane", -10.0);
    let split = split_all(&mut s, &[x]);
    check(&s, &[BLOCK]);
    // The update makes no body, and says what is missing.
    move_plane(&mut s, x, 30.0);
    check_told(&s, &[168_000.0], &[("Split.1", "warn_pd_split_loose")]);
    assert_eq!(s.cx.build.error(split), Some("warn_pd_split_loose"));
    s.activate(split);
    ok(&mut s, "again");
    check(&s, &[168_000.0, 72_000.0]);
    assert_eq!(s.cx.build.error(split), None);
    // One deleted by hand is not made again.
    let back = id(&s, "PartBody back");
    s.cx.doc.checkpoint();
    s.cx.doc.delete(back);
    run(&mut s, "fit_all");
    s.activate(split);
    ok(&mut s, "once more");
    check(&s, &[168_000.0]);
    assert_eq!(s.cx.build.error(split), None);
}

#[test]
fn sides_swap_bodies_and_one_side_drops_them() {
    let mut s = block();
    let x = plane_at(&mut s, "yz plane", 30.0);
    let split = split_all(&mut s, &[x]);
    s.activate(split);
    flag(&mut s, "f_pd_split_other", true);
    ok(&mut s, "other side");
    check(&s, &[72_000.0, 168_000.0]);
    s.activate(split);
    flag(&mut s, "f_pd_split_all", false);
    ok(&mut s, "one side");
    check(&s, &[72_000.0]);
    assert_eq!(s.cx.doc.bodies().len(), 1);
    // A plane has a side; a width below 0 is refused.
    s.activate(split);
    flag(&mut s, "f_pd_split_all", true);
    s.set_field("f_pd_split_gap", FieldValue::Length(-1.0));
    s.ok();
    assert_eq!(s.error, Some("err_pd_split_gap"));
    s.cancel();
}
