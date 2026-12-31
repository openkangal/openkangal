// SPDX-License-Identifier: AGPL-3.0-or-later
//! The joints of the second round (docs/design/kinematics.md): limits that
//! stop a mechanism, a stop before a clash, threads, racks and cables,
//! joints without an axis, laws over time, a new zero and the trace of a
//! point, each against its formula.

use super::constraint_tests::{cylinder, face, pick, plane};
use super::kinematics_tests::{
    angle, bar, drive, edge, gear_pair, hinge, join, lacks, origin, p, product, row, slide,
    slider_crank, value, wheel, Make,
};
use crate::asm_constraint::{element_of_sub, Element};
use crate::command::FieldValue;
use crate::common::products::{circle, pad, rectangle};
use crate::doc::{Document, FeatureId};
use crate::naming::SubRef;
use crate::product::{component_of, constraint_item, ComponentId};
use crate::session::Session;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

/// The corner of component `c` at `at`.
pub(super) fn corner(ws: &Workspace, c: ComponentId, at: DVec3) -> (FeatureId, SubRef) {
    for s in ws.cx.build.shapes.iter() {
        let near = |v: &DVec3| v.distance(at) < 1e-9;
        if component_of(s.feature) == c {
            if let Some(i) = s.solid.vertices.iter().position(near) {
                return (s.feature, SubRef::Vertex(i));
            }
        }
    }
    panic!("no corner of component {c} at {at}");
}

/// The circular edge of component `c` about `at`.
pub(super) fn rim(ws: &Workspace, c: ComponentId, at: DVec3) -> (FeatureId, SubRef) {
    for s in ws.cx.build.shapes.iter() {
        for i in 0..s.solid.edges.len() {
            let e = element_of_sub(s, SubRef::Edge(i));
            let there =
                matches!(e, Some(Element::Line { origin, .. }) if origin.distance(at) < 1e-9);
            if component_of(s.feature) == c && there {
                return (s.feature, SubRef::Edge(i));
            }
        }
    }
    panic!("no circular edge of component {c} about {at}");
}

fn list(rows: usize, selected: Option<usize>) -> FieldValue {
    FieldValue::List { rows, selected }
}

/// Edit Joint on joint `i` of the only mechanism with `set`, then OK.
fn edit(ws: &mut Workspace, i: usize, set: &[(&'static str, FieldValue)]) {
    let id = p(ws).mechanisms[0].joints[i].id;
    ws.click_empty();
    ws.click(constraint_item(id), false);
    assert!(ws.run("kin_joint_edit"));
    for (k, v) in set {
        ws.set_field(k, *v);
    }
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
}

fn simulate(ws: &mut Workspace) {
    ws.click_empty();
    assert!(ws.run("kin_simulation"), "{:?}", ws.notice);
    assert!(ws.error.is_none(), "{:?}", ws.error);
}

fn state(ws: &Workspace) -> String {
    row(ws, "f_kin_state").map_or_else(String::new, |_| ws.field_text("f_kin_state"))
}

#[test]
fn a_joint_at_its_limit_stops_the_mechanism() {
    let (mut ws, c) = slider_crank();
    let limits = [
        ("f_kin_stop_length", FieldValue::Bool(true)),
        ("f_kin_length_lower", FieldValue::Length(-20.0)),
        ("f_kin_length_upper", FieldValue::Length(20.0)),
    ];
    edit(&mut ws, 3, &limits);
    let stops = p(&ws).mechanisms[0].joints[3].stops.clone();
    assert_eq!((stops[0].lower, stops[0].upper), (-20.0, 20.0));
    // The file keeps them.
    let read = Document::read(&ws.document_text()).expect("reads");
    assert_eq!(read.product().unwrap().mechanisms, p(&ws).mechanisms);

    simulate(&mut ws);
    // The piston 20 mm back: the triangle of crank, rod and way gives the
    // crank's angle.
    let want = ((900.0 + 110.0 * 110.0 - 1e4) / (2.0 * 30.0 * 110.0_f64)).acos();
    slide(&mut ws, PI);
    assert!((value(&ws) - want).abs() < 1e-7, "{} {want}", value(&ws));
    assert!((origin(&ws, c[3]).x - 110.0).abs() < 1e-6);
    assert_eq!(state(&ws), "Prismatic.1 is at its limit");
    // It stays there, and goes back.
    slide(&mut ws, PI);
    assert!((value(&ws) - want).abs() < 1e-6);
    slide(&mut ws, 0.0);
    assert_eq!(state(&ws), "");
    assert!((origin(&ws, c[3]).x - 130.0).abs() < 1e-9);
    // Played, it stops there too.
    ws.press("f_kin_play");
    ws.tick(3.0);
    assert!(!ws.tick(1.0), "the play has ended");
    assert!((value(&ws) - want).abs() < 1e-6);
    ws.ok();
    // A limit the wrong way round is refused.
    let id = p(&ws).mechanisms[0].joints[3].id;
    ws.click(constraint_item(id), false);
    assert!(ws.run("kin_joint_edit"));
    ws.set_field("f_kin_length_upper", FieldValue::Length(-30.0));
    ws.ok();
    assert_eq!(ws.error, Some("err_kin_limits"));
}

/// A plate with a hole at the origin and a post on it whose face looks at
/// it from y = 35.
fn plate_with_post() -> Make {
    Box::new(|s| {
        let plate = |s: &mut Session| {
            rectangle(DVec2::new(-50.0, -50.0), DVec2::new(60.0, 60.0))(s);
            circle(DVec2::ZERO, 5.0)(s);
        };
        pad(s, false, plate, 5.0);
        let post = rectangle(DVec2::new(0.0, 35.0), DVec2::new(50.0, 45.0));
        pad(s, true, post, 20.0);
    })
}

#[test]
fn a_simulation_stops_before_two_parts_run_into_each_other() {
    let (mut ws, c) = product(vec![
        ("Plate", DVec3::ZERO, plate_with_post()),
        (
            "Arm",
            DVec3::new(0.0, 0.0, 5.0),
            bar(-10.0, 40.0, 10.0, vec![(0.0, 5.0)]),
        ),
    ]);
    hinge(&mut ws, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[drive(1)]);
    simulate(&mut ws);
    // Without the stop it goes through the post.
    slide(&mut ws, PI / 2.0);
    slide(&mut ws, 0.0);
    ws.set_field("f_kin_clash", FieldValue::Bool(true));
    let way = |ws: &Workspace| value(ws).abs();
    // The corner (40, 10) meets the face y = 35 at this angle; parts that
    // cross by less than the contact band (0.4 mm) touch.
    let reach = |y: f64| (y / 40.0_f64.hypot(10.0)).asin() - (10.0_f64 / 40.0).atan();
    let turn = if angle_sign(&mut ws, c[1]) { 1.0 } else { -1.0 };
    slide(&mut ws, turn * PI / 2.0);
    let at = way(&ws);
    assert!(at > reach(35.0) - 1e-3, "{at}");
    assert!(at < reach(36.5), "{at}");
    let said = state(&ws);
    assert!(said.contains("Arm") && said.contains("Plate"), "{said}");
    assert_eq!(ws.cx.held.len(), 2, "both are shown");
    // Back it goes freely, and the other way round to the post's far side.
    slide(&mut ws, 0.0);
    assert_eq!((way(&ws), state(&ws)), (0.0, String::new()));
    assert!(ws.cx.held.is_empty());
    ws.ok();
    // The stop is kept for the next simulation.
    simulate(&mut ws);
    assert_eq!(row(&ws, "f_kin_clash"), Some(FieldValue::Bool(true)));
}

/// Whether a positive value turns `c` counter-clockwise.
fn angle_sign(ws: &mut Workspace, c: ComponentId) -> bool {
    slide(ws, 0.1);
    let way = angle(ws, c) > 0.0;
    slide(ws, 0.0);
    way
}

#[test]
fn a_nut_climbs_by_its_pitch_and_a_rack_and_a_cable_by_their_ratio() {
    let frame = || bar(-100.0, 100.0, 20.0, vec![(0.0, 5.0)]);
    let (mut ws, c) = product(vec![
        ("Bolt", DVec3::ZERO, frame()),
        ("Nut", DVec3::new(0.0, 0.0, 5.0), wheel(15.0, 5.0)),
    ]);
    let s = &mut ws;
    let picks = [
        face(s, c[0], cylinder(5.0, 0.0, 0.0)),
        face(s, c[1], cylinder(5.0, 0.0, 0.0)),
    ];
    let set = [
        ("f_kin_pitch", FieldValue::Length(2.0)),
        drive(1),
        ("f_kin_upper", FieldValue::Angle(4.0 * TAU)),
    ];
    join(s, "kin_screw", &picks, &set);
    assert_eq!(lacks(s), Vec::<&str>::new());
    simulate(s);
    slide(s, 3.25 * TAU);
    // A right-hand thread: up along z as it turns about z.
    let quarter = angle(s, c[1]);
    assert!((quarter.abs() - PI / 2.0).abs() < 1e-8, "{quarter}");
    let want = 5.0 + quarter.signum() * 2.0 * 3.25;
    assert!((origin(s, c[1]).z - want).abs() < 1e-8);
    s.ok();
    // Driven by its length, a left-hand thread turns the other way.
    s.sync_products();
    let set = [
        ("f_kin_pitch", FieldValue::Length(-2.0)),
        drive(2),
        ("f_kin_upper", FieldValue::Length(10.0)),
    ];
    edit(s, 0, &set);
    simulate(s);
    slide(s, 0.5);
    let up = origin(s, c[1]).z - 5.0;
    assert!((up.abs() - 0.5).abs() < 1e-9);
    assert!((angle(s, c[1]) + up.signum() * PI / 2.0).abs() < 1e-8);
    s.ok();

    let (mut ws, c) = product(vec![
        ("Frame", DVec3::ZERO, frame()),
        ("Pinion", DVec3::new(0.0, 0.0, 5.0), wheel(20.0, 5.0)),
        (
            "Rack",
            DVec3::new(0.0, 25.0, 5.0),
            bar(-60.0, 60.0, 5.0, vec![]),
        ),
        (
            "Weight",
            DVec3::new(0.0, -25.0, 5.0),
            bar(-20.0, 20.0, 5.0, vec![]),
        ),
    ]);
    let s = &mut ws;
    hinge(s, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[drive(1)]);
    for (part, y) in [(c[2], 20.0), (c[3], -20.0)] {
        let picks = [
            edge(s, c[0], y, 5.0),
            edge(s, part, y, 5.0),
            face(s, c[0], plane(DVec3::Z, 5.0)),
            face(s, part, plane(-DVec3::Z, 5.0)),
        ];
        join(s, "kin_prismatic", &picks, &[]);
    }
    // Two prismatic joints could be the rack: the list stands open, the hint
    // says so and OK is refused until one is chosen.
    s.click_empty();
    assert!(s.run("kin_rack"));
    assert_eq!(row(s, "f_kin_pinion"), Some(list(1, Some(0))));
    assert_eq!(row(s, "f_kin_rack"), Some(list(2, None)));
    assert_eq!(
        s.prompt(),
        "Choose the prismatic joint of the rack in its list, then OK"
    );
    s.ok();
    assert_eq!(s.error, Some("err_kin_rack_two"));
    assert_eq!(s.active_id(), Some("kin_rack"), "the window stays");
    s.set_field("f_kin_rack", list(2, Some(0)));
    assert!(s.prompt().starts_with("Choose the joints of the pinion"));
    s.set_field("f_kin_travel", FieldValue::Length(40.0 * PI));
    s.ok();
    assert!(s.error.is_none(), "{:?}", s.error);
    s.sync_products();
    let ratio = [("f_kin_ratio", FieldValue::Number(-0.5))];
    join(s, "kin_cable", &[], &ratio);
    assert_eq!(lacks(s), Vec::<&str>::new());
    simulate(s);
    for turn in [0.4, 2.0, -1.0] {
        slide(s, turn);
        let (rack, weight) = (origin(s, c[2]).x, origin(s, c[3]).x);
        println!("turn {turn}: rack {rack}, weight {weight}");
        assert!((rack.abs() - 20.0 * turn.abs()).abs() < 1e-7, "{rack}");
        assert!((weight + 0.5 * rack).abs() < 1e-7, "{weight} {rack}");
    }
    s.ok();
    // The rack deleted, its couples go with it.
    let rack = p(s).mechanisms[0].joints[1].id;
    s.click(constraint_item(rack), false);
    assert!(s.run("delete"));
    assert_eq!(p(s).mechanisms[0].joints.len(), 2);
}

/// The degrees of freedom Mechanism Analysis reads.
fn freedoms(ws: &mut Workspace) -> usize {
    assert!(ws.run("kin_analysis"));
    let found = match row(ws, "f_kin_dof") {
        Some(FieldValue::Count(n)) => n,
        other => panic!("{other:?}"),
    };
    ws.ok();
    found
}

#[test]
fn the_joints_without_an_axis_leave_their_freedoms() {
    let two = || {
        product(vec![
            ("Base", DVec3::ZERO, bar(0.0, 60.0, 10.0, vec![])),
            (
                "Arm",
                DVec3::new(7.0, 30.0, 12.0),
                bar(0.0, 40.0, 5.0, vec![]),
            ),
        ])
    };
    let a = DVec3::new(60.0, 10.0, 5.0);
    let b = DVec3::new(7.0, 25.0, 12.0);

    let (mut ws, c) = two();
    let points = [corner(&ws, c[0], a), corner(&ws, c[1], b)];
    join(&mut ws, "kin_spherical", &points, &[]);
    assert!((origin(&ws, c[1]) - DVec3::new(60.0, 15.0, 5.0)).length() < 1e-6);
    assert_eq!(freedoms(&mut ws), 3);
    assert_eq!(lacks(&mut ws), ["kin_lack_command"]);

    let (mut ws, c) = two();
    let faces = [
        face(&ws, c[0], plane(DVec3::Z, 5.0)),
        face(&ws, c[1], plane(-DVec3::Z, 12.0)),
    ];
    let flush = [("f_kin_offset", FieldValue::Length(0.0))];
    join(&mut ws, "kin_planar", &faces, &flush);
    assert!((origin(&ws, c[1]).z - 5.0).abs() < 1e-9);
    assert_eq!(freedoms(&mut ws), 3);

    let (mut ws, c) = two();
    let up =
        |ws: &Workspace, c: ComponentId, at: DVec3| upright(ws, c, at).expect("an edge along z");
    let picks = [
        corner(&ws, c[0], a),
        corner(&ws, c[1], b),
        up(&ws, c[0], a),
        edge(&ws, c[1], 25.0, 12.0),
    ];
    join(&mut ws, "kin_universal", &picks, &[]);
    assert_eq!(freedoms(&mut ws), 2);

    // Two parts already held by such constraints get the same joints.
    let id = p(&ws).mechanisms[0].joints[0].id;
    ws.click(constraint_item(id), false);
    assert!(ws.run("delete"));
    ws.click_empty();
    assert!(ws.run("kin_from_constraints"), "{:?}", ws.error);
    let names: Vec<&str> = p(&ws).mechanisms[0]
        .joints
        .iter()
        .map(|j| j.name.as_str())
        .collect();
    assert_eq!(names, ["Universal.1"]);
}

/// The edge along z of component `c` through `at`.
fn upright(ws: &Workspace, c: ComponentId, at: DVec3) -> Option<(FeatureId, SubRef)> {
    let shapes = ws.cx.build.shapes.iter();
    shapes
        .filter(|s| component_of(s.feature) == c)
        .find_map(|s| {
            (0..s.solid.edges.len()).find_map(|i| {
                let e = element_of_sub(s, SubRef::Edge(i))?;
                let Element::Line { origin, dir } = e else {
                    return None;
                };
                let off = origin - at;
                let there = dir.z.abs() > 0.999 && off.x.hypot(off.y) < 1e-9;
                there.then_some((s.feature, SubRef::Edge(i)))
            })
        })
}

/// Ground 100, crank 30, coupler 90 and a rocker of 70, the crank driven.
fn four_bar() -> (Workspace, Vec<ComponentId>) {
    let rocker: Make = Box::new(|s| {
        let outline = |s: &mut Session| {
            rectangle(DVec2::new(-8.0, -10.0), DVec2::new(8.0, 80.0))(s);
            circle(DVec2::ZERO, 6.0)(s);
            circle(DVec2::new(0.0, 70.0), 4.0)(s);
        };
        pad(s, false, outline, 5.0);
    });
    let (mut ws, c) = product(vec![
        (
            "Frame",
            DVec3::ZERO,
            bar(-20.0, 120.0, 20.0, vec![(0.0, 5.0), (100.0, 6.0)]),
        ),
        (
            "Crank",
            DVec3::new(0.0, 0.0, 5.0),
            bar(-10.0, 40.0, 10.0, vec![(0.0, 5.0), (30.0, 4.0)]),
        ),
        (
            "Coupler",
            DVec3::new(30.0, 0.0, 10.0),
            bar(-10.0, 100.0, 8.0, vec![(0.0, 4.0), (90.0, 4.0)]),
        ),
        ("Rocker", DVec3::new(100.0, 0.0, 5.0), rocker),
    ]);
    let s = &mut ws;
    hinge(s, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[drive(1)]);
    hinge(s, (c[1], 10.0), (c[2], 10.0), (4.0, 30.0), &[]);
    hinge(s, (c[0], 5.0), (c[3], 5.0), (6.0, 100.0), &[]);
    let picks = [
        face(s, c[3], cylinder(4.0, 100.0, 70.0)),
        face(s, c[2], cylinder(4.0, 120.0, 0.0)),
        face(s, c[3], plane(DVec3::Z, 10.0)),
        face(s, c[2], plane(-DVec3::Z, 10.0)),
    ];
    join(s, "kin_revolute", &picks, &[]);
    (ws, c)
}

/// The pin of coupler and rocker with the crank at `phi`: where the circle
/// of 90 about the crank's pin meets that of 70 about (100, 0).
fn pin(phi: f64) -> DVec2 {
    let a = DVec2::new(phi.cos(), phi.sin()) * 30.0;
    let to = DVec2::new(100.0, 0.0) - a;
    let d = to.length();
    let along = (90.0 * 90.0 - 70.0 * 70.0 + d * d) / (2.0 * d);
    let across = (90.0 * 90.0 - along * along).sqrt();
    let u = to / d;
    a + u * along + u.perp() * across
}

#[test]
fn a_four_bar_follows_its_law_and_its_trace_is_measured() {
    let (mut ws, c) = four_bar();
    let s = &mut ws;
    assert_eq!(lacks(s), Vec::<&str>::new());
    let id = p(s).mechanisms[0].joints[0].id;
    s.click_empty();
    s.click(constraint_item(id), false);
    assert!(s.run("kin_joint_edit"));
    // A length is no value of an angle.
    s.set_field_text("f_kin_law", "36mm * t");
    s.ok();
    assert_eq!(s.error, Some("err_kin_law"));
    assert!(!s.field_text("f_kin_law_note").is_empty());
    s.set_field_text("f_kin_law", "36deg * t");
    s.ok();
    assert!(s.error.is_none(), "{:?}", s.error);
    s.sync_products();
    let file = serde_json::from_str(&s.document_text()).unwrap();
    let wrong = crate::test_support::product_schema_errors(&file);
    assert_eq!(wrong, Vec::<String>::new());

    // The slider is the time now.
    simulate(s);
    s.set_field("f_kin_seconds", FieldValue::Number(10.0));
    for t in [0.5, 2.0, 5.0, 7.5, 10.0] {
        slide(s, t);
        assert!((value(s) - t).abs() < 1e-12);
        let phi = angle(s, c[1]);
        let turned = (phi.abs() - (36.0 * t).to_radians()).rem_euclid(TAU);
        let turned = turned.min(TAU - turned);
        let back = (phi.abs() + (36.0 * t).to_radians()).rem_euclid(TAU);
        assert!(turned.min(back).min(TAU - back) < 1e-8, "{phi} at {t}");
        let tip = p(s).world(c[3]).unwrap().point(DVec3::new(0.0, 70.0, 0.0));
        assert!((tip.truncate() - pin(phi)).length() < 1e-6, "{tip} at {t}");
    }
    s.ok();
    s.sync_products();

    // The path of the crank's pin over two turns: 72 chords of 10 degrees.
    s.click_empty();
    assert!(s.run("kin_trace"));
    let crank = angle(s, c[1]);
    let at = DVec3::new(30.0 * crank.cos(), 30.0 * crank.sin(), 10.0);
    let edge = rim(s, c[1], at);
    pick(s, edge);
    let read = |s: &Workspace, key| match row(s, key) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{other:?}"),
    };
    let chords = 72.0 * 60.0 * (TAU / 72.0).sin();
    assert!((read(s, "f_kin_trace_length") - chords).abs() < 1e-6);
    let Some(FieldValue::ReadingPoint { v: high, .. }) = row(s, "f_kin_trace_high") else {
        panic!("the extent");
    };
    assert!((high[0] - 30.0).abs() < 0.12 && (high[2] - 10.0).abs() < 1e-9);
    assert_eq!(s.overlay().curves.len(), 72);
    // Seen from the crank itself the pin stands still.
    let none = FieldValue::Slot {
        filled: None,
        active: true,
    };
    s.set_field("f_kin_trace_from", none);
    s.click(crate::product::view_id(c[1], 0), false);
    assert!(read(s, "f_kin_trace_length") < 1e-6);
    s.press("f_kin_trace_export");
    assert!(s.cx.file_request.is_some());
    s.ok();
}

#[test]
fn a_new_zero_counts_from_where_the_parts_are_and_the_gear_still_meshes() {
    let (mut ws, c) = gear_pair();
    simulate(&mut ws);
    slide(&mut ws, 1.0);
    ws.press("f_kin_keep");
    ws.ok();
    ws.sync_products();
    let places = [origin(&ws, c[1]), origin(&ws, c[2])];
    let turns = [angle(&ws, c[1]), angle(&ws, c[2])];
    let id = p(&ws).mechanisms[0].joints[0].id;
    ws.click_empty();
    ws.click(constraint_item(id), false);
    assert!(ws.run("kin_joint_edit"));
    ws.press("f_kin_zero");
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    simulate(&mut ws);
    assert!(value(&ws).abs() < 1e-9, "{}", value(&ws));
    assert_eq!(places, [origin(&ws, c[1]), origin(&ws, c[2])]);
    assert!((angle(&ws, c[2]) - turns[1]).abs() < 1e-9, "not moved");
    slide(&mut ws, 0.5);
    let way = turns[0].signum();
    assert!((angle(&ws, c[1]) - way * 1.5).abs() < 1e-8);
    assert!((angle(&ws, c[2]) + way * 0.6).abs() < 1e-8);
}
