// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rounds and chamfers that go as far as they can (docs/design/fillet.md §7):
//! what is left out at an update, all edges but some, the largest that fits,
//! hollow edges with a radius of their own.

use crate::command::Pick;
use crate::doc::{ChamferObject, FeatureId};
use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

const LEFT: &str = "warn_dress_left_out";

/// A plate 120 x 40, `height` high.
fn plate(height: f64) -> (Session, FeatureId) {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(120.0, 40.0));
    let outline = exit(&mut s);
    let plate = pad(&mut s, outline, height);
    s.click_empty();
    (s, plate)
}

fn part_volume(s: &Session) -> f64 {
    let body = id(s, "PartBody");
    // What is left out is told by a note on the round, which is made.
    let others: Vec<_> = errors(s).into_iter().filter(|e| e.1 != LEFT).collect();
    assert_eq!(others, []);
    let made = solid(s, body);
    assert_eq!(kangal_core::kernel::check_solid(made), Ok(()));
    assert!(made.is_closed());
    volume(s, body)
}

fn near(got: f64, expected: f64) {
    assert!(rel_close(got, expected, 1e-6), "{got} vs {expected}");
}

/// What a round `r` takes off a square edge, per length.
fn corner(r: f64) -> f64 {
    r * r * (1.0 - PI / 4.0)
}

fn set_height(s: &mut Session, plate: FeatureId, height: f64) {
    s.activate(plate);
    length(s, "f_length", height);
    ok(s, "plate");
}

fn objects(s: &Session, feature: FeatureId) -> Vec<ChamferObject> {
    let kind = &s.cx.doc.feature(feature).unwrap().kind;
    kind.dress_up_objects().to_vec()
}

#[test]
fn an_update_leaves_out_what_no_longer_goes_and_takes_it_back() {
    let (mut s, plate) = plate(10.0);
    let along = [
        v3(60.0, 0.0, 10.0),
        v3(60.0, 0.0, 0.0),
        v3(60.0, 40.0, 10.0),
    ];
    let rounds = fillet(&mut s, &along, 4.0).unwrap();
    near(part_volume(&s), 48000.0 - 3.0 * 120.0 * corner(4.0));
    // The two at the front no longer go together on a side 7 high.
    set_height(&mut s, plate, 7.0);
    assert_eq!(s.cx.build.error(rounds), Some(LEFT));
    near(part_volume(&s), 33600.0 - 2.0 * 120.0 * corner(4.0));
    let text = s.cx.build.error_text(s.lang, rounds).unwrap();
    assert!(text.contains("Pad.1"), "{text}");
    // Nothing was forgotten.
    assert_eq!(objects(&s, rounds).len(), 3);
    set_height(&mut s, plate, 10.0);
    assert_eq!(s.cx.build.error(rounds), None);
    near(part_volume(&s), 48000.0 - 3.0 * 120.0 * corner(4.0));
}

#[test]
fn all_edges_with_one_left_out() {
    let (mut s, plate) = plate(10.0);
    run(&mut s, "edge_fillet");
    flag(&mut s, "f_all_edges", true);
    length(&mut s, "f_fillet_radius", 2.0);
    assert!(s.preview.is_some(), "{:?}", note(&s, "f_fillet_state"));
    // A click leaves the edge out, another takes it in again.
    click_edge(&mut s, v3(60.0, 0.0, 10.0), true);
    assert!(matches!(slot(&s, "f_left_out"), Some(Pick::Several(1))));
    click_edge(&mut s, v3(60.0, 0.0, 10.0), true);
    assert!(slot(&s, "f_left_out").is_none());
    ok(&mut s, "all edges");
    let rounds = last(&s);
    // The body all balls of radius 2 inside the box fill.
    let round_box = |a: f64, b: f64, c: f64, r: f64| {
        let [a, b, c] = [a, b, c].map(|v| v - 2.0 * r);
        a * b * c
            + 2.0 * r * (a * b + b * c + c * a)
            + PI * r * r * (a + b + c)
            + 4.0 / 3.0 * PI * r.powi(3)
    };
    near(part_volume(&s), round_box(120.0, 40.0, 10.0, 2.0));
    // They are asked for, not listed: a higher plate has its own.
    assert_eq!(objects(&s, rounds), [ChamferObject::All]);
    set_height(&mut s, plate, 20.0);
    assert_eq!(s.cx.build.error(rounds), None);
    near(part_volume(&s), round_box(120.0, 40.0, 20.0, 2.0));
    // The file keeps it.
    let back = reopen(&s);
    assert_eq!(objects(&back, rounds), [ChamferObject::All]);
}

#[test]
fn the_offers_beside_a_refusal() {
    let (mut s, _) = plate(10.0);
    let front = [v3(60.0, 0.0, 10.0), v3(60.0, 0.0, 0.0)];
    run(&mut s, "edge_fillet");
    for p in front {
        click_edge(&mut s, p, true);
    }
    length(&mut s, "f_fillet_radius", 4.0);
    assert!(!has_row(&s, "f_dress_largest"));
    length(&mut s, "f_fillet_radius", 6.0);
    let told = note(&s, "f_fillet_state").unwrap();
    assert!(told.contains("5 mm at most"), "{told}");
    // The largest: half the height of the side, or a step below it.
    s.press("f_dress_largest");
    assert_eq!(s.error, None);
    let crate::command::FieldValue::Length(r) = row(&s, "f_fillet_radius") else {
        panic!("no radius");
    };
    assert!((4.9..=5.0).contains(&r), "{r}");
    assert!(s.preview.is_some());
    // Or 6 on one of the two.
    length(&mut s, "f_fillet_radius", 6.0);
    s.press("f_dress_leave_out");
    assert_eq!(s.error, None);
    assert!(matches!(slot(&s, "f_left_out"), Some(Pick::Several(1))));
    ok(&mut s, "one of two");
    let rounds = last(&s);
    assert_eq!(s.cx.build.error(rounds), None);
    near(part_volume(&s), 48000.0 - 120.0 * corner(6.0));
}

#[test]
fn hollow_edges_with_a_radius_of_their_own() {
    let (mut s, _) = plate(10.0);
    sketch_on_face(&mut s, v3(60.0, 20.0, 10.0));
    let middle = at(&s, v3(20.0, 20.0, 10.0));
    circle(&mut s, middle, 8.0);
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 15.0);
    s.click_empty();
    run(&mut s, "edge_fillet");
    click_edge(&mut s, v3(28.0, 20.0, 10.0), true);
    click_edge(&mut s, v3(28.0, 20.0, 25.0), true);
    length(&mut s, "f_fillet_radius", 2.0);
    length(&mut s, "f_fillet_hollow", 3.0);
    ok(&mut s, "foot and top");
    // Both by Pappus: the foot stands outside the wall, the top lies inside.
    let moment = |r: f64| r.powi(3) * (5.0 / 6.0 - PI / 4.0);
    let foot = 2.0 * PI * (8.0 * corner(3.0) + moment(3.0));
    let top = 2.0 * PI * (8.0 * corner(2.0) - moment(2.0));
    let sharp = 48000.0 + PI * 64.0 * 15.0;
    near(part_volume(&s), sharp + foot - top);
}

#[test]
fn a_chamfer_goes_on_without_what_fails() {
    let (mut s, plate) = plate(10.0);
    let along = [
        v3(60.0, 0.0, 10.0),
        v3(60.0, 0.0, 0.0),
        v3(60.0, 40.0, 10.0),
    ];
    let cuts = chamfer(&mut s, &along, 4.0).unwrap();
    near(part_volume(&s), 48000.0 - 3.0 * 120.0 * 8.0);
    set_height(&mut s, plate, 7.0);
    assert_eq!(s.cx.build.error(cuts), Some(LEFT));
    near(part_volume(&s), 33600.0 - 2.0 * 120.0 * 8.0);
}
