// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints between points in the steps of a nonlinear study.

use crate::coupling::{FaceRef, Link, LinkKind, Model, Point, PointJoint, Section};
use crate::nonlinear::test_parts::*;
use crate::nonlinear::{Ending, Hardening, NodeRef, Outcome, Stage, Study};

const SIDE: f64 = 10.0;
const LONG: f64 = 40.0;

/// Two bars along x with a gap of 5, the first held at its start, each with a
/// point at its end in the gap (0 and 1) and the second with one at its far
/// end (2), where `force` acts. `join` makes the joint.
fn bars(join: impl FnOnce(&Model) -> PointJoint, force: [f64; 3]) -> Model {
    let mut model = Model::default();
    let bar = |from: f64| {
        block([LONG, SIDE, SIDE], [4, 1, 1], true, move |p| {
            [p[0] + from, p[1], p[2]]
        })
    };
    let first = bar(0.0);
    let mut held = empty();
    held.restrain_set(&first, "x0", [true; 3], 0.0).unwrap();
    model.body("First", first, held);
    model.body("Second", bar(LONG + 5.0), empty());
    let ends = [
        (LONG, 0, "x1"),
        (LONG + 5.0, 1, "x0"),
        (2.0 * LONG + 5.0, 1, "x1"),
    ];
    for (x, body, face) in ends {
        let point = model.point(Point::new(format!("At {x}"), [x, 0.5 * SIDE, 0.5 * SIDE]));
        model.links.push(Link {
            name: format!("Link at {x}"),
            point,
            face: FaceRef::new(body, face),
            kind: LinkKind::Spreading,
            zone: None,
        });
    }
    model.points[2].force = force;
    let joint = join(&model);
    model.joints.push(joint);
    model
}

const MIDDLE: [f64; 3] = [LONG + 2.5, 0.5 * SIDE, 0.5 * SIDE];

fn last(out: &Outcome) -> &crate::nonlinear::KeptStep {
    assert_eq!(out.ending, Ending::Complete);
    out.kept.last().unwrap()
}

/// Elastic bodies on a bushing that also holds two motions and is tightened:
/// every number as in the static case.
#[test]
fn a_bushing_carries_the_same_as_in_the_static_case() {
    let model = bars(
        |_| {
            let mut out = PointJoint::new("Bushing", 0, Some(1), MIDDLE)
                .along([1.0, 1.0, 0.0])
                .stiff([4e3, 2e3, 1e3, 3e6, 2e6, 1e6]);
            out.held[2] = Some(0.05);
            out.held[3] = Some(0.0);
            out.at_rest[0] = 150.0;
            out
        },
        [300.0, -200.0, 100.0],
    );
    let still = model.solve().unwrap();
    let out = compute(&Study::new(&model, vec![steel(), steel()]));
    let (got, want) = (last(&out).joints[0], still.joints[0]);
    println!("{got:?}\n{want:?}");
    let size = |v: &[f64]| v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    for (got, want) in [
        (&got.force[..3], &want.force[..3]),
        (&got.force[3..], &want.force[3..]),
        (&got.motion[..3], &want.motion[..3]),
        (&got.motion[3..], &want.motion[3..]),
    ] {
        for (a, b) in got.iter().zip(want) {
            assert!((a - b).abs() <= 1e-3 * size(want), "{a} is not {b}");
        }
    }
    let quality = out.history.last().unwrap().quality;
    assert!(quality.balance < 1e-3, "{quality:?}");
}

/// A bar that yields, pulled through a spring: the spring gets longer by the
/// force, the bar by its plastic strain, and when the pull is gone only that
/// is left.
#[test]
fn a_bar_yields_behind_a_spring() {
    let (stiffness, stress, tangent) = (5e4, 300.0, 10_000.0);
    let pull = stress * SIDE * SIDE;
    let mut model = bars(
        |m| PointJoint::spring("Spring", [0, 1], &m.points, stiffness, 0.0).unwrap(),
        [pull, 0.0, 0.0],
    );
    // The spring only pulls along its line, so the second bar is led; the
    // first may get thinner.
    let mesh = model.bodies[1].mesh.clone();
    for (set, dof) in [("y0", 1), ("z0", 2)] {
        hold(&mut model.bodies[1].problem, &mesh, set, dof, 0.0);
    }
    let mesh = model.bodies[0].mesh.clone();
    let mut led = empty();
    for (set, dof) in [("x0", 0), ("y0", 1), ("z0", 2)] {
        hold(&mut led, &mesh, set, dof, 0.0);
    }
    model.bodies[0].problem = led;
    let hard = Hardening::bilinear(YIELD, tangent, YOUNG);
    let mut study = Study::new(&model, vec![metal(hard), steel()]);
    study.stages = vec![Stage::all("Pull", 1, 1.0), Stage::all("Release", 1, 0.0)];
    let end = nearest(&model.bodies[1].mesh, [2.0 * LONG + 5.0, 0.0, 0.0]);
    study.watched.push(NodeRef { body: 1, node: end });
    let out = compute(&study);
    let joint = |k: usize| out.kept[k].joints[0];
    close(joint(0).force[0], pull, 1e-3, "force in the spring");
    close(joint(0).motion[0], pull / stiffness, 1e-3, "its stretch");
    let flowed = LONG * (stress - YIELD) * (1.0 / tangent - 1.0 / YOUNG);
    let elastic = 2.0 * LONG * stress / YOUNG + pull / stiffness;
    let moved = |k: usize| out.history[out.kept[k].history].watched[0][0];
    close(moved(0), elastic + flowed, 2e-3, "the end when pulled");
    close(moved(1), flowed, 2e-3, "the end when released");
    assert!(last(&out).joints[0].force[0].abs() < 1e-3 * pull);
}

/// A joint to the ground holds a bar that nothing else holds: the forces are
/// in balance with what it carries, and a bolt tells everything it carries.
#[test]
fn a_joint_to_the_ground_counts_in_the_balance() {
    let force = [0.0, 200.0, -1_000.0];
    let mut model = bars(|_| PointJoint::fixed("Ground", (1, None), MIDDLE), force);
    model.bolts.push(crate::coupling::Bolt {
        name: "Rod".into(),
        ends: [0, 1],
        section: Section::round(6.0),
        material: empty().material,
        preload: None,
    });
    let still = model.solve().unwrap();
    let out = compute(&Study::new(&model, vec![steel(), steel()]));
    let quality = out.history.last().unwrap().quality;
    assert!(quality.balance < 1e-3, "{quality:?}");
    let kept = last(&out);
    // On its first point: against the load.
    close(
        kept.joints[0].force[2],
        still.joints[0].force[2],
        1e-3,
        "held",
    );
    let (got, want) = (&kept.bolts[0], &still.bolts[0]);
    close(got.shear, want.shear, 1e-2, "shear of the rod");
    close(got.bending[0], want.bending[0], 1e-2, "bending of the rod");
}

/// With small loads the joints that turn carry what those that do not carry:
/// a bushing that also holds and drives, beside a tightened bolt.
#[test]
fn joints_that_turn_agree_for_small_motions() {
    let mut model = bars(
        |_| {
            let mut out = PointJoint::new("Bushing", 0, Some(1), MIDDLE)
                .along([1.0, 1.0, 0.0])
                .stiff([4e3, 2e3, 1e3, 3e6, 2e6, 1e6]);
            out.held[2] = Some(0.002);
            out.held[3] = Some(0.0);
            out.at_rest[0] = 5.0;
            out
        },
        [3.0, -2.0, 1.0],
    );
    model.bolts.push(crate::coupling::Bolt {
        name: "Rod".into(),
        ends: [0, 1],
        section: Section::round(2.0),
        material: empty().material,
        preload: None,
    });
    let small = Study::new(&model, vec![steel(), steel()]);
    let large = Study {
        large: true,
        ..small.clone()
    };
    let (small, large) = (compute(&small), compute(&large));
    let (got, want) = (last(&large), last(&small));
    let size = |v: &[f64]| v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let alike = |got: &[f64], want: &[f64]| {
        for (a, b) in got.iter().zip(want) {
            assert!(
                (a - b).abs() <= 0.01 * size(want),
                "{got:?} is not {want:?}"
            );
        }
    };
    let (a, b) = (got.joints[0], want.joints[0]);
    alike(&a.force[..3], &b.force[..3]);
    alike(&a.force[3..], &b.force[3..]);
    alike(&a.motion[..3], &b.motion[..3]);
    alike(&a.motion[3..], &b.motion[3..]);
    let (a, b) = (&got.bolts[0], &want.bolts[0]);
    alike(&[a.tension, a.shear], &[b.tension, b.shear]);
    alike(&a.bending, &b.bending);
}

/// A bar on a hinge with a spring that turns, pushed at its far end by a force
/// that keeps its direction: it stands where `stiffness × angle` is
/// `force × arm × cos(angle)`, half a radian away.
#[test]
fn a_bar_turns_far_on_a_spring_hinge() {
    let (stiffness, angle) = (1_000.0, 0.5f64);
    let arm = 2.0 * LONG + 5.0 - MIDDLE[0];
    let force = stiffness * angle / (arm * angle.cos());
    let model = bars(
        |_| {
            let mut out = PointJoint::hinge("Hinge", (0, Some(1)), MIDDLE, [0.0, 0.0, 1.0]);
            out.stiffness[3][3] = stiffness;
            out
        },
        [0.0, force, 0.0],
    );
    let study = Study {
        large: true,
        ..Study::new(&model, vec![steel(), steel()])
    };
    let out = compute(&study);
    let joint = last(&out).joints[0];
    close(joint.motion[3], angle, 5e-3, "the angle");
    close(joint.force[3], stiffness * angle, 5e-3, "the moment");
    assert!(
        joint.motion[..3].iter().all(|m| m.abs() < 1e-3),
        "{joint:?}"
    );
    let quality = out.history.last().unwrap().quality;
    assert!(quality.balance < 1e-3, "{quality:?}");
}
