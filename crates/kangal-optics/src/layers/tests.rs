// SPDX-License-Identifier: AGPL-3.0-or-later
//! Known answers of docs/design/light-waves.md: closed forms, and a separate
//! calculation in another language.

use super::*;

fn film(index: f64, loss: f64, thick: f64) -> Film {
    Film { index, loss, thick }
}

fn ends(n: f64) -> [Complex; 2] {
    [Complex::ONE, Complex::from(n)]
}

#[test]
fn three_layers_calm_the_light_over_all_colours() {
    let films = [
        film(1.38, 0.0, 550.0 / 4.0 / 1.38),
        film(2.05, 0.0, 550.0 / 2.0 / 2.05),
        film(1.62, 0.0, 550.0 / 4.0 / 1.62),
    ];
    let want = [
        (450.0, 0.001_946_68, 63.2394),
        (550.0, 0.002_398_38, 180.0),
        (650.0, 0.000_147_55, -150.3031),
    ];
    for (nm, share, phase) in want {
        let m = meet(&films, ends(1.52), 0.0, nm, Swing::Across).unwrap();
        assert!((m.reflected - share).abs() < 1e-8, "{nm}: {m:?}");
        assert!((m.reflected + m.passed - 1.0).abs() < 1e-12);
        let off = (m.back.phase().to_degrees() - phase).rem_euclid(360.0);
        assert!(off.min(360.0 - off) < 1e-3, "{nm}: {off}");
    }
}

#[test]
fn only_the_metal_in_a_stack_takes_light() {
    let films = [
        film(1.46, 0.0, 200.0),
        film(0.06, 3.6, 50.0),
        film(1.46, 0.0, 200.0),
    ];
    let m = meet(&films, ends(1.52), 0.0, 1000.0, Swing::Across).unwrap();
    assert!((m.reflected - 0.777_272_8).abs() < 1e-7, "{m:?}");
    assert!((m.passed - 0.192_612_1).abs() < 1e-7);
    assert!((m.taken[1] - 0.030_115_1).abs() < 1e-7);
    assert!(m.taken[0].abs() < 1e-12 && m.taken[2].abs() < 1e-12);
    // As thick as a hand it is dark and nothing overflows.
    let thick = [film(0.06, 3.6, 1e8)];
    let m = meet(&thick, ends(1.52), 0.3, 1000.0, Swing::Within).unwrap();
    assert!(m.passed == 0.0 && (m.reflected + m.taken[0] - 1.0).abs() < 1e-12);
}

#[test]
fn the_shares_are_those_of_the_coating() {
    let film = film(3.0, 0.1, 100.0);
    let s = 40f64.to_radians().sin();
    let coated = crate::surface::stack(std::iter::once(film), [1.0, 1.52], s, 550.0);
    let both = Swing::BOTH.map(|w| meet(&[film], ends(1.52), s, 550.0, w).unwrap());
    let mean = |of: fn(&Met) -> f64| 0.5 * (of(&both[0]) + of(&both[1]));
    assert!((mean(|m| m.reflected) - coated.reflected).abs() < 1e-12);
    assert!((mean(|m| m.passed) - coated.passed).abs() < 1e-12);
}

fn plate(loss: f64, thick: f64) -> Plate {
    Plate {
        around: 1.0,
        index: 1.5168,
        loss,
        thick,
        front: Vec::new(),
        rear: Vec::new(),
    }
}

#[test]
fn a_thick_plate_adds_light_and_not_waves() {
    let straight = plate(0.0, 1.0).meet(0.0, 550.0, Swing::Across).unwrap();
    assert!((straight.reflected - 0.080_917_3).abs() < 1e-7);
    assert!((straight.passed - 0.919_082_7).abs() < 1e-7);
    let s = 60f64.to_radians().sin();
    for (swing, want) in [(Swing::Across, 0.308_448_8), (Swing::Within, 0.003_135_2)] {
        let m = plate(0.0, 1.0).meet(s, 550.0, swing).unwrap();
        assert!((m.reflected - want).abs() < 1e-7, "{m:?}");
        assert!((m.reflected + m.passed - 1.0).abs() < 1e-12);
    }
    let dim = plate(1e-6, 10.0).meet(0.0, 550.0, Swing::Across).unwrap();
    assert!((dim.reflected - 0.066_687_0).abs() < 1e-7, "{dim:?}");
    assert!((dim.passed - 0.730_875_8).abs() < 1e-7);
}
