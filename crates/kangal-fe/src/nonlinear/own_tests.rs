// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body that touches itself, overlaps that come little by little, and friction
//! that has a limit.

use super::joint_tests::{stack, AREA};
use super::test_parts::*;
use super::{Ending, Keep, Law, Stage, Study};
use crate::coupling::{Contact, ContactLaw, FaceRef, Model, Start};
use std::f64::consts::PI;

const RADIUS: f64 = 100.0;
/// Half of the width of the strip.
const HALF: f64 = 5.0;
const THICK: f64 = 1.0;

/// Half of a thin ring pinched by two forces until its loaded places meet. They
/// do so at `P R² / EI = 7.99` (a line that does not stretch, by elliptic
/// integrals); from then on the ring keeps its shape, and what the places are
/// pressed together with more goes from one to the other.
#[test]
fn a_ring_is_pinched_until_it_touches_itself() {
    let young = 200_000.0;
    let ring = block([PI * RADIUS, HALF, THICK], [48, 1, 1], true, |[s, y, t]| {
        let (sin, cos) = (s / RADIUS).sin_cos();
        let r = RADIUS + 0.5 * THICK - t;
        [r * sin, y, RADIUS - r * cos]
    });
    let (near, end) = (198.9, 199.05);
    let mut own = empty();
    for (set, dof, way) in [
        ("x0", 0, 0.0),
        ("x0", 2, 0.0),
        ("x1", 0, 0.0),
        ("x1", 2, -end),
        ("y0", 1, 0.0),
    ] {
        hold(&mut own, &ring, set, dof, way);
    }
    let mut model = Model::default();
    let i = model.body("Ring", ring, own);
    // The inner side.
    let face = FaceRef::new(i, "z1");
    model.contacts.push(Contact::itself(
        "Ring with itself",
        face,
        ContactLaw::Smooth,
    ));
    // Without a change of width the strip is the beam of the hand calculation.
    let law = Law::Elastic {
        young,
        poisson: 0.0,
    };
    let study = Study {
        large: true,
        stages: vec![
            Stage {
                moved: near / end,
                ..Stage::all("Pinch", 1, 0.0)
            },
            Stage::all("Press", 1, 0.0).with_supports(1.0),
        ],
        ..Study::new(&model, vec![law])
    };
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    // Both halves of the width and of the ring.
    let force = |k: usize| {
        let reaction = &out.kept[k].bodies[0].reaction;
        let nodes = out.meshes[0].nodes.iter().enumerate();
        let top = nodes.filter(|(_, p)| p[2] > RADIUS && p[0].abs() < 1e-6);
        4.0 * top.map(|(n, _)| reaction[3 * n + 2]).sum::<f64>().abs()
    };
    let bends = young * 2.0 * HALF * THICK.powi(3) / 12.0;
    close(force(0), 7.99 * bends / RADIUS.powi(2), 0.02, "it bends");
    assert_eq!(out.kept[0].contacts[0].area, 0.0);
    let seat = &out.kept[1].contacts[0];
    println!("{:?} N on {:.2} mm²", seat.force, seat.area);
    assert!(seat.area > 0.0);
    // What is more than the bending goes through the places that touch.
    let through = 4.0 * seat.force[2].abs();
    close(force(1), force(0) + through, 0.02, "it presses");
}

/// Two blocks drawn 0.03 mm into each other, 30 mm high together: the pressure
/// rises with the overlap that counts, to 210 MPa.
#[test]
fn an_overlap_comes_little_by_little() {
    let mut model = stack(ContactLaw::Smooth, |p, m| hold(p, m, "z1", 2, 0.0));
    model.contacts[0].start = Start::Set(-0.03);
    for eased in [true, false] {
        let study = Study {
            eased,
            keep: Keep::All,
            ..Study::new(&model, vec![steel(), steel()])
        };
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        assert!(out.kept.len() > 2);
        for step in out.kept.iter().filter(|k| k.history > 0) {
            let part = out.history[step.history].at.part;
            let counts = if eased { part } else { 1.0 };
            let force = step.contacts[0].force[2].abs();
            close(force, counts * YOUNG * 1e-3 * AREA, 1e-3, "press");
        }
    }
}

/// Faces pressed with 100 MPa and a friction of 0.3 would hold 30 MPa; the limit
/// is 4: with much more the pull at the top tips the block and its back edge lifts.
#[test]
fn friction_has_a_limit() {
    let (press, most) = (100.0, 4.0);
    let mut model = stack(ContactLaw::Friction(0.3), |p, m| {
        force_on(p, m, "z1", [0.0, 0.0, -press * AREA]);
        p.restraints.clear();
        hold(p, m, "z1", 0, 0.05);
        hold(p, m, "z1", 1, 0.0);
    });
    model.contacts[0].most = Some(most);
    let mut study = Study::new(&model, vec![steel(), steel()]);
    study.stages = vec![
        Stage::all("Press", 1, 1.0).with_supports(0.0),
        Stage::all("Pull", 1, 1.0),
    ];
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let seat = &out.kept[1].contacts[0];
    close(seat.force[2], -press * AREA, 1e-3, "press");
    close(seat.force[0], most * AREA, 5e-3, "friction");
}
