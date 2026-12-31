// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::radiation::ball;
use kangal_linsolve::never;

fn unit() -> Medium {
    Medium::new(1.0, 1.0)
}

fn toward_z() -> Wave {
    Wave {
        way: [0.0, 0.0, 1.0],
        pressure: c64::new(1.0, 0.0),
    }
}

/// The mean over the pieces whose middle lies within 15 degrees of an angle
/// from the source.
fn seen(skin: &Skin, sizes: &[f64], angle: f64) -> f64 {
    let near = |p: &super::super::Piece| {
        let own = (-p.centre[2] / norm(p.centre)).acos();
        (own - angle).abs() < PI / 12.0
    };
    let own = skin.pieces.iter().zip(sizes).filter(|(p, _)| near(p));
    let own: Vec<f64> = own.map(|(_, s)| *s).collect();
    own.iter().sum::<f64>() / own.len() as f64
}

/// A hard ball: towards the source, at its side and behind, from the series
/// of the waves around it.
#[test]
fn a_hard_ball_in_a_wave() {
    let skin = Skin::of(&ball([0.0; 3], 1.0, 2), Around::Free).unwrap();
    for (ka, known) in [
        (0.1, [1.00085, 0.99781, 1.00070]),
        (1.0, [1.41840, 0.97330, 1.06812]),
    ] {
        let made = Thrown::of(&skin, unit(), &[toward_z()], ka / TAU, &never).unwrap();
        let sizes = made.on_skin();
        for (angle, known) in [0.0, 0.5 * PI, PI].into_iter().zip(known) {
            let got = seen(&skin, &sizes, angle);
            assert!((got / known - 1.0).abs() < 0.03, "{ka}: {got} for {known}");
        }
        // Far away the wave is alone again.
        let far = made.at(&[[0.0, 300.0, 0.0]])[0];
        assert!((far - 1.0).abs() < 0.01, "{far}");
    }
}

/// Two places `r` apart in a sound from all sides are alike by
/// `sin(k r)/(k r)`.
#[test]
fn sixty_waves_are_a_sound_from_all_sides() {
    let waves = from_all(60, 1.0);
    for way in [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]] {
        let each = waves.iter().map(|w| (2.0 * dot(w.way, way)).cos() / 60.0);
        let alike: f64 = each.sum();
        assert!((alike - 2f64.sin() / 2.0).abs() < 0.002, "{alike}");
    }
    let energy: f64 = waves.iter().map(|w| w.pressure.norm_sqr()).sum();
    assert!((energy - 1.0).abs() < 1e-12);
    assert_eq!(waves_needed(1.0, 1.0 / TAU, &unit()), 60);
    assert_eq!(waves_needed(5.0, 1.0 / TAU, &unit()), 200);
}

#[test]
fn a_body_on_a_floor_is_refused() {
    let around = Around::Plane {
        point: [0.0, 0.0, -2.0],
        normal: [0.0, 0.0, 1.0],
        hard: true,
    };
    let skin = Skin::of(&ball([0.0; 3], 1.0, 1), around).unwrap();
    assert!(Thrown::of(&skin, unit(), &[toward_z()], 0.1, &never).is_err());
}
