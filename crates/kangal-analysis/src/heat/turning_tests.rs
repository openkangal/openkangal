// SPDX-License-Identifier: AGPL-3.0-or-later
use super::super::passing::pressed_air;
use super::*;

fn state(shape: TurningShape, speed: f64) -> Turning {
    Turning {
        shape,
        speed,
        fluid: pressed_air(300.0, 0.101_325),
        around: 300.0,
        least: 0.0,
    }
}

/// The number of Reynolds of 1 rad/s at 100 mm.
fn reynolds(t: &Turning) -> f64 {
    0.01 * t.fluid.density / t.fluid.viscosity
}

#[test]
fn a_laminar_disc_has_one_film_all_over() {
    let disc = state(TurningShape::Disc, 100.0);
    let [middle, rim] = [0.0, 100.0].map(|r| disc.film(r).film);
    assert!((middle - rim).abs() < 1e-9 * rim);
    // 0.3286 sqrt(Re) at 0.72; here the air has 0.7125.
    let nusselt = rim * 0.1 / disc.fluid.conductivity;
    let known = 0.3286 * (100.0 * reynolds(&disc)).sqrt();
    assert!((nusselt / known - 1.0).abs() < 0.01, "{nusselt} {known}");
}

#[test]
fn a_fast_disc_is_turbulent_outside() {
    let mut disc = state(TurningShape::Disc, 1.0);
    disc.speed = 1e6 / reynolds(&disc);
    let nusselt = disc.film(100.0).film * 0.1 / disc.fluid.conductivity;
    // The published 0.0196 Re^0.8 for air.
    let known = 0.0196 * 1e6f64.powf(0.8);
    assert!((nusselt / known - 1.0).abs() < 0.01, "{nusselt} {known}");
    assert!(disc.film(100.0).film > 2.0 * disc.film(20.0).film);
    // It grows without a jump.
    for limit in CHANGING {
        let r = 100.0 * (limit / 1e6).sqrt();
        let (before, after) = (disc.film(0.9999 * r).film, disc.film(1.0001 * r).film);
        assert!((after / before - 1.0).abs() < 2e-3);
    }
}

#[test]
fn a_narrow_gap_only_conducts() {
    let slow = state(TurningShape::Annulus { gap: 0.2 }, 10.0);
    let through = slow.fluid.conductivity / 0.2e-3;
    assert!((slow.film(20.0).film - through).abs() < 1e-9 * through);
    let still = state(TurningShape::Facing { gap: 0.2 }, 0.0);
    assert!((still.film(20.0).film - through).abs() < 1e-9 * through);
}

#[test]
fn vortices_in_a_wide_gap_carry_more() {
    let film = |speed| {
        state(TurningShape::Annulus { gap: 2.0 }, speed)
            .film(20.0)
            .film
    };
    let (slow, fast) = (film(10.0), film(3000.0));
    assert!(fast > 3.0 * slow, "{slow} {fast}");
}

#[test]
fn a_shaft_as_measured() {
    // Re = 20 000 with the diameter: Nu = 0.318 · 20000^0.571 = 90.9.
    let mut shaft = state(TurningShape::Shaft, 1.0);
    shaft.speed = 1e4 / reynolds(&shaft);
    let found = shaft.film(100.0);
    let nusselt = found.film * 0.2 / shaft.fluid.conductivity;
    assert!((nusselt - 90.9).abs() < 0.5, "{nusselt}");
    assert!(found.known);
    shaft.speed *= 10.0;
    assert!(!shaft.film(100.0).known);
}

#[test]
fn friction_warms_and_rest_keeps_the_least() {
    // 300 m/s: 0.893 · 300² / (2 · 1006) = 40 K.
    let disc = state(TurningShape::Disc, 3000.0);
    let warmer = disc.film(100.0).around - 300.0;
    assert!((warmer - 40.0).abs() < 0.5, "{warmer}");
    let still = Turning {
        least: 5.0,
        ..state(TurningShape::Disc, 0.0)
    };
    assert_eq!(still.film(50.0).film, 5.0);
    assert_eq!(still.film(50.0).around, 300.0);
}

#[test]
fn thick_fluids_go_with_the_third_root() {
    assert!((laminar(0.72) - 0.3286).abs() < 0.0005);
    assert!((laminar(8000.0) / laminar(1000.0) - 2.0).abs() < 1e-3);
    assert!((laminar(0.175) / laminar(0.7) - 0.5).abs() < 1e-9);
}
