// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::hand::breathing_ball;
use crate::radiation::{ball, Around, Skin};
use crate::Medium;
use kangal_linsolve::never;

/// A shell that breathes, one of mass one on a spring, in a medium of density
/// and speed one: the pressure over the velocity is known, so are the added
/// mass, the loss and the new natural frequency.
#[test]
fn a_breathing_shell_is_pushed_as_its_closed_form_says() {
    let skin = Skin::of(&ball([0.0; 3], 1.0, 2), Around::Free).unwrap();
    let area: f64 = skin.pieces.iter().map(|p| p.area).sum();
    // One mode, and a pattern of the same shape imposed from outside.
    let even = vec![1.0; skin.pieces.len()];
    let patterns = [even.clone(), even];
    let medium = Medium::new(1.0, 1.0);
    let range = [0.02, 0.3];
    let transfer = Transfer::of(&skin, &medium, &patterns, &[], range, &never).unwrap();
    let dry = 0.2;
    for frequency in [0.05, 0.1, 0.25] {
        let w = TAU * frequency;
        let gives = 1.0 / c64::new((TAU * dry).powi(2) - w * w, 0.0);
        let known = area * breathing_ball(w) * c64::new(0.0, w);
        // Force one on it, and nothing imposed.
        let alone = Swing {
            frequency,
            weights: vec![gives, c64::default()],
        };
        let got = transfer.pushed(&alone, &[gives, c64::default()]).unwrap();
        let want = 1.0 / (1.0 / gives + known);
        assert!((got.weights[0] - want).norm() < 0.06 * want.norm());
        assert_eq!(got.weights[1], c64::default());
        // The imposed motion pushes the free one.
        let imposed = Swing {
            frequency,
            weights: vec![c64::default(), c64::new(1.0, 0.0)],
        };
        let got = transfer.pushed(&imposed, &[gives, c64::default()]).unwrap();
        assert_eq!(got.weights[1], c64::new(1.0, 0.0));
        assert!((got.weights[0] + known * want).norm() < 0.06 * (known * want).norm());
    }
    let wet = transfer.natural(&[dry]).unwrap()[0];
    let w = TAU * wet;
    let mass = 1.0 + area * breathing_ball(w).im / w;
    let known = dry / mass.sqrt();
    assert!((wet / known - 1.0).abs() < 0.03, "{wet} for {known}");
    assert!(transfer.natural(&[1.0; 3]).is_err());
}

/// Of a long wave only a small part of the pressure carries sound away. It
/// comes out as exactly as the rest, however long the wave.
#[test]
fn the_loss_to_long_waves_is_as_exact_as_the_mass() {
    let skin = Skin::of(&ball([0.0; 3], 1.0, 2), Around::Free).unwrap();
    let area: f64 = skin.pieces.iter().map(|p| p.area).sum();
    let even = [vec![1.0; skin.pieces.len()]];
    let medium = Medium::new(1.0, 1.0);
    for ka in [0.01, 0.1, 0.3, 0.6] {
        let f = ka / TAU;
        let one = Transfer::of(&skin, &medium, &even, &[], [f, f], &never).unwrap();
        let (got, known) = (one.products(f).unwrap()[0] / area, breathing_ball(ka));
        assert!(
            (got.re / known.re - 1.0).abs() < 0.03,
            "{ka}: {got} {known}"
        );
        assert!(
            (got.im / known.im - 1.0).abs() < 0.01,
            "{ka}: {got} {known}"
        );
    }
}
