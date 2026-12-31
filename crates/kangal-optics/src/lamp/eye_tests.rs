// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an eye sees of scenes worked by hand.

use super::super::tests::{ball, disc, order, point, wall};
use super::super::{run, Body, Scene};
use super::*;

const VIEW: View = View {
    wide: 0.024,
    pixels: [40, 40],
    each: 2,
};

fn seen(bodies: &[Body], source: Source, eye: Eye, rays: usize) -> Seen {
    let scene = Scene::new(bodies, 0.0).unwrap();
    let all = [source];
    let lit = run(&scene, &all, &order(rays), &|_| true).unwrap();
    look(&scene, &all, &lit, &eye, &VIEW, 1, &|| true).unwrap()
}

/// A matt ball in light from afar, seen under an angle from it:
/// `2/(3 pi) (sin a + (pi - a) cos a) rho E R^2`.
#[test]
fn a_lit_ball_as_the_moon() {
    let skin = ball(DVec3::ZERO, 50.0, 32, false);
    let sun = Pattern::Sun(DVec3::Z);
    let source = Source {
        lumens: Source::from_outside(&sun, &skin, 1000.0),
        shape: Shape::Into(skin.clone()),
        ..point(DVec3::ZERO, DVec3::Z, sun)
    };
    let body = wall("Ball", skin, Finish::matt(0.5));
    for (angle, known) in [(0.0f64, 0.833333), (60.0, 0.507498), (90.0, 0.265258)] {
        let (s, c) = angle.to_radians().sin_cos();
        let to = DVec3::new(s, 0.0, c);
        let eye = Eye {
            at: to * 5000.0,
            along: -to,
            up: DVec3::Y,
        };
        let seen = seen(&[body.clone()], source.clone(), eye, 400_000);
        // m² of a pixel at the ball.
        let pixel = (5.0 * 2.0 * 0.012f64.tan() / 40.0).powi(2);
        let candela: f64 = seen.picture.iter().map(|c| c.xyz[1] * pixel).sum();
        assert!((candela / known - 1.0).abs() < 0.04, "{angle} {candela}");
        if angle == 0.0 {
            let middle = seen.picture[20 * 40 + 20].xyz[1];
            assert!((middle / 159.155 - 1.0).abs() < 0.1, "{middle}");
        }
    }
}

/// A matt lamp shows lumens over pi and its area, in a mirror a part of it.
#[test]
fn a_lamp_seen_straight_and_in_a_mirror() {
    let front = disc(DVec3::ZERO, 100.0, 1.0);
    let level = 1000.0 / (PI * 1e-6 * area(&front));
    let source = Source {
        shape: Shape::Faces(front),
        ..point(DVec3::ZERO, DVec3::Z, Pattern::Matt)
    };
    let mirror = wall(
        "Mirror",
        disc(DVec3::Z * 2000.0, 300.0, -1.0),
        Finish::mirror(0.9),
    );
    let straight = Eye {
        at: DVec3::Z * 1000.0,
        along: DVec3::NEG_Z,
        up: DVec3::Y,
    };
    let back = Eye {
        along: DVec3::Z,
        ..straight
    };
    for (eye, part) in [(straight, 1.0), (back, 0.9)] {
        let seen = seen(&[mirror.clone()], source.clone(), eye, 2000);
        for c in &seen.picture {
            assert!((c.xyz[1] / (part * level) - 1.0).abs() < 1e-9);
        }
        assert_eq!(seen.glaring.len(), 1);
    }
}

/// Half of an even sky before the eye.
#[test]
fn an_eye_under_the_sky() {
    let speck = disc(DVec3::Z * -1000.0, 1.0, 1.0);
    let sky = Sky::new(5, DVec3::Z, DVec3::Z, 1000.0).unwrap();
    let pattern = Pattern::Sky(sky);
    let source = Source {
        lumens: Source::from_outside(&pattern, &speck, 0.0),
        shape: Shape::Into(speck.clone()),
        ..point(DVec3::ZERO, DVec3::Z, pattern)
    };
    let eye = Eye {
        at: DVec3::ZERO,
        along: DVec3::X,
        up: DVec3::Z,
    };
    let seen = seen(&[wall("Speck", speck, Finish::BLACK)], source, eye, 2000);
    assert!((seen.lux - 500.0).abs() < 5.0, "{}", seen.lux);
}

#[test]
fn pixels_that_touch_are_one_group() {
    let all = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0];
    let mut found = groups(&all, 3, |i| all[i] > 0.5);
    found.iter_mut().for_each(|g| g.sort_unstable());
    assert_eq!(found, [vec![0, 4], vec![9], vec![11]]);
}
