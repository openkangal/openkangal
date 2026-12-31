// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints on curves (docs/design/kinematics.md), driven like a user.

use super::constraint_tests::pick;
use super::kinematics_tests::{
    angle, bar, drive, hinge, join, lacks, p, product, row, slide, wheel,
};
use crate::command::FieldValue;
use crate::doc::{Document, FeatureId};
use crate::kinematics::JointKind;
use crate::naming::SubRef;
use crate::product::{component_of, constraint_item, ComponentId};
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_kernel::curve::Curve;
use std::f64::consts::{PI, TAU};

/// A round edge of component `c` of this radius, and its middle.
fn round(ws: &Workspace, c: ComponentId, radius: f64) -> ((FeatureId, SubRef), DVec3) {
    for s in ws.cx.build.shapes.iter() {
        for (i, e) in s.solid.edges.iter().enumerate() {
            let Curve::Circle(k) = &e.curve else { continue };
            if component_of(s.feature) == c && (k.radius - radius).abs() < 1e-9 {
                return ((s.feature, SubRef::Edge(i)), k.center);
            }
        }
    }
    panic!("no round edge of {radius}");
}

/// The one of them that lies at this height.
fn round_at(ws: &Workspace, c: ComponentId, radius: f64, z: f64) -> ((FeatureId, SubRef), DVec3) {
    let shapes = ws.cx.build.shapes.iter();
    let all = shapes
        .filter(|s| component_of(s.feature) == c)
        .flat_map(|s| {
            let edges = s.solid.edges.iter().enumerate();
            edges.map(move |(i, e)| ((s.feature, SubRef::Edge(i)), &e.curve))
        });
    let mut found = all.filter_map(|(at, curve)| match curve {
        Curve::Circle(k) if (k.radius - radius).abs() < 1e-9 => Some((at, k.center)),
        _ => None,
    });
    let here = found.find(|(_, middle)| (middle.z - z).abs() < 1e-9);
    here.expect("a round edge there")
}

fn within_half_a_turn(a: f64) -> f64 {
    (a + PI).rem_euclid(TAU) - PI
}

/// A disc of 10 on an arm rolls round one of 30: four turns for each of the
/// arm (methods, Q53).
#[test]
fn a_disc_rolls_round_another_and_comes_back() {
    let (mut ws, c) = product(vec![
        ("Ring", DVec3::ZERO, wheel(30.0, 5.0)),
        (
            "Arm",
            DVec3::new(0.0, 0.0, 5.0),
            bar(-10.0, 50.0, 8.0, vec![(0.0, 5.0), (40.0, 3.0)]),
        ),
        ("Disc", DVec3::new(40.0, 0.0, 10.0), wheel(10.0, 3.0)),
    ]);
    hinge(&mut ws, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[drive(1)]);
    hinge(&mut ws, (c[1], 10.0), (c[2], 10.0), (3.0, 40.0), &[]);
    assert_eq!(
        lacks(&mut ws),
        ["kin_lack_command"],
        "the disc turns freely"
    );
    let picks = [round(&ws, c[2], 10.0).0, round(&ws, c[0], 30.0).0];
    join(&mut ws, "kin_rolling", &picks, &[]);
    let joint = p(&ws).mechanisms[0].joints[2].clone();
    assert_eq!((joint.name.as_str(), joint.on.len()), ("Rolling.1", 2));
    assert_eq!(lacks(&mut ws), Vec::<&str>::new());

    let start = [c[1], c[2]].map(|part| angle(&ws, part));
    ws.click_empty();
    assert!(ws.run("kin_simulation"), "{:?}", ws.error);
    slide(&mut ws, 1.0);
    let now = [c[1], c[2]].map(|part| angle(&ws, part));
    let arm = now[0] - start[0];
    assert!((arm.abs() - 1.0).abs() < 1e-9);
    let off = now[1] - start[1] - 4.0 * arm;
    assert!(within_half_a_turn(off).abs() < 1e-7, "{off}");
    slide(&mut ws, TAU);
    let back = angle(&ws, c[2]) - start[1];
    assert!(within_half_a_turn(back).abs() < 1e-6, "{back}");
    ws.cancel();

    // Saved and read again, nothing is lost.
    let text = ws.document_text();
    let read = Document::read(&text).expect("reads");
    assert_eq!(read.product().unwrap().mechanisms, p(&ws).mechanisms);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(
        crate::test_support::product_schema_errors(&file),
        Vec::<String>::new()
    );

    // Slipping, the disc is free again.
    ws.click(constraint_item(joint.id), false);
    assert!(ws.run("kin_joint_edit"));
    ws.set_field("f_kin_slips", FieldValue::Bool(true));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let kind = p(&ws).mechanisms[0].joints[2].kind;
    assert_eq!(kind, JointKind::Rolling { slips: true });
    assert_eq!(lacks(&mut ws), ["kin_lack_command"]);
}

/// The middle of a hole is led round the rim of a disc of 50. The block can
/// still turn about it every way, so nothing is moved yet.
#[test]
fn a_pin_goes_round_an_edge_by_its_length() {
    let (mut ws, c) = product(vec![
        ("Plate", DVec3::ZERO, wheel(50.0, 5.0)),
        (
            "Block",
            DVec3::new(60.0, 3.0, 0.0),
            bar(-10.0, 10.0, 10.0, vec![(0.0, 4.0)]),
        ),
    ]);
    let (hole, middle) = round(&ws, c[1], 4.0);
    let own = p(&ws).world(c[1]).unwrap().inverse().point(middle);
    let (rim, _) = round(&ws, c[0], 50.0);
    ws.click_empty();
    assert!(ws.run("kin_point_curve"), "{:?}", ws.error);
    ws.ok();
    assert_eq!(ws.error, Some("err_kin_elements"));
    ws.error = None;
    pick(&mut ws, hole);
    pick(&mut ws, rim);
    let Some(FieldValue::Reading { value, .. }) = row(&ws, "f_kin_curve_long_2") else {
        panic!("the length");
    };
    assert!((value - TAU * 50.0).abs() < 1e-9, "{value}");
    let (key, along) = drive(1);
    ws.set_field(key, along);
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    let command = p(&ws).mechanisms[0].joints[0].command.unwrap();
    assert!(command.lower == 0.0 && (command.upper - TAU * 50.0).abs() < 1e-9);

    let at = |ws: &Workspace| p(ws).world(c[1]).unwrap().point(own);
    assert!((at(&ws).truncate().length() - 50.0).abs() < 1e-6);
    assert_eq!(lacks(&mut ws), ["kin_lack_command"]);
}

/// An arm on the axis of the disc whose hole goes along its rim: a quarter of
/// the rim is a quarter of a turn.
#[test]
fn a_way_along_a_rim_turns_an_arm() {
    let (mut ws, c) = product(vec![
        ("Plate", DVec3::ZERO, wheel(50.0, 5.0)),
        (
            "Arm",
            DVec3::new(0.0, 0.0, 5.0),
            bar(-10.0, 60.0, 10.0, vec![(0.0, 5.0), (50.0, 4.0)]),
        ),
    ]);
    hinge(&mut ws, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[]);
    // The two that lie in the plane between them.
    let picks = [
        round_at(&ws, c[1], 4.0, 5.0).0,
        round_at(&ws, c[0], 50.0, 5.0).0,
    ];
    join(&mut ws, "kin_point_curve", &picks, &[drive(1)]);
    let own = DVec3::new(50.0, 0.0, 0.0);
    let at = |ws: &Workspace| p(ws).world(c[1]).unwrap().point(own);
    assert_eq!(lacks(&mut ws), Vec::<&str>::new());
    ws.click_empty();
    assert!(ws.run("kin_simulation"), "{:?}", ws.error);
    slide(&mut ws, 0.0);
    let first = at(&ws).truncate();
    slide(&mut ws, 25.0 * PI);
    let second = at(&ws).truncate();
    assert!((second.length() - 50.0).abs() < 1e-6, "{second}");
    assert!(first.dot(second).abs() < 1e-5, "{first} {second}");
    ws.cancel();
}
