// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laws by a table, the even shaft joint and Clashes in Motion
//! (docs/design/kinematics.md), driven like a user.

use super::constraint_tests::{cylinder, face, pick, plane};
use super::kinematics_tests::{
    angle, bar, drive, edge, hinge, join, p, product, row, slide, slider_crank, wheel,
};
use crate::command::{FieldValue, FileRequest};
use crate::kinematics::time_table::Between;
use crate::kinematics::{JointKind, VALUE_ROW};
use crate::product::constraint_item;
use crate::workspace::Workspace;
use glam::DVec3;

fn choice(selected: usize) -> FieldValue {
    let options = &[];
    FieldValue::Choice { options, selected }
}

/// Edit Joint, open on the first joint.
fn edit_first(ws: &mut Workspace) {
    let id = p(ws).mechanisms[0].joints[0].id;
    ws.click(constraint_item(id), false);
    assert!(ws.run("kin_joint_edit"), "{:?}", ws.error);
}

/// A quarter turn in one second, held for two, and back (methods, Q53).
#[test]
fn a_command_follows_its_table() {
    let (mut ws, c) = slider_crank();
    edit_first(&mut ws);
    ws.set_field("f_kin_law_by", choice(1));
    ws.set_field_text("f_kin_table", "0\t0\n1\t90\n3\t90\n4\t0");
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let table = p(&ws).mechanisms[0].joints[0].table.clone().unwrap();
    assert_eq!((table.points.len(), table.between), (4, Between::Rest));

    let start = angle(&ws, c[1]);
    ws.click_empty();
    assert!(ws.run("kin_simulation"), "{:?}", ws.error);
    let Some(FieldValue::Slider { max, .. }) = row(&ws, VALUE_ROW) else {
        panic!("the time");
    };
    assert_eq!(max, 4.0, "as long as the table");
    for (t, want) in [(0.25, 9.316406), (0.5, 45.0), (2.0, 90.0), (3.5, 45.0)] {
        slide(&mut ws, t);
        let turned = (angle(&ws, c[1]) - start).abs().to_degrees();
        assert!((turned - want).abs() < 1e-5, "{t}: {turned}");
    }
    ws.cancel();

    // It cannot begin again with another value at its end.
    edit_first(&mut ws);
    ws.set_field_text("f_kin_table[#3,#1]", "10");
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.set_field("f_kin_table_again", FieldValue::Bool(true));
    ws.ok();
    assert_eq!(ws.error, Some("err_kin_table_ends"));
    ws.error = None;
    // Back to a formula, the table goes.
    ws.set_field("f_kin_law_by", choice(0));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert!(p(&ws).mechanisms[0].joints[0].table.is_none());
}

/// A second lever turns by a table over the first one: up 45 degrees at a
/// quarter turn and back at a half, resting at each (half way at 45).
#[test]
fn a_command_follows_another_joint() {
    let lever = || bar(-10.0, 35.0, 10.0, vec![(0.0, 5.0)]);
    let holes = vec![(0.0, 5.0), (100.0, 5.0)];
    let (mut ws, c) = product(vec![
        ("Frame", DVec3::ZERO, bar(-60.0, 160.0, 20.0, holes)),
        ("Lead", DVec3::new(0.0, 0.0, 5.0), lever()),
        ("Other", DVec3::new(100.0, 0.0, 5.0), lever()),
    ]);
    for (part, x) in [(c[1], 0.0), (c[2], 100.0)] {
        hinge(&mut ws, (c[0], 5.0), (part, 5.0), (5.0, x), &[drive(1)]);
    }
    let ids = [0, 1].map(|i| p(&ws).mechanisms[0].joints[i].id);
    ws.click(constraint_item(ids[1]), false);
    assert!(ws.run("kin_joint_edit"), "{:?}", ws.error);
    ws.set_field("f_kin_law_by", choice(2));
    assert_eq!(ws.list_rows("f_kin_table_lead").len(), 1);
    ws.set_field_text("f_kin_table", "0\t0\n90\t45\n180\t0");
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let over = p(&ws).mechanisms[0].joints[1].table.clone().unwrap().over;
    assert_eq!(over.map(|o| o.joint), Some(ids[0]));

    // The one it goes over cannot lose its command.
    ws.click_empty();
    ws.click(constraint_item(ids[0]), false);
    assert!(ws.run("kin_joint_edit"));
    ws.set_field("f_kin_drive", choice(0));
    ws.ok();
    assert_eq!(ws.error, Some("err_kin_table_lead"));
    ws.error = None;
    ws.cancel();

    let start = [c[1], c[2]].map(|part| angle(&ws, part));
    ws.click_empty();
    assert!(ws.run("kin_simulation"), "{:?}", ws.error);
    for (lead, want) in [(45.0, 22.5), (90.0, 45.0), (135.0, 22.5), (180.0, 0.0)] {
        slide(&mut ws, f64::to_radians(lead));
        let turned = (angle(&ws, c[2]) - start[1]).abs().to_degrees();
        assert!((turned - want).abs() < 1e-5, "{lead}: {turned}");
    }
    ws.cancel();
}

/// A belt over wheels of 50 and 25, 200 apart, is 638.7485 long; with a wheel
/// of 15 that presses on it from outside at (100, 45) 639.3806 (methods, Q53).
#[test]
fn a_belt_turns_its_wheels_by_their_radii_and_tells_its_length() {
    let (mut ws, c) = product(vec![
        (
            "Frame",
            DVec3::ZERO,
            bar(-60.0, 260.0, 60.0, vec![(0.0, 5.0), (200.0, 6.0)]),
        ),
        ("Large", DVec3::new(0.0, 0.0, 5.0), wheel(50.0, 5.0)),
        ("Small", DVec3::new(200.0, 0.0, 5.0), wheel(25.0, 6.0)),
    ]);
    hinge(&mut ws, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[drive(1)]);
    hinge(&mut ws, (c[0], 5.0), (c[2], 5.0), (6.0, 200.0), &[]);
    ws.click_empty();
    assert!(ws.run("kin_belt"), "{:?}", ws.error);
    ws.ok();
    assert_eq!(ws.error, Some("err_kin_belt_two"));
    ws.error = None;
    for (part, r, x) in [(c[1], 50.0, 0.0), (c[2], 25.0, 200.0)] {
        let at = face(&ws, part, cylinder(r, x, 0.0));
        pick(&mut ws, at);
    }
    assert_eq!(ws.list_rows("f_kin_belt_wheels").len(), 2);
    let length = |ws: &Workspace| match row(ws, "f_kin_belt_length") {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{other:?}"),
    };
    assert!((length(&ws) - 638.748537).abs() < 1e-5, "{}", length(&ws));
    // 20 longer: the small wheel goes about half of that away.
    ws.set_field("f_kin_belt_given", FieldValue::Bool(true));
    ws.set_field("f_kin_belt_wanted", FieldValue::Length(658.748537));
    assert!(ws.field_text("f_kin_belt_note").contains("move by 10.0"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let joint = p(&ws).mechanisms[0].joints[2].clone();
    assert_eq!(joint.name, "Belt.1");

    // The small wheel goes twice as far, the same way round.
    let start = [c[1], c[2]].map(|part| angle(&ws, part));
    let turned = |ws: &Workspace| {
        let now = [c[1], c[2]].map(|part| angle(ws, part));
        [now[0] - start[0], now[1] - start[1]]
    };
    ws.click_empty();
    assert!(ws.run("kin_simulation"), "{:?}", ws.error);
    slide(&mut ws, 1.0);
    let [a, b] = turned(&ws);
    assert!((a.abs() - 1.0).abs() < 1e-9 && (b - 2.0 * a).abs() < 1e-8);
    ws.cancel();

    // Crossed, the other way.
    ws.click(constraint_item(joint.id), false);
    assert!(ws.run("kin_joint_edit"));
    ws.set_field("f_kin_belt_crossed", FieldValue::Bool(true));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.click_empty();
    assert!(ws.run("kin_simulation"), "{:?}", ws.error);
    slide(&mut ws, 1.0);
    let [a, b] = turned(&ws);
    assert!((b + 2.0 * a).abs() < 1e-8, "{a} {b}");
    ws.cancel();
}

/// A ball joint leaves three turns; the even joint takes the twist.
#[test]
fn an_even_shaft_joint_leaves_a_bend_and_no_twist() {
    let (mut ws, c) = product(vec![
        ("Base", DVec3::ZERO, bar(0.0, 60.0, 10.0, vec![])),
        (
            "Arm",
            DVec3::new(7.0, 30.0, 12.0),
            bar(0.0, 40.0, 5.0, vec![]),
        ),
    ]);
    let picks = [
        super::joints_tests::corner(&ws, c[0], DVec3::new(60.0, 10.0, 5.0)),
        super::joints_tests::corner(&ws, c[1], DVec3::new(7.0, 25.0, 12.0)),
        edge(&ws, c[0], 10.0, 5.0),
        edge(&ws, c[1], 25.0, 12.0),
    ];
    join(&mut ws, "kin_even", &picks, &[]);
    let joint = p(&ws).mechanisms[0].joints[0].clone();
    assert_eq!(
        (joint.name.as_str(), joint.constraints.len()),
        ("Even.1", 1)
    );
    let JointKind::Even { shafts: [a, b] } = joint.kind else {
        panic!("{:?}", joint.kind)
    };
    // Both run along x, the same way.
    assert!((a[0] * b[0] - 1.0).abs() < 1e-9, "{a:?} {b:?}");
    ws.click_empty();
    assert!(ws.run("kin_analysis"));
    assert_eq!(row(&ws, "f_kin_dof"), Some(FieldValue::Count(2)));
    ws.ok();
}

/// A lever 20 wide that turns over a post from (-5, 32) up: its side meets the
/// corner of the post at 81.119 - asin(10 / 32.388) = 63.135 degrees. It is a
/// clash once what they share, a wedge 5 thick, is thicker than the band of
/// touching parts: twice its volume over its area is 0.4 at 65.009 degrees, and
/// again at 114.991; over two turns that is so twice. The corner of the lever
/// stands highest, 36.401, at 90 - atan(10 / 35) = 74.055 degrees and as far past
/// the middle: there it is 4.401 deep. (A post 2 lower would be left sooner
/// across the plates, by their 5 mm.)
#[test]
fn a_clash_on_the_way_is_told_from_where_to_where() {
    let (mut ws, c) = product(vec![
        (
            "Frame",
            DVec3::ZERO,
            bar(-60.0, 60.0, 20.0, vec![(0.0, 5.0)]),
        ),
        (
            "Lever",
            DVec3::new(0.0, 0.0, 5.0),
            bar(-10.0, 35.0, 10.0, vec![(0.0, 5.0)]),
        ),
        (
            "Post",
            DVec3::new(0.0, 42.0, 5.0),
            bar(-5.0, 5.0, 10.0, vec![]),
        ),
    ]);
    hinge(&mut ws, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[drive(1)]);
    // The post is where it was drawn.
    face(&ws, c[2], plane(DVec3::Z, 10.0));
    ws.click_empty();
    assert!(ws.run("kin_clashes"), "{:?}", ws.error);
    ws.press("f_kin_cross_run");
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.list_rows("f_kin_cross_found").len(), 2);
    ws.press("f_kin_cross_export");
    let Some(FileRequest::Export { bytes, .. }) = ws.take_file_request() else {
        panic!("a table");
    };
    let text = String::from_utf8(bytes).unwrap();
    let rows: Vec<[f64; 4]> = text
        .lines()
        .skip(1)
        .map(|l| {
            let cells: Vec<&str> = l.rsplitn(5, ',').collect();
            [3, 2, 1, 0].map(|i: usize| cells[i].parse().unwrap())
        })
        .collect();
    // Which way the joint counts, its constraints say.
    let forward = rows[0][0].rem_euclid(360.0) < 180.0;
    let (from, quarter) = if forward {
        (65.009, 90.0)
    } else {
        (245.009, -90.0)
    };
    for [is, to, depth, at] in rows {
        assert!((depth - 4.401).abs() < 0.05, "{depth} at {at}");
        let off = (at.rem_euclid(180.0) - 90.0).abs();
        assert!((off - 15.945).abs() < 0.5, "{depth} at {at}");
        assert!((is.rem_euclid(360.0) - from).abs() < 0.3, "{is} {to}");
        assert!((to - is - 49.982).abs() < 0.6, "{is} {to}");
    }

    // In steps of half a turn no step meets the post: the steps alone find
    // nothing, asked between them it is the same two.
    let steps = |value| FieldValue::Integer {
        value,
        min: 1,
        max: 2000,
    };
    ws.set_field("f_kin_cross_steps", steps(4));
    ws.press("f_kin_cross_run");
    assert!(ws.list_rows("f_kin_cross_found").is_empty());
    ws.set_field("f_kin_cross_between", FieldValue::Bool(true));
    ws.press("f_kin_cross_run");
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.press("f_kin_cross_export");
    let Some(FileRequest::Export { bytes, .. }) = ws.take_file_request() else {
        panic!("a table");
    };
    let between = String::from_utf8(bytes).unwrap();
    let ends = |l: &str| -> [f64; 2] {
        let cells: Vec<&str> = l.rsplitn(5, ',').collect();
        [cells[3], cells[2]].map(|c| c.parse().unwrap())
    };
    let [seen, asked] = [&text, &between].map(|t| t.lines().skip(1).map(ends).collect::<Vec<_>>());
    assert_eq!((seen.len(), asked.len()), (2, 2));
    for (a, b) in seen.iter().zip(&asked) {
        assert!(
            (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01,
            "{a:?} {b:?}"
        );
    }
    ws.ok();

    // The simulation goes through it and says so.
    assert!(ws.run("kin_simulation"), "{:?}", ws.error);
    ws.set_field("f_kin_clash_show", FieldValue::Bool(true));
    assert!(row(&ws, "f_kin_state").is_none());
    slide(&mut ws, f64::to_radians(quarter));
    assert!(ws.field_text("f_kin_state").ends_with('1'));
    slide(&mut ws, f64::to_radians(2.0 * quarter));
    assert!(row(&ws, "f_kin_state").is_none());
    ws.cancel();
}
