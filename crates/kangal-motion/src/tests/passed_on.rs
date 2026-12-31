// SPDX-License-Identifier: AGPL-3.0-or-later
//! Teeth, belts, cams and pins with play (docs/design/motion.md).

use super::*;
use crate::{
    chain_radius, lift, pin_wears, Belt, BeltWheel, By, Cam, Coupling, Effort, Flanks, Grip,
    JointSpring, MeshStiffness, MotionError, OnCam, Play, StartAt, Teeth,
};
use std::f64::consts::{PI, TAU};

/// A disc of steel about Z.
fn disc(name: &str, at: DVec3, [outer, bore, width]: [f64; 3]) -> Body {
    let (a, b) = (outer * outer, bore * bore);
    let mass = 7.85e-9 * PI * (a - b) * width;
    let polar = 0.5 * mass * (a + b);
    let flat = 0.5 * polar + mass * width * width / 12.0;
    let inertia = DMat3::from_diagonal(DVec3::new(flat, flat, polar));
    Body::new(name, mass, at, inertia)
}

fn torque(joint: usize, size: f64) -> Drive {
    Drive {
        name: "Torque".into(),
        joint,
        along: Along::Turn,
        how: How::Pushes(Effort::even(size)),
    }
}

/// 20 and 40 teeth of module 2, 20 mm wide, each on its hinge.
fn wheels(flanks: Flanks) -> Model {
    let second = DVec3::new(60.0, 0.0, 0.0);
    let mut out = Model {
        bodies: vec![
            Body::ground("Frame"),
            disc("Small", DVec3::ZERO, [20.0, 8.0, 20.0]),
            disc("Large", second, [40.0, 12.0, 20.0]),
        ],
        joints: vec![
            hinge("First", [0, 1], DVec3::ZERO),
            hinge("Second", [0, 2], second),
        ],
        ..Model::default()
    };
    out.teeth.push(Teeth {
        name: "Gear".into(),
        joints: [0, 1],
        radii: [20.0, 40.0],
        pressure: 20f64.to_radians(),
        helix: 0.0,
        flanks,
    });
    out
}

fn give(stiffness: f64, play: f64) -> Flanks {
    Flanks::Give {
        stiffness: MeshStiffness::Even(stiffness),
        play,
        bounce: 1.0,
        teeth: 20,
        error: [0.0; 2],
    }
}

/// 50 N·m against each other: 2500 N across the line of the axes and 909.926
/// along it in each bearing.
#[test]
fn an_exact_ratio_pushes_the_bearings_apart() {
    let mut m = wheels(Flanks::Exact { coupling: 0 });
    let ratio = m.teeth[0].ratio(&m).unwrap();
    assert_near(ratio, 2.0, 1e-12);
    m.couplings.push(Coupling {
        name: "Gear".into(),
        first: (0, Along::Turn),
        second: (1, Along::Turn),
        ratio,
    });
    m.drives.push(turns(0, Law::even(0.0, 1.0)));
    m.drives.push(torque(1, 100_000.0));
    let out = go(&m, 0.1, 4);
    let last = out.moments.last().unwrap();
    // The second wheel turns backwards and is braked.
    assert_near(last.teeth[0], 2660.444, 1e-2);
    for j in &last.joints {
        assert_near(j.force.length(), 2660.444, 1e-2);
    }
    assert_balanced(&m, &out);
}

/// The flanks part and meet again: 0.1 mm at 100 N along the line of action.
#[test]
fn a_wheel_crosses_its_play() {
    let mut m = wheels(give(321_745.0, 0.1));
    assert_near(m.teeth[0].own_swing(&m).unwrap(), 9657.0, 1.0);
    let base = 20.0 * 20f64.to_radians().cos();
    // From one flank to the other with 100 N: the second wheel stays free.
    m.start.push(StartAt {
        joint: 0,
        along: Along::Turn,
        value: Some(-0.05 / base),
        speed: None,
    });
    m.drives.push(torque(0, 100.0 * base));
    // Against each other as two masses with nothing between them.
    m.drives.push(torque(1, 100.0 * 2.0 * base));
    let time = 4.180711e-4;
    let out = go(&m, time * 0.999, 50);
    assert!(out.moments.iter().all(|m| m.teeth[0].abs() < 1e-6));
    let last = out.moments.last().unwrap();
    let fast = base * (last.joints[0].speeds[0] + 2.0 * last.joints[1].speeds[0]);
    assert_near(fast, 0.999 * 478.3875, 0.5);
    let on = go(&m, 1.05 * time, 50);
    assert!(on.moments.last().unwrap().teeth[0] > 0.0);
    assert!(on.quality.imbalance < 1e-4, "{:?}", on.quality);
}

/// It turns what it drives with the load along its line of action.
#[test]
fn flanks_that_give_carry_the_load() {
    let mut m = wheels(give(321_745.0, 0.05));
    if let Flanks::Give { bounce, .. } = &mut m.teeth[0].flanks {
        *bounce = 0.1;
    }
    m.drives.push(turns(0, Law::even(0.0, 10.0)));
    m.drives.push(torque(1, 10_000.0));
    m.joint_springs.push(JointSpring {
        name: "Oil".into(),
        joint: 1,
        along: Along::Turn,
        stiffness: 0.0,
        damping: 2000.0,
        free_at: 0.0,
    });
    let out = go(&m, 0.05, 20);
    let last = out.moments.last().unwrap();
    // 10 N·m and the drag at 5 rad/s on a radius of 40 cos 20.
    let base = 40.0 * 20f64.to_radians().cos();
    assert_near(last.joints[1].speeds[0], -5.0, 0.02);
    assert_near(last.teeth[0], (10_000.0 + 2000.0 * 5.0) / base, 5.0);
    assert_balanced(&m, &out);
}

fn belt(torque_on_second: f64, stop: bool) -> Model {
    let second = DVec3::new(300.0, 0.0, 0.0);
    let mut out = Model {
        bodies: vec![
            Body::ground("Frame"),
            disc("Small", DVec3::ZERO, [50.0, 5.0, 20.0]),
            disc("Large", second, [100.0, 5.0, 20.0]),
        ],
        joints: vec![
            hinge("First", [0, 1], DVec3::ZERO),
            hinge("Second", [0, 2], second),
        ],
        ..Model::default()
    };
    let wheel = |joint: usize, radius| BeltWheel {
        body: joint + 1,
        joint,
        radius,
        inside: true,
    };
    out.belts.push(Belt {
        name: "Belt".into(),
        wheels: vec![wheel(0, 50.0), wheel(1, 100.0)],
        stiffness: 20_000.0,
        damping: 1.0,
        pull: 200.0,
        mass: 0.0,
        grip: Grip::Friction(0.3),
    });
    out.drives.push(turns(0, Law::even(0.0, 100.0)));
    if stop {
        out.drives.push(turns(1, Law::still(0.0)));
    } else {
        out.start.push(StartAt {
            joint: 1,
            along: Along::Turn,
            value: None,
            speed: Some(50.0),
        });
        out.drives.push(torque(1, -torque_on_second));
    }
    out
}

/// 6 N·m on the small wheel: 260 and 140 N, and 0.5923 % of the speed lost.
#[test]
fn a_belt_carries_its_torque_and_creeps() {
    let mut m = belt(12_000.0, false);
    m.joint_springs.push(JointSpring {
        name: "Oil".into(),
        joint: 1,
        along: Along::Turn,
        stiffness: 0.0,
        damping: 20.0,
        free_at: 0.0,
    });
    // The damper takes 20 N·mm s of the torque.
    if let How::Pushes(e) = &mut m.drives[1].how {
        *e = Effort::even(-12_000.0 + 20.0 * 49.7);
    }
    let out = go(&m, 1.5, 30);
    let last = out.moments.last().unwrap();
    let mut pulls = last.belts[0].pulls.clone();
    pulls.sort_by(f64::total_cmp);
    assert_near(pulls[0], 140.178, 0.5);
    assert_near(pulls[1], 260.178, 0.5);
    let lost = 1.0 - 2.0 * last.joints[1].speeds[0] / 100.0;
    assert_near(lost, 0.005_922_95, 5e-5);
    assert!(last.belts[0].slides.iter().all(|v| v.abs() < 1e-3));
}

/// A wheel that is held lets the belt slide at `e` to the friction times the
/// smaller wrap, that of the driving wheel.
#[test]
fn a_belt_slides_at_the_limit_of_its_friction() {
    let m = belt(0.0, true);
    let out = go(&m, 0.2, 20);
    let last = &out.moments.last().unwrap().belts[0];
    let (a, b) = (last.pulls[0], last.pulls[1]);
    let limit = (0.3 * 160.8119f64.to_radians()).exp();
    assert_near(a.max(b) / a.min(b), limit, 0.02);
    assert!(last.slides[0].abs() > 1000.0, "{last:?}");
}

#[test]
fn links_run_on_a_polygon() {
    assert_near(chain_radius(12.7, 17), 34.55791, 1e-5);
    let half = (0.5 * 12.7 / chain_radius(12.7, 17)).asin();
    assert_near(1.0 - half.cos(), 0.017_026_9, 1e-7);
}

/// A cam with a cycloidal rise of 10 mm over 120 degrees at 100 rad/s, its
/// roller 40 mm from the axis, on a slider of 1 kg.
fn cam(held: OnCam, spring: f64) -> Model {
    let rise = |angle: f64| {
        let be = 2.0 * PI / 3.0;
        let y = angle.rem_euclid(TAU) / be;
        let up = |y: f64| {
            [
                10.0 * (y - (TAU * y).sin() / TAU),
                10.0 / be * (1.0 - (TAU * y).cos()),
                TAU * 10.0 / (be * be) * (TAU * y).sin(),
            ]
        };
        match y {
            y if y < 1.0 => up(y),
            y if y < 2.0 => {
                let [s, v, a] = up(2.0 - y);
                [s, -v, a]
            }
            _ => [0.0; 3],
        }
    };
    let roller = DVec3::new(40.0, 0.0, 0.0);
    let mut out = Model {
        bodies: vec![
            Body::ground("Frame"),
            disc("Cam", DVec3::ZERO, [40.0, 5.0, 10.0]),
            ball("Follower", 1e-3, 10.0, roller),
        ],
        joints: vec![
            hinge("Turns", [0, 1], DVec3::ZERO),
            Joint::new("Slides", JointKind::Prismatic, [0, 2], roller, DVec3::X),
        ],
        cams: vec![Cam {
            name: "Cam".into(),
            bodies: [1, 2],
            at: DVec3::ZERO,
            axis: DVec3::Z,
            angle: 0.0,
            roller,
            lift: Law::new(rise),
            held,
        }],
        drives: vec![turns(0, Law::even(0.0, 100.0))],
        ..Model::default()
    };
    if spring > 0.0 {
        out.joint_springs.push(JointSpring {
            name: "Spring".into(),
            joint: 1,
            along: Along::Slide,
            stiffness: spring,
            damping: 0.0,
            free_at: -20.0,
        });
    }
    out
}

#[test]
fn a_follower_goes_as_its_cam_lifts() {
    let m = cam(OnCam::Both, 0.0);
    let turn = 2.0 * PI / 3.0 / 100.0;
    let out = go(&m, turn, 400);
    assert_eq!(out.freedom.left, 0);
    let fast = out.moments.iter().map(|m| m.joints[1].speeds[1]);
    assert_near(fast.fold(0.0, f64::max), 954.9297, 1e-3);
    let faster = out.moments.iter().map(|m| m.accelerations[2].along.x);
    assert_near(faster.fold(0.0, f64::max), 143_239.45, 0.1);
    for m in &out.moments {
        // The push leans by the slope of the line against the way.
        let along = 1e-3 * m.accelerations[2].along.x;
        let far = 40.0 + m.joints[1].values[1];
        let lean = m.joints[1].speeds[1] / 100.0 / far;
        assert_near(m.cams[0], along * (1.0 + lean * lean).sqrt(), 1e-6);
        assert_near(m.joints[1].force.length(), (along * lean).abs(), 1e-6);
    }
    assert_balanced(&m, &out);
    assert!(out.quality.imbalance < 1e-6, "{:?}", out.quality);
}

/// 143 N slow the follower at most: a spring that pulls more keeps it on the
/// cam, a weak one does not.
#[test]
fn a_weak_spring_lets_the_roller_leave() {
    let held = OnCam::Pushed {
        stiffness: 1e5,
        bounce: 0.3,
    };
    let least = |spring: f64| {
        let out = go(&cam(held, spring), 0.04, 200);
        let push = out.moments[25..].iter().map(|m| m.cams[0]);
        push.fold(f64::INFINITY, f64::min)
    };
    assert!(least(8.0) > 10.0);
    assert_eq!(least(1.0), 0.0);
}

/// A bar of 200 mm on a pin with a play of 0.5 mm swings a little slower:
/// 1.363211 Hz against 1.365165 on an exact hinge.
#[test]
fn a_pin_with_play_swings_slower() {
    let a: f64 = 0.02;
    let turned = |p: DVec3| glam::DQuat::from_rotation_z(a) * p;
    // On the lowest place of the hole, the bar turned about its pin.
    let pin = DVec3::new(0.0, -(0.5 + 9.81 / 1e4), 0.0);
    let end = pin + turned(DVec3::new(0.0, -200.0, 0.0));
    let mut swinging = bar("Bar", 1e-3, pin, end);
    // Seen from the joint both stand at the middle of the hole.
    let down = -pin;
    swinging.centre += down;
    let mut joint = hinge("Pin", [0, 1], DVec3::ZERO);
    joint.play = Some(Play {
        clearance: 0.5,
        radius: 5.5,
        stiffness: 1e4,
        bounce: 0.3,
        friction: 0.0,
    });
    let m = Model {
        bodies: vec![Body::ground("Frame"), swinging],
        joints: vec![joint],
        gravity: DVec3::new(0.0, -G, 0.0),
        ..Model::default()
    };
    // It first falls through its play; that shakes, and fades from the swing.
    let out = go(&m, 6.0, 6000);
    assert_eq!(out.freedom.left, 3);
    let angle: Vec<[f64; 2]> = (out.moments.iter())
        .map(|m| [m.time, m.joints[0].values[0] + a])
        .collect();
    let rises = angle.windows(2).filter(|w| w[0][1] < 0.0 && w[1][1] >= 0.0);
    let at: Vec<f64> = rises
        .map(|w| w[0][0] - w[0][1] * (w[1][0] - w[0][0]) / (w[1][1] - w[0][1]))
        .collect();
    let often = (at.len() - 1) as f64 / (at[at.len() - 1] - at[0]);
    assert_near(often, 1.3632, 5e-3);
    assert!(out.quality.imbalance < 1e-2, "{:?}", out.quality);
    let own = out.moments.last().unwrap().applied.iter();
    assert!(own.filter(|p| p.by == By::Joint(0)).count() >= 2);
}

/// 100 N on a pin of 10 mm that turns ten times, at 1e-8 mm²/N: a million
/// turns would take 0.1 mm.
#[test]
fn a_pin_wears_with_its_load_and_its_way() {
    let mut m = Model {
        bodies: vec![
            Body::ground("Frame"),
            disc("Wheel", DVec3::ZERO, [50.0, 5.0, 10.0]),
        ],
        joints: vec![hinge("Pin", [0, 1], DVec3::ZERO)],
        drives: vec![turns(0, Law::even(0.0, 10.0 * TAU))],
        ..Model::default()
    };
    m.gravity = DVec3::Y * (-100.0 / m.bodies[1].mass);
    let out = go(&m, 1.0, 100);
    let worn = pin_wears(&out, 0, [5.0, 10.0], 1e-8);
    assert_near(worn.depth, 1e-6, 1e-12);
    assert_near(worn.way, 10.0 * TAU * 5.0, 1e-6);
}

#[test]
fn what_cannot_be_is_refused() {
    let settings = |from_rest| Settings {
        from_rest,
        ..Settings::default()
    };
    let refused = |m: &Model, rest: bool| {
        let out = run(m, &settings(rest), &mut |_| true);
        assert!(matches!(out, Err(MotionError::BadValue(_))), "{out:?}");
    };
    let mut far = wheels(give(1e5, 0.0));
    far.teeth[0].radii = [20.0, 30.0];
    refused(&far, false);
    refused(&wheels(give(0.0, 0.0)), false);
    refused(&wheels(Flanks::Exact { coupling: 0 }), false);
    refused(&wheels(give(1e5, 0.1)), true);
    let mut wide = belt(0.0, false);
    wide.belts[0].wheels[1].radius = 400.0;
    refused(&wide, false);
    refused(&belt(0.0, false), true);
    // A table that does not go around.
    assert!(lift(&[[0.0, 0.0], [1.0, 1.0], [2.0, 1.0], [3.0, 0.0]]).is_err());
}
