// SPDX-License-Identifier: AGPL-3.0-or-later
//! Known answers of docs/design/light-waves.md: even layers, grooves far
//! finer than the wave, and a separate calculation in another language.

use super::*;
use crate::layers::meet;
use crate::surface::Film;

/// The wave of all tests, nm: sizes are in parts of it.
const WAVE: f64 = 1000.0;

fn bars(period: f64, deep: f64, share: f64, index: Complex, below: Complex) -> Grating {
    let cell = |index, from, to| Cell { index, from, to };
    Grating {
        period: WAVE * period,
        above: 1.0,
        below,
        layers: vec![Layer {
            thick: WAVE * deep,
            cells: vec![cell(index, 0.0, share), cell(Complex::ONE, share, 1.0)],
        }],
        angle: 0.0,
    }
}

fn at(g: Grating, degrees: f64) -> Grating {
    Grating {
        angle: degrees.to_radians(),
        ..g
    }
}

#[test]
fn even_layers_are_a_stack() {
    let even = |index: f64, thick: f64| Layer {
        thick: WAVE * thick,
        cells: vec![Cell {
            index: Complex::from(index),
            from: 0.0,
            to: 1.0,
        }],
    };
    let g = Grating {
        period: 1.3 * WAVE,
        above: 1.0,
        below: Complex::from(1.52),
        layers: vec![even(1.5, 0.3), even(1.7, 0.2)],
        angle: 30f64.to_radians(),
    };
    let film = |index: f64, thick: f64| Film {
        index,
        loss: 0.0,
        thick: WAVE * thick,
    };
    let films = [film(1.5, 0.3), film(1.7, 0.2)];
    for swing in Swing::BOTH {
        let ends = [Complex::ONE, Complex::from(1.52)];
        let want = meet(&films, ends, 0.5, WAVE, swing).unwrap();
        let found = g.shares(WAVE, swing, 3).unwrap();
        let zero = found.of(0).unwrap();
        assert!((zero.back - want.reflected).abs() < 1e-9, "{swing:?}");
        assert!((zero.on - want.passed).abs() < 1e-9, "{swing:?}");
        assert!((found.total() - 1.0).abs() < 1e-9);
    }
}

/// The grooved plate that was also computed by elements: s 0.576242,
/// p 0.295112 there.
#[test]
fn bars_send_light_into_the_first_order() {
    let glass = Complex::from(1.5);
    let g = at(bars(1.2, 0.5, 0.4, Complex::from(2.0), glass), 10.0);
    let want = [
        (Swing::Across, [0.573_484, 0.576_038, 0.576_500], 0.576_242),
        (Swing::Within, [0.291_378, 0.294_615, 0.294_899], 0.295_112),
    ];
    for (swing, by_sum, by_elements) in want {
        for (q, want) in [4, 8, 16].into_iter().zip(by_sum) {
            let found = g.shares(WAVE, swing, q).unwrap();
            let first = found.of(1).unwrap().on;
            assert!((first - want).abs() < 2e-6, "{swing:?} {q}: {first}");
            assert!((found.total() - 1.0).abs() < 1e-9);
        }
        let settled = g.settled(WAVE, swing, 1e-3, &|| false).unwrap();
        assert!(settled.changed < 1e-3);
        assert!((settled.of(1).unwrap().on - by_elements).abs() < 2e-3);
    }
}

#[test]
fn metal_grooves_settle_slowly() {
    let metal = Complex::new(0.22, 6.71);
    let g = at(bars(1.0, 1.0, 0.5, metal, metal), 30.0);
    let want = [
        (Swing::Across, [0.742_32, 0.122_82]),
        (Swing::Within, [0.102_12, 0.842_34]),
    ];
    for (swing, [first, zero]) in want {
        let found = g.shares(WAVE, swing, 16).unwrap();
        // An order runs exactly along the face here.
        let own = [-1, 0].map(|n| found.of(n).unwrap().back);
        assert!((own[0] - first).abs() < 1e-3, "{swing:?}: {own:?}");
        assert!((own[1] - zero).abs() < 1e-3, "{swing:?}: {own:?}");
        assert!(found.orders.iter().map(|o| o.back).sum::<f64>() < 1.0);
    }
}

/// For grooves far finer than the wave the mean of n² counts, or that of
/// 1/n² for the other swing.
#[test]
fn fine_grooves_are_a_layer_of_a_mean_index() {
    let g = bars(0.02, 0.3, 0.4, Complex::from(2.0), Complex::from(1.5));
    let want = [
        (Swing::Across, 0.039_526_7, 2.2f64.sqrt()),
        (Swing::Within, 0.016_692_9, (1.0 / 0.7f64).sqrt()),
    ];
    for (swing, back, mean) in want {
        let found = g.shares(WAVE, swing, 8).unwrap();
        let zero = found.of(0).unwrap().back;
        assert!((zero - back).abs() < 1e-6, "{swing:?}: {zero}");
        let film = Film {
            index: mean,
            loss: 0.0,
            thick: 0.3 * WAVE,
        };
        let ends = [Complex::ONE, Complex::from(1.5)];
        let even = meet(&[film], ends, 0.0, WAVE, swing).unwrap();
        assert!((zero - even.reflected).abs() < 1e-4);
    }
}

#[test]
fn outlines_fill_what_they_should() {
    let of = |outline| Grooves {
        outline,
        deep: 100.0,
        above: 1.0,
        below: Complex::from(1.5),
    };
    let filled = |outline| -> f64 {
        let layers = of(outline).layers(SLICES);
        let own = layers.iter().flat_map(|l| &l.cells);
        let own = own.filter(|c| c.index == Complex::from(1.5));
        own.map(|c| c.to - c.from).sum::<f64>() / layers.len() as f64
    };
    assert!((filled(Outline::Bars(0.3)) - 0.3).abs() < 1e-12);
    for half in [Outline::Saw, Outline::Tooth, Outline::Round] {
        assert!((filled(half) - 0.5).abs() < 1e-12, "{half:?}");
    }
    let layers = of(Outline::Saw).layers(4);
    // The narrow edge is on top, at the end of the period.
    assert_eq!((layers.len(), layers[0].cells[1].from), (4, 0.875));
}

/// Saw teeth of the index 1.5, one wave high, at a period of 12 waves: most
/// of the light goes into the first order, as the thin rule says.
#[test]
fn saw_teeth_send_light_one_way() {
    let own = Grooves {
        outline: Outline::Saw,
        deep: 2.0 * WAVE,
        above: 1.0,
        below: Complex::from(1.5),
    };
    let g = Grating {
        period: 12.0 * WAVE,
        above: 1.0,
        below: Complex::from(1.5),
        layers: own.layers(4),
        angle: 0.0,
    };
    let found = g.shares(WAVE, Swing::Across, 30).unwrap();
    let best = found.orders.iter().max_by(|a, b| a.on.total_cmp(&b.on));
    assert_eq!(best.unwrap().number, 1, "{found:?}");
    assert!((thin_rule(1, 550.0, 550.0, [0.5, 0.5]) - 1.0).abs() < 1e-15);
    // Seen at half the wave the light is in the second order.
    assert!((thin_rule(2, 550.0, 275.0, [0.5, 0.5]) - 1.0).abs() < 1e-12);
    assert!(thin_rule(1, 550.0, 275.0, [0.5, 0.5]) < 1e-12);
}

#[test]
fn what_makes_no_sense_is_refused() {
    let one = Complex::from(1.5);
    let coarse = bars(200.0, 1.0, 0.5, one, one);
    assert!(coarse
        .settled(WAVE, Swing::Across, 1e-3, &|| false)
        .is_err());
    let g = bars(1.0, 1.0, 0.5, one, one);
    let stop = g.settled(WAVE, Swing::Across, 1e-9, &|| true);
    assert_eq!(stop, Err(OpticsError::Stopped));
    let shines = bars(1.0, 1.0, 0.5, Complex::new(1.5, -0.1), one);
    assert!(shines.shares(WAVE, Swing::Across, 4).is_err());
}
