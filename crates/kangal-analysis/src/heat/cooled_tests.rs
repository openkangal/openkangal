// SPDX-License-Identifier: AGPL-3.0-or-later
use super::super::passing::pressed_air;
use super::*;

fn wall(covering: Covering) -> CooledWall {
    CooledWall {
        gas_film: 1000.0,
        gas: 1600.0,
        coolant: 700.0,
        flux: 3.0,
        fluid: pressed_air(700.0, 1.0),
        holes: HoleRows {
            bore: 0.5,
            length: 2.0,
            apart: 5.0,
        },
        covering,
    }
}

/// Heat into the wall at `t` counted flow by flow, W/m².
fn balance(w: &CooledWall, covered: f64, t: f64) -> f64 {
    let (picked, _) = w.picked_up();
    let leaves = w.coolant + picked * (t - w.coolant);
    let over = w.gas - covered * (w.gas - leaves);
    w.gas_film * (over - t) - w.flux * w.fluid.heat_capacity * (leaves - w.coolant)
}

#[test]
fn without_coolant_it_is_plain_convection() {
    let covering = Covering::Rows {
        mixing: 0.05,
        gas_flux: 100.0,
    };
    let dry = CooledWall {
        flux: 0.0,
        ..wall(covering)
    };
    assert_eq!(dry.seen(30.0), [1000.0, 1600.0]);
}

#[test]
fn the_line_is_the_balance_of_the_flows() {
    let w = wall(Covering::Given(0.4));
    let [film, seen] = w.seen(0.0);
    for t in [700.0, 1100.0, 1500.0] {
        let direct = balance(&w, 0.4, t);
        assert!((film * (seen - t) - direct).abs() < 1e-6 * direct.abs().max(1.0));
    }
    let picked = w.picked_up().0;
    assert!(picked > 0.0 && picked < 1.0, "{picked}");
}

#[test]
fn one_row_is_the_slot_of_the_report() {
    // x / (M s) = 2.5 / (3 · 5 / 100) = 16.67: 1 / (1 + 0.05 · 16.67) = 0.545.
    let w = wall(Covering::Rows {
        mixing: 0.05,
        gas_flux: 100.0,
    });
    assert!((w.covered(1.0) - 0.545_454).abs() < 1e-5);
    let along: Vec<f64> = [1.0, 11.0, 51.0].map(|x| w.covered(x)).to_vec();
    assert!(along.windows(2).all(|p| p[1] > p[0]) && along[2] < 1.0);
}

#[test]
fn an_even_outflow_holds_the_heat_off() {
    let w = wall(Covering::Even);
    let blown = w.flux * w.fluid.heat_capacity / w.gas_film;
    let (picked, _) = w.picked_up();
    let left = 1000.0 * blown / (blown.exp() - 1.0);
    let expected = left + w.flux * w.fluid.heat_capacity * picked;
    assert!((w.seen(0.0)[0] / expected - 1.0).abs() < 1e-12);
    assert!(w.seen(0.0)[1] < wall(Covering::None).seen(0.0)[1]);
}

#[test]
fn better_covered_walls_are_cooler() {
    let seen = |share| wall(Covering::Given(share)).seen(0.0)[1];
    assert!(seen(0.0) > seen(0.3) && seen(0.3) > seen(0.6));
    assert!(seen(0.6) > 700.0);
}
