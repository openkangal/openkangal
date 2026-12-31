// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places of rest and the small swings about them, against closed forms.

use super::*;
use crate::{Effort, JointSpring, MotionError, Push, Rest, Spring, StartAt, Stop};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const LENGTH: f64 = 300.0;
const MASS: f64 = 1e-3;

/// A bar on a pivot at the origin that is drawn towards `to`.
fn pendulum(to: DVec3) -> Model {
    Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("Bar", MASS, DVec3::ZERO, to * LENGTH),
        ],
        joints: vec![hinge("Pivot", [0, 1], DVec3::ZERO)],
        gravity: DVec3::NEG_Y * G,
        ..Model::default()
    }
}

fn tried(model: &Model) -> Result<Outcome, MotionError> {
    let settings = Settings {
        time: 0.1,
        kept: 2,
        from_rest: true,
        ..Settings::default()
    };
    run(model, &settings, &mut |_| true)
}

fn rested(model: &Model) -> Rest {
    let out = tried(model).unwrap_or_else(|e| panic!("{e}"));
    // What is let go there stays there.
    for (a, b) in out.moments[0].places.iter().zip(&out.moments[2].places) {
        assert!(a.at.distance(b.at) < 1e-5, "{} {}", a.at, b.at);
    }
    out.rest.unwrap()
}

#[test]
fn a_bar_let_go_comes_to_hang() {
    let rest = rested(&pendulum(DVec3::X));
    assert_near(rest.values[0][0], -FRAC_PI_2, 1e-8);
    // m g l / 2 over m l² / 3.
    let square = 1.5 * G / LENGTH;
    assert_eq!(rest.motions.len(), 1);
    assert_near(rest.motions[0].square, square, 1e-5 * square);
    let frequency = rest.motions[0].frequency().unwrap();
    assert_near(frequency, square.sqrt() / TAU, 1e-5);
    assert_near(rest.motions[0].damping, 0.0, 1e-9);
}

#[test]
fn a_bar_on_its_head_stands_until_it_is_touched() {
    let rest = rested(&pendulum(DVec3::Y));
    assert_near(rest.values[0][0], 0.0, 1e-8);
    let square = -1.5 * G / LENGTH;
    assert!(rest.motions[0].falls());
    assert_near(rest.motions[0].square, square, 1e-5 * -square);
    // A touch, and it goes all the way down.
    let mut touched = pendulum(DVec3::Y);
    touched.start = vec![StartAt {
        joint: 0,
        along: Along::Turn,
        value: Some(0.01),
        speed: None,
    }];
    assert_near(rested(&touched).values[0][0], PI, 1e-8);
}

/// Two equal masses on two equal threads: `g / l (2 -+ sqrt 2)` (a textbook
/// answer, in every direction once; here the hinges leave one).
#[test]
fn a_double_pendulum_has_its_two_swings() {
    let at = |k: f64| DVec3::NEG_Y * (k * LENGTH);
    let mut model = pendulum(DVec3::NEG_Y);
    model.bodies = vec![
        Body::ground("Frame"),
        ball("First", MASS, 0.1, at(1.0)),
        ball("Second", MASS, 0.1, at(2.0)),
    ];
    model.joints.push(hinge("Knee", [1, 2], at(1.0)));
    model.start = vec![StartAt {
        joint: 0,
        along: Along::Turn,
        value: Some(1.0),
        speed: None,
    }];
    let rest = rested(&model);
    for (m, by) in rest.motions.iter().zip([-1.0, 1.0]) {
        let want = G / LENGTH * (2.0 + by * 2f64.sqrt());
        assert_near(m.square, want, 1e-4 * want);
    }
    assert!(!rest.without_energy);
}

/// Two links that hang, pushed at the end along the lower one towards its
/// joint, whichever way it turns. By hand (angles of both links, equations of
/// motion without energy) the squares are 31.1708 and 115.029 at 5 N, a pair
/// 48.1 +- 6.75981i at 10 N, whose swing grows with 0.486147 1/s, and
/// 7.939 and -11.739 at 20 N, which falls away with 3.42623 1/s.
#[test]
fn a_push_that_turns_with_its_part_makes_a_swing_grow() {
    let at = |k: f64| DVec3::NEG_Y * (k * 200.0);
    let grows = |push: f64| {
        let mut model = pendulum(DVec3::NEG_Y);
        model.bodies = vec![
            Body::ground("Frame"),
            ball("First", MASS, 0.1, at(1.0)),
            ball("Second", MASS, 0.1, at(2.0)),
        ];
        model.joints.push(hinge("Knee", [1, 2], at(1.0)));
        model.pushes = vec![Push {
            name: "Jet".into(),
            body: 2,
            at: at(2.0),
            force: DVec3::Y * push,
            moment: DVec3::ZERO,
            turns: true,
            course: Effort::even(1.0),
            by: None,
        }];
        let rest = tried(&model).unwrap().rest.unwrap();
        assert!(rest.without_energy);
        // What is the same both ways of it would hold up to 14.5 N.
        assert!(push > 14.0 || rest.motions.iter().all(|m| !m.falls()));
        assert_eq!(rest.is_unstable(), rest.grows > 0.0);
        rest.grows
    };
    assert_eq!(grows(5.0), 0.0);
    assert_near(grows(10.0), 0.486147, 1e-3);
    assert_near(grows(20.0), 3.42623, 1e-3);
}

/// In a chain of equal links the pull to the side is the same everywhere and
/// each link carries the weight below it: the slopes rise evenly.
#[test]
fn a_chain_of_links_hangs_as_statics_say() {
    let ways = [(60.0, -80.0), (80.0, -60.0), (60.0, 80.0), (80.0, 60.0)];
    let mut model = Model {
        bodies: vec![Body::ground("Frame")],
        gravity: DVec3::NEG_Y * G,
        ..Model::default()
    };
    let mut at = DVec3::ZERO;
    for (i, (x, y)) in ways.into_iter().enumerate() {
        let next = at + DVec3::new(x, y, 0.0);
        model.bodies.push(bar(&format!("Link {i}"), MASS, at, next));
        model
            .joints
            .push(hinge(&format!("Pin {i}"), [i, i + 1], at));
        at = next;
    }
    model.joints.push(hinge("Last", [4, 0], at));
    let rest = rested(&model);
    assert_eq!(rest.motions.len(), 2);
    assert!(rest.motions.iter().all(|m| m.square > 0.0));
    let slope = |i: usize| {
        let (x, y) = ways[i];
        let way = rest.places[i + 1].turn * DVec3::new(x, y, 0.0);
        way.y / way.x
    };
    let slopes: Vec<f64> = (0..4).map(slope).collect();
    let step = slopes[1] - slopes[0];
    assert!(step > 0.0);
    for w in slopes.windows(2) {
        assert_near(w[1] - w[0], step, 1e-6);
    }
    assert_near(slopes[0], -1.5 * step, 1e-6);
}

fn slide(spring: f64, damping: f64) -> Model {
    let mut model = Model {
        bodies: vec![Body::ground("Frame"), ball("Load", MASS, 10.0, DVec3::ZERO)],
        gravity: DVec3::NEG_Y * G,
        ..Model::default()
    };
    model.joints = vec![Joint::new(
        "Guide",
        JointKind::Prismatic,
        [0, 1],
        DVec3::ZERO,
        DVec3::Y,
    )];
    model.joint_springs = vec![JointSpring {
        name: "Spring".into(),
        joint: 0,
        along: Along::Slide,
        stiffness: spring,
        damping,
        free_at: 0.0,
    }];
    model
}

#[test]
fn a_load_sinks_into_its_spring_and_bounces_on_it() {
    let (spring, damping) = (2.0, 0.01);
    let rest = rested(&slide(spring, damping));
    assert_near(rest.values[0][1], -MASS * G / spring, 1e-7);
    let own = (spring / MASS).sqrt();
    let motion = &rest.motions[0];
    assert_near(motion.frequency().unwrap(), own / TAU, 1e-5 * own);
    let ratio = damping / (2.0 * MASS * own);
    assert_near(motion.damping, ratio, 1e-5 * ratio);
}

/// A force that falls by the way it goes: it rests where both are equal, and
/// the fall of the force is a part of the stiffness.
#[test]
fn a_force_by_a_table_over_the_way_takes_part() {
    let mut model = slide(2.0, 0.0);
    model.gravity = DVec3::ZERO;
    model.pushes = vec![Push {
        name: "Magnet".into(),
        body: 1,
        at: DVec3::ZERO,
        force: DVec3::Y,
        moment: DVec3::ZERO,
        turns: false,
        course: Effort::new(|now| 30.0 - 1.0 * now.value),
        by: Some((0, Along::Slide)),
    }];
    let rest = rested(&model);
    assert_near(rest.values[0][1], 10.0, 1e-7);
    assert_near(rest.motions[0].square, 3.0 / MASS, 1e-2);
}

#[test]
fn what_nothing_holds_finds_no_rest() {
    let mut model = slide(0.0, 0.0);
    model.joint_springs.clear();
    assert_eq!(tried(&model).unwrap_err(), MotionError::NoRest);
    // On its stop it rests.
    model.stops = vec![Stop {
        name: "End".into(),
        joint: 0,
        along: Along::Slide,
        lower: -50.0,
        upper: f64::INFINITY,
        stiffness: 100.0,
        bounce: 0.3,
    }];
    let out = rested(&model);
    assert_near(out.values[0][1], -50.0 - MASS * G / 100.0, 1e-6);
    assert_near(out.motions[0].damping, 0.0, 1e-6);
}

#[test]
fn without_forces_it_stays_where_it_is() {
    let mut model = pendulum(DVec3::X);
    model.gravity = DVec3::ZERO;
    let rest = rested(&model);
    assert_near(rest.values[0][0], 0.0, 1e-15);
    assert_eq!(rest.motions[0].square, 0.0);
    // One that is driven has nothing to look for.
    model.drives = vec![turns(0, Law::even(0.0, 1.0))];
    let out = tried(&model).unwrap();
    assert!(out.rest.unwrap().motions.is_empty());
    assert_near(out.moments[2].joints[0].values[0], 0.1, 1e-9);
}

/// A bar with a spring to the side of its pivot, let go from far off: where
/// it rests the moments are equal.
#[test]
fn a_spring_and_a_weight_share_the_bar() {
    let mut model = pendulum(DVec3::X);
    let post = DVec3::Y * LENGTH;
    model.springs = vec![Spring {
        name: "Spring".into(),
        bodies: [0, 1],
        points: [post, DVec3::X * LENGTH],
        stiffness: 0.05,
        damping: 0.0,
        length: 100.0,
    }];
    let rest = rested(&model);
    let end = 2.0 * rest.places[1].at;
    let pull = post - end;
    let force = 0.05 * (pull.length() - 100.0) * pull.normalize();
    let moment = end.cross(force).z - 0.5 * end.x * MASS * G;
    assert_near(moment, 0.0, 1e-5);
    assert!(rest.motions[0].square > 0.0);
}
