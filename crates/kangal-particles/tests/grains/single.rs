// SPDX-License-Identifier: AGPL-3.0-or-later
//! One grain, whose way is known in closed form.

use crate::parts::{floor, followed, rub, study, G};
use glam::DVec3;
use kangal_particles::grains::{Frame, Grain, Rub, Seen, Settings, Shape};

const R: f64 = 0.01;

fn only(f: &Frame) -> &Seen {
    assert_eq!(f.grains.len(), 1);
    &f.grains[0]
}

/// How deep a resting ball sinks into the floor (Hertz).
fn sunk(young: f64) -> f64 {
    let weight = 2500.0 * 4.0 / 3.0 * std::f64::consts::PI * R.powi(3) * G;
    let stiff = 4.0 / 3.0 * young / (2.0 * (1.0 - 0.0625)) * R.sqrt();
    (weight / stiff).powf(2.0 / 3.0)
}

/// Thrown flat over the floor, it slips until it rolls, at 5/7 of its speed
/// after 2 v / (7 µ g).
#[test]
fn a_ball_that_slides_begins_to_roll() {
    let (speed, friction) = (1.0, 0.3);
    let mut s = study(R, 1e7, rub(0.5, friction, 0.0));
    s.walls.push(floor(1.0, 0.0));
    s.start.push(Grain {
        velocity: DVec3::X * speed,
        ..Grain::at(0, DVec3::new(-0.8, 0.0, R - sunk(1e7)))
    });
    let rolls = 2.0 * speed / (7.0 * friction * G);
    s.end = 4.0 * rolls;
    let out = followed(
        &s,
        &Settings {
            frames: 400,
            ..Settings::default()
        },
    );
    for f in &out.frames {
        let g = only(f);
        let want = match f.time < rolls {
            true => speed - friction * G * f.time,
            false => 5.0 / 7.0 * speed,
        };
        assert!(
            (g.velocity.x - want).abs() < 0.01,
            "{} at {}",
            g.velocity.x,
            f.time
        );
        assert!(g.velocity.y.abs() < 1e-9);
    }
}

/// With a moment µr R N against it, a rolling ball slows down by 5/7 µr g.
#[test]
fn a_rolling_ball_comes_to_rest() {
    let (speed, rolling) = (0.3, 0.02);
    let mut s = study(R, 1e7, rub(0.5, 0.5, rolling));
    s.walls.push(floor(1.0, 0.0));
    s.start.push(Grain {
        velocity: DVec3::X * speed,
        spin: DVec3::Y * (speed / R),
        ..Grain::at(0, DVec3::new(-0.5, 0.0, R - sunk(1e7)))
    });
    let slows = 5.0 / 7.0 * rolling * G;
    s.end = 1.3 * speed / slows;
    let out = followed(
        &s,
        &Settings {
            frames: 100,
            ..Settings::default()
        },
    );
    for f in &out.frames {
        let want = (speed - slows * f.time).max(0.0);
        let own = only(f).velocity.x;
        assert!(
            (own - want).abs() < 0.02 * speed,
            "{own} for {want} at {}",
            f.time
        );
    }
    let way = only(out.frames.last().unwrap()).at.x + 0.5;
    assert!((way / (0.5 * speed * speed / slows) - 1.0).abs() < 0.03);
}

/// On a slope steeper than atan(7/2 µ) a ball slips, on a flatter one it
/// rolls: 5/7 g sin a. The slope is made by the pull.
#[test]
fn a_ball_runs_down_a_slope() {
    for (angle, friction, rolls) in [(20.0f64, 0.3, true), (60.0, 0.2, false)] {
        let (sin, cos) = angle.to_radians().sin_cos();
        let mut s = study(R, 1e7, rub(0.5, friction, 0.0));
        s.gravity = G * DVec3::new(sin, 0.0, -cos);
        s.walls.push(floor(2.0, 0.0));
        s.start.push(Grain::at(0, DVec3::new(-1.8, 0.0, R)));
        s.end = 0.4;
        let out = followed(&s, &Settings::default());
        let want = match rolls {
            true => 5.0 / 7.0 * G * sin,
            false => G * (sin - friction * cos),
        };
        let fast = only(out.frames.last().unwrap()).velocity.x;
        assert!((fast / (want * 0.4) - 1.0).abs() < 0.01, "{fast}");
    }
}

/// Dropped, it comes back up to e² of the height, and the push on the floor
/// over all of the time is its weight.
#[test]
fn a_dropped_ball_bounces_as_asked() {
    let (height, bounce) = (0.2, 0.8);
    let mut s = study(R, 1e8, rub(bounce, 0.0, 0.0));
    s.walls.push(floor(1.0, 0.0));
    s.start.push(Grain::at(0, DVec3::Z * (R + height)));
    let fall = (2.0 * height / G).sqrt();
    s.end = fall * (1.0 + 2.0 * bounce);
    let out = followed(
        &s,
        &Settings {
            frames: 2000,
            ..Settings::default()
        },
    );
    let after = out.frames.iter().filter(|f| f.time > 1.2 * fall);
    let top = after.map(|f| only(f).at.z).fold(0.0, f64::max);
    assert!(
        ((top - R) / (bounce * bounce * height) - 1.0).abs() < 0.01,
        "{top}"
    );
    let mass = out.samples[0].mass;
    let score = out.mean[0].triangles.iter().map(|t| t.force.z).sum::<f64>();
    // The change of its speed at the blow, by the time.
    let blow = mass * (1.0 + bounce) * (2.0 * G * height).sqrt() / s.end;
    assert!((score / -blow - 1.0).abs() < 0.02, "{score} for {blow}");
    // Hertz with the damper of this bounce, integrated outside of the program:
    // 5.09 % of the radius; without a damper it would be 5.54 %.
    let deepest = out.deepest;
    assert!((deepest / 0.0509 - 1.0).abs() < 0.01, "{deepest}");
}

/// Hung under a plate, a sticky grain stays when the pull of the sticking,
/// 2 π R Γ, is more than its weight, else it falls.
#[test]
fn a_sticky_grain_holds_its_weight() {
    let mut s = study(0.001, 1e6, rub(0.2, 0.3, 0.0));
    let weight = 2500.0 * Shape::ball(0.001).volume() * G;
    let needed = weight / (2.0 * std::f64::consts::PI * 0.001);
    s.walls.push(floor(0.1, 0.0));
    s.end = 0.1;
    for (part, stays) in [(1.3, true), (0.7, false)] {
        s.rubs = vec![vec![Rub {
            sticky: part * needed,
            ..rub(0.2, 0.3, 0.0)
        }]];
        s.start = vec![Grain::at(0, DVec3::Z * -0.000_999_9)];
        let out = followed(&s, &Settings::default());
        let z = only(out.frames.last().unwrap()).at.z;
        assert_eq!(z > -0.001_01, stays, "{z}");
    }
}

/// A rod put down upright on its end falls over and comes to lie flat.
#[test]
fn a_rod_falls_over() {
    let mut s = study(R, 1e7, rub(0.3, 0.5, 0.01));
    s.kinds[0].shape = Shape::rod(0.005, 0.04).unwrap();
    s.walls.push(floor(1.0, 0.0));
    s.start.push(Grain {
        // Its long axis is one of its own: a little off the upright.
        turn: glam::DQuat::from_rotation_y(1.4),
        ..Grain::at(0, DVec3::Z * 0.0205)
    });
    s.end = 1.5;
    let out = followed(&s, &Settings::default());
    let last = only(out.frames.last().unwrap());
    assert!((last.at.z - 0.005).abs() < 2e-4, "{}", last.at.z);
    assert!(out.samples.last().unwrap().energy < 1e-3 * out.samples[0].mass * G * 0.02);
}
