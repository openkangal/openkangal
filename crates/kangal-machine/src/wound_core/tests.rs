// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cores against numbers worked out by hand and by two worked examples of
//! the lecture named in the module.

use super::size::{over_gap, warmth};
use super::*;

/// V·s/mm² in a tesla.
const TESLA: f64 = 1e-6;

#[track_caller]
fn close(value: f64, wanted: f64, part: f64) {
    assert!(
        (value / wanted - 1.0).abs() < part,
        "{value} instead of {wanted}"
    );
}

/// 100 kHz, 0.2 T: 0.672 W/cm³ at room temperature.
fn ferrite() -> CoreLoss {
    CoreLoss {
        density: 6.716_78e-4,
        frequency: 1e5,
        flux: 0.2 * TESLA,
        powers: [1.634_929, 2.252_711],
    }
}

fn asked(duty: Duty) -> Asked {
    Asked {
        duty,
        frequency: 1e5,
        flux: 0.3 * TESLA,
        permeability: 2200.0,
        loss: ferrite(),
        filled: 0.4,
        around: 25.0,
        warmer: 40.0,
        size: None,
    }
}

const CHOKE: Duty = Duty::Choke {
    inductance: 1e-4,
    current: 5.0,
    ripple: 2.0,
};

/// 100 µH with 20 turns on 10 x 10 mm, 10 mm of leg on each side.
#[test]
fn a_gap_that_bulges_is_wider() {
    let straight = MU_0 * 400.0 * 100.0 / 1e-4;
    close(straight, 0.502_655, 1e-5);
    close(400.0 * over_gap([10.0, 10.0], 0.704_825, 10.0), 1e-4, 1e-5);
}

#[test]
fn a_face_gives_off_its_heat() {
    close(warmth(25.0, 2.0 / 4000.0).unwrap(), 40.20, 1e-3);
    close(warmth(25.0, 3e-4).unwrap(), 26.26, 1e-3);
    close(warmth(25.0, 7e-4).unwrap(), 52.78, 1e-3);
    assert_eq!(warmth(25.0, 1.0), None);
}

/// 5e-4 V·s, 4 A in both, a window of 150 mm², 30 % metal, on 120 mm² and
/// 11 cm³.
#[test]
fn the_best_swing_parts_the_heat_by_the_power_of_the_flux() {
    let copper = 1.724e-5 * 60.0 * (5e-4f64 * 4.0).powi(2) / (4.0 * 0.3 * 150.0 * 120.0 * 120.0);
    let core = 11_000.0 * ferrite().at(1e5, 1.0);
    let best = best_swing(copper, core, 2.252_711);
    close(best, 0.056_975_7 * TESLA, 1e-4);
    close(copper / (best * best), 0.491_739, 1e-4);
    close(core * best.powf(2.252_711), 0.436_575, 1e-4);
    close(5e-4 / (2.0 * best * 120.0), 36.565, 1e-4);
}

/// With the square of the slope it is `8 / π²`.
#[test]
fn a_triangle_loses_less_than_a_sine() {
    close(triangle(2.0), 0.810_569, 1e-5);
    close(triangle(1.634_929), 0.886_054, 1e-4);
}

#[test]
fn a_choke_has_its_inductance_and_stays_cool() {
    let a = asked(CHOKE);
    let all = wound_core(&a).unwrap();
    assert!(!all.is_empty() && all.len() <= 3);
    for f in &all {
        let n = f.coils[0].turns as f64;
        let s = &f.size;
        let core = s.way() / (MU_0 * 2200.0 * s.section());
        close(n * n / (core + 1.0 / s.over_gap(f.gap)), 1e-4, 1e-6);
        // 6 A at the peak.
        close(f.flux, 6e-4 / (n * s.section()), 1e-9);
        assert!(f.flux <= a.flux * (1.0 + 1e-6));
        assert!(f.warmer <= 40.1);
        close(s.heat_at(25.0, f.warmer), f.copper + f.core, 0.01);
        let wire = f.coils[0].wire;
        let metal = n * wire.count as f64 * 0.25 * PI * wire.diameter.powi(2);
        close(metal, 0.4 * s.window(), 1e-9);
    }
    // One size down does not do it.
    let smaller = Size::row().take_while(|s| s.leg < all[0].size.leg).last();
    let one = Asked { size: smaller, ..a };
    assert!(smaller.is_none() || wound_core(&one).is_err());
}

#[test]
fn a_transformer_turns_its_voltage_down() {
    let a = asked(Duty::Transformer {
        voltage: 300.0,
        out: 12.0,
        load: 5.0,
    });
    let f = &wound_core(&a).unwrap()[0];
    let [first, second] = [0, 1].map(|i| f.coils[i].turns as f64);
    close(second / first, 12.0 / 300.0, 0.5 / second);
    // Half a period of 300 V at 100 kHz.
    close(f.flux, 1.5e-3 / (2.0 * first * f.size.section()), 1e-9);
    assert!(f.gap == 0.0 && f.leakage.unwrap() < 0.05 * f.inductance);
    assert!(f.coils.iter().all(|c| c.factor >= 1.0));
    assert!(f.coils[0].out[1] < f.coils[1].out[0]);
    assert!(f.coils[1].out[1] < f.size.wide);
}

#[test]
fn what_cannot_be_is_refused() {
    let huge = Duty::Choke {
        inductance: 1.0,
        current: 100.0,
        ripple: 1.0,
    };
    let why = wound_core(&asked(huge)).unwrap_err().to_string();
    assert!(why.contains("No core of the row"), "{why}");
    let none = Asked {
        frequency: 0.0,
        ..asked(CHOKE)
    };
    assert!(wound_core(&none).is_err());
}

/// Every outline is closed, and its area is that of core and coil.
#[test]
fn the_bodies_have_closed_outlines() {
    let f = &wound_core(&asked(CHOKE)).unwrap()[0];
    let ends = |p: &Piece| match *p {
        Piece::Line(ends) | Piece::Arc { ends, .. } => ends,
    };
    let near = |a: crate::P, b: crate::P| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9;
    let drawn = f.drawn();
    assert_eq!(drawn.len(), 2);
    for l in drawn.iter().flat_map(|d| &d.loops) {
        for (i, p) in l.iter().enumerate() {
            assert!(near(ends(p)[1], ends(&l[(i + 1) % l.len()])[0]));
        }
    }
    // The core: its outside less both windows and the gap.
    let area = |l: &[Piece]| {
        let one = |p: &Piece| {
            let [a, b] = ends(p);
            0.5 * (a[0] * b[1] - a[1] * b[0])
        };
        l.iter().map(one).sum::<f64>().abs()
    };
    let core = &drawn[0];
    let s = &f.size;
    let whole = 2.0 * (s.leg + s.wide) * (s.high + s.leg);
    close(area(&core.loops[0]), whole, 1e-9);
    close(area(&core.loops[1]), 2.0 * s.window() + f.gap * s.leg, 1e-9);
}
