// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rotor Dynamics on a condensed housing in the window
//! (docs/design/rotor-dynamics.md, "On its housing"): each bearing of the
//! stiff shaft of the rotor tests stands on an arm that is soft across and
//! stiff along itself.

use crate::analysis::CriticalValue;
use crate::bars::analyse;
use crate::bolted_joint::{click_at, face_at, steel};
use crate::command::FieldValue;
use crate::common::products::{pad, product_of, rectangle};
use crate::common::studies::begin_study;
use crate::naming::SubRef;
use crate::rotor_tests::{bearing, inertia, shaft_of_steel, solution_of, SEAT, STIFFNESS};
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// How far the end of an arm is from the axis, its length and its thickness
/// both ways, mm.
const GAP: f64 = 6.5;
const ARM: f64 = 100.0;
const THICK: f64 = 10.0;
/// Where the arms leave the block, and the far side and half the height of it.
const ROOT: f64 = GAP + ARM;
const BACK: f64 = ROOT + 20.0;
const HALF: f64 = 15.0;
/// The middles of the seats along the axis.
const SEATS: [f64; 2] = [0.5 * SEAT[1], 130.0];

/// The block with an arm.
fn with_arm(s: &mut Session) {
    let half = 0.5 * THICK;
    let corners = [
        (GAP, -half),
        (ROOT, -half),
        (ROOT, -HALF),
        (BACK, -HALF),
        (BACK, HALF),
        (ROOT, HALF),
        (ROOT, half),
        (GAP, half),
    ];
    assert!(s.run("profile"));
    for (x, y) in corners.into_iter().chain([corners[0]]) {
        s.point(DVec2::new(x, y), 0.01);
    }
}

/// Two arms along X on a block.
fn housing(s: &mut Session) {
    let block = rectangle(DVec2::new(ROOT, -HALF), DVec2::new(BACK, HALF));
    pad(s, false, with_arm, THICK);
    pad(s, true, block, SEATS[1] - SEATS[0] - THICK);
    pad(s, true, with_arm, THICK);
    steel(s);
}

/// Holds the block where the arms leave it.
fn hold(ws: &mut Workspace) {
    let beside = 0.5 * (HALF + 0.5 * THICK);
    let middle = 0.5 * (SEATS[0] + SEATS[1]);
    let mut at = vec![DVec3::new(ROOT, 0.0, middle)];
    for z in SEATS {
        at.extend([-beside, beside].map(|y| DVec3::new(ROOT, y, z)));
    }
    let mut faces: Vec<_> = at.iter().map(|p| face_at(ws, *p, -DVec3::X)).collect();
    // One face when the pads made it one: a second click would let it go.
    faces.sort_unstable();
    faces.dedup();
    assert!(ws.run("ana_clamp"));
    for (feature, face) in faces {
        ws.click_sub(feature, SubRef::Face(face), false);
    }
    ws.ok();
    accepted(ws);
}

/// The product in an analysis with the housing condensed to the ends of its
/// arms, computed.
fn condensed() -> Workspace {
    let files = ["/work/parts/Shaft.kpart", "/work/parts/Housing.kpart"];
    let lifted = DVec3::Z * (SEATS[0] - 0.5 * THICK);
    let (mut ws, _) = product_of(
        &[("Shaft", shaft_of_steel), ("Housing", housing)],
        &files,
        &[DVec3::ZERO, lifted],
    );
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_condensed"), "{:?}", ws.error);
    ws.ok();
    accepted(&ws);
    hold(&mut ws);
    for z in SEATS {
        assert!(ws.run("ana_kept_place"), "{:?}", ws.error);
        click_at(&mut ws, DVec3::new(GAP, 0.0, z), -DVec3::X);
        ws.ok();
        accepted(&ws);
    }
    solution_of(&mut ws);
    ws
}

/// The stiffness of an arm where the axis is, across and along it, N/mm: a
/// bar held at one end, lengthened stiffly by the gap.
fn arm() -> [f64; 2] {
    let steel = crate::material::builtin("Steel").unwrap();
    let e = steel.young_modulus;
    let area = THICK * THICK;
    let second = THICK.powi(4) / 12.0;
    let bent = (ARM.powi(3) / 3.0 + GAP * ARM * ARM + GAP * GAP * ARM) / (e * second);
    let sheared = ARM * 2.0 * (1.0 + steel.poisson_ratio) / (e * area * 5.0 / 6.0);
    [1.0 / (bent + sheared), e * area / ARM]
}

/// The lower speed, 1/min, of half the shaft on its bearing on an arm of the
/// stiffness `under` that takes `along` with it.
fn bounces(half: f64, under: f64, along: f64) -> f64 {
    // det [k - w m, -k; -k, k + under - w along] = 0, w the square.
    let a = half * along;
    let b = STIFFNESS * along + (STIFFNESS + under) * half;
    let c = STIFFNESS * under;
    let square = (b - (b * b - 4.0 * a * c).sqrt()) / (2.0 * a);
    square.sqrt() * 30.0 / PI
}

#[test]
fn a_shaft_bounces_with_the_arms_its_bearings_stand_on() {
    let mut ws = condensed();
    assert!(begin_study(&mut ws, "ana_case_rotor"), "{:?}", ws.error);
    let rows = ws.list_rows("f_ana_feed_housing").len();
    assert_eq!(rows, 2, "none and the condensed housing");
    let selected = Some(1);
    ws.set_field("f_ana_feed_housing", FieldValue::List { rows, selected });
    ws.ok();
    accepted(&ws);
    for z in SEATS {
        bearing(&mut ws, z);
    }
    let v = solution_of(&mut ws).as_rotor().unwrap().clone();

    let density = 7.85e-9;
    let half = 0.5 * inertia(density)[0];
    let own = density * ARM * THICK * THICK;
    let [across, along] = arm();
    // About 33/140 of a bar swings with its free end when it bends, a third
    // when it is pulled.
    let soft = bounces(half, across, own * 33.0 / 140.0);
    let stiff = bounces(half, along, own / 3.0);
    // On solid ground both were the same.
    assert!(soft < 0.75 * stiff, "{soft} and {stiff}");
    let first = v.first().unwrap();
    assert!((first / soft - 1.0).abs() < 0.02, "{first} for {soft}");
    let near = |c: &CriticalValue| (c.speed / stiff - 1.0).abs() < 0.02;
    assert!(
        v.criticals.iter().any(near),
        "none at {stiff}: {:?}",
        v.criticals
    );
}
