// SPDX-License-Identifier: AGPL-3.0-or-later
//! The laws against numbers worked out apart from this code, and their slopes
//! against differences of the field.

use super::*;
use crate::ElectroError;

/// `A/mm` in an A/m, V·s/mm² in a T and J/mm³ in a J/m³.
const MILLI: f64 = 1e-3;
const TESLA: f64 = 1e-6;
const JOULE: f64 = 1e-9;

/// `H = a B + c B⁹`, A/m over T, through points so near that the curve between
/// them is as good as this law.
fn power(a: f64, c: f64) -> BhCurve {
    let points: Vec<[f64; 2]> = (1..=2300)
        .map(|i| {
            let b = 0.001 * f64::from(i);
            [(a * b + c * b.powi(9)) * MILLI, b * TESLA]
        })
        .collect();
    BhCurve::new(&points).unwrap()
}

#[track_caller]
fn near(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() < part, "{got} instead of {want}");
}

/// The slope is that of the field, and symmetric; the field that of the energy.
#[track_caller]
fn belongs(answer: impl Fn(V3) -> Answer, b: V3, part: f64) {
    let at = answer(b);
    let step = 1e-4 * norm(b);
    let size = at
        .slope
        .iter()
        .map(|r| norm(*r))
        .fold(0.0, kangal_field::larger);
    for k in 0..3 {
        let ends = [-1.0, 1.0].map(|way| {
            let mut p = b;
            p[k] += way * step;
            answer(p)
        });
        for i in 0..3 {
            let slope = (ends[1].h[i] - ends[0].h[i]) / (2.0 * step);
            let own = at.slope[i][k];
            assert!((slope - own).abs() < part * size, "{i} {k}: {slope} {own}");
            assert!((own - at.slope[k][i]).abs() < 1e-9 * size);
        }
        let h = (ends[1].energy - ends[0].energy) / (2.0 * step);
        assert!((h - at.h[k]).abs() < part * norm(at.h), "{k}: {h}");
    }
}

#[test]
fn a_stack_of_straight_steel_has_two_permeabilities() {
    let s = Stack::new(Law::Straight(5000.0), [0.0, 0.0, 2.0], 0.95).unwrap();
    let b = [0.6 * TESLA, -0.3 * TESLA, 0.2 * TESLA];
    let h = s.answer(b).h;
    near(b[0] / (MU_0 * h[0]), 4750.05, 1e-9);
    near(b[1] / (MU_0 * h[1]), 4750.05, 1e-9);
    near(b[2] / (MU_0 * h[2]), 19.924_288, 1e-7);
    belongs(|b| s.answer(b), b, 1e-7);
}

#[test]
fn a_stack_with_a_curve_has_more_flux_in_its_steel() {
    let steel = Law::Curve(power(80.0, 8.0));
    let s = Stack::new(steel, [0.0, 0.0, 1.0], 0.95).unwrap();
    let b = [1.2 * TESLA, 0.5 * TESLA, 0.3 * TESLA];
    let h = s.answer(b).h;
    for (h, want) in h.iter().zip([250.952_277, 104.563_449, 11_993.242_583]) {
        near(h / MILLI, want, 1e-4);
    }
    let inside = s.in_steel(b);
    near(inside[0] / TESLA, 1.263_141_3, 1e-6);
    near(inside[1] / TESLA, 0.526_308_9, 1e-6);
    near(inside[2] / TESLA, 0.3, 1e-12);
    belongs(|b| s.answer(b), b, 1e-3);
}

/// The way through the sheets may lie anywhere.
#[test]
fn a_turned_stack_answers_turned() {
    let steel = || Law::Curve(power(80.0, 8.0));
    let along = Stack::new(steel(), [0.0, 0.0, 1.0], 0.9).unwrap();
    let turned = Stack::new(steel(), [1.0, 0.0, 0.0], 0.9).unwrap();
    let a = along.answer([1.1 * TESLA, 0.4 * TESLA, 0.2 * TESLA]).h;
    let b = turned.answer([0.2 * TESLA, 1.1 * TESLA, 0.4 * TESLA]).h;
    for k in 0..3 {
        near(b[(k + 1) % 3], a[k], 1e-9);
    }
    assert!(Stack::new(steel(), [0.0; 3], 0.9).is_err());
    assert!(Stack::new(steel(), [0.0, 0.0, 1.0], 1.2).is_err());
}

#[test]
fn a_grain_has_its_curves_on_its_axes_and_ellipses_between() {
    let grain = Grain::new([1.0, 0.0, 0.0], [power(20.0, 0.4), power(150.0, 12.0)]).unwrap();
    let wanted = [
        (0.0, [30.242, 0.0], 17.4514),
        (30.0, [43.998, 126.244], 50.9870),
        (55.0, [45.404, 214.344], 102.1589),
        (90.0, [0.0, 322.254], 143.2930),
    ];
    for (degrees, h, energy) in wanted {
        let angle = f64::to_radians(degrees);
        let b = [1.3 * TESLA * angle.cos(), 0.0, 1.3 * TESLA * angle.sin()];
        let own = grain.answer(b);
        for (got, want) in [(own.h[0], h[0]), (own.h[2], h[1])] {
            let off = (got / MILLI - want).abs();
            assert!(off < 1e-3 * 322.0, "{degrees}: {got} instead of {want}");
        }
        near(own.energy / JOULE, energy, 1e-3);
        belongs(|b| grain.answer(b), b, 2e-3);
    }
    // A stack of it is stiffer through the sheets.
    let stack = Stack::new(Law::Grain(grain), [0.0, 1.0, 0.0], 0.95).unwrap();
    belongs(
        |b| stack.answer(b),
        [0.9 * TESLA, 0.1 * TESLA, 0.5 * TESLA],
        2e-3,
    );
}

/// Br 1.25 T, Hc 1000 kA/m at 20 °C; less by 0.11 % and 0.55 % for a degree.
fn magnet(celsius: f64) -> MagnetCurve {
    let warmer = celsius - 20.0;
    let kept = 1.25 * TESLA * (1.0 - 0.0011 * warmer);
    let coercivity = 1000.0 * (1.0 - 0.0055 * warmer);
    // The width of the bend stays at 25 kA/m.
    MagnetCurve::new(kept, coercivity, 1.05, 25.0 / coercivity).unwrap()
}

/// Where the magnet works against the load line `B = -μ0 P H`.
fn works(m: &MagnetCurve, line: f64, share: f64) -> [f64; 2] {
    let (mut low, mut high) = (0.0, 1.3 * TESLA);
    for _ in 0..200 {
        let b = 0.5 * (low + high);
        let h = m.answer([0.0, 0.0, b], [0.0, 0.0, 1.0], share).h[2];
        // More flux: less against it.
        if -MU_0 * line * h > b {
            low = b;
        } else {
            high = b;
        }
    }
    [low, -low / (MU_0 * line)]
}

#[test]
fn a_hot_magnet_loses_strength_and_keeps_the_loss() {
    let rows = [
        (1.0, 0.609_76, -485.23, 0.491_88, -391.43, 0.9064, 0.552_68),
        (0.5, 0.403_23, -641.75, 0.262_50, -417.78, 0.7315, 0.294_94),
    ];
    let (cold, hot) = (magnet(20.0), magnet(120.0));
    near(hot.knee(), -393.1, 1e-3);
    for (line, b20, h20, b120, h120, left, back) in rows {
        let [b, h] = works(&cold, line, 1.0);
        near(b / TESLA, b20, 1e-4);
        near(h, h20, 1e-4);
        assert!(cold.share_after(h, 1.0) > 0.999);
        let [b, h] = works(&hot, line, 1.0);
        near(b / TESLA, b120, 1e-4);
        near(h, h120, 1e-4);
        let share = hot.share_after(h, 1.0);
        near(share, left, 2e-4);
        // The same field once more takes nothing more away.
        let again = works(&hot, line, share);
        near(again[0], b, 1e-9);
        near(hot.share_after(again[1], share), share, 1e-9);
        near(works(&cold, line, share)[0] / TESLA, back, 2e-4);
    }
    assert!(MagnetCurve::is_beyond(0.7315) && !MagnetCurve::is_beyond(0.9064));
}

#[test]
fn the_field_of_a_magnet_is_the_slope_of_its_energy() {
    let hot = magnet(120.0);
    let kept = [0.0, 0.6, 0.8];
    for (level, share) in [(0.9, 1.0), (0.3, 1.0), (0.2, 0.7), (-0.4, 0.7), (-0.9, 1.0)] {
        let b = [0.1 * TESLA, 0.6 * level * TESLA, 0.8 * level * TESLA];
        belongs(|b| hot.answer(b, kept, share), b, 1e-2);
    }
    // Nothing against it: the energy is counted from there.
    let still = hot.answer([0.0, 0.0, 1.1125 * TESLA], [0.0, 0.0, 1.0], 1.0);
    assert!(still.h[2].abs() < 1e-3 && still.energy.abs() < 1e-3 * JOULE);
    // Its permeability would make more of it than there is.
    let bad = MagnetCurve::new(0.4 * TESLA, 1000.0, 1.5, 0.025);
    assert!(matches!(bad, Err(ElectroError::BadValue(_))));
}
