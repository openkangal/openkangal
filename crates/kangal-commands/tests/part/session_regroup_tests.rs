// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insert in New Body and Change Main Body, driven through the session like
//! a user (docs/design/features.md §12).

use crate::doc::{BooleanOp, FeatureId};
use crate::parts::*;
use crate::session::Session;

const PLATE: f64 = 100.0 * 60.0 * 10.0;
const BOSS: f64 = 30.0 * 20.0 * 15.0;

/// A plate with a filleted boss on it and a pocket through its corner.
fn plate_with_boss() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 60.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 10.0);
    sketch_on_face(&mut s, v3(50.0, 30.0, 10.0));
    rectangle(&mut s, v2(40.0, 20.0), v2(70.0, 40.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 15.0);
    fillet(&mut s, &[v3(40.0, 20.0, 18.0)], 4.0).expect("the boss is rounded");
    sketch_on_face(&mut s, v3(10.0, 10.0, 10.0));
    rectangle(&mut s, v2(0.0, 0.0), v2(20.0, 15.0));
    let sketch = exit(&mut s);
    pocket(&mut s, sketch, 4.0);
    s
}

fn part_volume(s: &Session) -> f64 {
    let part = id(s, "PartBody");
    assert_valid(s, part);
    volume(s, part)
}

fn insert(s: &mut Session, names: &[&str]) {
    s.click_empty();
    for (i, name) in names.iter().enumerate() {
        let feature = id(s, name);
        s.click(feature, i > 0);
    }
    run(s, "insert_in_new_body");
}

fn names_in(s: &Session, body: FeatureId) -> Vec<String> {
    let members = s.cx.doc.members(body);
    members.into_iter().map(|m| name(s, m)).collect()
}

#[test]
fn a_boss_with_its_fillet_goes_into_a_body_of_its_own() {
    let mut s = plate_with_boss();
    let before = part_volume(&s);
    insert(&mut s, &["Pad.2", "EdgeFillet.1"]);
    ok(&mut s, "insert in new body");
    assert_eq!(errors(&s), Vec::new());
    assert!(rel_close(part_volume(&s), before, 1e-9));
    let body = id(&s, "Body.2");
    assert_eq!(names_in(&s, body), ["Sketch.2", "Pad.2", "EdgeFillet.1"]);
    // The Assemble stands where the boss was, before the pocket.
    let part = id(&s, "PartBody");
    let order = names_in(&s, part);
    let at = |n: &str| order.iter().position(|m| m == n).unwrap();
    assert!(at("Pad.1") < at("Assemble.1") && at("Assemble.1") < at("Pocket.1"));
    // The boss is one thing now: Assemble turned into Remove leaves the
    // plate without the pocket's corner.
    let assemble = id(&s, "Assemble.1");
    assert_eq!(
        s.cx.doc.feature(assemble).unwrap().kind.boolean(),
        Some((BooleanOp::Assemble, body))
    );
    assert!(rel_close(part_volume(&reopen(&s)), before, 1e-9));
    run(&mut s, "undo");
    assert_eq!(try_id(&s, "Body.2"), None);
    assert!(rel_close(part_volume(&s), before, 1e-9));
}

#[test]
fn a_pocket_goes_into_a_body_that_removes() {
    let mut s = plate_with_boss();
    let before = part_volume(&s);
    insert(&mut s, &["Pocket.1"]);
    ok(&mut s, "insert in new body");
    assert_eq!(errors(&s), Vec::new());
    assert!(rel_close(part_volume(&s), before, 1e-9));
}

#[test]
fn a_group_that_leaves_a_feature_behind_says_which() {
    let mut s = plate_with_boss();
    insert(&mut s, &["EdgeFillet.1"]);
    s.ok();
    assert_eq!(s.error, Some("err_new_body_works_on"));
    let said = note(&s, "f_regroup_state").expect("the note says why");
    assert!(said.contains("Pad.2"), "{said}");
    // The missing one clicked, it goes.
    click_named(&mut s, "Pad.2");
    ok(&mut s, "with the pad");
}

#[test]
fn another_body_becomes_the_main_body() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(40.0, 20.0), v2(70.0, 40.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 15.0);
    let part = id(&s, "PartBody");
    run(&mut s, "insert_body");
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 60.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 10.0);
    let body = id(&s, "Body.2");
    s.click_empty();
    run(&mut s, "change_main_body");
    s.ok();
    assert_eq!(s.error, Some("err_main_body_none"));
    s.cancel();
    // A pad selected before stands for its body.
    click_named(&mut s, "Pad.2");
    run(&mut s, "change_main_body");
    ok(&mut s, "change main body");
    assert_eq!(s.cx.doc.main_body(), Some(body));
    assert!(rel_close(volume(&s, body), PLATE, 1e-9));
    assert!(rel_close(volume(&s, part), BOSS, 1e-9));
    // The former main body is operated into the new one.
    s.click(part, false);
    run(&mut s, "boolean_add");
    ok(&mut s, "add");
    assert!(rel_close(volume(&s, body), PLATE + BOSS / 3.0, 1e-9));
    // An operated body cannot be the main body.
    s.click_empty();
    run(&mut s, "change_main_body");
    s.click(part, false);
    s.ok();
    assert_eq!(s.error, Some("err_main_body_used"));
}
