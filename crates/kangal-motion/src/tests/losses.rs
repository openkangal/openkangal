// SPDX-License-Identifier: AGPL-3.0-or-later
//! Friction and stops.

use super::*;
use crate::hand::sliding_distance;
use crate::{By, Friction, StartAt, Stop};

fn block(friction: f64, speed: f64) -> Model {
    let mut guide = Joint::new("Guide", JointKind::Prismatic, [0, 1], DVec3::ZERO, DVec3::X);
    guide.friction = Some(Friction {
        coefficient: friction,
        ..Friction::default()
    });
    Model {
        bodies: vec![
            Body::ground("Floor"),
            ball("Block", 1e-3, 10.0, DVec3::ZERO),
        ],
        joints: vec![guide],
        gravity: DVec3::NEG_Z * G,
        start: vec![StartAt {
            joint: 0,
            along: Along::Slide,
            value: None,
            speed: Some(speed),
        }],
        ..Model::default()
    }
}

#[test]
fn a_block_slides_until_friction_has_its_energy() {
    let model = block(0.3, 1000.0);
    let out = go(&model, 0.5, 20);
    let last = &out.moments[20];
    let want = sliding_distance(1000.0, 0.3, G);
    assert_near(last.joints[0].values[1], want, 1e-3 * want);
    assert_near(last.energy.lost, 0.5 * 1e-3 * 1e6, 1e-3 * 500.0);
    assert!(out.quality.imbalance < 1e-5, "{:?}", out.quality);
}

/// On a slope it stays below the angle of friction, but for a creep slower
/// than what counts as standing, and slides above it.
#[test]
fn a_slope_holds_up_to_the_angle_of_friction() {
    for (angle, slides) in [(0.2f64, false), (0.4, true)] {
        let mut model = block(0.3, 0.0);
        model.gravity = DVec3::new(angle.sin(), 0.0, -angle.cos()) * G;
        let out = go(&model, 0.2, 5);
        let way = out.moments[5].joints[0].values[1];
        if slides {
            let a = G * (angle.sin() - 0.3 * angle.cos());
            assert_near(way, 0.5 * a * 0.04, 1e-2 * way);
        } else {
            assert!((0.0..0.2 * model.slow).contains(&way), "{way}");
        }
    }
}

/// The torque that turns a loaded pin: friction times force times radius.
#[test]
fn a_loaded_pin_takes_its_torque() {
    let mut pivot = hinge("Pin", [0, 1], DVec3::ZERO);
    pivot.friction = Some(Friction {
        coefficient: 0.1,
        radius: 8.0,
        drag: 5.0,
        ..Friction::default()
    });
    let model = Model {
        bodies: vec![
            Body::ground("Frame"),
            ball("Wheel", 1e-2, 50.0, DVec3::ZERO),
        ],
        joints: vec![pivot],
        drives: vec![turns(0, Law::even(0.0, 20.0))],
        gravity: DVec3::NEG_Y * G,
        ..Model::default()
    };
    let out = go(&model, 1.0, 4);
    let want = 0.1 * 1e-2 * G * 8.0 + 5.0;
    for m in &out.moments {
        assert_near(m.drives[0].effort, want, 1e-6);
    }
    assert_near(out.moments[4].energy.lost, 20.0 * want, 1e-4);
}

#[test]
fn a_stop_gives_back_the_part_of_the_speed_it_is_told() {
    for bounce in [0.4, 1.0] {
        let mut model = block(0.0, 500.0);
        model.gravity = DVec3::ZERO;
        model.stops = vec![Stop {
            name: "Stop".into(),
            joint: 0,
            along: Along::Slide,
            lower: f64::NEG_INFINITY,
            upper: 50.0,
            stiffness: 1e3,
            bounce,
        }];
        let out = go(&model, 0.2, 40);
        let last = out.moments[40].joints[0];
        assert_near(last.speeds[1], -500.0 * bounce, 2.0);
        let deepest = out.moments.iter().map(|m| m.joints[0].values[1]);
        assert!(deepest.fold(0.0, f64::max) < 51.0);
        assert!(out.quality.imbalance < 1e-4, "{:?}", out.quality);
    }
}

/// A block of 1 kg meets an elastic stop of 1e6 N/m at 1 m/s: v sqrt(k m) =
/// 1000 N, pi sqrt(m / k) = 3.14 ms long. The kept moments, 50 ms apart, lie
/// beside it.
#[test]
fn a_blow_between_the_kept_moments_is_found() {
    let mut model = block(0.0, 1000.0);
    // t, N/mm.
    let (mass, stiffness) = (1e-3, 1e3);
    model.stops = vec![Stop {
        name: "End".into(),
        joint: 0,
        along: Along::Slide,
        lower: f64::NEG_INFINITY,
        upper: 120.0,
        stiffness,
        bounce: 1.0,
    }];
    let out = go(&model, 0.5, 10);
    let pushed = |m: &crate::Moment| {
        let own = m.applied.iter().filter(|a| a.by == By::Stop(0));
        own.map(|a| a.force.length()).fold(0.0, f64::max)
    };
    assert_eq!(out.moments.len(), 11);
    assert!(out.moments.iter().all(|m| pushed(m) == 0.0), "beside it");
    assert_eq!(out.peaks.len(), 1);
    let peak = &out.peaks[0];
    let want = 1000.0 * (stiffness * mass).sqrt();
    assert_near(pushed(peak), want, 1e-2 * want);
    let lasts = std::f64::consts::PI * (mass / stiffness).sqrt();
    assert_near(peak.time, 0.12 + 0.5 * lasts, 0.05 * lasts);
    // All of it is of one instant: the stop alone slows the block.
    let slowed = peak.accelerations[1].along.x;
    assert_near(-mass * slowed, pushed(peak), 1e-9 * want);
    let loads = crate::on_body(&model, peak, 1).unwrap();
    assert!(loads.left[0] < 1e-9, "{:?}", loads.left);
    let times: Vec<f64> = out.every().iter().map(|m| m.time).collect();
    assert!(times.len() == 12 && times.windows(2).all(|w| w[0] < w[1]));
}

/// What changes slowly against the kept moments gets no more of them.
#[test]
fn a_smooth_motion_has_no_peaks_beside_its_moments() {
    let out = go(&block(0.3, 1000.0), 0.1, 200);
    assert!(out.peaks.is_empty(), "{}", out.peaks.len());
}
