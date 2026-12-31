// SPDX-License-Identifier: AGPL-3.0-or-later
//! All edges between two features (docs/design/fillet-options.md): a plate
//! with bosses whose feet are rounded or chamfered by asking for them, not
//! by picking them.

use crate::doc::{Between, ChamferObject, FeatureId, FeatureKind};
use crate::parts::*;
use crate::session::Session;
use crate::sketch::SketchEntity;
use std::f64::consts::PI;

const PLATE: f64 = 120.0 * 40.0 * 10.0;

/// What the round `r` adds at the foot of a boss of radius `b`: the corner
/// between a square of side r and its quarter circle, of area r²(1 - π/4)
/// and first moment r³(5/6 - π/4) about the wall, turned about the axis.
fn foot(b: f64, r: f64) -> f64 {
    2.0 * PI * (b * r * r * (1.0 - PI / 4.0) + r.powi(3) * (5.0 / 6.0 - PI / 4.0))
}

fn boss(b: f64) -> f64 {
    PI * b * b * 15.0
}

/// A plate 120 x 40 x 10 and a sketch of one boss of radius 8 on it, padded
/// 15 high.
fn plate_with_boss() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(120.0, 40.0));
    let outline = exit(&mut s);
    let plate = pad(&mut s, outline, 10.0);
    sketch_on_face(&mut s, v3(60.0, 20.0, 10.0));
    let at = at(&s, v3(20.0, 20.0, 10.0));
    circle(&mut s, at, 8.0);
    let sketch = exit(&mut s);
    let boss = pad(&mut s, sketch, 15.0);
    s.click_empty();
    (s, plate, boss)
}

fn part_volume(s: &Session) -> f64 {
    let body = id(s, "PartBody");
    assert_valid(s, body);
    volume(s, body)
}

fn near(got: f64, expected: f64) {
    assert!(rel_close(got, expected, 1e-6), "{got} vs {expected}");
}

/// The dialog `command` with the pair in its box, picked in the tree.
fn asked(s: &mut Session, command: &str, one: FeatureId, other: FeatureId) {
    s.click_empty();
    run(s, command);
    activate_box(s, "f_between");
    assert_eq!(s.prompt(), crate::i18n::tr(s.lang, "prompt_between_first"));
    s.click(one, false);
    assert_eq!(s.prompt(), crate::i18n::tr(s.lang, "prompt_between_second"));
    s.click(other, false);
}

fn objects(s: &Session, feature: FeatureId) -> Vec<ChamferObject> {
    let kind = &s.cx.doc.feature(feature).unwrap().kind;
    kind.dress_up_objects().to_vec()
}

#[test]
fn bosses_added_later_are_rounded_too() {
    let (mut s, plate, first) = plate_with_boss();
    asked(&mut s, "edge_fillet", first, plate);
    length(&mut s, "f_fillet_radius", 2.0);
    ok(&mut s, "fillet");
    let fillet = last(&s);
    let pair = Between::new(plate, first).unwrap();
    assert_eq!(objects(&s, fillet), [ChamferObject::Between(pair)]);
    near(part_volume(&s), PLATE + boss(8.0) + foot(8.0, 2.0));

    // Two more bosses in the same sketch.
    let sketch = s.cx.doc.feature(first).unwrap().kind.profile_sketch();
    let sketch = sketch.unwrap();
    let drawn = &s.cx.doc.sketch(sketch).unwrap().elements;
    let center = drawn.iter().find_map(|e| match &e.curve {
        SketchEntity::Circle { center, .. } => Some(*center),
        _ => None,
    });
    let center = center.expect("the boss is a circle");
    s.cx.doc.checkpoint();
    for (x, r) in [(40.0, 6.0), (80.0, 10.0)] {
        let circle = SketchEntity::Circle {
            center: center + v2(x, 0.0),
            radius: r,
        };
        s.cx.doc.sketch_mut(sketch).unwrap().add(circle);
    }
    s.refresh();
    assert_eq!(errors(&s), []);
    let all = [8.0, 6.0, 10.0].map(|b| boss(b) + foot(b, 2.0));
    near(part_volume(&s), PLATE + all.iter().sum::<f64>());
    near(part_volume(&reopen(&s)), PLATE + all.iter().sum::<f64>());
}

#[test]
fn feet_are_chamfered_and_the_pair_is_picked_by_faces() {
    let (mut s, _, _) = plate_with_boss();
    run(&mut s, "edge_chamfer");
    activate_box(&mut s, "f_between");
    // The wall of the boss and the top of the plate.
    click_face(&mut s, v3(28.0, 20.0, 18.0), false);
    click_face(&mut s, v3(100.0, 10.0, 10.0), false);
    length(&mut s, "f_chamfer_length1", 3.0);
    ok(&mut s, "chamfer");
    // A triangle of legs 3 whose centroid lies 1 off the wall.
    let ring = 2.0 * PI * (8.0 + 1.0) * 4.5;
    near(part_volume(&s), PLATE + boss(8.0) + ring);
}

#[test]
fn the_same_two_again_take_the_pair_out() {
    let (mut s, plate, first) = plate_with_boss();
    asked(&mut s, "edge_fillet", first, plate);
    assert!(slot(&s, "f_fillet_objects").is_some());
    s.click(plate, false);
    s.click(first, false);
    assert_eq!(slot(&s, "f_fillet_objects"), None);
    // One feature twice is no pair and lets it go.
    s.click(plate, false);
    s.click(plate, false);
    assert_eq!(slot(&s, "f_between"), None);
    assert_eq!(slot(&s, "f_fillet_objects"), None);
}

/// The copies of a pattern belong to the boss they are copies of.
#[test]
fn copies_of_a_boss_are_its_own() {
    let (mut s, plate, first) = plate_with_boss();
    s.click(first, false);
    run(&mut s, "rect_pattern");
    integer(&mut s, "f_pat_instances1", 3);
    length(&mut s, "f_pat_spacing1", 40.0);
    activate_box(&mut s, "f_pat_reference1");
    click_named(&mut s, "yz plane");
    ok(&mut s, "pattern");
    let bare = PLATE + 3.0 * boss(8.0);
    near(part_volume(&s), bare);
    asked(&mut s, "edge_fillet", plate, first);
    length(&mut s, "f_fillet_radius", 2.0);
    ok(&mut s, "fillet");
    near(part_volume(&s), bare + 3.0 * foot(8.0, 2.0));
}

#[test]
fn a_side_that_is_gone_is_named() {
    let (mut s, plate, first) = plate_with_boss();
    asked(&mut s, "edge_fillet", first, plate);
    length(&mut s, "f_fillet_radius", 2.0);
    ok(&mut s, "fillet");
    let fillet = last(&s);
    // The boss moves off the plate: it meets it nowhere.
    let sketch = s.cx.doc.feature(first).unwrap().kind.profile_sketch();
    s.cx.doc.checkpoint();
    for e in &mut s.cx.doc.sketch_mut(sketch.unwrap()).unwrap().elements {
        if let SketchEntity::Circle { center, .. } = &mut e.curve {
            center.x += 500.0;
        }
    }
    s.refresh();
    assert_eq!(s.cx.build.error(fillet), Some("err_between_none"));
    let why = s.cx.build.error_text(s.lang, fillet).unwrap();
    assert!(why.contains("Pad.1") && why.contains("Pad.2"), "{why}");
    assert!(s.run("undo"));
    assert_eq!(errors(&s), []);
    // Features that do not meet are refused at the pick.
    let xy = id(&s, "xy plane");
    s.click_empty();
    run(&mut s, "edge_fillet");
    activate_box(&mut s, "f_between");
    s.click(xy, false);
    assert_eq!(slot(&s, "f_between"), None);
}

/// The fillet depends on both, so neither goes without it being asked for.
#[test]
fn a_fillet_between_two_features_depends_on_both() {
    let (s, plate, first) = plate_with_boss();
    let mut doc = s.cx.doc.without_history();
    let pair = ChamferObject::Between(Between::new(plate, first).unwrap());
    let kind = FeatureKind::EdgeFillet(crate::doc::EdgeFillet::new(vec![pair]));
    let fillet = doc.add("EdgeFillet", kind);
    let kind = &doc.feature(fillet).unwrap().kind;
    let mut reads = kind.depends_on();
    reads.sort();
    assert_eq!(reads, [plate, first]);
}
