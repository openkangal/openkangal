// SPDX-License-Identifier: AGPL-3.0-or-later
//! What bolts press on: a ring around each, not the whole face they share.

use crate::flange::{bolted, flange, places, BEARING, HOLE};
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::Hold;
use std::f64::consts::PI;

/// The bolts of the structure, for changes.
fn each_bolt(s: &mut Structure, mut change: impl FnMut(usize, &mut Bolt)) {
    let kinds = s.joints.iter_mut().map(|j| &mut j.kind);
    let bolts = kinds.filter_map(|k| match k {
        JointKind::Bolt(b) => Some(b),
        _ => None,
    });
    bolts.enumerate().for_each(|(i, b)| change(i, b));
}

/// Four bolts on one flange: each presses on its own ring with its own
/// force, and the flange between them hardly feels them.
#[test]
fn the_bolts_of_a_flange_press_apart() {
    let solids = [flange(0.0, 15.0), flange(15.0, 27.0)];
    let mut s = bolted(&solids, FaceJoint::Bonded, 6.0);
    let preload = |i: usize| 8000.0 + 3000.0 * i as f64;
    each_bolt(&mut s, |i, b| b.preload = Some(preload(i)));
    let r = run(&s, &[]).unwrap();
    let ring = PI * (BEARING * BEARING - HOLE * HOLE);
    for (i, j) in r.joints[1..].iter().enumerate() {
        near("the tension", j.tension.unwrap(), preload(i), 1e-6);
        // On the upper flange, whose head face looks up. The flange also
        // bends the bolt a little, which is a force across it.
        near("the force of the head", -j.force.z, preload(i), 1e-6);
        let across = j.force.x.hypot(j.force.y);
        assert!(across < 1e-3 * preload(i), "error: {across} N across");
        near("the pressed ring", j.area, ring, 0.02);
        near("the pressure on it", j.pressure, preload(i) / ring, 0.02);
    }
    // Two rings of 8 mm cannot meet when their middles are 64 mm apart; what
    // is pressed shows it: stresses under a bolt and half way to the next.
    let mean = |at: DVec3, within: f64| {
        let nodes = r.bodies[1].nodes.clone();
        let near = nodes.filter(|n| (r.field.nodes[*n] - at).length() < within);
        let all: Vec<f64> = near.map(|n| r.field.von_mises[n]).collect();
        assert!(!all.is_empty(), "error: no node near {at}");
        all.iter().sum::<f64>() / all.len() as f64
    };
    let top = DVec3::Z * 27.0;
    let [first, .., last] = places();
    let under = mean(last + top, BEARING);
    let between = mean((last + first).normalize() * 45.0 + top, 6.0);
    println!("on {under:.1} MPa under a bolt, {between:.2} MPa between two");
    assert!(between < 0.05 * under, "error: {between} beside {under}");
}

/// The pressed parts under one bolt against the usual estimate: two frustums
/// of 30 degrees from the head and the nut to the middle.
#[test]
fn the_clamped_parts_are_as_stiff_as_two_cones() {
    let solids = [flange(0.0, 15.0), flange(15.0, 27.0)];
    let mut s = bolted(&solids, FaceJoint::Bonded, 6.0);
    s.joints.truncate(2);
    s.restraints = vec![hold(Hold::Clamp, round(&s, 0, 60.0))];
    let r = run(&s, &[]).unwrap();
    let at = places()[0];
    // The mean sinking of the ring under the head and under the nut.
    let sinking = |body: usize, z: f64| {
        let nodes = r.bodies[body].nodes.clone().filter(|n| {
            let p = r.field.nodes[*n] - at;
            (p.z - z).abs() < 1e-9 && p.x.hypot(p.y) < BEARING
        });
        let all: Vec<f64> = nodes.map(|n| r.field.displacement[n].z).collect();
        all.iter().sum::<f64>() / all.len() as f64
    };
    let stiffness = r.joints[1].tension.unwrap() / (sinking(0, 0.0) - sinking(1, 27.0));
    let (d, w, tan) = (2.0 * HOLE, 2.0 * BEARING, (PI / 6.0).tan());
    let wide = w + 2.0 * tan * 13.5;
    let ratio = (wide - d) * (w + d) / ((wide + d) * (w - d));
    let cones = PI * STEEL.young * d * tan / ratio.ln() / 2.0;
    // A rule of thumb: measured parts are within a quarter of it.
    near("the stiffness of the parts", stiffness, cones, 0.25);
}

/// A head that reaches nothing is refused with the name of its bolt.
#[test]
fn a_head_that_presses_on_nothing_is_named() {
    let solids = [flange(0.0, 15.0), flange(15.0, 27.0)];
    let mut s = bolted(&solids, FaceJoint::Bonded, 13.0);
    // Smaller than the hole.
    each_bolt(&mut s, |i, b| b.bearing[1] = if i == 2 { 4.0 } else { 0.0 });
    let e = run(&s, &[]).unwrap_err().to_string();
    println!("on {e}");
    assert!(
        e.contains("Bolt 3") && e.contains("under its nut"),
        "error: {e}"
    );
}

/// In a threaded hole the force goes into the wall near the end of the bolt.
#[test]
fn a_thread_holds_near_the_end_of_the_bolt() {
    let solids = [ring(4.0, 20.0, 0.0, 40.0), ring(4.5, 20.0, 40.0, 50.0)];
    let mut s = Structure {
        bodies: vec![
            body("Block", &solids[0], STEEL, 5.0),
            body("Lid", &solids[1], STEEL, 5.0),
        ],
        ..Structure::default()
    };
    let up = [0.0, 0.0, 1.0];
    let down = [0.0, 0.0, -1.0];
    let (a, b) = (
        flat(&s, 0, [12.0, 0.0, 40.0], up),
        flat(&s, 1, [12.0, 0.0, 40.0], down),
    );
    s.joints
        .push(joint("Seat", vec![a], vec![b], FaceJoint::Bonded));
    let (head, thread) = (flat(&s, 1, [12.0, 0.0, 50.0], up), round(&s, 0, 4.0));
    s.joints.push(Joint {
        name: "Screw".into(),
        kind: JointKind::Bolt(Bolt {
            ends: [vec![head], thread],
            axis: [DVec3::Z * 50.0, DVec3::Z * 30.0],
            diameter: 8.0,
            bearing: [0.0; 2],
            material: STEEL,
            preload: Some(10_000.0),
        }),
    });
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [12.0, 0.0, 0.0], down)])];
    let r = run(&s, &[]).unwrap();
    near("the tension", r.joints[1].tension.unwrap(), 10_000.0, 1e-6);
    // 6.4 mm: the usual head.
    near(
        "the pressed ring",
        r.joints[1].area,
        PI * (6.4f64.powi(2) - 20.25),
        0.03,
    );
    // Below the thread there is no force; above it the parts are pressed.
    let mean = |from: f64, to: f64| {
        let all = r.bodies[0].nodes.clone().filter(|n| {
            let p = r.field.nodes[*n];
            p.z > from && p.z < to && p.x.hypot(p.y) < 5.0
        });
        let all: Vec<f64> = all.map(|n| r.field.von_mises[n]).collect();
        all.iter().sum::<f64>() / all.len() as f64
    };
    let (deep, engaged) = (mean(0.0, 10.0), mean(24.0, 36.0));
    println!("on {deep:.2} MPa deep in the hole, {engaged:.1} MPa at the thread");
    assert!(deep < 0.05 * engaged, "error: {deep} beside {engaged}");
}
