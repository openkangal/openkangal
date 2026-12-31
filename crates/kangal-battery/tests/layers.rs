// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cell worked out from its layers.

use kangal_battery::layers::{as_circuit, draw, Layers, MEASURED_AT};
use kangal_battery::{library, run, Cooling, Draw, Load, Pack, Start, Wiring};

const NEVER: &dyn Fn() -> bool = &|| false;

/// Slowly drawn it gives its capacity at its open voltage; faster it gives
/// less. What the cell gave less what came out is its heat.
#[test]
fn slow_and_fast() {
    let l = Layers::published();
    let capacity = l.capacity().unwrap();
    let mut last = f64::INFINITY;
    for rate in [0.05, 0.5, 1.0, 1.5] {
        let d = draw(&l, rate * 5.0, MEASURED_AT, NEVER).unwrap();
        println!(
            "{rate} C: {:.3} Ah of {capacity:.3}, mean {:.3} V, {:.0} s",
            d.given,
            d.mean,
            d.points.last().unwrap().time
        );
        assert!(d.whole && d.given < last && d.heat > 0.0);
        last = d.given;
        let open: f64 = (d.points.windows(2))
            .map(|w| 0.5 * (w[0].open + w[1].open) * (w[1].given - w[0].given) * 3600.0)
            .sum();
        assert!(
            ((open - d.energy) / d.heat - 1.0).abs() < 0.02,
            "{} {}",
            open - d.energy,
            d.heat
        );
    }
    let slow = draw(&l, 0.05, MEASURED_AT, NEVER).unwrap();
    assert!((slow.given / capacity - 1.0).abs() < 0.01, "{}", slow.given);
}

/// Half the area is half the cell; thick layers stand a current worse.
#[test]
fn sizes_change_it_as_they_must() {
    let l = Layers::published();
    let half = Layers {
        area: 0.5 * l.area,
        ..l
    };
    let [a, b] = [(l, 5.0), (half, 2.5)].map(|(l, i)| draw(&l, i, MEASURED_AT, NEVER).unwrap());
    assert!((a.given / b.given - 2.0).abs() < 1e-6 && (a.mean - b.mean).abs() < 1e-9);
    let mut thick = l;
    thick.negative.thickness *= 1.5;
    thick.positive.thickness *= 1.5;
    let share = |l: &Layers| {
        let c = l.capacity().unwrap();
        draw(l, c, MEASURED_AT, NEVER).unwrap().given / c
    };
    assert!(share(&thick) < share(&l) - 0.02);
    // The faster it is charged, the nearer the graphite gets to lithium, as
    // long as the highest voltage does not end the charge first; a cell with
    // too little graphite is there sooner.
    let nearest = |l: &Layers, i: f64| {
        let d = draw(l, i, MEASURED_AT, NEVER).unwrap();
        let least = d.points.iter().map(|p| p.negative);
        let least = least.fold(f64::INFINITY, f64::min);
        println!("{i} A: {least:.4} V, {:.2} Ah", d.given);
        assert_eq!(d.plates, least < 0.0);
        least
    };
    let all = [-0.5, -2.5, -5.0].map(|i| nearest(&l, i));
    assert!(
        all.windows(2).all(|w| w[1] < w[0]) && all[0] > 0.03,
        "{all:?}"
    );
    // At 0.95 it is 95.7 % full at 4.2 V; at 0.9 it would be full before.
    let mut thin = l;
    thin.negative.thickness *= 0.95;
    assert!(nearest(&thin, -2.5) < all[1]);
}

/// The circuit made from the layers gives nearly the same discharge.
#[test]
fn the_circuit_answers_like_the_layers() {
    let l = Layers::published();
    let like = library::known("power_18650").unwrap().cell;
    let cell = as_circuit(&l, MEASURED_AT, like).unwrap();
    for (charge, r) in [0.1, 0.5, 0.9].map(|c| (c, cell.resistance(c, MEASURED_AT))) {
        println!("{charge}: {:.1} mohm", 1e3 * r);
        assert!((0.005..0.12).contains(&r));
    }
    let start = Start {
        charge: 1.0,
        kelvin: MEASURED_AT,
    };
    for amps in [2.5, 5.0] {
        let pack = Pack::even(cell.clone(), 1, 1, Wiring::default());
        let load = Load::constant(Draw::Current, amps, 1e5);
        // Held at one temperature.
        let cooling = Cooling::even(1, 1e4, MEASURED_AT);
        let a = run(&pack, &load, &cooling, start, 50, NEVER).unwrap();
        let b = draw(&l, amps, MEASURED_AT, NEVER).unwrap();
        println!("{amps} A: {:.3} and {:.3} Ah", a.given, b.given);
        assert!(
            (a.given / b.given - 1.0).abs() < 0.05,
            "{} {}",
            a.given,
            b.given
        );
        assert!((a.energy / b.energy - 1.0).abs() < 0.05);
    }
}
