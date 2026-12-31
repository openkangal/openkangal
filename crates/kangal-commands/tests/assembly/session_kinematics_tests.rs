// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mechanisms of a product (docs/design/kinematics.md): a slider-crank, a
//! gear pair and a rotor on an eccentric with a 3:2 gear, joined by picks
//! in the view and moved by the simulation; joints from constraints, the
//! analysis, Keep Position, undo, save and open.

use super::constraint_tests::{constrain, cylinder, face, pick, plane};
use crate::asm_constraint::{element_of_sub, Element, Member};
use crate::asm_journal::ProductStep;
use crate::command::FieldValue;
use crate::common::products::{circle, insert, pad, rectangle, Disk};
use crate::doc::{Document, FeatureId};
use crate::kinematics::{JointKind, Motion};
use crate::naming::SubRef;
use crate::product::{component_of, view_id, ComponentId, Placement, Product};
use crate::session::Session;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

pub(super) type Make = Box<dyn Fn(&mut Session)>;

/// A product of one instance of each part, at the places given, the first
/// one fixed.
pub(super) fn product(parts: Vec<(&str, DVec3, Make)>) -> (Workspace, Vec<ComponentId>) {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    let mut files = Vec::new();
    for (name, _, make) in &parts {
        ws.new_document();
        make(&mut ws);
        files.push(format!("/work/{name}.kpart"));
        disk.save_as.push(format!("/work/{name}.kpart"));
        assert!(ws.run("save"));
        disk.serve(&mut ws);
    }
    assert!(ws.run("new_product"));
    let doc = ws.active_document().unwrap();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    assert_eq!(insert(&mut ws, &disk, &files), parts.len());
    let ids: Vec<ComponentId> = ws.components(doc).iter().map(|c| c.id).collect();
    let components = ids
        .iter()
        .zip(&parts)
        .map(|(c, (_, at, _))| Member {
            component: *c,
            at: Placement::translation(*at),
        })
        .collect();
    ws.apply_product_step(&ProductStep::Place { components })
        .expect("placed");
    ws.sync_products();
    ws.click_empty();
    ws.click(view_id(ids[0], 0), false);
    assert!(ws.run("asm_fix"));
    ws.click_empty();
    (ws, ids)
}

/// A bar of thickness 5 with holes of the radii given at points of y = 0.
pub(super) fn bar(from: f64, to: f64, half: f64, holes: Vec<(f64, f64)>) -> Make {
    Box::new(move |s| {
        let holes = holes.clone();
        pad(
            s,
            false,
            move |s: &mut Session| {
                rectangle(DVec2::new(from, -half), DVec2::new(to, half))(s);
                for (x, r) in holes {
                    circle(DVec2::new(x, 0.0), r)(s);
                }
            },
            5.0,
        );
    })
}

/// A disc of thickness 5 with a hole in its middle and a key on top.
pub(super) fn wheel(radius: f64, hole: f64) -> Make {
    Box::new(move |s| {
        pad(
            s,
            false,
            |s: &mut Session| {
                circle(DVec2::ZERO, radius)(s);
                circle(DVec2::ZERO, hole)(s);
            },
            5.0,
        );
        let key = rectangle(DVec2::new(hole + 2.0, -2.0), DVec2::new(radius - 2.0, 2.0));
        pad(s, true, key, 3.0);
    })
}

pub(super) fn p(ws: &Workspace) -> &Product {
    ws.cx.doc.product().unwrap()
}

pub(super) fn origin(ws: &Workspace, c: ComponentId) -> DVec3 {
    p(ws).world(c).unwrap().translation
}

/// The angle of the x axis of component `c` in the xy plane.
pub(super) fn angle(ws: &Workspace, c: ComponentId) -> f64 {
    let d = p(ws).world(c).unwrap().direction(DVec3::X);
    d.y.atan2(d.x)
}

/// `a` within half a turn.
fn wrapped(a: f64) -> f64 {
    (a + PI).rem_euclid(TAU) - PI
}

/// The straight edge of component `c` along x through (y, z).
pub(super) fn edge(ws: &Workspace, c: ComponentId, y: f64, z: f64) -> (FeatureId, SubRef) {
    for s in ws.cx.build.shapes.iter() {
        if component_of(s.feature) != c {
            continue;
        }
        for i in 0..s.solid.edges.len() {
            if let Some(Element::Line { origin, dir }) = element_of_sub(s, SubRef::Edge(i)) {
                if dir.x.abs() > 0.999 && (origin.y - y).hypot(origin.z - z) < 1e-9 {
                    return (s.feature, SubRef::Edge(i));
                }
            }
        }
    }
    panic!("no such edge on component {c}");
}

pub(super) fn drive(selected: usize) -> (&'static str, FieldValue) {
    let choice = FieldValue::Choice {
        options: &[],
        selected,
    };
    ("f_kin_drive", choice)
}

/// Joint command `id` with its boxes filled in order, then `set`, then OK.
pub(super) fn join(
    ws: &mut Workspace,
    id: &str,
    picks: &[(FeatureId, SubRef)],
    set: &[(&'static str, FieldValue)],
) {
    ws.click_empty();
    assert!(ws.run(id));
    assert_eq!(ws.active_id(), Some(id), "opens with nothing selected");
    for at in picks {
        pick(ws, *at);
    }
    for (k, v) in set {
        ws.set_field(k, *v);
    }
    ws.ok();
    assert!(ws.error.is_none(), "{id}: {:?}", ws.error);
    ws.sync_products();
}

/// A revolute joint of `a` and `b` about the holes of radius `r` at `at`,
/// between the plane of `a` up at `za` and that of `b` down at `zb`.
pub(super) fn hinge(
    ws: &mut Workspace,
    (a, za): (ComponentId, f64),
    (b, zb): (ComponentId, f64),
    (r, x): (f64, f64),
    set: &[(&'static str, FieldValue)],
) {
    let picks = [
        face(ws, a, cylinder(r, x, 0.0)),
        face(ws, b, cylinder(r, x, 0.0)),
        face(ws, a, plane(DVec3::Z, za)),
        face(ws, b, plane(-DVec3::Z, zb)),
    ];
    join(ws, "kin_revolute", &picks, set);
}

/// Moves the slider of the open simulation to `to` (radians or mm).
pub(super) fn slide(ws: &mut Workspace, to: f64) {
    let Some(FieldValue::Slider { min, max, unit, .. }) = row(ws, "f_kin_value") else {
        panic!("a slider");
    };
    let value = FieldValue::Slider {
        value: to,
        min,
        max,
        unit,
    };
    ws.set_field("f_kin_value", value);
    assert!(ws.error.is_none(), "{:?}", ws.error);
}

pub(super) fn row(ws: &Workspace, key: &str) -> Option<FieldValue> {
    ws.dialog()?.iter().find(|f| f.key == key).map(|f| f.value)
}

pub(super) fn value(ws: &Workspace) -> f64 {
    match row(ws, "f_kin_value") {
        Some(FieldValue::Slider { value, .. }) => value,
        other => panic!("{other:?}"),
    }
}

/// What Mechanism Analysis says is to be done.
pub(super) fn lacks(ws: &mut Workspace) -> Vec<&'static str> {
    assert!(ws.run("kin_analysis"), "{:?}", ws.error);
    let out = ws.list_rows("f_kin_lacks").iter().map(|r| r.key).collect();
    ws.ok();
    out
}

/// Frame, crank of 30, rod of 100 and piston; the crank driven.
pub(super) fn slider_crank() -> (Workspace, Vec<ComponentId>) {
    slider_crank_of(&|part| part)
}

/// The same with each part made by what `with` makes of it.
pub(super) fn slider_crank_of(with: &dyn Fn(Make) -> Make) -> (Workspace, Vec<ComponentId>) {
    let mut parts = vec![
        (
            "Frame",
            DVec3::ZERO,
            bar(-50.0, 200.0, 20.0, vec![(0.0, 5.0)]),
        ),
        (
            "Crank",
            DVec3::new(0.0, 0.0, 5.0),
            bar(-10.0, 40.0, 10.0, vec![(0.0, 5.0), (30.0, 4.0)]),
        ),
        (
            "Rod",
            DVec3::new(30.0, 0.0, 10.0),
            bar(-10.0, 110.0, 8.0, vec![(0.0, 4.0), (100.0, 4.0)]),
        ),
        (
            "Piston",
            DVec3::new(130.0, 0.0, 5.0),
            bar(-20.0, 20.0, 20.0, vec![(0.0, 4.0)]),
        ),
    ];
    for part in &mut parts {
        let made = std::mem::replace(&mut part.2, Box::new(|_| ()));
        part.2 = with(made);
    }
    let (mut ws, c) = product(parts);
    let s = &mut ws;
    hinge(s, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[drive(1)]);
    hinge(s, (c[1], 10.0), (c[2], 10.0), (4.0, 30.0), &[]);
    hinge(s, (c[3], 10.0), (c[2], 10.0), (4.0, 130.0), &[]);
    let picks = [
        edge(s, c[0], -20.0, 5.0),
        edge(s, c[3], -20.0, 5.0),
        face(s, c[0], plane(DVec3::Z, 5.0)),
        face(s, c[3], plane(-DVec3::Z, 5.0)),
    ];
    join(s, "kin_prismatic", &picks, &[]);
    (ws, c)
}

#[test]
fn a_slider_crank_follows_its_formula_and_leaves_the_product_as_it_was() {
    let (mut ws, c) = slider_crank();
    assert_eq!(p(&ws).mechanisms.len(), 1, "every joint in one mechanism");
    let m = &p(&ws).mechanisms[0];
    let names: Vec<&str> = m.joints.iter().map(|j| j.name.as_str()).collect();
    assert_eq!(
        names,
        ["Revolute.1", "Revolute.2", "Revolute.3", "Prismatic.1"]
    );
    assert_eq!(m.fixed, Some(c[0]), "held by a Fix");
    assert_eq!(lacks(&mut ws), Vec::<&str>::new());
    let before = p(&ws).clone();
    let depth = ws.cx.doc.undo_depth();

    ws.click_empty();
    assert!(ws.run("kin_simulation"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
    for k in 1..=24 {
        let phi = TAU * f64::from(k) / 24.0;
        slide(&mut ws, phi);
        assert!((value(&ws) - phi).abs() < 1e-12);
        let want = 30.0 * phi.cos() + (1e4 - (30.0 * phi.sin()).powi(2)).sqrt();
        let at = origin(&ws, c[3]);
        assert!(
            (at - DVec3::new(want, 0.0, 5.0)).length() < 1e-6,
            "{at} at {phi}"
        );
    }
    assert_eq!(p(&ws).constraints, before.constraints);
    // Closed: everything is where it was, without an undo step.
    ws.ok();
    ws.sync_products();
    assert_eq!(*p(&ws), before);
    assert_eq!(ws.cx.doc.undo_depth(), depth);

    // Back and forth: from near the end it turns round; the row is kept.
    let way = |ws: &mut Workspace, selected| {
        let options = &["kin_play_once", "kin_play_again", "kin_play_to_and_fro"];
        ws.set_field("f_kin_way", FieldValue::Choice { options, selected });
    };
    assert!(ws.run("kin_simulation"));
    way(&mut ws, 2);
    slide(&mut ws, TAU - 0.1);
    ws.press("f_kin_play");
    assert!(ws.tick(0.5));
    assert!((value(&ws) - TAU).abs() < 1e-9, "at the end");
    assert!(ws.tick(0.5));
    assert!(
        (value(&ws) - 5.0 / 6.0 * TAU).abs() < 1e-9,
        "on its way back"
    );
    ws.ok();
    assert!(ws.run("kin_simulation"));
    assert!(matches!(
        row(&ws, "f_kin_way"),
        Some(FieldValue::Choice { selected: 2, .. })
    ));
    way(&mut ws, 0);
    ws.ok();

    // Played: 720 degrees in 6 seconds; paused, stepped and kept.
    assert!(ws.run("kin_simulation"));
    ws.press("f_kin_play");
    for _ in 0..10 {
        assert!(ws.tick(0.1));
    }
    assert!((value(&ws) - TAU / 3.0).abs() < 1e-9, "{}", value(&ws));
    ws.press("f_kin_pause");
    assert!(!ws.tick(0.1));
    ws.press("f_kin_forward");
    let kept = value(&ws);
    assert!((kept - TAU / 3.0 - 2.0 * TAU / 36.0).abs() < 1e-9);
    ws.press("f_kin_keep");
    let place = origin(&ws, c[3]);
    slide(&mut ws, 0.0);
    ws.press("f_kin_reset");
    assert!(
        (value(&ws) - kept).abs() < 1e-9,
        "back to the position kept"
    );
    slide(&mut ws, 1.0);
    ws.cancel();
    ws.sync_products();
    assert!((origin(&ws, c[3]) - place).length() < 1e-9);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    // Update has nothing to move, and undo takes the position back.
    assert!(!ws.needs_update());
    assert!(ws.run("undo"));
    assert_eq!(*p(&ws), before);
}

/// Frame, a pinion of 20 teeth and a wheel of 50.
pub(super) fn gear_pair() -> (Workspace, Vec<ComponentId>) {
    gear_pair_of(&|part| part)
}

/// The same with each part made by what `with` makes of it.
pub(super) fn gear_pair_of(with: &dyn Fn(Make) -> Make) -> (Workspace, Vec<ComponentId>) {
    let (mut ws, c) = product(vec![
        (
            "Frame",
            DVec3::ZERO,
            with(bar(-30.0, 130.0, 20.0, vec![(0.0, 5.0), (70.0, 6.0)])),
        ),
        ("Pinion", DVec3::new(0.0, 0.0, 5.0), with(wheel(20.0, 5.0))),
        ("Wheel", DVec3::new(70.0, 0.0, 5.0), with(wheel(50.0, 6.0))),
    ]);
    hinge(&mut ws, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[drive(1)]);
    hinge(&mut ws, (c[0], 5.0), (c[2], 5.0), (6.0, 70.0), &[]);
    let teeth = [
        ("f_kin_teeth_1", FieldValue::Number(20.0)),
        ("f_kin_teeth_2", FieldValue::Number(50.0)),
    ];
    join(&mut ws, "kin_gear", &[], &teeth);
    (ws, c)
}

#[test]
fn a_gear_pair_turns_by_its_teeth_and_edits_undo() {
    let (mut ws, c) = gear_pair();
    let made = p(&ws).clone();
    assert_eq!(lacks(&mut ws), Vec::<&str>::new());
    assert!(ws.run("kin_simulation"), "{:?}", ws.error);
    slide(&mut ws, 1.0);
    let way = angle(&ws, c[1]).signum();
    assert!((angle(&ws, c[1]) - way).abs() < 1e-9);
    assert!((angle(&ws, c[2]) + way * 0.4).abs() < 1e-9, "the other way");
    slide(&mut ws, TAU);
    assert!(angle(&ws, c[1]).abs() < 1e-8);
    assert!((wrapped(angle(&ws, c[2]) + way * TAU * 0.4)).abs() < 1e-8);
    // The position kept counts the whole turn: the wheels still mesh.
    ws.press("f_kin_keep");
    ws.ok();
    ws.sync_products();
    assert!(ws.run("kin_simulation"));
    assert!((value(&ws) - TAU).abs() < 1e-8, "{}", value(&ws));
    slide(&mut ws, 0.0);
    assert!(angle(&ws, c[2]).abs() < 1e-8);
    ws.ok();
    ws.sync_products();

    // Saved and read again, nothing is lost.
    let text = ws.document_text();
    let read = Document::read(&text).expect("reads");
    assert_eq!(read.product().unwrap().mechanisms, p(&ws).mechanisms);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(
        crate::test_support::product_schema_errors(&file),
        Vec::<String>::new()
    );

    // A wheel of 40 teeth, by a double-click on the gear in the tree.
    let gear = p(&ws).mechanisms[0].joints[2].id;
    ws.click(crate::product::constraint_item(gear), false);
    assert!(ws.run("kin_joint_edit"));
    ws.set_field("f_kin_teeth_2", FieldValue::Number(40.0));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let sizes = |ws: &Workspace| match p(ws).mechanisms[0].joints[2].kind {
        JointKind::Gear { sizes, .. } => sizes,
        other => panic!("{other:?}"),
    };
    assert_eq!(sizes(&ws), [20.0, 40.0]);
    assert!(ws.run("undo"));
    assert_eq!(sizes(&ws), [20.0, 50.0]);
    assert!(ws.run("redo"));
    assert_eq!(sizes(&ws), [20.0, 40.0]);
    assert!(ws.run("undo"));
    assert!(ws.run("undo"), "the position kept");
    assert_eq!(*p(&ws), made);

    // A revolute joint deleted in the tree takes the gear with it.
    let first = p(&ws).mechanisms[0].joints[0].id;
    ws.click(crate::product::constraint_item(first), false);
    assert!(ws.enabled("delete") && ws.run("delete"));
    let left: Vec<&str> = p(&ws).mechanisms[0]
        .joints
        .iter()
        .map(|j| j.name.as_str())
        .collect();
    assert_eq!(left, ["Revolute.2"]);
    assert_eq!(p(&ws).constraints, made.constraints);
}

#[test]
fn a_rotor_with_a_three_to_two_gear_keeps_its_tips_on_the_epitrochoid() {
    // A rotary engine: the rotor turns on the shaft's eccentric, 15 off
    // its axis, its ring gear of 30 teeth on the housing's gear of 20.
    let (e, tip) = (15.0, 105.0);
    let shaft: Make = Box::new(|s| {
        pad(s, false, circle(DVec2::ZERO, 5.0), 5.0);
        pad(s, true, circle(DVec2::new(15.0, 0.0), 30.0), 5.0);
    });
    let rotor: Make = Box::new(move |s| {
        pad(
            s,
            false,
            |s: &mut Session| {
                circle(DVec2::ZERO, 110.0)(s);
                circle(DVec2::ZERO, 30.0)(s);
                // The apex seals.
                for k in 0..3 {
                    let a = TAU * f64::from(k) / 3.0;
                    circle(DVec2::new(tip * a.cos(), tip * a.sin()), 2.0)(s);
                }
            },
            5.0,
        );
    });
    let (mut ws, c) = product(vec![
        (
            "Housing",
            DVec3::ZERO,
            bar(-150.0, 150.0, 130.0, vec![(0.0, 5.0)]),
        ),
        ("Shaft", DVec3::ZERO, shaft),
        ("Rotor", DVec3::new(e, 0.0, 5.0), rotor),
    ]);
    let s = &mut ws;
    let picks = [
        face(s, c[0], cylinder(5.0, 0.0, 0.0)),
        face(s, c[1], cylinder(5.0, 0.0, 0.0)),
        face(s, c[0], plane(-DVec3::Z, 0.0)),
        face(s, c[1], plane(-DVec3::Z, 0.0)),
    ];
    join(s, "kin_revolute", &picks, &[drive(1)]);
    let picks = [
        face(s, c[1], cylinder(30.0, e, 0.0)),
        face(s, c[2], cylinder(30.0, e, 0.0)),
        face(s, c[1], plane(DVec3::Z, 10.0)),
        face(s, c[2], plane(DVec3::Z, 10.0)),
    ];
    join(s, "kin_revolute", &picks, &[]);
    let internal = FieldValue::Choice {
        options: &[],
        selected: 1,
    };
    let gear = [
        ("f_kin_teeth_1", FieldValue::Number(20.0)),
        ("f_kin_teeth_2", FieldValue::Number(30.0)),
        ("f_kin_mesh", internal),
    ];
    join(s, "kin_gear", &[], &gear);
    assert_eq!(lacks(s), Vec::<&str>::new());
    assert!(s.run("kin_simulation"));
    assert_eq!(s.notice, None);
    slide(s, 0.1);
    let way = angle(s, c[1]).signum();
    for k in 1..=24 {
        let phi = way * TAU * f64::from(k) / 24.0;
        slide(s, way * phi);
        let at = p(s).world(c[2]).unwrap();
        for seal in 0..3 {
            let a = TAU * f64::from(seal) / 3.0;
            let here = at.point(DVec3::new(tip * a.cos(), tip * a.sin(), 0.0));
            let t = phi / 3.0 + a;
            let want = DVec2::new(
                e * (3.0 * t).cos() + tip * t.cos(),
                e * (3.0 * t).sin() + tip * t.sin(),
            );
            assert!((here.truncate() - want).length() < 1e-6, "{here} at {phi}");
        }
    }
    let turned = angle(s, c[2]);
    assert!((turned - way * TAU / 3.0).abs() < 1e-8, "a third: {turned}");
}

#[test]
fn joints_come_from_the_constraints_two_parts_have() {
    let (mut ws, c) = product(vec![
        (
            "Frame",
            DVec3::ZERO,
            bar(-30.0, 130.0, 20.0, vec![(0.0, 5.0)]),
        ),
        ("Knob", DVec3::new(0.0, 0.0, 5.0), wheel(20.0, 5.0)),
        (
            "Slide",
            DVec3::new(70.0, 0.0, 5.0),
            bar(-10.0, 10.0, 20.0, vec![]),
        ),
    ]);
    let s = &mut ws;
    let (a, b) = (
        face(s, c[1], cylinder(5.0, 0.0, 0.0)),
        face(s, c[0], cylinder(5.0, 0.0, 0.0)),
    );
    constrain(s, "asm_coincidence", a, b, &[]);
    let top = face(s, c[0], plane(DVec3::Z, 5.0));
    let under = face(s, c[1], plane(-DVec3::Z, 5.0));
    constrain(s, "asm_contact", under, top, &[]);
    let key = face(s, c[1], plane(DVec3::Y, 2.0));
    let end = face(s, c[0], plane(DVec3::X, 130.0));
    constrain(s, "asm_angle", key, end, &[]);
    let under = face(s, c[2], plane(-DVec3::Z, 5.0));
    constrain(s, "asm_contact", under, top, &[]);
    let (side, flank) = (
        face(s, c[2], plane(DVec3::Y, 20.0)),
        face(s, c[0], plane(DVec3::Y, 20.0)),
    );
    constrain(s, "asm_coincidence", side, flank, &[]);
    let near_end = face(s, c[2], plane(DVec3::X, 80.0));
    constrain(s, "asm_offset", near_end, end, &[]);
    s.click_empty();
    assert!(s.run("asm_update"));
    s.sync_products();
    let constraints = p(s).constraints.clone();

    s.click_empty();
    assert!(s.run("kin_from_constraints"));
    assert!(s.notice.is_none(), "{:?}", s.notice);
    assert_eq!(p(s).constraints, constraints);
    let m = &p(s).mechanisms[0];
    let got: Vec<_> = m
        .joints
        .iter()
        .map(|j| (j.kind, j.parts.clone(), j.command.map(|d| d.motion)))
        .collect();
    assert_eq!(
        got,
        [
            (JointKind::Revolute, vec![c[0], c[1]], Some(Motion::Angle)),
            (JointKind::Prismatic, vec![c[0], c[2]], Some(Motion::Length)),
        ]
    );
    assert_eq!(lacks(s), Vec::<&str>::new());

    // The slide moved by 25 and the knob by a radian, and kept: the Offset
    // and the Angle follow, so that Update leaves them there.
    s.click_empty();
    assert!(s.run("kin_simulation"));
    assert_eq!(s.notice, None);
    slide(s, 1.0);
    let second = FieldValue::List {
        rows: 2,
        selected: Some(1),
    };
    s.set_field("f_kin_commands", second);
    slide(s, 25.0);
    s.press("f_kin_keep");
    s.ok();
    s.sync_products();
    assert!((angle(s, c[1]).abs() - 1.0).abs() < 1e-9);
    assert!(((origin(s, c[2]).x - 70.0).abs() - 25.0).abs() < 1e-9);
    assert!(!s.needs_update());
    assert_ne!(p(s).constraints, constraints);
    // A second conversion finds nothing new.
    s.click_empty();
    s.run("kin_from_constraints");
    assert_eq!(s.notice.take(), Some("err_kin_none_made"));
}

#[test]
fn a_rigid_joint_carries_a_part_along() {
    let (mut ws, c) = product(vec![
        (
            "Frame",
            DVec3::ZERO,
            bar(-30.0, 60.0, 20.0, vec![(0.0, 5.0)]),
        ),
        ("Knob", DVec3::new(0.0, 0.0, 5.0), wheel(20.0, 5.0)),
        (
            "Handle",
            DVec3::new(12.0, 0.0, 13.0),
            bar(-4.0, 4.0, 2.0, vec![]),
        ),
    ]);
    let s = &mut ws;
    hinge(s, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[drive(1)]);
    s.click_empty();
    assert!(s.run("kin_rigid"));
    // The same part on both sides is refused.
    s.click(view_id(c[1], 0), false);
    s.click(view_id(c[1], 0), false);
    assert_eq!(s.error, Some("err_kin_same_part"));
    s.click(view_id(c[2], 0), false);
    s.ok();
    assert!(s.error.is_none(), "{:?}", s.error);
    s.sync_products();
    // Another fixed part chosen, and back.
    s.click_empty();
    assert!(s.run("kin_fixed"));
    s.click(view_id(c[1], 0), false);
    s.ok();
    assert_eq!(p(s).mechanisms[0].fixed, Some(c[1]));
    assert!(s.run("undo"));
    assert_eq!(p(s).mechanisms[0].fixed, Some(c[0]));

    s.click_empty();
    assert!(s.run("kin_simulation"));
    assert_eq!(s.notice, None);
    slide(s, PI / 2.0);
    let at = origin(s, c[2]);
    assert!(
        (at.x.abs() < 1e-8) && ((at.y.abs() - 12.0).abs() < 1e-8),
        "{at}"
    );
    assert!((angle(s, c[2]) - angle(s, c[1])).abs() < 1e-8);
    s.cancel();
    s.sync_products();
    // The handle removed: its joint goes too.
    s.click_empty();
    s.click(view_id(c[2], 0), false);
    assert!(s.run("delete"));
    assert_eq!(p(s).mechanisms[0].joints.len(), 1);
}

#[test]
fn the_analysis_says_what_a_mechanism_lacks() {
    let (mut ws, c) = product(vec![
        (
            "Frame",
            DVec3::ZERO,
            bar(-30.0, 60.0, 20.0, vec![(0.0, 5.0)]),
        ),
        ("Knob", DVec3::new(0.0, 0.0, 5.0), wheel(20.0, 5.0)),
    ]);
    let s = &mut ws;
    s.run("kin_analysis");
    assert_eq!(s.notice.take(), Some("err_kin_no_mechanism"));
    s.click_empty();
    assert!(s.run("kin_mechanism"));
    assert_eq!(lacks(s), ["kin_lack_joints"]);
    hinge(s, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[]);
    assert_eq!(p(s).mechanisms.len(), 1, "the joint went into it");
    assert_eq!(lacks(s), ["kin_lack_command"]);
    s.run("kin_simulation");
    assert_eq!(s.notice.take(), Some("err_kin_not_ready"));
    // Its plane constraint deactivated: the joint would slide too.
    let plane_constraint = p(s).mechanisms[0].joints[0].constraints[1];
    s.click(crate::product::constraint_item(plane_constraint), false);
    assert!(s.run("asm_constraint_toggle"));
    s.click_empty();
    assert!(lacks(s).contains(&"kin_lack_joint"));
    let rows = s.product_tree();
    let joint = rows.iter().find(|r| r.text.starts_with("Revolute.1"));
    assert!(joint.is_some_and(|r| r.problem.is_some()));
}

fn sample() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kangal-core/tests/samples/gear_pair.kproduct")
}

#[test]
fn the_sample_keeps_its_gear_pair() {
    let text = std::fs::read_to_string(sample()).expect("the sample");
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["version"], crate::product::FORMAT_VERSION);
    let doc = Document::read(&text).expect("reads");
    let m = &doc.product().unwrap().mechanisms[0];
    assert_eq!(m.joints[0].command.map(|d| d.motion), Some(Motion::Angle));
    let JointKind::Gear {
        first,
        second,
        sizes,
        internal,
        ..
    } = m.joints[2].kind
    else {
        panic!("a gear");
    };
    assert_eq!((first, second), (m.joints[0].id, m.joints[1].id));
    assert_eq!((sizes, internal), ([20.0, 50.0], false));
    // Written back, nothing is lost.
    let again: serde_json::Value =
        serde_json::from_str(&crate::product::to_json_at(&doc, None)).unwrap();
    assert_eq!(
        again["document"]["mechanisms"],
        file["document"]["mechanisms"]
    );
}
