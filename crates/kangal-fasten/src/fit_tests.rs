// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

const STEEL: Side = Side {
    free: 0.0,
    young: 210_000.0,
    poisson: 0.3,
    expansion: 12e-6,
};

fn fit() -> Fit {
    Fit {
        diameter: 40.0,
        length: 6.0,
        interference: 0.04,
        roughness: 0.0,
        shaft: Side {
            free: 20.0,
            ..STEEL
        },
        hub: Side {
            free: 64.0,
            ..STEEL
        },
        friction: 0.12,
    }
}

/// The same bush and ring as in the reference problem of the engine.
#[test]
fn a_bush_in_a_ring_has_the_pressure_of_lame() {
    let got = fit().joined().unwrap();
    let (a, b, c) = (100.0, 400.0, 1024.0);
    let bush: f64 = (b + a) / (b - a) - 0.3;
    let ring: f64 = (c + b) / (c - b) + 0.3;
    let want = 0.02 * 210_000.0 / (20.0 * (bush + ring));
    assert!((got.pressure - want).abs() < 1e-9 * want);
    assert!((got.shaft + 2.0 * want * b / (b - a)).abs() < 1e-9 * want);
    assert!((got.hub - want * (c + b) / (c - b)).abs() < 1e-9 * want);
    let back = fit().interference_for(got.pressure).unwrap();
    assert!((back - 0.04).abs() < 1e-12);
}

#[test]
fn a_full_shaft_of_the_same_steel_follows_the_short_formula() {
    let mut f = fit();
    f.shaft.free = 0.0;
    let q: f64 = 40.0 / 64.0;
    let want = 0.04 / 40.0 * 210_000.0 * (1.0 - q * q) / 2.0;
    assert!((f.joined().unwrap().pressure - want).abs() < 1e-9 * want);
}

/// DIN 7190-1:2017: 0.4 of both roughnesses is pressed flat, 0.4 of
/// 6.3 + 6.3 um here.
#[test]
fn rough_surfaces_lose_a_part_of_the_interference() {
    let mut f = fit();
    f.roughness = 0.0126;
    let got = f.joined().unwrap();
    assert!((got.works - (0.04 - 0.00504)).abs() < 1e-12, "{got:?}");
    let back = f.interference_for(got.pressure).unwrap();
    assert!((back - 0.04).abs() < 1e-12);
}

#[test]
fn heat_puts_it_together_and_can_let_it_go() {
    let f = fit();
    let rise = f.warmer(0.02).unwrap();
    assert!((rise - 0.06 / (12e-6 * 40.0)).abs() < 1e-9);
    assert!(f.at(0.0, rise).interference < 0.0);
    assert_eq!(f.at(0.0, rise).joined().unwrap().pressure, 0.0);
    assert!((f.at(50.0, 50.0).interference - 0.04).abs() < 1e-15);
}

#[test]
fn a_hub_smaller_than_the_shaft_is_refused() {
    let mut f = fit();
    f.hub.free = 30.0;
    assert!(f.joined().is_err());
}
